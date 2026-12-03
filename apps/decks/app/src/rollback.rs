//! HV-119 (1.0.1): rollback in Preferences > Updates, and "skip this version".
//!
//! Before an update puts a new exe in place, the running version's exe is copied to
//! `%LOCALAPPDATA%\Harvesta\previous` with its version and checksum (`previous.txt`). One step
//! back is kept: the next update replaces it. Preferences > Updates then offers "Go back to
//! <version>", which swaps the kept exe in the same way an update installs (`update::swap`: on any
//! error the current exe stays), keeps the version it left so the user can go forward again, and
//! marks that version skipped so the updater does not put it straight back. It needs no network.
//! The user's settings and collection are untouched: an older build ignores settings keys it does
//! not know (`Settings::from_text`).
//!
//! Skipped versions are one per line in `skipped.txt`; the updater neither downloads nor installs
//! them, and a newer release is offered as usual.

use sha2::{Digest, Sha256};
use std::io::Read;
use std::path::{Path, PathBuf};

const PREVIOUS: &str = "previous";
const KEPT: &str = "previous.txt";
const SKIPPED: &str = "skipped.txt";

/// The version kept for going back (or forward, after a rollback).
#[derive(Clone, Debug, PartialEq)]
pub struct Kept {
    pub version: String,
    pub exe: PathBuf,
    sha256: String,
}

/// The folder rollback works in: `HARVESTA_ROLLBACK_DIR` (tests), else `%LOCALAPPDATA%\Harvesta`
/// (beside the downloaded updates).
pub fn home() -> Option<PathBuf> {
    if let Some(d) = std::env::var_os("HARVESTA_ROLLBACK_DIR") {
        return Some(PathBuf::from(d));
    }
    let base = std::env::var_os("LOCALAPPDATA").or_else(|| std::env::var_os("HOME"))?;
    Some(PathBuf::from(base).join("Harvesta"))
}

fn exe_name(version: &str) -> String {
    let safe: String = version.chars().filter(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '+')).collect();
    format!("harvesta-{safe}.exe")
}

fn sha256(p: &Path) -> Option<String> {
    let mut f = std::fs::File::open(p).ok()?;
    let (mut hash, mut buf) = (Sha256::new(), vec![0u8; 256 * 1024]);
    loop {
        let n = f.read(&mut buf).ok()?;
        if n == 0 {
            return Some(hash.finalize().iter().map(|b| format!("{b:02x}")).collect());
        }
        hash.update(&buf[..n]);
    }
}

/// Keeps a copy of `exe` (version `version`) in `home\previous`, in place of what was kept before.
/// The copy is written under a temporary name first, so a failure leaves the earlier one as it was.
pub fn keep_in(home: &Path, exe: &Path, version: &str) -> Result<(), String> {
    let dir = home.join(PREVIOUS);
    std::fs::create_dir_all(&dir).map_err(|e| format!("could not make {} ({e})", dir.display()))?;
    let part = dir.join("keeping.part");
    std::fs::copy(exe, &part).map_err(|e| format!("could not copy {} ({e})", exe.display()))?;
    let Some(sum) = sha256(&part) else {
        let _ = std::fs::remove_file(&part);
        return Err("could not read the copy back".into());
    };
    let name = exe_name(version);
    // the earlier kept version goes (one step back is kept)
    if let Ok(rd) = std::fs::read_dir(&dir) {
        for e in rd.flatten() {
            let p = e.path();
            if p.extension().is_some_and(|x| x == "exe") && p.file_name().is_some_and(|n| n != name.as_str()) {
                let _ = std::fs::remove_file(p);
            }
        }
    }
    let target = dir.join(&name);
    let _ = std::fs::remove_file(&target);
    std::fs::rename(&part, &target).map_err(|e| format!("could not keep {} ({e})", target.display()))?;
    std::fs::write(dir.join(KEPT), format!("version={version}\nexe={name}\nsha256={sum}\n")).map_err(|e| e.to_string())?;
    Ok(())
}

/// The update hook: just before an update swaps in a new exe, keep the running one. Never stops
/// the update; a failure is only noted in the health log.
pub fn keep_current() {
    let (Some(home), Ok(cur)) = (home(), std::env::current_exe()) else { return };
    keep_or_note(&home, &cur, env!("CARGO_PKG_VERSION"));
}

