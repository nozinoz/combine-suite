//! HV-121: the stems model as its own hash-checked download (1.0.1).
//!
//! The model set (htdemucs.onnx, onnxruntime.dll, the OpenVINO runtime files and the Visual C++ runtime
//! that goes with them, as in tools/stems/README.md) is published as release assets of the public repo
//! beside a small manifest, `harvesta-model.txt`, built by tools\publish-model.ps1:
//!
//! ```text
//! models=1                          informative: the set's label
//! base=https://.../download/models/ optional; default: the folder of the manifest's own URL
//! file=openvino/onnxruntime.dll|<sha256>|<size>|<asset name>
//! ```
//! `sync` makes the data folder's `models` match the manifest: a file whose size and SHA-256 already match
//! is kept (never downloaded again, which is also why an update of Harvesta never touches the model); any
//! other is downloaded to `<name>.part`, hashed while it arrives, and only a file whose size and hash match
//! is put in place. A refused download leaves nothing behind. `stems::separate_blocker` looks at the
//! files each time, so stems work as soon as the files are in place, with no restart.
//!
//! A models folder copied from another laptop (the offline gig laptop) needs no manifest: the files are
//! used as they are; `sync` is only for fetching and refreshing.
//! The weights are never in git (tools/stems/README.md); nothing here ships them.