/// Keep `exe`, or note why not; returns whether it was kept.
fn keep_or_note(home: &Path, exe: &Path, version: &str) -> bool {
    match keep_in(home, exe, version) {
        Ok(()) => true,
        Err(e) => {
            crate::health::event("update", &format!("the previous version could not be kept: {e}"));
            false
        }
    }
}

/// The kept version, if its exe is still there and still matches its checksum.
pub fn kept_in(home: &Path) -> Option<Kept> {
    let dir = home.join(PREVIOUS);
    let text = std::fs::read_to_string(dir.join(KEPT)).ok()?;
    let get = |k: &str| text.lines().find_map(|l| l.strip_prefix(k).and_then(|r| r.strip_prefix('='))).map(|s| s.trim().to_string());
    let (version, name, sum) = (get("version")?, get("exe")?, get("sha256")?);
    let exe = dir.join(name);
    (sha256(&exe)? == sum).then_some(Kept { version, exe, sha256: sum })
}

pub fn kept() -> Option<Kept> {
    kept_in(&home()?)
}

/// The kept version without reading the exe through (cheap enough for a Preferences page each
/// frame): `previous.txt` and its exe being there. `go_back` still checks the checksum.
pub fn kept_quick_in(home: &Path) -> Option<Kept> {
    let dir = home.join(PREVIOUS);
    let text = std::fs::read_to_string(dir.join(KEPT)).ok()?;
    let get = |k: &str| text.lines().find_map(|l| l.strip_prefix(k).and_then(|r| r.strip_prefix('='))).map(|s| s.trim().to_string());
    let (version, name, sum) = (get("version")?, get("exe")?, get("sha256")?);
    let exe = dir.join(name);
    exe.is_file().then_some(Kept { version, exe, sha256: sum })
}

/// The Preferences > Updates row, ready to show: "Go back to 1.0" (or "Go to 1.0.1"), None when
/// there is nothing to go to.
pub fn row() -> Option<String> {
    row_words(kept_quick_in(&home()?).as_ref(), env!("CARGO_PKG_VERSION"))
}

/// The Preferences > Updates row's words: "Go back to 1.0", or "Go to 1.0.1" when the kept
/// version is the newer one (after a rollback); None when nothing is kept or it is this version.
pub fn row_words(kept: Option<&Kept>, current: &str) -> Option<String> {
    let k = kept?;
    if k.version == current {
        return None;
    }
    let v = crate::update::short(&k.version);
    Some(if crate::update::newer(&k.version, current) { format!("Go to {v}") } else { format!("Go back to {v}") })
}

/// Swaps the kept version in for the exe `cur` (version `current`), as an update installs. The
/// version left is kept in its place (to go forward again) and marked skipped. On any error the
/// current exe and the kept one stay as they were. Returns the version now installed; the caller
/// restarts the app.
pub fn go_back_in(home: &Path, cur: &Path, current: &str) -> Result<String, String> {
    let k = kept_in(home).ok_or("the previous version is no longer kept")?;
    if k.version == current {
        return Err(format!("version {} is the one running", crate::update::short(current)));
    }
    let dir = home.join(PREVIOUS);
    // copy the running version aside first, so it can be kept once the swap has worked
    let leaving = dir.join("leaving.part");
    std::fs::copy(cur, &leaving).map_err(|e| format!("could not copy the running version ({e})"))?;
    let back = dir.join("going-back.part");
    if let Err(e) = std::fs::copy(&k.exe, &back) {
        let _ = std::fs::remove_file(&leaving);
        return Err(format!("could not read the kept version ({e})"));
    }
    if sha256(&back).as_deref() != Some(k.sha256.as_str()) {
        let _ = std::fs::remove_file(&leaving);
        let _ = std::fs::remove_file(&back);
        return Err("the kept version is damaged".into());
    }
    if let Err(e) = crate::update::swap(cur, &back) {
        let _ = std::fs::remove_file(&leaving);
        let _ = std::fs::remove_file(&back);
        return Err(e);
    }
    let _ = std::fs::remove_file(&back);
    // the version left becomes the kept one, and is not offered again by the updater
    let kept = keep_in(home, &leaving, current);
    let _ = std::fs::remove_file(&leaving);
    if let Err(e) = kept {
        crate::health::event("update", &format!("going back worked, but version {current} could not be kept: {e}"));
    }
    skip_in(home, current);
    Ok(k.version)
}