use sha2::{Digest, Sha256};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Sender};
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// The model manifest on the public releases repo (a permanent release named `models`, files replaced in place).
pub const MANIFEST_URL: &str = "https://github.com/nozinoz/combine-suite-releases/releases/download/models/harvesta-model.txt";
/// `HARVESTA_MODEL_URL` replaces it in a test build only (tests with a local server); a final build ignores it.
pub fn manifest_url() -> String {
    crate::build_info::env_override("HARVESTA_MODEL_URL").unwrap_or_else(|| MANIFEST_URL.to_string())
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Entry {
    /// relative to the models folder, `/` separated
    pub path: String,
    pub sha256: String,
    pub size: u64,
    /// the release asset's file name
    pub asset: String,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct ModelManifest {
    pub label: String,
    pub base: Option<String>,
    pub files: Vec<Entry>,
}

/// Only plain relative paths to model-set file types: no `..`, no drive, no absolute path.
fn safe_path(p: &str) -> bool {
    let l = p.to_ascii_lowercase();
    !p.is_empty()
        && !p.starts_with('/')
        && !p.contains(['\\', ':'])
        && p.split('/').all(|c| !c.is_empty() && c != "." && c != "..")
        && (l.ends_with(".onnx") || l.ends_with(".dll") || l.ends_with(".json"))
}

impl ModelManifest {
    pub fn parse(text: &str) -> Result<ModelManifest, String> {
        let mut m = ModelManifest::default();
        for line in text.lines() {
            let Some((k, v)) = line.trim_end_matches('\r').split_once('=') else { continue };
            match k.trim() {
                "models" => m.label = v.trim().to_string(),
                "base" => m.base = Some(v.trim().to_string()).filter(|b| !b.is_empty()),
                "file" => {
                    let f: Vec<&str> = v.split('|').collect();
                    if f.len() != 4 {
                        return Err(format!("a line of the model list is not understood: '{v}'"));
                    }
                    let e = Entry { path: f[0].trim().to_string(), sha256: f[1].trim().to_ascii_lowercase(), size: f[2].trim().parse().map_err(|_| format!("the size of {} is not a number", f[0]))?, asset: f[3].trim().to_string() };
                    if !safe_path(&e.path) {
                        return Err(format!("the model list names a file that is not allowed: '{}'", e.path));
                    }
                    if e.sha256.len() != 64 || !e.sha256.chars().all(|c| c.is_ascii_hexdigit()) || e.size == 0 || e.asset.is_empty() || e.asset.contains(['/', '\\']) {
                        return Err(format!("the model list entry for {} is incomplete", e.path));
                    }
                    m.files.push(e);
                }
                _ => {}
            }
        }
        if m.files.is_empty() {
            return Err("the model list has no files".into());
        }
        Ok(m)
    }
}

/// What the downloader is doing, for Preferences and the stems messages.
#[derive(Clone, Debug, PartialEq)]
pub enum ModelState {
    Idle,
    Checking,
    /// the files are in place and match the list
    UpToDate,
    Downloading { file: String, index: usize, count: usize, done: u64, total: u64 },
    Failed(String),
}

impl ModelState {
    pub fn text(&self) -> String {
        match self {
            ModelState::Idle => "The stem model has not been checked.".into(),
            ModelState::Checking => "Checking the stem model...".into(),
            ModelState::UpToDate => "The stem model is in place.".into(),
            ModelState::Downloading { file, index, count, done, total } => {
                format!("Downloading the stem model: {file} ({}/{count}), {} of {} MB", index + 1, done >> 20, total >> 20)
            }
            ModelState::Failed(e) => format!("The stem model could not be downloaded: {e}"),
        }
    }
}

/// What a `sync` did.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Report {
    pub downloaded: Vec<String>,
    pub kept: Vec<String>,
}

pub(crate) fn agent() -> ureq::Agent {
    use ureq::tls::{TlsConfig, TlsProvider};
    ureq::Agent::config_builder()
        .tls_config(TlsConfig::builder().provider(TlsProvider::NativeTls).build())
        .timeout_connect(Some(Duration::from_secs(15)))
        .timeout_recv_body(Some(Duration::from_secs(120)))
        .user_agent(format!("DECKS/{}", crate::version()))
        .build()
        .into()
}

pub(crate) fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

/// SHA-256 of a file, or None when it cannot be read.
pub fn file_sha256(p: &Path) -> Option<String> {
    let mut f = std::fs::File::open(p).ok()?;
    let (mut h, mut buf) = (Sha256::new(), vec![0u8; 1 << 20]);
    loop {
        let n = f.read(&mut buf).ok()?;
        if n == 0 {
            return Some(hex(&h.finalize()));
        }
        h.update(&buf[..n]);
    }
}

/// The file in place matches its entry (size first, then the hash).
fn matches(dir: &Path, e: &Entry) -> bool {
    let p = dir.join(&e.path);
    std::fs::metadata(&p).map(|m| m.len() == e.size).unwrap_or(false) && file_sha256(&p).as_deref() == Some(e.sha256.as_str())
}

/// Make `dir` match the manifest at `url`: fetch what is missing or different, keep what matches.
/// `progress` is called as bytes arrive. Blocking: run it off the UI thread (`ModelDownloader` does).
pub fn sync(url: &str, dir: &Path, progress: &mut dyn FnMut(ModelState)) -> Result<Report, String> {
    let ag = agent();
    progress(ModelState::Checking);
    let text = ag.get(url).call().map_err(net_error)?.body_mut().with_config().limit(256 * 1024).read_to_string().map_err(net_error)?;
    let m = ModelManifest::parse(&text)?;
    let base = m.base.clone().unwrap_or_else(|| url.rsplit_once('/').map(|(b, _)| format!("{b}/")).unwrap_or_default());
    let base = if base.ends_with('/') { base } else { format!("{base}/") };
    std::fs::create_dir_all(dir).map_err(|e| format!("cannot make the models folder: {e}"))?;
    let mut rep = Report::default();
    for (i, e) in m.files.iter().enumerate() {
        if matches(dir, e) {
            rep.kept.push(e.path.clone());
            continue;
        }
        let dest = dir.join(&e.path);
        if let Some(parent) = dest.parent() {
            std::fs::create_dir_all(parent).map_err(|x| x.to_string())?;
        }
        let part = dest.with_file_name(format!("{}.part", dest.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()));
        let r = download_one(&ag, &format!("{base}{}", e.asset), &part, e, &mut |done| {
            progress(ModelState::Downloading { file: e.path.clone(), index: i, count: m.files.len(), done, total: e.size });
        });
        if let Err(x) = r {
            let _ = std::fs::remove_file(&part);
            return Err(format!("{}: {x}", e.path));
        }
        // only a file that matched is put in place; the old one (if any) is replaced in one step
        let _ = std::fs::remove_file(&dest);
        std::fs::rename(&part, &dest).map_err(|x| format!("{}: cannot put the file in place ({x})", e.path))?;
        rep.downloaded.push(e.path.clone());
    }
    Ok(rep)
}

pub(crate) fn download_one(ag: &ureq::Agent, url: &str, part: &Path, e: &Entry, on_bytes: &mut dyn FnMut(u64)) -> Result<(), String> {
    let resp = ag.get(url).call().map_err(net_error)?;
    let mut body = resp.into_body().into_with_config().limit(e.size + 1).reader();
    let mut f = std::fs::File::create(part).map_err(|x| x.to_string())?;
    let (mut h, mut buf, mut got, mut last) = (Sha256::new(), vec![0u8; 256 * 1024], 0u64, 0u64);
    loop {
        let n = body.read(&mut buf).map_err(|x| format!("the download stopped: {x}"))?;
        if n == 0 {
            break;
        }
        f.write_all(&buf[..n]).map_err(|x| x.to_string())?;
        h.update(&buf[..n]);
        got += n as u64;
        if got - last >= 1 << 20 || got == e.size {
            last = got;
            on_bytes(got);
        }
    }
    f.sync_all().map_err(|x| x.to_string())?;
    drop(f);
    if got != e.size || hex(&h.finalize()) != e.sha256 {
        return Err("the download did not match its checksum and was thrown away".into());
    }
    Ok(())
}

pub(crate) fn net_error(e: ureq::Error) -> String {
    match e {
        ureq::Error::StatusCode(404) => "not found on the server".into(),
        ureq::Error::StatusCode(c) => format!("the server answered {c}"),
        ureq::Error::Io(e) => format!("no connection ({e})"),
        e => e.to_string(),
    }
}

/// Both files stems need are in the models folder (what `stems::separate_blocker` asks).
pub fn models_present(dir: &Path) -> bool {
    ["onnxruntime.dll", "htdemucs.onnx"].iter().all(|f| dir.join(f).is_file())
}

/// The status-bar texts when stems cannot be made because the model is not there. Short enough for the bar at
/// 1280 px (the full reason is in the health log and in the Preferences note); both point at the download.
pub const LINE_BUDGET: usize = 90;
pub const NO_MODEL_LINE: &str = "No stem model yet. Download in Preferences > Stems model or Combine Package Manager.";
pub fn no_stems_line(deck: impl std::fmt::Display) -> String {
    format!("Deck {deck}: no stems. Download stem model in Preferences > Stems model or Package Manager.")
}

/// Why a download did not start while a deck plays or DJ power mode is on.
pub const WAIT_TEXT: &str = "wait until no deck plays and DJ power mode is off";

enum Cmd {
    Sync,
}

/// The one downloader of this run (started on first use): Preferences and the stems messages share it.
pub fn global() -> &'static ModelDownloader {
    static G: std::sync::OnceLock<ModelDownloader> = std::sync::OnceLock::new();
    G.get_or_init(|| ModelDownloader::start(manifest_url(), crate::stems::models_dir()))
}