/// Preferences > Updates > Go back: swaps in the kept version over this exe. Then the app restarts
/// (`update::request_restart`).
pub fn go_back() -> Result<String, String> {
    let home = home().ok_or("there is no folder for the previous version")?;
    let cur = std::env::current_exe().map_err(|e| e.to_string())?;
    let r = go_back_in(&home, &cur, env!("CARGO_PKG_VERSION"));
    match &r {
        Ok(v) => crate::health::event("update", &format!("went from version {} to {}", crate::version(), crate::update::short(v))),
        Err(e) => crate::health::event("update", &format!("going back failed: {e}")),
    }
    r
}

/// The go-back confirm's extra words when the kept version is older than 1.0.1: 1.0.0 has no rollback code and its
/// updater ignores `skipped.txt`, so it offers 1.0.1 again at once. None when the kept version knows about skipping.
pub fn old_version_warning(kept_version: &str) -> Option<String> {
    if !crate::update::newer("1.0.1", kept_version) {
        return None;
    }
    let v = crate::update::short(kept_version);
    Some(format!("{v} will offer this update again. To stay on {v}, turn off Check for Updates (Preferences > Global Settings > Updates) after going back."))
}

/// What the Go back click asks first: the warning for the kept version, if it needs one.
pub fn go_back_ask() -> Option<String> {
    let k = kept_quick_in(&home()?)?;
    let w = old_version_warning(&k.version)?;
    Some(format!("Go back to v{}? {w}", crate::update::short(&k.version)))
}

/// The first message after a restart from version `from` into `now`: "Updated to Harvesta
/// v1.0.1 (from v1.0)." or, after a go back, "Went back to v1.0 (from v1.0.1)."
pub fn start_message(now: &str, from: &str) -> String {
    // as the app shows versions ("1.0", "1.0.1"), whether given as "1.0.0" or already as "1.0"
    let shown = |v: &str| match crate::update::parse_version(v) {
        Some((a, b, 0)) => format!("{a}.{b}"),
        Some((a, b, c)) => format!("{a}.{b}.{c}"),
        None => v.to_string(),
    };
    let (n, f) = (shown(now), shown(from));
    if crate::update::newer(from, now) { format!("Went back to v{n} (from v{f}).") } else { format!("Updated to Harvesta v{n} (from v{f}).") }
}

fn skipped_list(home: &Path) -> Vec<String> {
    std::fs::read_to_string(home.join(SKIPPED)).map(|t| t.lines().map(|l| l.trim().to_string()).filter(|l| !l.is_empty()).collect()).unwrap_or_default()
}

fn write_skipped(home: &Path, list: &[String]) {
    let _ = std::fs::create_dir_all(home);
    let _ = std::fs::write(home.join(SKIPPED), list.iter().map(|v| format!("{v}\n")).collect::<String>());
}

/// "Skip this version": the updater will not offer `version` again.
pub fn skip_in(home: &Path, version: &str) {
    let mut list = skipped_list(home);
    if !list.iter().any(|v| v == version) {
        list.push(version.to_string());
        write_skipped(home, &list);
    }
}

/// Offer `version` again (installing it on purpose).
pub fn unskip_in(home: &Path, version: &str) {
    let list: Vec<String> = skipped_list(home).into_iter().filter(|v| v != version).collect();
    write_skipped(home, &list);
}

pub fn is_skipped_in(home: &Path, version: &str) -> bool {
    skipped_list(home).iter().any(|v| v == version)
}

/// The updater hook: a skipped version is neither downloaded nor installed.
pub fn is_skipped(version: &str) -> bool {
    home().is_some_and(|h| is_skipped_in(&h, version))
}

pub fn skip(version: &str) {
    if let Some(h) = home() {
        skip_in(&h, version);
    }
}

pub fn unskip(version: &str) {
    if let Some(h) = home() {
        unskip_in(&h, version);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("hv119-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    /// An update keeps the version it replaces; going back swaps it in and keeps the newer one, so
    /// going forward works too (HV-119 criterion 4).
    #[test]
    fn an_update_then_back_then_forward_in_a_temp_folder() {
        let (home, app) = (temp("home"), temp("app"));
        let cur = app.join("harvesta.exe");
        std::fs::write(&cur, "v1.0.0").unwrap();
        assert_eq!(kept_in(&home), None);
        assert_eq!(row_words(None, "1.0.0"), None, "nothing kept: no row");
        // the update to 1.0.1: the running 1.0.0 is kept, then swapped
        keep_in(&home, &cur, "1.0.0").unwrap();
        let new = app.join("download.exe");
        std::fs::write(&new, "v1.0.1").unwrap();
        crate::update::swap(&cur, &new).unwrap();
        assert_eq!(std::fs::read_to_string(&cur).unwrap(), "v1.0.1");
        let k = kept_in(&home).unwrap();
        assert_eq!(k.version, "1.0.0");
        assert_eq!(kept_quick_in(&home).as_ref(), Some(&k));
        assert_eq!(row_words(Some(&k), "1.0.1").as_deref(), Some("Go back to 1.0"), "as the app shows versions (update::short)");
        // go back
        std::fs::remove_file(app.join("harvesta.old.exe")).unwrap();
        assert_eq!(go_back_in(&home, &cur, "1.0.1").unwrap(), "1.0.0");
        assert_eq!(std::fs::read_to_string(&cur).unwrap(), "v1.0.0");
        assert!(is_skipped_in(&home, "1.0.1"), "the updater does not put it straight back");
        let k = kept_in(&home).unwrap();
        assert_eq!((k.version.as_str(), std::fs::read_to_string(&k.exe).unwrap().as_str()), ("1.0.1", "v1.0.1"));
        assert_eq!(row_words(Some(&k), "1.0.0").as_deref(), Some("Go to 1.0.1"));
        // and forward again
        std::fs::remove_file(app.join("harvesta.old.exe")).unwrap();
        assert_eq!(go_back_in(&home, &cur, "1.0.0").unwrap(), "1.0.1");
        assert_eq!(std::fs::read_to_string(&cur).unwrap(), "v1.0.1");
        assert_eq!(kept_in(&home).unwrap().version, "1.0.0");
        // one step back is kept: a later update replaces it
        keep_in(&home, &cur, "1.0.1").unwrap();
        let exes = std::fs::read_dir(home.join(PREVIOUS)).unwrap().flatten().filter(|e| e.path().extension().is_some_and(|x| x == "exe")).count();
        assert_eq!((kept_in(&home).unwrap().version.as_str(), exes), ("1.0.1", 1));
        let _ = (std::fs::remove_dir_all(&home), std::fs::remove_dir_all(&app));
    }

    /// A failed go-back keeps the current exe, and the kept version stays offered.
    #[test]
    fn a_failed_go_back_keeps_the_current_exe() {
        let (home, app) = (temp("fail-home"), temp("fail-app"));
        let cur = app.join("harvesta.exe");
        std::fs::write(&cur, "v1.0.0").unwrap();
        keep_in(&home, &cur, "1.0.0").unwrap();
        std::fs::write(&cur, "v1.0.1").unwrap();
        // an exe moved aside by an earlier update is still running: the swap cannot start
        let old = app.join("harvesta.old.exe");
        std::fs::write(&old, "running").unwrap();
        #[cfg(windows)]
        let held = {
            use std::os::windows::fs::OpenOptionsExt;
            std::fs::OpenOptions::new().read(true).share_mode(1).open(&old).unwrap()
        };
        #[cfg(windows)]
        {
            assert!(go_back_in(&home, &cur, "1.0.1").is_err());
            assert_eq!(std::fs::read_to_string(&cur).unwrap(), "v1.0.1", "the current exe stays");
            assert_eq!(kept_in(&home).unwrap().version, "1.0.0", "still offered");
            assert!(!is_skipped_in(&home, "1.0.1"));
            drop(held);
        }
        // a damaged kept exe is refused before anything moves
        std::fs::remove_file(&old).unwrap();
        let k = kept_in(&home).unwrap();
        std::fs::write(&k.exe, "tampered").unwrap();
        assert_eq!(kept_in(&home), None, "a damaged copy is not offered");
        assert!(kept_quick_in(&home).is_some(), "the quick look only sees it is there; go back checks it");
        assert!(go_back_in(&home, &cur, "1.0.1").is_err());
        assert_eq!(std::fs::read_to_string(&cur).unwrap(), "v1.0.1");
        // nothing kept, or the kept one is this version: nothing to do
        assert!(go_back_in(&temp("empty"), &cur, "1.0.1").is_err());
        keep_in(&home, &cur, "1.0.1").unwrap();
        assert!(go_back_in(&home, &cur, "1.0.1").is_err());
        assert_eq!(row_words(kept_in(&home).as_ref(), "1.0.1"), None);
        let _ = (std::fs::remove_dir_all(&home), std::fs::remove_dir_all(&app));
    }

    /// The copy failing (no folder can be made) only notes it: the update still installs.
    #[test]
    fn a_failed_keep_never_stops_the_update() {
        let (base, app) = (temp("keep-fail"), temp("keep-fail-app"));
        let home = base.join("a-file");
        std::fs::write(&home, "not a folder").unwrap();
        let cur = app.join("harvesta.exe");
        std::fs::write(&cur, "v1.0.0").unwrap();
        assert!(!keep_or_note(&home, &cur, "1.0.0"));
        assert!(!keep_or_note(&base, &app.join("gone.exe"), "1.0.0"), "nothing to copy");
        let new = app.join("download.exe");
        std::fs::write(&new, "v1.0.1").unwrap();
        crate::update::swap(&cur, &new).unwrap();
        assert_eq!(std::fs::read_to_string(&cur).unwrap(), "v1.0.1");
        assert_eq!(kept_in(&base), None);
        let _ = (std::fs::remove_dir_all(&base), std::fs::remove_dir_all(&app));
    }

    /// After the restart: an update says "Updated to", a go back says "Went back to".
    #[test]
    fn the_message_after_the_restart() {
        assert_eq!(start_message("1.0.1", "1.0"), "Updated to Harvesta v1.0.1 (from v1.0).");
        assert_eq!(start_message("1.0.0", "1.0.1"), "Went back to v1.0 (from v1.0.1).");
        assert_eq!(start_message("1.1.0", "1.0.0"), "Updated to Harvesta v1.1 (from v1.0).");
    }

    /// "Skip this version" is remembered, only for that version, and can be undone.
    #[test]
    fn skip_this_version() {
        let home = temp("skip");
        assert!(!is_skipped_in(&home, "1.0.2"));
        skip_in(&home, "1.0.2");
        skip_in(&home, "1.0.2");
        assert!(is_skipped_in(&home, "1.0.2"));
        assert!(!is_skipped_in(&home, "1.0.3"), "a newer release is offered as usual");
        assert_eq!(std::fs::read_to_string(home.join(SKIPPED)).unwrap(), "1.0.2\n", "once");
        skip_in(&home, "1.0.3");
        unskip_in(&home, "1.0.2");
        assert!(!is_skipped_in(&home, "1.0.2") && is_skipped_in(&home, "1.0.3"));
        let _ = std::fs::remove_dir_all(&home);
    }
}

#[cfg(test)]
mod prerelease_tests {
    use super::*;

    #[test]
    fn going_back_past_1_0_1_warns_that_the_old_updater_offers_the_update_again() {
        let w = old_version_warning("1.0.0").unwrap();
        assert!(w.starts_with("1.0 will offer this update again. To stay on 1.0, turn off Check for Updates (Preferences > Global Settings > Updates)"), "{w}");
        assert!(old_version_warning("0.5.0").is_some());
        // 1.0.1 and later know skipped.txt; a pre-release of 1.0.1 is older than 1.0.1 and warns too
        assert!(old_version_warning("1.0.1").is_none() && old_version_warning("1.0.2").is_none());
        assert!(old_version_warning("1.0.1-rc.1").is_some());
        assert!(old_version_warning("junk").is_none());
    }

    #[test]
    fn a_kept_release_is_a_go_to_from_a_prerelease_and_a_go_back_from_a_later_one() {
        let kept = |v: &str| Kept { version: v.into(), exe: PathBuf::from("x"), sha256: String::new() };
        assert_eq!(row_words(Some(&kept("1.0.2")), "1.0.1-rc.1").as_deref(), Some("Go to 1.0.2"));
        assert_eq!(row_words(Some(&kept("1.0.0")), "1.0.1-rc.1").as_deref(), Some("Go back to 1.0"));
        assert_eq!(row_words(Some(&kept("1.0.1-rc.1")), "1.0.1").as_deref(), Some("Go back to 1.0.1-rc.1"));
    }
}