/// The downloader the Preferences page and the stems message use: a thread and the state to show.
pub struct ModelDownloader {
    state: Arc<Mutex<ModelState>>,
    tx: Sender<Cmd>,
}

impl ModelDownloader {
    /// `dir` is the models folder, `url` the manifest (`manifest_url()`).
    pub fn start(url: String, dir: PathBuf) -> ModelDownloader {
        let state = Arc::new(Mutex::new(ModelState::Idle));
        let (tx, rx) = channel::<Cmd>();
        let st = state.clone();
        let _ = std::thread::Builder::new().name("model-download".into()).spawn(move || {
            while let Ok(Cmd::Sync) = rx.recv() {
                let set = |s: ModelState| {
                    if let Ok(mut g) = st.lock() {
                        *g = s;
                    }
                };
                match sync(&url, &dir, &mut |s| set(s)) {
                    Ok(r) => {
                        crate::health::event("stem_model", &format!("{} downloaded, {} already in place", r.downloaded.len(), r.kept.len()));
                        set(ModelState::UpToDate)
                    }
                    Err(e) => {
                        crate::health::event("stem_model", &format!("failed: {e}"));
                        set(ModelState::Failed(e))
                    }
                }
            }
        });
        ModelDownloader { state, tx }
    }
    /// Start fetching (ignored while a fetch is running). Like the updater (HV-118), nothing is fetched
    /// while a deck plays or DJ power mode is on: the state then says why and nothing is downloaded.
    pub fn download(&self) {
        let busy = matches!(self.state(), ModelState::Checking | ModelState::Downloading { .. });
        if busy {
            return;
        }
        if crate::update::busy() {
            if let Ok(mut g) = self.state.lock() {
                *g = ModelState::Failed(WAIT_TEXT.into());
            }
            return;
        }
        let _ = self.tx.send(Cmd::Sync);
    }
    pub fn state(&self) -> ModelState {
        self.state.lock().map(|s| s.clone()).unwrap_or(ModelState::Idle)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;
    use std::io::{BufRead, BufReader};
    use std::net::TcpListener;

    /// A tiny local HTTP server: path -> bytes, with a count of the requests for each path.
    struct Server {
        port: u16,
        hits: Arc<Mutex<HashMap<String, u32>>>,
        files: Arc<Mutex<HashMap<String, Vec<u8>>>>,
    }
    fn serve() -> Server {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = l.local_addr().unwrap().port();
        let hits: Arc<Mutex<HashMap<String, u32>>> = Arc::default();
        let files: Arc<Mutex<HashMap<String, Vec<u8>>>> = Arc::default();
        let (h, f) = (hits.clone(), files.clone());
        std::thread::spawn(move || {
            for s in l.incoming().flatten() {
                let (h, f) = (h.clone(), f.clone());
                std::thread::spawn(move || {
                    let mut r = BufReader::new(s.try_clone().unwrap());
                    let mut line = String::new();
                    if r.read_line(&mut line).is_err() {
                        return;
                    }
                    let path = line.split_whitespace().nth(1).unwrap_or("/").to_string();
                    loop {
                        let mut l2 = String::new();
                        if r.read_line(&mut l2).unwrap_or(0) <= 2 {
                            break;
                        }
                    }
                    *h.lock().unwrap().entry(path.clone()).or_insert(0) += 1;
                    let body = f.lock().unwrap().get(&path).cloned();
                    let mut s = s;
                    match body {
                        Some(b) => {
                            let _ = write!(s, "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", b.len());
                            let _ = s.write_all(&b);
                        }
                        None => {
                            let _ = write!(s, "HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
                        }
                    }
                });
            }
        });
        Server { port, hits, files }
    }
    impl Server {
        fn url(&self, p: &str) -> String {
            format!("http://127.0.0.1:{}/{p}", self.port)
        }
        fn put(&self, p: &str, b: Vec<u8>) {
            self.files.lock().unwrap().insert(format!("/{p}"), b);
        }
        fn hits(&self, p: &str) -> u32 {
            *self.hits.lock().unwrap().get(&format!("/{p}")).unwrap_or(&0)
        }
    }
    fn blob(seed: u8, n: usize) -> Vec<u8> {
        (0..n).map(|i| (i as u8).wrapping_mul(31).wrapping_add(seed)).collect()
    }
    fn sha(b: &[u8]) -> String {
        hex(&Sha256::digest(b))
    }
    fn tmp(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("hv_modeldl_{tag}_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        d
    }
    /// A server with a three-file model set (one in a subfolder) and its manifest.
    fn model_set(s: &Server, a: &[u8], b: &[u8], c: &[u8]) {
        s.put("htdemucs.onnx", a.to_vec());
        s.put("onnxruntime.dll", b.to_vec());
        s.put("openvino__onnxruntime.dll", c.to_vec());
        let m = format!(
            "models=1\nfile=htdemucs.onnx|{}|{}|htdemucs.onnx\nfile=onnxruntime.dll|{}|{}|onnxruntime.dll\nfile=openvino/onnxruntime.dll|{}|{}|openvino__onnxruntime.dll\n",
            sha(a),
            a.len(),
            sha(b),
            b.len(),
            sha(c),
            c.len()
        );
        s.put("harvesta-model.txt", m.into_bytes());
    }

    #[test]
    fn a_good_download_arrives_checked_and_enables_stems_files_in_place() {
        let s = serve();
        let (a, b, c) = (blob(1, 3_000_000), blob(2, 500_000), blob(3, 700_000));
        model_set(&s, &a, &b, &c);
        let dir = tmp("good");
        assert!(!models_present(&dir));
        let mut seen = Vec::new();
        let r = sync(&s.url("harvesta-model.txt"), &dir, &mut |st| seen.push(st)).unwrap();
        assert_eq!(r.downloaded.len(), 3);
        assert!(r.kept.is_empty());
        assert_eq!(std::fs::read(dir.join("htdemucs.onnx")).unwrap(), a);
        assert_eq!(std::fs::read(dir.join("openvino").join("onnxruntime.dll")).unwrap(), c);
        assert!(models_present(&dir), "the two files stems need are there: no restart needed");
        // no .part left, progress was reported and reached the end of the big file
        assert!(!std::fs::read_dir(&dir).unwrap().flatten().any(|e| e.file_name().to_string_lossy().ends_with(".part")));
        assert!(seen.iter().any(|st| matches!(st, ModelState::Downloading { file, done, total, .. } if file == "htdemucs.onnx" && done == total)));
        assert_eq!(seen[0], ModelState::Checking);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn nothing_is_downloaded_again_when_the_model_is_unchanged_and_only_a_changed_file_is() {
        let s = serve();
        let (a, b, c) = (blob(1, 1_000_000), blob(2, 200_000), blob(3, 300_000));
        model_set(&s, &a, &b, &c);
        let dir = tmp("again");
        sync(&s.url("harvesta-model.txt"), &dir, &mut |_| {}).unwrap();
        let before = (s.hits("htdemucs.onnx"), s.hits("onnxruntime.dll"), s.hits("openvino__onnxruntime.dll"));
        assert_eq!(before, (1, 1, 1));
        // the same model again (an update of Harvesta, a second click): the files are kept
        let r = sync(&s.url("harvesta-model.txt"), &dir, &mut |_| {}).unwrap();
        assert_eq!((r.downloaded.len(), r.kept.len()), (0, 3));
        assert_eq!((s.hits("htdemucs.onnx"), s.hits("onnxruntime.dll"), s.hits("openvino__onnxruntime.dll")), before, "no second download");
        assert_eq!(s.hits("harvesta-model.txt"), 2, "only the list is fetched");
        // one file of the model changes: only that one is fetched, the others stay
        let c2 = blob(9, 350_000);
        model_set(&s, &a, &b, &c2);
        let r = sync(&s.url("harvesta-model.txt"), &dir, &mut |_| {}).unwrap();
        assert_eq!((r.downloaded.clone(), r.kept.len()), (vec!["openvino/onnxruntime.dll".to_string()], 2));
        assert_eq!(std::fs::read(dir.join("openvino").join("onnxruntime.dll")).unwrap(), c2);
        // a damaged local file is replaced
        std::fs::write(dir.join("onnxruntime.dll"), b"damaged").unwrap();
        let r = sync(&s.url("harvesta-model.txt"), &dir, &mut |_| {}).unwrap();
        assert_eq!(r.downloaded, vec!["onnxruntime.dll".to_string()]);
        assert_eq!(std::fs::read(dir.join("onnxruntime.dll")).unwrap(), b);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_corrupt_download_is_refused_and_leaves_nothing_in_place() {
        let s = serve();
        let (a, b, c) = (blob(1, 400_000), blob(2, 100_000), blob(3, 100_000));
        model_set(&s, &a, &b, &c);
        // the server sends different bytes of the right length for the big file
        let mut bad = a.clone();
        bad[1234] ^= 0xFF;
        s.put("htdemucs.onnx", bad);
        let dir = tmp("bad");
        let e = sync(&s.url("harvesta-model.txt"), &dir, &mut |_| {}).unwrap_err();
        assert!(e.contains("htdemucs.onnx") && e.contains("checksum"), "{e}");
        assert!(!dir.join("htdemucs.onnx").exists(), "a refused file is never put in place");
        assert!(!std::fs::read_dir(&dir).map(|rd| rd.flatten().any(|e| e.file_name().to_string_lossy().ends_with(".part"))).unwrap_or(false));
        assert!(!models_present(&dir));
        // a truncated body (wrong length) is refused too, and a good copy afterwards works
        s.put("htdemucs.onnx", a[..a.len() - 10].to_vec());
        assert!(sync(&s.url("harvesta-model.txt"), &dir, &mut |_| {}).is_err());
        assert!(!dir.join("htdemucs.onnx").exists());
        s.put("htdemucs.onnx", a.clone());
        sync(&s.url("harvesta-model.txt"), &dir, &mut |_| {}).unwrap();
        assert!(models_present(&dir));
        // a corrupt replacement does not destroy a good file already in place
        let a2 = blob(7, 400_000);
        model_set(&s, &a2, &b, &c);
        let mut bad2 = a2.clone();
        bad2[5] ^= 1;
        s.put("htdemucs.onnx", bad2);
        assert!(sync(&s.url("harvesta-model.txt"), &dir, &mut |_| {}).is_err());
        assert_eq!(std::fs::read(dir.join("htdemucs.onnx")).unwrap(), a, "the old, good model is still there");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_manifest_is_read_strictly_and_unsafe_paths_are_refused() {
        let h = "a".repeat(64);
        let ok = format!("models=3\nbase=https://x/y\nfile=a/b.dll|{h}|10|a__b.dll\n");
        let m = ModelManifest::parse(&ok).unwrap();
        assert_eq!((m.label.as_str(), m.base.as_deref(), m.files.len(), m.files[0].size), ("3", Some("https://x/y"), 1, 10));
        for bad in [
            format!("file=../evil.dll|{h}|10|e.dll"),
            format!("file=/abs.dll|{h}|10|e.dll"),
            format!("file=C:evil.dll|{h}|10|e.dll"),
            format!("file=a\\b.dll|{h}|10|e.dll"),
            format!("file=a//b.dll|{h}|10|e.dll"),
            format!("file=payload.exe|{h}|10|e.exe"),
            format!("file=a.dll|short|10|a.dll"),
            format!("file=a.dll|{h}|0|a.dll"),
            format!("file=a.dll|{h}|10|dir/a.dll"),
            format!("file=a.dll|{h}|ten|a.dll"),
            "file=a.dll|only|three".to_string(),
            "models=1".to_string(),
        ] {
            assert!(ModelManifest::parse(&bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn the_no_model_status_lines_fit_the_bar_and_point_at_the_download() {
        for l in [NO_MODEL_LINE.to_string(), no_stems_line('A'), no_stems_line('D')] {
            assert!(l.chars().count() <= LINE_BUDGET, "{} chars: {l}", l.chars().count());
            assert!(l.contains("Preferences > Stems model"), "{l}");
            assert!(l.to_lowercase().contains("stem model"), "{l}");
        }
        // never the song's title or a long reason: a long title cannot push it off the bar
        assert!(!no_stems_line('A').contains("data folder"));
    }

    #[test]
    fn nothing_is_fetched_while_a_deck_plays_or_dj_power_mode_is_on() {
        let s = serve();
        let (a, b, c) = (blob(1, 300_000), blob(2, 100_000), blob(3, 100_000));
        model_set(&s, &a, &b, &c);
        let dir = tmp("busy");
        let d = ModelDownloader::start(s.url("harvesta-model.txt"), dir.clone());
        crate::update::set_busy(true);
        d.download();
        assert!(matches!(d.state(), ModelState::Failed(ref m) if m == WAIT_TEXT), "{:?}", d.state());
        std::thread::sleep(Duration::from_millis(300));
        assert_eq!(s.hits("harvesta-model.txt"), 0, "no request went out");
        assert!(!models_present(&dir));
        // clear again: the same click now fetches
        crate::update::set_busy(false);
        d.download();
        let t = std::time::Instant::now();
        while d.state() != ModelState::UpToDate && t.elapsed() < Duration::from_secs(20) {
            std::thread::sleep(Duration::from_millis(20));
        }
        assert_eq!(d.state(), ModelState::UpToDate);
        assert!(models_present(&dir));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn with_no_server_the_error_is_plain_and_a_copied_models_folder_still_counts() {
        // a copied folder (the offline gig laptop) needs no network for stems to be there
        let dir = tmp("copied");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("onnxruntime.dll"), b"x").unwrap();
        std::fs::write(dir.join("htdemucs.onnx"), b"y").unwrap();
        assert!(models_present(&dir));
        // fetching with nothing listening fails with a message and does not touch the files
        let e = sync("http://127.0.0.1:9/harvesta-model.txt", &dir, &mut |_| {}).unwrap_err();
        assert!(!e.is_empty());
        assert_eq!(std::fs::read(dir.join("htdemucs.onnx")).unwrap(), b"y");
        // the downloader thread reports the failure as a state
        let d = ModelDownloader::start("http://127.0.0.1:9/harvesta-model.txt".into(), dir.clone());
        assert_eq!(d.state(), ModelState::Idle);
        d.download();
        let t = std::time::Instant::now();
        while !matches!(d.state(), ModelState::Failed(_)) && t.elapsed() < Duration::from_secs(20) {
            std::thread::sleep(Duration::from_millis(20));
        }
        assert!(matches!(d.state(), ModelState::Failed(_)), "{:?}", d.state());
        assert!(d.state().text().contains("could not be downloaded"));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
