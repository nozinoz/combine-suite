//! Mashup: the project (tracks, stem lanes, clips), its mix, and the render. No window code here (the page is app/mashup_page.rs).
//!
//! The timeline is counted in bars at the project tempo; a bar is 4 beats. Every track's stems are retimed to the project tempo (and shifted in key when the keys
//! do not match) once, when they are loaded; a clip then only picks a section of its stem by bar ("trim, not stretch": the music keeps its speed), repeats it
//! (loops) and follows a volume curve of dB points. The mix is a plain function so it is tested with no sound device. Source files and Harvesta's stems are only
//! read; the render is a new 16-bit WAV in Crate's folder.
use std::path::{Path, PathBuf};

pub const SR: u32 = 44_100;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Stem {
    Vocals,
    Drums,
    Bass,
    Other,
}

impl Stem {
    /// The lane order of the board.
    pub const ALL: [Stem; 4] = [Stem::Vocals, Stem::Drums, Stem::Bass, Stem::Other];
    pub fn idx(self) -> usize {
        Stem::ALL.iter().position(|s| *s == self).unwrap_or(0)
    }
    pub fn name(self) -> &'static str {
        ["Vocals", "Drums", "Bass", "Other"][self.idx()]
    }
    /// The file name Harvesta's stem store uses.
    pub fn file(self) -> &'static str {
        ["vocals", "drums", "bass", "other"][self.idx()]
    }
    pub fn parse(s: &str) -> Option<Stem> {
        Stem::ALL.into_iter().find(|t| t.file() == s)
    }
    pub fn rgb(self) -> [u8; 3] {
        [[0x5C, 0xC9, 0x8A], [0xE8, 0x60, 0x48], [0xE3, 0xB8, 0x4A], [0xB9, 0x8C, 0xF5]][self.idx()]
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct MTrack {
    pub uid: [u8; 16],
    pub title: String,
    pub path: String,
    pub bpm: f64,
    pub key: String,
    /// seconds from the start of the file to the first beat of its grid
    pub first_beat: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Clip {
    pub track: usize,
    pub stem: Stem,
    /// the first bar of the track's stem that this block plays (bars of the track, 0 = its first beat)
    pub src_bar: f64,
    /// the length of the block on the timeline, in bars
    pub len: f64,
    /// where the block starts on the timeline, in bars (0 = the start)
    pub pos: f64,
    /// the section (len / loops bars) is played this many times to fill the block
    pub loops: u32,
    /// a copy of another block (drawn dashed)
    pub copy: bool,
    pub label: String,
    /// the block's own level in dB
    pub level_db: f64,
    /// the volume curve: (place in the block 0..1, dB), in order of place; empty = flat
    pub points: Vec<(f64, f64)>,
    /// per-clip pitch offset in semitones (-12.0..=12.0)
    pub pitch_st: f32,
    /// preserve vocal/instrument formants when shifting `pitch_st`
    pub formant_preserve: bool,
    /// optional per-clip playback rate override (None = follow project tempo)
    pub rate_override: Option<f64>,
}

impl Clip {
    pub fn end(&self) -> f64 {
        self.pos + self.len
    }
    /// The level at a place in the block (0..1): the block's level plus the curve (linear in dB between points, held flat outside them).
    pub fn db_at(&self, frac: f64) -> f64 {
        let c = match self.points.as_slice() {
            [] => 0.0,
            [p] => p.1,
            pts => {
                if frac <= pts[0].0 {
                    pts[0].1
                } else if let Some(w) = pts.windows(2).find(|w| frac <= w[1].0) {
                    let span = (w[1].0 - w[0].0).max(1e-9);
                    w[0].1 + (w[1].1 - w[0].1) * (frac - w[0].0) / span
                } else {
                    pts[pts.len() - 1].1
                }
            }
        };
        self.level_db + c
    }
}

impl Ord for Stem {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        self.idx().cmp(&other.idx())
    }
}

impl PartialOrd for Stem {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Project {
    pub name: String,
    pub tempo: f64,
    pub key: String,
    pub tracks: Vec<MTrack>,
    pub clips: Vec<Clip>,
    pub muted: Vec<(usize, Stem)>,
    pub soloed: Vec<(usize, Stem)>,
    /// Per-lane gain trim in dB (`(track, stem) -> dB`, 0.0 when absent).
    pub lane_gains: std::collections::BTreeMap<(usize, Stem), f64>,
    /// "Also render stems"
    pub also_stems: bool,
}

/// The length of a bar in seconds at a tempo.
pub fn bar_seconds(tempo: f64) -> f64 {
    240.0 / tempo.max(1.0)
}

/// Semitones to move a track so that its key fits the project's: 0 when the keys are the same or next to each other on the wheel (they mix as they are),
/// else the shortest way to the project's key, at most 6 either way.
pub fn key_shift(track_key: &str, project_key: &str) -> i32 {
    let (Some((tp, tm)), Some((pp, pm))) = (crate::keys::parse(track_key), crate::keys::parse(project_key)) else { return 0 };
    let (tn, pn) = (crate::keys::camelot(tp, tm) as i32, crate::keys::camelot(pp, pm) as i32);
    let d = (tn - pn).rem_euclid(12);
    let near = d == 0 || ((d == 1 || d == 11) && tm == pm);
    if near {
        return 0;
    }
    // compare the keys as the major keys with the same notes, then take the short way round
    let eq = |pc: u8, minor: bool| if minor { (pc as i32 + 3) % 12 } else { pc as i32 };
    let s = (eq(pp, pm) - eq(tp, tm)).rem_euclid(12);
    if s > 6 {
        s - 12
    } else {
        s
    }
}

/// The text "+0.8% tempo, key matches" of the project strip for a track (None for the first track, which sets the project).
pub fn match_note(t: &MTrack, p: &Project) -> String {
    let pct = if t.bpm > 0.0 { (p.tempo / t.bpm - 1.0) * 100.0 } else { 0.0 };
    let sh = key_shift(&t.key, &p.key);
    let key = if sh == 0 { "key matches".to_string() } else { format!("key {sh:+} semitones") };
    format!("{}: {pct:+.1}% tempo, {key}", t.title)
}

impl Project {
    pub fn new() -> Project {
        Project { name: "Untitled mashup".into(), tempo: 124.0, ..Default::default() }
    }
    pub fn is_muted(&self, t: usize, s: Stem) -> bool {
        self.muted.contains(&(t, s))
    }
    pub fn is_soloed(&self, t: usize, s: Stem) -> bool {
        self.soloed.contains(&(t, s))
    }
    /// A lane is heard when it is not muted and, if any lane is soloed, when it is one of those.
    pub fn audible(&self, t: usize, s: Stem) -> bool {
        !self.is_muted(t, s) && (self.soloed.is_empty() || self.is_soloed(t, s))
    }
    pub fn lane_gain_db(&self, t: usize, s: Stem) -> f64 {
        self.lane_gains.get(&(t, s)).copied().unwrap_or(0.0)
    }
    pub fn set_lane_gain_db(&mut self, t: usize, s: Stem, db: f64) {
        let clamped = db.clamp(-24.0, 6.0);
        if clamped.abs() < 0.05 {
            self.lane_gains.remove(&(t, s));
        } else {
            self.lane_gains.insert((t, s), clamped);
        }
    }
    /// The timeline's length in bars: 64 at least, the last block's end rounded up to 8 otherwise.
    pub fn bars(&self) -> f64 {
        let end = self.clips.iter().map(Clip::end).fold(0.0, f64::max);
        ((end / 8.0).ceil() * 8.0).max(64.0)
    }
    /// A new track: it takes the project's tempo and key when it is the first one.
    pub fn add_track(&mut self, t: MTrack) -> usize {
        if self.tracks.is_empty() {
            if t.bpm > 0.0 {
                self.tempo = (t.bpm * 100.0).round() / 100.0;
            }
            self.key = t.key.clone();
        }
        self.tracks.push(t);
        self.tracks.len() - 1
    }
    /// A track's four stem lanes each get one block over the whole track, as long as the song is (in bars), starting at bar `pos`.
    pub fn add_whole_clips(&mut self, track: usize, song_seconds: f64, pos: f64) {
        let Some(t) = self.tracks.get(track) else { return };
        let bars = ((song_seconds - t.first_beat).max(0.0) / (240.0 / t.bpm.max(1.0))).floor().max(1.0);
        for s in Stem::ALL {
            self.clips.push(Clip { track, stem: s, src_bar: 0.0, len: bars, pos, loops: 1, copy: false, label: String::new(), level_db: 0.0, points: Vec::new(), pitch_st: 0.0, formant_preserve: false, rate_override: None });
        }
    }
    /// MSH-019: drag a block: it starts on the bar nearest `pos` (never before the start); its length and the music in it do not change.
    pub fn move_clip(&mut self, clip: usize, pos: f64) -> bool {
        let Some(c) = self.clips.get_mut(clip) else { return false };
        c.pos = pos.round().max(0.0);
        true
    }
    /// MSH-019: drag a block's left edge to a bar: the block shortens or grows from the left and the music under it stays where it was
    /// (pulling out shows more of the track: trim, not stretch). `orig` is the block as it was when the drag began.
    pub fn trim_left(&mut self, clip: usize, orig: &Clip, to_bar: f64) -> bool {
        let Some(c) = self.clips.get_mut(clip) else { return false };
        let new_pos = to_bar.round().clamp(0.0, orig.end() - 1.0);
        let src = orig.src_bar + (new_pos - orig.pos);
        c.pos = new_pos;
        c.len = orig.end() - new_pos;
        c.src_bar = src.max(0.0);
        if src < 0.0 {
            // there is no more track before its start: the edge stops where the track begins
            c.pos = new_pos - src;
            c.len = orig.end() - c.pos;
        }
        c.points = remap_clip_points(orig, c.pos, c.len);
        true
    }
    /// MSH-019: drag a block's right edge to a bar (at least one bar long); the music keeps its place and speed.
    pub fn trim_right(&mut self, clip: usize, orig: &Clip, to_bar: f64) -> bool {
        let Some(c) = self.clips.get_mut(clip) else { return false };
        c.len = (to_bar.round() - orig.pos).max(1.0);
        c.points = remap_clip_points(orig, c.pos, c.len);
        true
    }
    /// MSH-026: a click on a block's line adds a volume point at a place in the block (0..1) with a level (dB); the points stay in order of place.
    pub fn add_point(&mut self, clip: usize, frac: f64, db: f64) -> bool {
        let Some(c) = self.clips.get_mut(clip) else { return false };
        let clamped_db = db.clamp(-24.0 - c.level_db, 6.0 - c.level_db);
        c.points.push((frac.clamp(0.0, 1.0), clamped_db));
        c.points.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
        true
    }
    /// MSH-026: a right-click on a point removes it.
    pub fn remove_point(&mut self, clip: usize, point: usize) -> bool {
        match self.clips.get_mut(clip) {
            Some(c) if point < c.points.len() => {
                c.points.remove(point);
                true
            }
            _ => false,
        }
    }
    /// Cut a block in two at a project bar (rounded to the bar); the second half plays the rest of the same section.
    pub fn split(&mut self, clip: usize, at_bar: f64) -> bool {
        let at = at_bar.round();
        let Some(c) = self.clips.get(clip).cloned() else { return false };
        if at <= c.pos + 0.5 || at >= c.end() - 0.5 || c.loops != 1 {
            return false;
        }
        let first = c.len.min(at - c.pos);
        let (mut a, mut b) = (c.clone(), c.clone());
        a.len = first;
        b.pos = at;
        b.src_bar = c.src_bar + first;
        b.len = c.len - first;
        let base = c.label.trim();
        let stem_root = if base.is_empty() { c.stem.name() } else { base };
        a.label = format!("{stem_root} (1)");
        b.label = format!("{stem_root} (2)");
        a.points = remap_clip_points(&c, a.pos, a.len);
        b.points = remap_clip_points(&c, b.pos, b.len);
        self.clips[clip] = a;
        self.clips.insert(clip + 1, b);
        true
    }
}

/// Remap `orig`'s volume curve points onto `[new_pos .. new_pos + new_len]` so split or trimmed
/// clips preserve interpolated dB breakpoints across the new clip bounds.
pub fn remap_clip_points(orig: &Clip, new_pos: f64, new_len: f64) -> Vec<(f64, f64)> {
    if orig.points.is_empty() || orig.len <= 1e-9 || new_len <= 1e-9 {
        return Vec::new();
    }
    let orig_start = orig.pos;
    let orig_len = orig.len;
    let f0 = ((new_pos - orig_start) / orig_len).clamp(0.0, 1.0);
    let f1 = (((new_pos + new_len) - orig_start) / orig_len).clamp(0.0, 1.0);
    if f1 <= f0 + 1e-9 {
        let db = (orig.db_at(f0) - orig.level_db).clamp(-24.0 - orig.level_db, 6.0 - orig.level_db);
        return vec![(0.0, db)];
    }
    let mut pts: Vec<(f64, f64)> = orig
        .points
        .iter()
        .filter_map(|&(fx, db)| {
            let t_bar = orig_start + fx * orig_len;
            let nf = (t_bar - new_pos) / new_len;
            if (-1e-5..=1.0 + 1e-5).contains(&nf) {
                Some((nf.clamp(0.0, 1.0), db.clamp(-24.0 - orig.level_db, 6.0 - orig.level_db)))
            } else {
                None
            }
        })
        .collect();
    if new_pos > orig_start + 1e-6 && !pts.iter().any(|p| p.0 < 1e-4) {
        let db0 = (orig.db_at(f0) - orig.level_db).clamp(-24.0 - orig.level_db, 6.0 - orig.level_db);
        pts.push((0.0, db0));
    }
    if new_pos + new_len < orig.end() - 1e-6 && !pts.iter().any(|p| p.0 > 1.0 - 1e-4) {
        let db1 = (orig.db_at(f1) - orig.level_db).clamp(-24.0 - orig.level_db, 6.0 - orig.level_db);
        pts.push((1.0, db1));
    }
    pts.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
    pts.dedup_by(|b, a| (a.0 - b.0).abs() < 1e-6);
    pts
}

// ---- saving: a small text file ------------------------------------------------------------------------------------------------------------------------------

fn hex(u: &[u8; 16]) -> String {
    u.iter().map(|b| format!("{b:02x}")).collect()
}

fn unhex(s: &str) -> Option<[u8; 16]> {
    if s.len() != 32 {
        return None;
    }
    let mut o = [0u8; 16];
    for (i, b) in o.iter_mut().enumerate() {
        *b = u8::from_str_radix(s.get(i * 2..i * 2 + 2)?, 16).ok()?;
    }
    Some(o)
}

/// The project file's text (tab separated lines; texts have their tabs and line breaks turned to spaces).
pub fn to_text(p: &Project) -> String {
    let clean = |s: &str| s.replace(['\t', '\r', '\n'], " ");
    let mut o = String::from("crate-mashup\t2\n");
    o += &format!("name\t{}\ntempo\t{}\nkey\t{}\nalso_stems\t{}\n", clean(&p.name), p.tempo, clean(&p.key), p.also_stems as u8);
    for t in &p.tracks {
        o += &format!("track\t{}\t{}\t{}\t{}\t{}\t{}\n", hex(&t.uid), clean(&t.title), clean(&t.path), t.bpm, clean(&t.key), t.first_beat);
    }
    for (t, s) in &p.muted {
        o += &format!("mute\t{t}\t{}\n", s.file());
    }
    for (t, s) in &p.soloed {
        o += &format!("solo\t{t}\t{}\n", s.file());
    }
    for ((t, s), db) in &p.lane_gains {
        if db.abs() >= 0.05 {
            o += &format!("lane_gain\t{t}\t{}\t{db}\n", s.file());
        }
    }
    for c in &p.clips {
        let pts = c.points.iter().map(|(x, d)| format!("{x}:{d}")).collect::<Vec<_>>().join(",");
        let rate_str = c.rate_override.map(|r| format!("{r}")).unwrap_or_default();
        o += &format!(
            "clip\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\n",
            c.track, c.stem.file(), c.src_bar, c.len, c.pos, c.loops, c.copy as u8, clean(&c.label), c.level_db, pts, c.pitch_st, rate_str, c.formant_preserve as u8
        );
    }
    o
}

pub fn from_text(text: &str) -> Result<Project, String> {
    let mut lines = text.lines();
    if lines.next().map(|l| l.starts_with("crate-mashup")) != Some(true) {
        return Err("this is not a Crate mashup file".into());
    }
    let mut p = Project::new();
    for l in lines {
        let f: Vec<&str> = l.split('\t').collect();
        let num = |i: usize| f.get(i).and_then(|v| v.parse::<f64>().ok()).ok_or_else(|| format!("bad line: {l}"));
        match f[0] {
            "name" => p.name = f.get(1).unwrap_or(&"").to_string(),
            "tempo" => p.tempo = num(1)?,
            "key" => p.key = f.get(1).unwrap_or(&"").to_string(),
            "also_stems" => p.also_stems = f.get(1) == Some(&"1"),
            "track" => p.tracks.push(MTrack { uid: unhex(f.get(1).unwrap_or(&"")).ok_or("bad track id")?, title: f.get(2).unwrap_or(&"").to_string(), path: f.get(3).unwrap_or(&"").to_string(), bpm: num(4)?, key: f.get(5).unwrap_or(&"").to_string(), first_beat: num(6)? }),
            "mute" | "solo" => {
                let (t, s) = (num(1)? as usize, Stem::parse(f.get(2).unwrap_or(&"")).ok_or("bad stem")?);
                if f[0] == "mute" {
                    p.muted.push((t, s));
                } else {
                    p.soloed.push((t, s));
                }
            }
            "lane_gain" => {
                let (t, s, db) = (num(1)? as usize, Stem::parse(f.get(2).unwrap_or(&"")).ok_or("bad stem")?, num(3)?);
                p.set_lane_gain_db(t, s, db);
            }
            "clip" => {
                let points = f.get(10).unwrap_or(&"").split(',').filter(|s| !s.is_empty()).filter_map(|s| s.split_once(':')).filter_map(|(a, b)| Some((a.parse().ok()?, b.parse().ok()?))).collect();
                let pitch_st = f.get(11).and_then(|v| v.trim().parse::<f32>().ok()).filter(|v| v.is_finite()).unwrap_or(0.0);
                let rate_override = f.get(12).map(|v| v.trim()).filter(|v| !v.is_empty()).and_then(|v| v.parse::<f64>().ok()).filter(|v| v.is_finite() && *v > 0.0);
                let formant_preserve = f.get(13).map(|v| v.trim()) == Some("1");
                p.clips.push(Clip {
                    track: num(1)? as usize,
                    stem: Stem::parse(f.get(2).unwrap_or(&"")).ok_or("bad stem")?,
                    src_bar: num(3)?,
                    len: num(4)?,
                    pos: num(5)?,
                    loops: num(6)? as u32,
                    copy: f.get(7) == Some(&"1"),
                    label: f.get(8).unwrap_or(&"").to_string(),
                    level_db: num(9)?,
                    points,
                    pitch_st,
                    formant_preserve,
                    rate_override,
                });
            }
            _ => {}
        }
    }
    if p.clips.iter().any(|c| c.track >= p.tracks.len()) {
        return Err("a block names a track the file does not hold".into());
    }
    Ok(p)
}

/// Mashup projects live in Crate's folder, `Mashups\<name>.mashup`.
pub fn projects_dir(library: &Path) -> PathBuf {
    library.join("Mashups")
}

pub fn file_name_of(name: &str) -> String {
    let n: String = name.chars().map(|c| if c.is_alphanumeric() || " -_()".contains(c) { c } else { '_' }).collect();
    let n = n.trim().to_string();
    format!("{}.mashup", if n.is_empty() { "Untitled mashup".to_string() } else { n })
}

pub fn save(library: &Path, p: &Project) -> Result<PathBuf, String> {
    let dir = projects_dir(library);
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let path = dir.join(file_name_of(&p.name));
    let part = path.with_extension("mashup.part");
    std::fs::write(&part, to_text(p)).map_err(|e| e.to_string())?;
    std::fs::rename(&part, &path).map_err(|e| e.to_string())?;
    Ok(path)
}

pub fn load(path: &Path) -> Result<Project, String> {
    from_text(&std::fs::read_to_string(path).map_err(|e| e.to_string())?)
}

/// List saved `.mashup` project files in Crate's `Mashups` folder, sorted by display name.
pub fn list_saved(library: &Path) -> Vec<(String, PathBuf)> {
    let dir = projects_dir(library);
    let Ok(rd) = std::fs::read_dir(&dir) else {
        return Vec::new();
    };
    let mut out: Vec<(String, PathBuf)> = rd
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.is_file() && p.extension().and_then(|e| e.to_str()) == Some("mashup"))
        .map(|p| {
            let fallback = p
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("Untitled mashup")
                .to_string();
            let title = load(&p)
                .ok()
                .map(|proj| proj.name.trim().to_string())
                .filter(|s| !s.is_empty())
                .unwrap_or(fallback);
            (title, p)
        })
        .collect();
    out.sort_by(|a, b| a.0.to_lowercase().cmp(&b.0.to_lowercase()));
    out
}

// ---- stems: Harvesta's store, read only ---------------------------------------------------------------------------------------------------------------------

/// A song's content key as Harvesta makes it (a 64-bit FNV-1a over its bytes, 8 at a time, and its length): the same song has the same key anywhere.
pub fn content_key(file: &Path) -> Option<String> {
    let bytes = std::fs::read(file).ok()?;
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    let mut words = bytes.chunks_exact(8);
    for w in &mut words {
        h ^= u64::from_le_bytes(w.try_into().unwrap_or_default());
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
    }
    for &b in words.remainder() {
        h ^= b as u64;
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
    }
    Some(format!("{h:016x}{:012x}", bytes.len() as u64 & 0xffff_ffff_ffff))
}

static CUSTOM_STEMS_STORE: std::sync::RwLock<Option<PathBuf>> = std::sync::RwLock::new(None);

/// Override the active stems store directory at runtime (when the user moves stems to another drive).
pub fn set_custom_stems_store(dir: Option<PathBuf>) {
    if let Ok(mut g) = CUSTOM_STEMS_STORE.write() {
        *g = dir.filter(|p| !p.as_os_str().is_empty());
    }
}

/// Default Harvesta stems store (`%APPDATA%\Harvesta\Stems`) ignoring any user relocation override.
pub fn default_stems_store() -> PathBuf {
    std::env::var_os("APPDATA").map(|a| PathBuf::from(a).join("Harvesta").join("Stems")).unwrap_or_default()
}

/// Harvesta's stems store: its data folder's `Stems` (CRATE_STEMS_STORE overrides it, for tests).
pub fn stems_store() -> PathBuf {
    if let Some(p) = std::env::var_os("CRATE_STEMS_STORE").filter(|s| !s.is_empty()) {
        return PathBuf::from(p);
    }
    if let Ok(g) = CUSTOM_STEMS_STORE.read() {
        if let Some(ref custom) = *g {
            return custom.clone();
        }
    }
    default_stems_store()
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ParsedStemManifest {
    pub sample_rate: u32,
    pub algorithm: String,
    pub stems: Vec<String>,
}

/// Read multi-stem manifest metadata from `stems.json` (or `stems.txt` fallback) without requiring external JSON deps.
pub(crate) fn read_stem_manifest(dir: &Path) -> Option<ParsedStemManifest> {
    if let Ok(json) = std::fs::read_to_string(dir.join("stems.json")) {
        let extract_str = |key: &str| -> Option<String> {
            let pat = format!("\"{key}\"");
            let idx = json.find(&pat)?;
            let rest = &json[idx + pat.len()..];
            let colon = rest.find(':')?;
            let after_colon = rest[colon + 1..].trim_start();
            let q0 = after_colon.strip_prefix('"')?;
            let q1 = q0.find('"')?;
            Some(q0[..q1].to_string())
        };
        let extract_u32 = |key: &str| -> Option<u32> {
            let pat = format!("\"{key}\"");
            let idx = json.find(&pat)?;
            let rest = &json[idx + pat.len()..];
            let colon = rest.find(':')?;
            let after_colon = rest[colon + 1..].trim_start();
            let digits: String = after_colon.chars().take_while(|c| c.is_ascii_digit()).collect();
            digits.parse().ok()
        };
        let extract_stems = || -> Option<Vec<String>> {
            let idx = json.find("\"stems\"")?;
            let rest = &json[idx + "\"stems\"".len()..];
            let lbr = rest.find('[')?;
            let rbr = rest[lbr + 1..].find(']')?;
            let body = &rest[lbr + 1..lbr + 1 + rbr];
            let mut out = Vec::new();
            let mut cur = body;
            while let Some(q0) = cur.find('"') {
                let after = &cur[q0 + 1..];
                let Some(q1) = after.find('"') else { break };
                let s = after[..q1].trim();
                if !s.is_empty() {
                    out.push(s.to_string());
                }
                cur = &after[q1 + 1..];
            }
            (!out.is_empty()).then_some(out)
        };
        if let Some(stems) = extract_stems() {
            return Some(ParsedStemManifest {
                sample_rate: extract_u32("sample_rate").unwrap_or(SR),
                algorithm: extract_str("algorithm").unwrap_or_else(|| "Photon".to_string()),
                stems,
            });
        }
    }
    if let Ok(meta) = std::fs::read_to_string(dir.join("stems.txt")) {
        let mut sr = SR;
        let mut algorithm = "HT-Demucs".to_string();
        let mut stems = Vec::new();
        for line in meta.lines() {
            if let Some(v) = line.strip_prefix("sr=") {
                if let Ok(parsed) = v.trim().parse::<u32>() {
                    sr = parsed;
                }
            } else if let Some(v) = line.strip_prefix("algorithm=") {
                algorithm = v.trim().to_string();
            } else if let Some(v) = line.strip_prefix("stems=") {
                stems = v
                    .split(',')
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(str::to_string)
                    .collect();
            }
        }
        if !stems.is_empty() {
            return Some(ParsedStemManifest { sample_rate: sr, algorithm, stems });
        }
    }
    None
}

/// The finished stems of a song in the store (full FLAC entries; the vocal-model mode, then the standard mode), if there are any.
pub fn stems_entry(store: &Path, song: &Path) -> Option<PathBuf> {
    let key = content_key(song)?;
    for mode in ["vocal-model", "standard"] {
        let dir = store.join(format!("{key}-{mode}"));
        if let Some(manifest) = read_stem_manifest(&dir) {
            if !manifest.stems.is_empty() && manifest.stems.iter().all(|s| dir.join(format!("{s}.flac")).is_file()) {
                return Some(dir);
            }
        }
        let Ok(meta) = std::fs::read_to_string(dir.join("stems.txt")) else {
            continue;
        };
        let ok = meta.lines().any(|l| l == format!("key={key}")) && !meta.lines().any(|l| l == "format=masks") && Stem::ALL.iter().all(|s| dir.join(format!("{}.flac", s.file())).is_file());
        if ok {
            return Some(dir);
        }
    }
    None
}

/// Resample interleaved stereo to SR (linear: the stems are 44.1 or 48 kHz).
fn to_rate(d: Vec<f32>, sr: u32) -> Vec<f32> {
    if sr == SR || sr == 0 {
        return d;
    }
    let n_out = (d.len() / 2) as f64 * SR as f64 / sr as f64;
    let mut o = Vec::with_capacity(n_out as usize * 2);
    for i in 0..n_out as usize {
        let x = i as f64 * sr as f64 / SR as f64;
        let (a, f) = (x as usize, (x - x.floor()) as f32);
        let b = (a + 1).min(d.len() / 2 - 1);
        for c in 0..2 {
            o.push(d[a.min(d.len() / 2 - 1) * 2 + c] * (1.0 - f) + d[b * 2 + c] * f);
        }
    }
    o
}

/// Spectral and harmonic profile of a track's Vocal and Bass stems (computed once off-thread on load).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct StemProfile {
    pub vocal_chroma: Option<[f64; 12]>,
    pub bass_chroma: Option<[f64; 12]>,
    /// 4-band normalized RMS energy `[sub <120Hz, low-mid 120..450Hz, vocal-mid 450..3500Hz, air >3500Hz]`.
    pub vocal_bands: [f32; 4],
    pub bass_bands: [f32; 4],
    pub vocal_rms: f32,
    pub bass_rms: f32,
}

fn stem_rms(d: &[f32]) -> f32 {
    if d.is_empty() {
        return 0.0;
    }
    let step = (d.len() / 16_384).max(1);
    let mut sq = 0.0f64;
    let mut count = 0usize;
    for &s in d.iter().step_by(step) {
        sq += (s as f64) * (s as f64);
        count += 1;
    }
    (sq / count.max(1) as f64).sqrt() as f32
}

/// Computes Vocal and Bass spectral + chromagram profiles for a set of `[Vocals, Drums, Bass, Other]` stem buffers at `SR`.
pub fn compute_stem_profile(stems: &[std::sync::Arc<Vec<f32>>; 4]) -> StemProfile {
    let vocals = &stems[Stem::Vocals.idx()];
    let bass = &stems[Stem::Bass.idx()];
    StemProfile {
        vocal_chroma: crate::analysis::chromagram(vocals, SR),
        bass_chroma: crate::analysis::chromagram(bass, SR),
        vocal_bands: crate::analysis::band_energies(vocals, SR),
        bass_bands: crate::analysis::band_energies(bass, SR),
        vocal_rms: stem_rms(vocals),
        bass_rms: stem_rms(bass),
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ClashSeverity {
    Clean,
    Caution,
    Clash,
}

impl ClashSeverity {
    pub const fn label(self) -> &'static str {
        match self {
            ClashSeverity::Clean => "Clean",
            ClashSeverity::Caution => "Caution",
            ClashSeverity::Clash => "Clash",
        }
    }

    pub const fn mashup_label(self) -> &'static str {
        match self {
            ClashSeverity::Clean => "Match",
            ClashSeverity::Caution => "Caution",
            ClashSeverity::Clash => "Clash",
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct StemCompatibility {
    pub score: u8,
    pub harmonic_score: u8,
    pub spectral_score: u8,
    pub tempo_score: u8,
    pub severity: ClashSeverity,
    pub badge: String,
    pub detail: String,
    pub hint: Option<String>,
}

fn build_compatibility(
    harmonic_01: f64,
    spectral_01: f64,
    tempo_01: f64,
    primary_issue: Option<&str>,
    hint: Option<String>,
) -> StemCompatibility {
    let harmonic_score = (harmonic_01.clamp(0.0, 1.0) * 100.0).round() as u8;
    let spectral_score = (spectral_01.clamp(0.0, 1.0) * 100.0).round() as u8;
    let tempo_score = (tempo_01.clamp(0.0, 1.0) * 100.0).round() as u8;
    let overall = (0.42 * harmonic_01 + 0.36 * spectral_01 + 0.22 * tempo_01).clamp(0.0, 1.0);
    let score = (overall * 100.0).round() as u8;
    let severity = if score >= 76 && harmonic_score >= 60 && spectral_score >= 58 {
        ClashSeverity::Clean
    } else if score >= 52 {
        ClashSeverity::Caution
    } else {
        ClashSeverity::Clash
    };
    let badge = match (severity, primary_issue) {
        (ClashSeverity::Clean, _) => format!("{score}% {}", severity.label()),
        (_, Some(issue)) => format!("{score}% {issue}"),
        (ClashSeverity::Caution | ClashSeverity::Clash, None) => format!("{score}% {}", severity.label()),
    };
    let detail = format!(
        "Harmonic {harmonic_score}% · Vocal/Bass spectral {spectral_score}% · Tempo {tempo_score}%{}",
        hint.as_deref().map(|h| format!(" — {h}")).unwrap_or_default()
    );
    StemCompatibility {
        score,
        harmonic_score,
        spectral_score,
        tempo_score,
        severity,
        badge,
        detail,
        hint,
    }
}

fn camelot_harmony_01(key_a: &str, key_b: &str) -> Option<f64> {
    let ((ap, am), (bp, bm)) = (crate::keys::parse(key_a)?, crate::keys::parse(key_b)?);
    let (an, bn) = (crate::keys::camelot(ap, am) as i32, crate::keys::camelot(bp, bm) as i32);
    let d = (an - bn).rem_euclid(12);
    let d = d.min(12 - d);
    Some(match (d, am == bm) {
        (0, true) => 1.0,
        (0, false) => 0.90,
        (1, true) => 0.85,
        (2, true) => 0.55,
        (1, false) => 0.40,
        (3..=4, _) => 0.28,
        _ => 0.12,
    })
}

fn tempo_fit_01(bpm_a: f64, bpm_b: f64) -> f64 {
    if bpm_a <= 0.0 || bpm_b <= 0.0 {
        return 0.5;
    }
    let ratio_fit = |r: f64| {
        let d = (r - 1.0).abs();
        if d <= 0.005 {
            1.0
        } else {
            (1.0 - (d - 0.005) / 0.085).clamp(0.0, 1.0)
        }
    };
    ratio_fit(bpm_b / bpm_a)
        .max(0.9 * ratio_fit(bpm_b / (bpm_a * 2.0)))
        .max(0.9 * ratio_fit(bpm_b / (bpm_a / 2.0)))
}

fn overlap_bars(proj: &Project, track_a: usize, stem_a: Stem, track_b: usize, stem_b: Stem) -> f64 {
    if !proj.audible(track_a, stem_a) || !proj.audible(track_b, stem_b) {
        return 0.0;
    }
    let mut sum = 0.0f64;
    for ca in proj.clips.iter().filter(|c| c.track == track_a && c.stem == stem_a) {
        for cb in proj.clips.iter().filter(|c| c.track == track_b && c.stem == stem_b) {
            let lo = ca.pos.max(cb.pos);
            let hi = ca.end().min(cb.end());
            if hi > lo {
                sum += hi - lo;
            }
        }
    }
    sum
}

fn mean_clip_pitch_st(proj: &Project, track: usize, stem: Stem) -> i32 {
    let mut sum = 0.0f32;
    let mut w = 0.0f32;
    for c in proj.clips.iter().filter(|c| c.track == track && c.stem == stem) {
        let weight = c.len.max(1.0) as f32;
        sum += c.pitch_st * weight;
        w += weight;
    }
    if w > 0.0 { (sum / w).round() as i32 } else { 0 }
}

/// Scores cross-stem Vocal/Bass spectral + harmonic clash compatibility between `track_a` and `track_b`
/// in a Mashup project (accounting for clip overlaps, mute/solo state, and per-clip pitch shifts).
pub fn score_stem_compatibility(
    proj: &Project,
    audio: &[Option<TrackAudio>],
    track_a: usize,
    track_b: usize,
) -> Option<StemCompatibility> {
    let ta = proj.tracks.get(track_a)?;
    let tb = proj.tracks.get(track_b)?;
    let tempo_01 = tempo_fit_01(ta.bpm, tb.bpm);
    let key_base = camelot_harmony_01(&ta.key, &tb.key).unwrap_or(0.65);

    let prof_a = audio.get(track_a).and_then(|o| o.as_ref()).map(|a| &a.profile);
    let prof_b = audio.get(track_b).and_then(|o| o.as_ref()).map(|a| &a.profile);

    let v_a_b_ov = overlap_bars(proj, track_a, Stem::Vocals, track_b, Stem::Bass);
    let v_b_a_ov = overlap_bars(proj, track_b, Stem::Vocals, track_a, Stem::Bass);
    let dual_bass_ov = overlap_bars(proj, track_a, Stem::Bass, track_b, Stem::Bass);
    let dual_vocal_ov = overlap_bars(proj, track_a, Stem::Vocals, track_b, Stem::Vocals);

    let Some((pa, pb)) = prof_a.zip(prof_b) else {
        return score_metadata_compatibility(ta.bpm, &ta.key, &[], tb.bpm, &tb.key, &[]);
    };

    let check_vb = |v_prof: &StemProfile, v_track: usize, b_prof: &StemProfile, b_track: usize, ov: f64| -> (f64, f64, bool) {
        let shift_v = mean_clip_pitch_st(proj, v_track, Stem::Vocals);
        let shift_b = mean_clip_pitch_st(proj, b_track, Stem::Bass);
        // TrackAudio stems are already shifted by `key_shift(track.key, proj.key)` unless pitch_st overrides it
        let net_shift = shift_v - shift_b;
        let harm = match (&v_prof.vocal_chroma, &b_prof.bass_chroma) {
            (Some(vc), Some(bc)) => {
                let (cons, clash) = crate::analysis::harmonic_clash(vc, bc, net_shift);
                (0.55 * cons + 0.45 * key_base - 0.65 * clash).clamp(0.0, 1.0)
            }
            _ => key_base,
        };
        // Spectral masking: cross-band power overlap in low-mid (150..450 Hz) and vocal-presence (450..3500 Hz)
        let low_mid_overlap = (v_prof.vocal_bands[1] * b_prof.bass_bands[1]) as f64
            + 0.8 * (v_prof.vocal_bands[2] * b_prof.bass_bands[2]) as f64;
        let ov_factor = if ov > 0.0 || proj.clips.is_empty() { 1.0 } else { 0.45 };
        let spec = (1.0 - (low_mid_overlap * 1.9 * ov_factor)).clamp(0.15, 1.0);
        (harm, spec, harm < 0.48)
    };

    let (h1, s1, c1) = check_vb(pa, track_a, pb, track_b, v_a_b_ov);
    let (h2, s2, c2) = check_vb(pb, track_b, pa, track_a, v_b_a_ov);

    let (harm_01, mut spec_01, harm_clash) = if v_a_b_ov > 0.0 && v_b_a_ov <= 0.0 {
        (h1, s1, c1)
    } else if v_b_a_ov > 0.0 && v_a_b_ov <= 0.0 {
        (h2, s2, c2)
    } else {
        (h1.min(h2), s1.min(s2), c1 || c2)
    };

    let mut issue: Option<&str> = None;
    let mut hint: Option<String> = None;
    if dual_bass_ov > 1.0 && pa.bass_rms > 0.02 && pb.bass_rms > 0.02 {
        spec_01 = (spec_01 - 0.28).clamp(0.08, 1.0);
        issue = Some("Dual Bass");
        hint = Some("Mute one Bass lane where basslines overlap".into());
    }
    if dual_vocal_ov > 1.0 && pa.vocal_rms > 0.02 && pb.vocal_rms > 0.02 {
        spec_01 = (spec_01 - 0.22).clamp(0.08, 1.0);
        if issue.is_none() {
            issue = Some("Dual Vocal");
            hint = Some("Trim or duck overlapping Vocals clips".into());
        }
    }
    if harm_clash {
        issue = Some("Vocal/Bass clash");
        hint = Some("Adjust clip pitch (+/-1..2 st) or key match".into());
    } else if spec_01 < 0.58 && issue.is_none() {
        issue = Some("Mid overlap");
        hint = Some("Trim low-mid clash or duck Bass lane -2 dB".into());
    }
    Some(build_compatibility(harm_01, spec_01, tempo_01, issue, hint))
}

/// Scores overall compatibility across the active Mashup project (comparing track 0 against the first active partner, or worst pair).
pub fn score_project_compatibility(proj: &Project, audio: &[Option<TrackAudio>]) -> Option<StemCompatibility> {
    if proj.tracks.len() < 2 {
        return None;
    }
    let mut worst: Option<StemCompatibility> = None;
    for b in 1..proj.tracks.len() {
        if let Some(c) = score_stem_compatibility(proj, audio, 0, b) {
            if worst.as_ref().is_none_or(|w| c.score < w.score) {
                worst = Some(c);
            }
        }
    }
    worst
}

/// Metadata + overview energy fallback compatibility scoring for Library inspector & Mashup track picker.
pub fn score_metadata_compatibility(
    bpm_a: f64,
    key_a: &str,
    bars_a: &[u8],
    bpm_b: f64,
    key_b: &str,
    bars_b: &[u8],
) -> Option<StemCompatibility> {
    if bpm_a <= 0.0 && bpm_b <= 0.0 && key_a.trim().is_empty() && key_b.trim().is_empty() {
        return None;
    }
    let tempo_01 = tempo_fit_01(bpm_a, bpm_b);
    let harm_01 = camelot_harmony_01(key_a, key_b).unwrap_or(0.60);
    // Estimate headroom/masking risk from overview dynamic contrast when bars are available
    let spec_01 = if !bars_a.is_empty() && !bars_b.is_empty() {
        let avg = |b: &[u8]| b.iter().map(|&v| v as f64).sum::<f64>() / (b.len() as f64 * 255.0);
        let density = (avg(bars_a) + avg(bars_b)) * 0.5;
        (1.0 - (density - 0.45).max(0.0) * 0.65).clamp(0.45, 0.96)
    } else {
        // Without stems/bars, spectral risk tracks harmonic compatibility + tempo stretch
        (0.65 + 0.30 * harm_01).clamp(0.45, 0.95)
    };
    let (issue, hint) = if harm_01 < 0.45 {
        (Some("Key clash"), Some(format!("Keys {} vs {} clash harmonically", crate::keys::show(key_a), crate::keys::show(key_b))))
    } else if tempo_01 < 0.55 {
        (Some("Tempo gap"), Some(format!("Large BPM delta ({bpm_a:.0} vs {bpm_b:.0})")))
    } else {
        (None, None)
    };
    Some(build_compatibility(harm_01, spec_01, tempo_01, issue, hint))
}

/// One track's stems, retimed to the project: stereo interleaved at SR, in the order of Stem::ALL, with where its first beat is now.
#[derive(Clone)]
pub struct TrackAudio {
    pub stems: [std::sync::Arc<Vec<f32>>; 4],
    /// seconds from the start of a stem to the first beat, after the retiming
    pub first_beat: f64,
    /// the loudness of each stem for drawing: the peak of every ENV_FRAMES frames
    pub env: [Vec<f32>; 4],
    /// precomputed Vocal/Bass harmonic + spectral profile
    pub profile: StemProfile,
}

pub const ENV_FRAMES: usize = 1024;

/// The peak of every ENV_FRAMES frames of a stereo stem.
pub fn envelope(d: &[f32]) -> Vec<f32> {
    d.chunks(ENV_FRAMES * 2).map(|c| c.iter().fold(0.0f32, |a, b| a.max(b.abs()))).collect()
}

/// Read a song's four stems and retime them to the project's tempo and key. `stems` are the four files' samples (stereo, at `sr`), in Stem::ALL order.
pub fn retime_track(t: &MTrack, p: &Project, parts: [Vec<f32>; 4], sr: u32) -> TrackAudio {
    let speed = if t.bpm > 0.0 { p.tempo / t.bpm } else { 1.0 };
    let semis = key_shift(&t.key, &p.key);
    let outs: Vec<Vec<f32>> = std::thread::scope(|sc| {
        let hs: Vec<_> = parts.into_iter().map(|d| sc.spawn(move || retime(&to_rate(d, sr), speed, semis))).collect();
        hs.into_iter().map(|h| h.join().unwrap_or_default()).collect()
    });
    let [a, b, c, d]: [Vec<f32>; 4] = outs.try_into().unwrap_or_default();
    // the file's stems come in the store's order; the caller passes them already in Stem::ALL order
    let env = [&a, &b, &c, &d].map(|x| envelope(x));
    let stems = [a, b, c, d].map(std::sync::Arc::new);
    let profile = compute_stem_profile(&stems);
    TrackAudio { stems, first_beat: t.first_beat / speed, env, profile }
}

pub fn load_stems(entry: &Path) -> Result<([Vec<f32>; 4], u32), String> {
    if let Some(manifest) = read_stem_manifest(entry) {
        if !manifest.stems.is_empty() && !Stem::ALL.iter().all(|s| entry.join(format!("{}.flac", s.file())).is_file()) {
            let mut sr = manifest.sample_rate.max(1);
            let mut out: [Vec<f32>; 4] = Default::default();
            let mix_into = |dst: &mut Vec<f32>, src: &[f32]| {
                if dst.is_empty() {
                    *dst = src.to_vec();
                } else {
                    if dst.len() < src.len() {
                        dst.resize(src.len(), 0.0);
                    }
                    for (a, &b) in dst.iter_mut().zip(src.iter()) {
                        *a += b;
                    }
                }
            };
            for name in &manifest.stems {
                let p = entry.join(format!("{name}.flac"));
                if !p.is_file() {
                    continue;
                }
                let d = crate::prelisten::decode(&p)?;
                sr = d.sr;
                match name.to_ascii_lowercase().as_str() {
                    "vocals" | "voice" | "dialogue" => mix_into(&mut out[Stem::Vocals.idx()], &d.data),
                    "drums" | "kick" | "snare" | "cymbals" | "toms" | "effects" => mix_into(&mut out[Stem::Drums.idx()], &d.data),
                    "bass" | "music" => mix_into(&mut out[Stem::Bass.idx()], &d.data),
                    _ => mix_into(&mut out[Stem::Other.idx()], &d.data),
                }
            }
            return Ok((out, sr));
        }
    }
    let mut sr = SR;
    let mut out: [Vec<f32>; 4] = Default::default();
    for s in Stem::ALL {
        let d = crate::prelisten::decode(&entry.join(format!("{}.flac", s.file())))?;
        sr = d.sr;
        out[s.idx()] = d.data;
    }
    Ok((out, sr))
}

// ---- retiming (WSOLA) ---------------------------------------------------------------------------------------------------------------------------------------

/// `data` (stereo interleaved) played `speed` times faster (tempo) and `semis` semitones higher, with the tempo and the pitch changed apart.
pub fn retime(data: &[f32], speed: f64, semis: i32) -> Vec<f32> {
    retime_f(data, speed, semis as f64)
}

/// Fractional-semitone variant of `retime`: `data` played `speed` times faster and `semis` semitones higher.
pub fn retime_f(data: &[f32], speed: f64, semis: f64) -> Vec<f32> {
    if data.is_empty() {
        return Vec::new();
    }
    let speed = speed.clamp(0.25, 4.0);
    let pitch = 2f64.powf(semis / 12.0);
    let moved = if semis.abs() < 1e-4 { data.to_vec() } else { resample_by(data, pitch) };
    // the pitch change also changed the speed by `pitch`; the stretch makes up the difference
    let rate = speed / pitch;
    if (rate - 1.0).abs() < 1e-4 {
        return moved;
    }
    wsola(&moved, rate)
}

/// Formant-preserving pitch shift & time stretch: shifts harmonic pitch by `semis` while warping spectral envelope back
/// toward the unshifted reference so vocals/leads avoid chipmunk or muffled timbral distortion.
pub fn retime_formant(data: &[f32], speed: f64, semis: f64, formant_preserve: bool) -> Vec<f32> {
    let shifted = retime_f(data, speed, semis);
    if !formant_preserve || semis.abs() < 0.05 || shifted.len() < 4096 {
        return shifted;
    }
    let reference = retime_f(data, speed, 0.0);
    let n_frames = (shifted.len() / 2).min(reference.len() / 2);
    if n_frames < 2048 {
        return shifted;
    }
    const BINS: usize = 1025;
    let smooth_env = |mag: &[f32]| -> Vec<f32> {
        let half_w = 18isize;
        let mut env = vec![0.0_f32; BINS];
        for k in 0..BINS {
            let a = (k as isize - half_w).max(0) as usize;
            let b = (k as isize + half_w).min(BINS as isize - 1) as usize;
            let sum: f32 = mag[a..=b].iter().sum();
            env[k] = sum / (b - a + 1) as f32;
        }
        env
    };
    let mut out = vec![0.0_f32; shifted.len()];
    for ch in 0..2 {
        let sh_ch: Vec<f32> = shifted.iter().skip(ch).step_by(2).copied().collect();
        let ref_ch: Vec<f32> = reference.iter().skip(ch).step_by(2).copied().collect();
        let mut ref_envs: Vec<Vec<f32>> = Vec::new();
        crate::audio_edit::stft(&ref_ch, |re, im, _| {
            let mut m = vec![0.0_f32; BINS];
            for k in 0..BINS {
                m[k] = (re[k] * re[k] + im[k] * im[k]).sqrt();
            }
            ref_envs.push(smooth_env(&m));
        });
        let proc_ch = crate::audio_edit::stft(&sh_ch, |re, im, idx| {
            let Some(ref_env) = ref_envs.get(idx).or_else(|| ref_envs.last()) else { return };
            let mut m = vec![0.0_f32; BINS];
            for k in 0..BINS {
                m[k] = (re[k] * re[k] + im[k] * im[k]).sqrt();
            }
            let sh_env = smooth_env(&m);
            for k in 0..BINS {
                let g = if sh_env[k] > 1e-5 {
                    (ref_env[k] / sh_env[k]).clamp(0.25, 3.0)
                } else {
                    1.0
                };
                re[k] *= g;
                im[k] *= g;
            }
        });
        for (i, &v) in proc_ch.iter().enumerate() {
            if i * 2 + ch < out.len() {
                out[i * 2 + ch] = v;
            }
        }
    }
    out
}

fn resample_by(d: &[f32], factor: f64) -> Vec<f32> {
    let n = d.len() / 2;
    let n_out = (n as f64 / factor) as usize;
    let mut o = Vec::with_capacity(n_out * 2);
    for i in 0..n_out {
        let x = i as f64 * factor;
        let (a, f) = (x as usize, (x - x.floor()) as f32);
        let a = a.min(n - 1);
        let b = (a + 1).min(n - 1);
        for c in 0..2 {
            o.push(d[a * 2 + c] * (1.0 - f) + d[b * 2 + c] * f);
        }
    }
    o
}

/// Waveform-similarity overlap-add: `rate` 1.02 gives a track that is 2% faster (shorter) at the same pitch.
fn wsola(d: &[f32], rate: f64) -> Vec<f32> {
    const N: usize = 2048;
    const HS: usize = N / 2;
    const TOL: isize = 384;
    let n = d.len() / 2;
    if n < N * 2 {
        return resample_by(d, rate);
    }
    let win: Vec<f32> = (0..N).map(|i| 0.5 - 0.5 * (2.0 * std::f32::consts::PI * i as f32 / N as f32).cos()).collect();
    // a coarse mono copy for the search (every 8th frame, the two channels summed)
    let mono: Vec<f32> = (0..n).step_by(8).map(|i| d[i * 2] + d[i * 2 + 1]).collect();
    let out_frames = (n as f64 / rate) as usize;
    let mut out = vec![0.0f32; (out_frames + N) * 2];
    let mut norm = vec![0.0f32; out_frames + N];
    let ha = HS as f64 * rate;
    let mut prev: isize = 0;
    let mut k = 0usize;
    loop {
        let o = k * HS;
        if o >= out_frames {
            break;
        }
        let nominal = (k as f64 * ha) as isize;
        let start = if k == 0 {
            0
        } else {
            // the natural continuation of the last chosen segment is the input HS frames after it; look for the segment near `nominal` that looks most like it
            let want = prev + HS as isize;
            let (lo, hi) = ((nominal - TOL).max(0), (nominal + TOL).min(n as isize - N as isize));
            if hi <= lo {
                nominal.clamp(0, (n as isize - N as isize).max(0))
            } else {
                let mut best = (f32::MIN, nominal.clamp(lo, hi));
                let m = N / 8;
                let wbase = (want / 8) as usize;
                let mut c = lo;
                while c <= hi {
                    let cb = (c / 8) as usize;
                    if wbase + m <= mono.len() && cb + m <= mono.len() {
                        let mut s = 0.0f32;
                        for j in (0..m).step_by(2) {
                            s += mono[wbase + j] * mono[cb + j];
                        }
                        if s > best.0 {
                            best = (s, c);
                        }
                    }
                    c += 16;
                }
                best.1
            }
        };
        let start = start.clamp(0, (n as isize - N as isize).max(0));
        for i in 0..N {
            let w = win[i];
            let (si, oi) = (start as usize + i, o + i);
            out[oi * 2] += d[si * 2] * w;
            out[oi * 2 + 1] += d[si * 2 + 1] * w;
            norm[oi] += w;
        }
        prev = start;
        k += 1;
    }
    let mut o = Vec::with_capacity(out_frames * 2);
    for i in 0..out_frames {
        let g = if norm[i] > 1e-3 { 1.0 / norm[i] } else { 1.0 };
        o.push(out[i * 2] * g);
        o.push(out[i * 2 + 1] * g);
    }
    o
}

// ---- the mix --------------------------------------------------------------------------------------------------------------------------------------------------

fn db_gain(db: f64) -> f32 {
    if db <= -90.0 {
        0.0
    } else {
        10f64.powf(db / 20.0) as f32
    }
}

/// Mix the project to stereo interleaved at SR. `audio[t]` is track t's retimed stems (a track with none loaded is silent). Lanes follow mute and solo (or
/// every lane when `all_lanes`), and `only` limits the mix to one track's lanes (Play pair uses it for pairs). The result is as long as the last block.
pub fn mix(p: &Project, audio: &[Option<TrackAudio>], only: Option<&dyn Fn(&Clip) -> bool>) -> Vec<f32> {
    let bar = bar_seconds(p.tempo) * SR as f64;
    let frames = (p.clips.iter().map(Clip::end).fold(0.0, f64::max) * bar).ceil() as usize;
    let mut out = vec![0.0f32; frames * 2];
    for c in &p.clips {
        if !p.audible(c.track, c.stem) || only.is_some_and(|f| !f(c)) {
            continue;
        }
        let Some(Some(a)) = audio.get(c.track) else { continue };
        let stem = &a.stems[c.stem.idx()];
        let lane_db = p.lane_gain_db(c.track, c.stem);
        let loops = c.loops.max(1) as f64;
        let seg = c.len / loops;
        let seg_frames = (seg * bar) as usize;
        if seg_frames == 0 {
            continue;
        }
        let rate = c.rate_override.unwrap_or(1.0).clamp(0.25, 4.0);
        let needs_retime = c.pitch_st.abs() > 1e-3 || (rate - 1.0).abs() > 1e-4;
        let fade = 96usize.min(seg_frames / 2);
        let src0 = ((a.first_beat * SR as f64) + c.src_bar * bar) as i64;
        let retimed_seg: Option<Vec<f32>> = if needs_retime && src0 >= 0 {
            let s0 = (src0 as usize).min(stem.len() / 2);
            let need_src_frames = ((seg_frames as f64 * rate).ceil() as usize).saturating_add(4096);
            let s1 = (s0 + need_src_frames).min(stem.len() / 2);
            if s1 > s0 {
                Some(retime_formant(&stem[s0 * 2..s1 * 2], rate, c.pitch_st as f64, c.formant_preserve))
            } else {
                None
            }
        } else {
            None
        };
        for k in 0..c.loops.max(1) {
            let dst0 = ((c.pos + k as f64 * seg) * bar) as i64;
            for i in 0..seg_frames {
                let di = dst0 + i as i64;
                if di < 0 || di as usize >= frames {
                    continue;
                }
                let (sl, sr_sample) = if let Some(ref rt) = retimed_seg {
                    if i * 2 + 1 >= rt.len() {
                        continue;
                    }
                    (rt[i * 2], rt[i * 2 + 1])
                } else {
                    let si = src0 + i as i64;
                    if si < 0 || (si as usize) * 2 + 1 >= stem.len() {
                        continue;
                    }
                    (stem[si as usize * 2], stem[si as usize * 2 + 1])
                };
                let frac = ((k as f64 * seg_frames as f64) + i as f64) / (loops * seg_frames as f64);
                let mut g = db_gain(c.db_at(frac) + lane_db);
                if i < fade {
                    g *= i as f32 / fade as f32;
                } else if i + fade >= seg_frames {
                    g *= (seg_frames - i) as f32 / fade as f32;
                }
                out[di as usize * 2] += sl * g;
                out[di as usize * 2 + 1] += sr_sample * g;
            }
        }
    }
    out
}

/// The loudest sample of a mix.
pub fn peak(m: &[f32]) -> f32 {
    m.iter().fold(0.0f32, |a, b| a.max(b.abs()))
}

/// 16-bit stereo WAV bytes of a mix, with TPDF dither; a mix above full scale is turned down to 0.98 first (a mix is never clipped).
pub fn wav_bytes(m: &[f32]) -> Vec<u8> {
    let pk = peak(m);
    let g = if pk > 0.98 { 0.98 / pk } else { 1.0 };
    let frames = m.len() / 2;
    let data_len = (frames * 4) as u32;
    let mut o = Vec::with_capacity(44 + data_len as usize);
    o.extend_from_slice(b"RIFF");
    o.extend_from_slice(&(36 + data_len).to_le_bytes());
    o.extend_from_slice(b"WAVEfmt ");
    o.extend_from_slice(&16u32.to_le_bytes());
    o.extend_from_slice(&1u16.to_le_bytes());
    o.extend_from_slice(&2u16.to_le_bytes());
    o.extend_from_slice(&SR.to_le_bytes());
    o.extend_from_slice(&(SR * 4).to_le_bytes());
    o.extend_from_slice(&4u16.to_le_bytes());
    o.extend_from_slice(&16u16.to_le_bytes());
    o.extend_from_slice(b"data");
    o.extend_from_slice(&data_len.to_le_bytes());
    let mut s = 0x9E37_79B9_7F4A_7C15u64;
    let mut rnd = || {
        s ^= s << 13;
        s ^= s >> 7;
        s ^= s << 17;
        (s >> 40) as f32 / (1u64 << 24) as f32
    };
    for v in m {
        let q = (v * g * 32767.0 + (rnd() - rnd())).round().clamp(-32768.0, 32767.0) as i16;
        o.extend_from_slice(&q.to_le_bytes());
    }
    o
}

/// Outcome of a completed mashup render into the Library.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Rendered {
    pub uid: [u8; 16],
    pub path: PathBuf,
    pub stem_dir: Option<PathBuf>,
    pub title: String,
}

/// MSH-058: render the project to a WAV file under `<library dir>\\Mashups\\Rendered` and list it in the Library as one new, ordinary track (its own record,
/// "Made from: ..." in the comment); the source tracks are not touched. Returns the rendered track details.
pub fn render_into_library(h: &combine_library::LibraryHandle, library_dir: &Path, p: &Project, audio: &[Option<TrackAudio>]) -> Result<Rendered, String> {
    render_into_library_with_progress(h, library_dir, p, audio, |_, _| {})
}

/// Same as `render_into_library` with progress callbacks `(fraction 0..=1, stage_label)` for background worker threads.
pub fn render_into_library_with_progress(
    h: &combine_library::LibraryHandle,
    library_dir: &Path,
    p: &Project,
    audio: &[Option<TrackAudio>],
    mut on_progress: impl FnMut(f32, &str),
) -> Result<Rendered, String> {
    on_progress(0.1, "Mixing mashup\u{2026}");
    let title = render_title(p);
    let mixed = mix(p, audio, None);
    if mixed.is_empty() {
        return Err("there is nothing to mix yet".into());
    }
    let dir = projects_dir(library_dir).join("Rendered");
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let stem_name: String = title.chars().map(|c| if c.is_alphanumeric() || " -_()\u{00D7}".contains(c) { c } else { '_' }).collect();
    let path = dir.join(format!("{stem_name}.wav"));
    on_progress(0.35, "Writing stereo WAV\u{2026}");
    std::fs::write(&path, wav_bytes(&mixed)).map_err(|e| e.to_string())?;
    let mut stem_dir = None;
    if p.also_stems {
        let sd = dir.join(format!("{stem_name} (stems)"));
        std::fs::create_dir_all(&sd).map_err(|e| e.to_string())?;
        for (idx, s) in Stem::ALL.into_iter().enumerate() {
            on_progress(0.45 + 0.1 * idx as f32, &format!("Writing {} stem\u{2026}", s.name()));
            let only: &dyn Fn(&Clip) -> bool = &|c: &Clip| c.stem == s;
            let part = mix(p, audio, Some(only));
            std::fs::write(sd.join(format!("{}.wav", s.file())), wav_bytes(&part)).map_err(|e| e.to_string())?;
            if let Ok(flac) = combine_io::stems_runtime::encode_flac_16bit_stereo(&part, SR) {
                let _ = std::fs::write(sd.join(format!("{}.flac", s.file())), flac);
            }
        }
        stem_dir = Some(sd);
    }
    on_progress(0.88, "Importing into Library\u{2026}");
    let run = h.begin_import(combine_library::Role::Prep, "Mashup render", &path.display().to_string()).map_err(|e| format!("{e:?}"))?;
    let made_from = p.tracks.iter().map(|t| t.title.clone()).collect::<Vec<_>>().join(" + ");
    let rec = combine_library::api::ImportRecord {
        title: title.clone(),
        path: path.display().to_string(),
        original_path: path.display().to_string(),
        bpm: Some(p.tempo),
        key: p.key.clone(),
        length_s: Some(mixed.len() as f64 / 2.0 / SR as f64),
        comment: format!("Made from: {made_from}"),
        grid: Some(combine_library::api::ImportGrid { kind: "constant".into(), bpm: p.tempo, offset_ms: 0.0, locked: false, anchors: vec![] }),
        ..Default::default()
    };
    h.import_records(combine_library::Role::Prep, run, vec![rec]).map_err(|e| format!("{e:?}"))?;
    let uid = h.find_by_path(&path.display().to_string()).map_err(|e| format!("{e:?}"))?.ok_or_else(|| "the new track was not found".to_string())?;
    on_progress(1.0, "Render complete");
    Ok(Rendered { uid, path, stem_dir, title })
}

/// The name of the rendered track: "A × B (Mashup)" from the first two tracks.
pub fn render_title(p: &Project) -> String {
    match p.tracks.as_slice() {
        [] => format!("{} (Mashup)", p.name),
        [a] => format!("{} (Mashup)", a.title),
        [a, b, ..] => format!("{} \u{00D7} {} (Mashup)", a.title, b.title),
    }
}

// ---- Combine Assist Smart Set & Mashup Curve Preset JSON Import -------------------------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq)]
pub struct AssistCurvePoint {
    pub bar: f32,
    pub deck_a_bass: f32,
    pub deck_b_bass: f32,
    pub deck_a_vocal: f32,
    pub deck_b_vocal: f32,
    pub crossfader: f32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct AssistMashupPreset {
    pub preset_id: String,
    pub name: String,
    pub transition_bars: u32,
    pub bass_swap_bar: f32,
    pub vocal_duck_db: f32,
    pub hpf_sweep_hz: f32,
    pub curve_points: Vec<AssistCurvePoint>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct AssistSmartSetTrack {
    pub slot: usize,
    pub id: i64,
    pub title: String,
    pub artist: String,
    pub bpm: Option<f64>,
    pub key: String,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct AssistSmartSetDraft {
    pub title: String,
    pub gig_order: Vec<AssistSmartSetTrack>,
    pub presets: Vec<AssistMashupPreset>,
}

fn parse_assist_curve_preset_val(v: &crate::soulseek::JsonVal) -> Option<AssistMashupPreset> {
    let o = v.as_obj()?;
    let pts_arr = o.get("curve_points").and_then(|x| x.as_arr())?;
    let mut curve_points = Vec::with_capacity(pts_arr.len());
    for p in pts_arr {
        let Some(po) = p.as_obj() else { continue };
        curve_points.push(AssistCurvePoint {
            bar: po.get("bar").and_then(|x| x.as_f64()).unwrap_or(0.0) as f32,
            deck_a_bass: po.get("deck_a_bass").and_then(|x| x.as_f64()).unwrap_or(1.0) as f32,
            deck_b_bass: po.get("deck_b_bass").and_then(|x| x.as_f64()).unwrap_or(1.0) as f32,
            deck_a_vocal: po.get("deck_a_vocal").and_then(|x| x.as_f64()).unwrap_or(1.0) as f32,
            deck_b_vocal: po.get("deck_b_vocal").and_then(|x| x.as_f64()).unwrap_or(1.0) as f32,
            crossfader: po.get("crossfader").and_then(|x| x.as_f64()).unwrap_or(0.0) as f32,
        });
    }
    if curve_points.is_empty() {
        return None;
    }
    Some(AssistMashupPreset {
        preset_id: o
            .get("preset_id")
            .and_then(|x| x.as_str())
            .unwrap_or("assist-preset")
            .to_string(),
        name: o
            .get("name")
            .and_then(|x| x.as_str())
            .unwrap_or("Assist Mashup Curve")
            .to_string(),
        transition_bars: o
            .get("transition_bars")
            .and_then(|x| x.as_u64())
            .unwrap_or(8)
            .max(1) as u32,
        bass_swap_bar: o.get("bass_swap_bar").and_then(|x| x.as_f64()).unwrap_or(4.0) as f32,
        vocal_duck_db: o.get("vocal_duck_db").and_then(|x| x.as_f64()).unwrap_or(0.0) as f32,
        hpf_sweep_hz: o.get("hpf_sweep_hz").and_then(|x| x.as_f64()).unwrap_or(180.0) as f32,
        curve_points,
    })
}

fn parse_smart_set_draft_obj(
    draft_obj: &std::collections::HashMap<String, crate::soulseek::JsonVal>,
) -> AssistSmartSetDraft {
    let mut out = AssistSmartSetDraft {
        title: draft_obj
            .get("title")
            .and_then(|v| v.as_str())
            .unwrap_or("Assist Smart Set")
            .to_string(),
        ..Default::default()
    };

    if let Some(payload) = draft_obj.get("payload").and_then(|v| v.as_obj()) {
        // Format A: generate_smart_set_mashup_draft payload (`gig_order` + `mashup_presets`)
        if let Some(arr) = payload.get("gig_order").and_then(|v| v.as_arr()) {
            for (idx, item) in arr.iter().enumerate() {
                let Some(o) = item.as_obj() else { continue };
                out.gig_order.push(AssistSmartSetTrack {
                    slot: o.get("slot").and_then(|v| v.as_u64()).unwrap_or((idx + 1) as u64) as usize,
                    id: o.get("id").and_then(|v| v.as_i64()).unwrap_or(0),
                    title: o.get("title").and_then(|v| v.as_str()).unwrap_or("").to_string(),
                    artist: o.get("artist").and_then(|v| v.as_str()).unwrap_or("").to_string(),
                    bpm: o.get("bpm").and_then(|v| v.as_f64()).filter(|b| *b > 0.0),
                    key: o.get("key").and_then(|v| v.as_str()).unwrap_or("").to_string(),
                });
            }
        }
        // Format B: demo_draft_bundle / SmartSetPlan payload (`tracks` + `transitions`)
        if out.gig_order.is_empty() {
            if let Some(arr) = payload.get("tracks").and_then(|v| v.as_arr()) {
                for (idx, entry) in arr.iter().enumerate() {
                    let Some(eo) = entry.as_obj() else { continue };
                    let track_obj = eo.get("track").and_then(|v| v.as_obj()).unwrap_or(eo);
                    out.gig_order.push(AssistSmartSetTrack {
                        slot: eo.get("slot").and_then(|v| v.as_u64()).unwrap_or((idx + 1) as u64) as usize,
                        id: track_obj.get("id").and_then(|v| v.as_i64()).unwrap_or(0),
                        title: track_obj.get("title").and_then(|v| v.as_str()).unwrap_or("").to_string(),
                        artist: track_obj.get("artist").and_then(|v| v.as_str()).unwrap_or("").to_string(),
                        bpm: track_obj.get("bpm").and_then(|v| v.as_f64()).filter(|b| *b > 0.0),
                        key: track_obj
                            .get("key_text")
                            .or_else(|| track_obj.get("key"))
                            .and_then(|v| v.as_str())
                            .unwrap_or("")
                            .to_string(),
                    });
                }
            }
        }
        if let Some(arr) = payload.get("mashup_presets").and_then(|v| v.as_arr()) {
            for item in arr {
                if let Some(p) = parse_assist_curve_preset_val(item) {
                    out.presets.push(p);
                }
            }
        }
        if out.presets.is_empty() {
            if let Some(arr) = payload.get("transitions").and_then(|v| v.as_arr()) {
                for tr in arr {
                    if let Some(preset_val) = tr.as_obj().and_then(|o| o.get("mashup_preset")) {
                        if let Some(p) = parse_assist_curve_preset_val(preset_val) {
                            out.presets.push(p);
                        }
                    }
                }
            }
        }
    }

    // Fallback: extract gig_order / synthetic curve presets from `operations` or `accepted_operations`
    let ops_arr = draft_obj
        .get("operations")
        .or_else(|| draft_obj.get("accepted_operations"))
        .and_then(|v| v.as_arr());
    if let Some(ops) = ops_arr {
        for op in ops {
            let Some(oo) = op.as_obj() else { continue };
            let action = oo.get("action").and_then(|v| v.as_str()).unwrap_or("");
            let after = oo.get("after").and_then(|v| v.as_obj());
            if action == "propose_gig_order_slot" && out.gig_order.is_empty() {
                if let Some(ao) = after {
                    let label = oo.get("track_label").and_then(|v| v.as_str()).unwrap_or("");
                    let (artist, title) = label
                        .split_once(" - ")
                        .map(|(a, t)| (a.trim().to_string(), t.trim().to_string()))
                        .unwrap_or_else(|| (String::new(), label.trim().to_string()));
                    out.gig_order.push(AssistSmartSetTrack {
                        slot: ao.get("gig_order").and_then(|v| v.as_u64()).unwrap_or((out.gig_order.len() + 1) as u64) as usize,
                        id: oo.get("target_id").and_then(|v| v.as_i64()).unwrap_or(0),
                        title,
                        artist,
                        bpm: ao.get("bpm").and_then(|v| v.as_f64()).filter(|b| *b > 0.0),
                        key: ao.get("key").and_then(|v| v.as_str()).unwrap_or("").to_string(),
                    });
                }
            } else if action == "propose_mashup_curve_preset" && out.presets.is_empty() {
                if let Some(ao) = after {
                    let t_bars = ao.get("transition_bars").and_then(|v| v.as_u64()).unwrap_or(8).max(1) as u32;
                    let swap_bar = ao.get("bass_swap_bar").and_then(|v| v.as_f64()).unwrap_or(t_bars as f64 * 0.5) as f32;
                    let vocal_duck_db = ao.get("vocal_duck_db").and_then(|v| v.as_f64()).unwrap_or(0.0) as f32;
                    let hpf_sweep_hz = ao.get("hpf_sweep_hz").and_then(|v| v.as_f64()).unwrap_or(180.0) as f32;
                    let name = ao
                        .get("mashup_preset")
                        .and_then(|v| v.as_str())
                        .unwrap_or("Assist Curve Preset")
                        .to_string();
                    let duck_lin = if vocal_duck_db < -6.0 { 0.20 } else if vocal_duck_db < -1.0 { 0.65 } else { 0.90 };
                    out.presets.push(AssistMashupPreset {
                        preset_id: oo.get("op_id").and_then(|v| v.as_str()).unwrap_or("assist-op").to_string(),
                        name,
                        transition_bars: t_bars,
                        bass_swap_bar: swap_bar,
                        vocal_duck_db,
                        hpf_sweep_hz,
                        curve_points: vec![
                            AssistCurvePoint { bar: 0.0, deck_a_bass: 1.0, deck_b_bass: 0.0, deck_a_vocal: 1.0, deck_b_vocal: 0.15, crossfader: -1.0 },
                            AssistCurvePoint { bar: swap_bar * 0.5, deck_a_bass: 0.90, deck_b_bass: 0.15, deck_a_vocal: duck_lin, deck_b_vocal: 0.45, crossfader: -0.45 },
                            AssistCurvePoint { bar: swap_bar, deck_a_bass: 0.10, deck_b_bass: 0.95, deck_a_vocal: duck_lin * 0.4, deck_b_vocal: 0.90, crossfader: 0.0 },
                            AssistCurvePoint { bar: t_bars as f32, deck_a_bass: 0.0, deck_b_bass: 1.0, deck_a_vocal: 0.0, deck_b_vocal: 1.0, crossfader: 1.0 },
                        ],
                    });
                }
            }
        }
    }

    out.gig_order.sort_by_key(|t| t.slot);
    out
}

/// Parse Combine Assist JSON output (`combine.assist.bundle.v1`, `combine.assist.draft.v1` for
/// `DraftPipelineKind::SmartSetMashupPlanner`, `combine.assist.accepted.v1`, standalone `SmartSetPlan`,
/// or standalone `build_mashup_curve_preset` JSON).
pub fn parse_assist_smart_set_json(json_str: &str) -> Result<AssistSmartSetDraft, String> {
    let val = crate::soulseek::JsonVal::parse(json_str)
        .map_err(|e| format!("Invalid Combine Assist JSON: {e}"))?;
    let obj = val
        .as_obj()
        .ok_or_else(|| "Expected JSON object in Combine Assist draft".to_string())?;

    // 1. Standalone MashupCurvePreset JSON (`build_mashup_curve_preset` output)
    if let Some(preset) = parse_assist_curve_preset_val(&val) {
        return Ok(AssistSmartSetDraft {
            title: preset.name.clone(),
            gig_order: Vec::new(),
            presets: vec![preset],
        });
    }

    // 2. Full bundle (`combine.assist.bundle.v1`) or accepted bundle (`combine.assist.accepted.v1`)
    let draft_list = obj
        .get("drafts")
        .or_else(|| obj.get("accepted_drafts"))
        .and_then(|v| v.as_arr());
    if let Some(arr) = draft_list {
        for d in arr {
            let Some(do_) = d.as_obj() else { continue };
            let pipe = do_.get("pipeline").and_then(|v| v.as_str()).unwrap_or("");
            if pipe == "smart_set_mashup_planner" || pipe == "SmartSetMashupPlanner" {
                return Ok(parse_smart_set_draft_obj(do_));
            }
        }
        return Err("No smart_set_mashup_planner draft found in Combine Assist bundle".to_string());
    }

    // 3. Single ReviewableDiffDraft
    if obj.get("payload").is_some() || obj.get("operations").is_some() || obj.get("accepted_operations").is_some() {
        let draft = parse_smart_set_draft_obj(obj);
        if !draft.gig_order.is_empty() || !draft.presets.is_empty() {
            return Ok(draft);
        }
    }

    // 4. Standalone SmartSetPlan JSON (`tracks` + `transitions`)
    if obj.get("tracks").is_some() || obj.get("transitions").is_some() {
        let mut synthetic = std::collections::HashMap::new();
        synthetic.insert("payload".to_string(), val.clone());
        let draft = parse_smart_set_draft_obj(&synthetic);
        if !draft.gig_order.is_empty() || !draft.presets.is_empty() {
            return Ok(draft);
        }
    }

    Err("JSON does not contain a Smart Set or Mashup curve preset".to_string())
}

fn gain_to_curve_db(linear: f32) -> f64 {
    if !linear.is_finite() || linear <= 0.06 {
        -24.0
    } else {
        let db = 20.0 * (linear as f64).log10();
        ((db.clamp(-24.0, 6.0) * 10.0).round()) / 10.0
    }
}

/// Apply an imported [`AssistMashupPreset`] onto matching `Bass` and `Vocals` clips of `Project`.
/// Returns the number of clips whose volume curve was updated.
pub fn apply_assist_curve_preset(
    p: &mut Project,
    preset: &AssistMashupPreset,
    transition_start_bar: Option<f64>,
) -> usize {
    if preset.curve_points.is_empty() {
        return 0;
    }
    let t_bars = preset.transition_bars.max(1) as f64;
    let mut updated = 0usize;

    for clip in &mut p.clips {
        let is_deck_b = clip.track >= 1;
        let selector: Option<fn(&AssistCurvePoint) -> f32> = match (clip.stem, is_deck_b) {
            (Stem::Bass, false) => Some(|pt| pt.deck_a_bass),
            (Stem::Bass, true) => Some(|pt| pt.deck_b_bass),
            (Stem::Vocals, false) => Some(|pt| pt.deck_a_vocal),
            (Stem::Vocals, true) => Some(|pt| pt.deck_b_vocal),
            _ => None,
        };
        let Some(pick_gain) = selector else { continue };

        let mut pts: Vec<(f64, f64)> = Vec::with_capacity(preset.curve_points.len());
        for pt in &preset.curve_points {
            let frac = match transition_start_bar {
                Some(start_bar) => ((start_bar + pt.bar as f64 - clip.pos) / clip.len.max(1e-6)).clamp(0.0, 1.0),
                None => (pt.bar as f64 / t_bars).clamp(0.0, 1.0),
            };
            let db = gain_to_curve_db(pick_gain(pt)) - clip.level_db;
            if let Some(last) = pts.last_mut() {
                if (last.0 - frac).abs() < 1e-4 {
                    last.1 = db;
                    continue;
                }
            }
            pts.push((frac, db));
        }
        pts.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
        clip.points = pts;
        updated += 1;
    }
    if p.name.trim().is_empty() || p.name == "Untitled mashup" {
        p.name = preset.name.clone();
    }
    updated
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sine(freq: f64, secs: f64) -> Vec<f32> {
        (0..(secs * SR as f64) as usize).flat_map(|i| {
            let v = (2.0 * std::f64::consts::PI * freq * i as f64 / SR as f64).sin() as f32 * 0.5;
            [v, v]
        }).collect()
    }

    fn track(bpm: f64, key: &str) -> MTrack {
        MTrack { uid: [1; 16], title: "A".into(), path: "a.wav".into(), bpm, key: key.into(), first_beat: 0.0 }
    }

    fn flat(d: Vec<f32>, first_beat: f64) -> TrackAudio {
        let a = std::sync::Arc::new(d);
        let env = [envelope(&a), envelope(&a), envelope(&a), envelope(&a)];
        let stems = [a.clone(), a.clone(), a.clone(), a];
        let profile = compute_stem_profile(&stems);
        TrackAudio { stems, first_beat, env, profile }
    }

    #[test]
    fn mashup_row_msh_save_and_open_keep_everything() {
        let mut p = Project::new();
        p.add_track(track(124.0, "8A"));
        p.add_whole_clips(0, 100.0, 0.0);
        p.clips[0].points = vec![(0.0, 0.0), (0.5, -9.0), (1.0, 0.0)];
        p.clips[1].loops = 4;
        p.clips[1].copy = true;
        p.muted.push((0, Stem::Drums));
        p.soloed.push((0, Stem::Vocals));
        let q = from_text(&to_text(&p)).expect("reads back");
        assert_eq!(p, q);
        assert!(from_text("nonsense").is_err());
    }

    #[test]
    fn a_volume_curve_is_linear_in_db_between_points_and_flat_outside() {
        let mut c = Clip { track: 0, stem: Stem::Vocals, src_bar: 0.0, len: 32.0, pos: 0.0, loops: 1, copy: false, label: String::new(), level_db: -3.0, points: vec![(0.25, 0.0), (0.5, -9.0)], pitch_st: 0.0, formant_preserve: false, rate_override: None };
        assert!((c.db_at(0.0) - -3.0).abs() < 1e-9, "before the first point: held");
        assert!((c.db_at(0.375) - -7.5).abs() < 1e-9, "half way down");
        assert!((c.db_at(1.0) - -12.0).abs() < 1e-9, "after the last point: held");
        c.points.clear();
        assert_eq!(c.db_at(0.4), -3.0);
    }

    #[test]
    fn keys_next_to_each_other_need_no_shift_and_far_ones_take_the_short_way() {
        assert_eq!(key_shift("8A", "8A"), 0);
        assert_eq!(key_shift("9A", "8A"), 0);
        assert_eq!(key_shift("8B", "8A"), 0);
        assert_eq!(key_shift("1A", "8A").abs() <= 6, true);
        assert_ne!(key_shift("2A", "8A"), 0);
    }

    #[test]
    fn splitting_a_block_cuts_it_at_the_bar_and_keeps_the_music_in_place() {
        let mut p = Project::new();
        p.add_track(track(124.0, "8A"));
        p.add_whole_clips(0, 100.0, 0.0);
        let n = p.clips.len();
        let (len, src) = (p.clips[0].len, p.clips[0].src_bar);
        assert!(p.split(0, 10.4));
        assert_eq!(p.clips.len(), n + 1);
        assert_eq!((p.clips[0].pos, p.clips[0].len), (0.0, 10.0));
        assert_eq!((p.clips[1].pos, p.clips[1].src_bar, p.clips[1].len), (10.0, src + 10.0, len - 10.0));
        assert!(!p.split(0, 0.0), "not at the very start");
    }

    #[test]
    fn split_and_trim_name_clips_distinctly_and_preserve_interpolated_curve_points() {
        let mut p = Project::new();
        p.add_track(track(124.0, "8A"));
        p.clips.push(Clip {
            track: 0,
            stem: Stem::Vocals,
            src_bar: 0.0,
            len: 16.0,
            pos: 0.0,
            loops: 1,
            copy: false,
            label: "chorus".into(),
            level_db: 0.0,
            points: vec![(0.0, 0.0), (1.0, -12.0)],
            pitch_st: 0.0,
            formant_preserve: false,
            rate_override: None,
        });
        assert!(p.split(0, 8.0));
        assert_eq!(p.clips[0].label, "chorus (1)");
        assert_eq!(p.clips[1].label, "chorus (2)");
        assert!((p.clips[0].db_at(0.0) - 0.0).abs() < 1e-6);
        assert!((p.clips[0].db_at(1.0) - -6.0).abs() < 1e-6, "split left end preserves -6 dB midpoint");
        assert!((p.clips[1].db_at(0.0) - -6.0).abs() < 1e-6, "split right start preserves -6 dB midpoint");
        assert!((p.clips[1].db_at(1.0) - -12.0).abs() < 1e-6);

        let orig = p.clips[1].clone();
        assert!(p.trim_left(1, &orig, 12.0));
        assert!((p.clips[1].db_at(0.0) - -9.0).abs() < 1e-6, "trim_left preserves interpolated -9 dB");
        assert!((p.clips[1].db_at(1.0) - -12.0).abs() < 1e-6);
    }

    #[test]
    fn the_mix_places_a_block_by_bar_trims_by_bar_and_follows_mute_and_solo() {
        let bar = bar_seconds(120.0);
        let mut p = Project::new();
        p.tempo = 120.0;
        p.add_track(track(120.0, "8A"));
        p.tempo = 120.0;
        // a 4-bar section of a constant tone; the block plays bars 1..3 of it at bar 2 of the project
        let audio = vec![Some(flat(sine(440.0, bar * 4.0), 0.0))];
        p.clips.push(Clip { track: 0, stem: Stem::Vocals, src_bar: 1.0, len: 2.0, pos: 2.0, loops: 1, copy: false, label: String::new(), level_db: 0.0, points: vec![], pitch_st: 0.0, formant_preserve: false, rate_override: None });
        let m = mix(&p, &audio, None);
        assert_eq!(m.len() / 2, (4.0 * bar * SR as f64).ceil() as usize);
        let rms = |a: usize, b: usize| (m[a * 2..b * 2].iter().map(|v| v * v).sum::<f32>() / ((b - a) * 2) as f32).sqrt();
        let bf = (bar * SR as f64) as usize;
        assert!(rms(0, bf * 2) < 1e-6, "silent before the block");
        assert!(rms(bf * 2 + 500, bf * 4 - 500) > 0.3, "sound in the block");
        p.muted.push((0, Stem::Vocals));
        assert!(peak(&mix(&p, &audio, None)) < 1e-6, "muted");
        p.muted.clear();
        p.soloed.push((0, Stem::Drums));
        assert!(peak(&mix(&p, &audio, None)) < 1e-6, "another lane soloed");
    }

    #[test]
    fn a_looped_block_repeats_its_section_to_fill_the_block() {
        let bar = bar_seconds(120.0);
        let mut p = Project::new();
        p.add_track(track(120.0, "8A"));
        p.tempo = 120.0;
        // a rising ramp: bar 0 of the source is quiet, bar 1 is loud
        let n = (bar * 2.0 * SR as f64) as usize;
        let d: Vec<f32> = (0..n).flat_map(|i| { let v = if i < n / 2 { 0.1 } else { 0.8 }; [v, v] }).collect();
        let audio = vec![Some(flat(d, 0.0))];
        p.clips.push(Clip { track: 0, stem: Stem::Bass, src_bar: 1.0, len: 4.0, pos: 0.0, loops: 4, copy: false, label: String::new(), level_db: 0.0, points: vec![], pitch_st: 0.0, formant_preserve: false, rate_override: None });
        let m = mix(&p, &audio, None);
        let bf = (bar * SR as f64) as usize;
        for k in 0..4 {
            assert!(m[(k * bf + bf / 2) * 2] > 0.7, "loop {k} plays the loud bar");
        }
    }

    #[test]
    fn retiming_changes_the_length_by_the_tempo_and_keeps_the_pitch() {
        let d = sine(440.0, 6.0);
        let fast = retime(&d, 1.05, 0);
        let want = (d.len() / 2) as f64 / 1.05;
        assert!(((fast.len() / 2) as f64 - want).abs() < 2.0, "length {} vs {want}", fast.len() / 2);
        // count zero crossings in the middle second: the pitch is the same as the source's
        let zc = |x: &[f32]| x.chunks(2).map(|c| c[0]).collect::<Vec<_>>().windows(2).filter(|w| w[0] < 0.0 && w[1] >= 0.0).count();
        let mid = |x: &[f32]| x[SR as usize * 2 * 2..SR as usize * 2 * 3].to_vec();
        let (a, b) = (zc(&mid(&d)) as i32, zc(&mid(&fast)) as i32);
        assert!((a - b).abs() <= 6, "{a} vs {b} crossings a second");
        let up = retime(&d, 1.0, 12);
        assert!(((up.len() / 2) as f64 - (d.len() / 2) as f64).abs() < 4096.0, "an octave up keeps the length");
        assert!(zc(&mid(&up)) as i32 > 2 * a - 20, "an octave up doubles the pitch");
    }

    #[test]
    fn the_wav_is_16_bit_stereo_and_a_hot_mix_is_turned_down() {
        let m = vec![2.0f32, -2.0, 0.5, 0.5];
        let w = wav_bytes(&m);
        assert_eq!(&w[0..4], b"RIFF");
        assert_eq!(u32::from_le_bytes(w[40..44].try_into().unwrap()), 8);
        let s0 = i16::from_le_bytes(w[44..46].try_into().unwrap());
        assert!(s0 > 31000 && s0 < 32767, "0.98 of full scale, not clipped: {s0}");
    }

    #[test]
    fn the_content_key_is_the_same_for_the_same_bytes_anywhere() {
        let dir = std::env::temp_dir().join(format!("crate-mashup-key-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (a, b) = (dir.join("a.bin"), dir.join("sub.bin"));
        std::fs::write(&a, b"hello world, a song").unwrap();
        std::fs::write(&b, b"hello world, a song").unwrap();
        assert_eq!(content_key(&a), content_key(&b));
        assert_eq!(content_key(&a).unwrap().len(), 28);
        let _ = std::fs::remove_dir_all(&dir);
    }

    fn one_track_project(secs: f64) -> (Project, Vec<Option<TrackAudio>>) {
        let mut p = Project::new();
        p.name = "Night mix".into();
        p.add_track(track(124.0, "8A"));
        p.add_whole_clips(0, secs, 0.0);
        let audio = vec![Some(flat(sine(220.0, secs), 0.0))];
        (p, audio)
    }

    /// MSH-019: dragging a block moves it by bars, dragging an edge trims it and the music under it stays put (pulling out shows more of the track).
    #[test]
    fn msh_019_dragging_moves_a_block_and_the_edges_trim_without_stretching() {
        let mut p = Project::new();
        p.add_track(track(124.0, "8A"));
        p.clips.push(Clip { track: 0, stem: Stem::Drums, src_bar: 4.0, len: 20.0, pos: 8.0, loops: 1, copy: false, label: String::new(), level_db: 0.0, points: vec![], pitch_st: 0.0, formant_preserve: false, rate_override: None });
        let orig = p.clips[0].clone();
        // move: whole bars, never before the start; length and music unchanged
        assert!(p.move_clip(0, 12.4));
        assert_eq!((p.clips[0].pos, p.clips[0].len, p.clips[0].src_bar), (12.0, 20.0, 4.0));
        assert!(p.move_clip(0, -5.0));
        assert_eq!(p.clips[0].pos, 0.0);
        p.clips[0] = orig.clone(); // each drag begins from the block as it was
        // right edge shortens (and pulls out): the start and the music stay
        assert!(p.trim_right(0, &orig, 14.2));
        assert_eq!((p.clips[0].pos, p.clips[0].len, p.clips[0].src_bar), (8.0, 6.0, 4.0));
        assert!(p.trim_right(0, &orig, 40.0));
        assert_eq!((p.clips[0].len, p.clips[0].src_bar), (32.0, 4.0));
        p.clips[0] = orig.clone(); // each drag begins from the block as it was
        // left edge pushed in: the block starts later and plays the music from later (the same music at the same place)
        assert!(p.trim_left(0, &orig, 12.0));
        assert_eq!((p.clips[0].pos, p.clips[0].len, p.clips[0].src_bar, p.clips[0].end()), (12.0, 16.0, 8.0, 28.0));
        p.clips[0] = orig.clone(); // each drag begins from the block as it was
        // left edge pulled out: more of the track shows, the end stays
        assert!(p.trim_left(0, &orig, 6.0));
        assert_eq!((p.clips[0].pos, p.clips[0].len, p.clips[0].src_bar, p.clips[0].end()), (6.0, 22.0, 2.0, 28.0));
        p.clips[0] = orig.clone(); // each drag begins from the block as it was
        // pulled past the start of the track: it stops where the track begins
        assert!(p.trim_left(0, &orig, 0.0));
        assert_eq!((p.clips[0].pos, p.clips[0].src_bar, p.clips[0].end()), (4.0, 0.0, 28.0));
        assert!(!p.move_clip(7, 1.0), "no such block");
    }

    /// MSH-026: a click adds a point (kept in order of place), a right-click removes one; the curve follows.
    #[test]
    fn msh_026_a_point_is_added_in_order_and_removed_and_the_curve_follows() {
        let (mut p, _) = one_track_project(8.0);
        assert!(p.clips[0].points.is_empty());
        assert!(p.add_point(0, 0.75, -6.0));
        assert!(p.add_point(0, 0.25, -12.0));
        assert!(p.add_point(0, 1.4, 0.0), "a place beyond the block is held at its end");
        assert_eq!(p.clips[0].points, vec![(0.25, -12.0), (0.75, -6.0), (1.0, 0.0)]);
        assert!((p.clips[0].db_at(0.5) - -9.0).abs() < 1e-9, "linear in dB between the points");
        assert!(p.remove_point(0, 0));
        assert_eq!(p.clips[0].points, vec![(0.75, -6.0), (1.0, 0.0)]);
        assert!((p.clips[0].db_at(0.1) - -6.0).abs() < 1e-9, "held flat before the first point");
        assert!(!p.remove_point(0, 5), "no such point");
        assert!(!p.add_point(9, 0.5, 0.0), "no such block");
    }

    /// MSH-058: the render is listed in the Library as one new, ordinary track; the project's own source tracks are not changed.
    #[test]
    fn msh_058_the_render_is_listed_in_the_library_as_an_ordinary_track() {
        let d = std::env::temp_dir().join(format!("crate-msh058-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let lib = crate::library::Library::open(&d.join("lib")).unwrap();
        let (p, audio) = one_track_project(8.0);
        let before = lib.handle.status().unwrap().records;
        let rendered = render_into_library(&lib.handle, &lib.dir, &p, &audio).unwrap();
        assert_eq!(lib.handle.status().unwrap().records, before + 1, "one new track");
        let rows = crate::related::search(&lib.handle, "(Mashup)", 10);
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].title.as_deref(), Some(render_title(&p).as_str()), "listed by its own title, like any track");
        assert_eq!(rows[0].uid, rendered.uid);
        assert!(rendered.path.is_file(), "the rendered file exists");
        assert_eq!(rows[0].path.as_deref(), Some(rendered.path.to_string_lossy().as_ref()));
        drop(lib);
        let _ = std::fs::remove_dir_all(&d);
    }

    /// MSH-059: a saved mashup project is not a track: it is in no Library list and not in an export.
    #[test]
    fn msh_059_a_mashup_project_is_not_in_the_library_or_in_an_export() {
        let d = std::env::temp_dir().join(format!("crate-msh059-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let lib = crate::library::Library::open(&d.join("lib")).unwrap();
        let (p, audio) = one_track_project(8.0);
        let saved = save(&lib.dir, &p).unwrap();
        assert!(saved.is_file());
        let listed = list_saved(&lib.dir);
        assert_eq!(listed.len(), 1);
        assert_eq!(listed[0].1, saved);
        render_into_library(&lib.handle, &lib.dir, &p, &audio).unwrap();
        assert!(crate::related::search(&lib.handle, "Night mix", 10).is_empty(), "the project is no track in the Library");
        let done = std::sync::atomic::AtomicU64::new(0);
        let w = crate::app::export_check::run_export(&lib.handle, vec![], vec![], true, false, false, false, false, false, false, false, false, None, vec![d.join("out")], &done).unwrap();
        let list = std::fs::read_to_string(w[0].folder.join("Playlists").join("All music.m3u8")).unwrap();
        assert!(list.contains("(Mashup).wav"), "the render, an ordinary track, is exported");
        assert!(!list.contains("Night mix") && !list.contains(".mashup"), "the project is not");
        fn walk(dir: &Path, out: &mut Vec<PathBuf>) {
            for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
                let p = e.path();
                if p.is_dir() { walk(&p, out) } else { out.push(p) }
            }
        }
        let mut files = Vec::new();
        walk(&d.join("out"), &mut files);
        assert!(!files.iter().any(|f| f.extension().is_some_and(|x| x == "mashup")), "no project file in the export folder");
        drop(lib);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn stems_entry_falls_back_to_standard_when_vocal_model_missing() {
        let d = std::env::temp_dir().join(format!("crate-stems-entry-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let store = d.join("Stems");
        std::fs::create_dir_all(&store).unwrap();
        let song = d.join("song.mp3");
        std::fs::write(&song, b"dummy-audio-bytes").unwrap();
        let key = content_key(&song).unwrap();

        let std_dir = store.join(format!("{key}-standard"));
        std::fs::create_dir_all(&std_dir).unwrap();
        std::fs::write(std_dir.join("stems.txt"), format!("key={key}\n")).unwrap();
        for s in Stem::ALL {
            std::fs::write(std_dir.join(format!("{}.flac", s.file())), b"fLaC").unwrap();
        }

        assert_eq!(stems_entry(&store, &song), Some(std_dir));
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn stems_entry_accepts_photon_flac16_store_metadata() {
        let d = std::env::temp_dir().join(format!("crate-stems-photon-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let store = d.join("Stems");
        std::fs::create_dir_all(&store).unwrap();
        let song = d.join("track.flac");
        std::fs::write(&song, b"photon-track-bytes").unwrap();
        let key = content_key(&song).unwrap();

        let std_dir = store.join(format!("{key}-standard"));
        std::fs::create_dir_all(&std_dir).unwrap();
        std::fs::write(
            std_dir.join("stems.txt"),
            format!("key={key}\nengine=photon\nalgorithm=stem1\nsr=44100\nformat=flac16\n"),
        )
        .unwrap();
        for s in Stem::ALL {
            std::fs::write(std_dir.join(format!("{}.flac", s.file())), b"fLaC").unwrap();
        }

        assert_eq!(stems_entry(&store, &song), Some(std_dir));
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn mashup_v2_roundtrip_and_v1_backwards_compat() {
        let mut p = Project::new();
        p.name = "V2 Mix".into();
        p.tempo = 128.0;
        p.key = "9A".into();
        p.add_track(track(124.0, "8A"));
        p.set_lane_gain_db(0, Stem::Vocals, -3.5);
        p.clips.push(Clip {
            track: 0,
            stem: Stem::Vocals,
            src_bar: 1.0,
            len: 4.0,
            pos: 2.0,
            loops: 2,
            copy: false,
            label: "Hook".into(),
            level_db: 1.5,
            points: vec![(0.0, -6.0), (0.5, 0.0)],
            pitch_st: 2.5,
            formant_preserve: true,
            rate_override: Some(1.125),
        });
        let text = to_text(&p);
        assert!(text.starts_with("crate-mashup\t2\n"), "got:\n{text}");
        let loaded = from_text(&text).unwrap();
        assert_eq!(loaded.lane_gain_db(0, Stem::Vocals), -3.5);
        assert_eq!(loaded.clips.len(), 1);
        assert!((loaded.clips[0].pitch_st - 2.5).abs() < 1e-4);
        assert!(loaded.clips[0].formant_preserve);
        assert!((loaded.clips[0].rate_override.unwrap() - 1.125).abs() < 1e-6);

        // v1 text without pitch/rate columns or lane_gain lines must still load cleanly
        let v1 = "crate-mashup\t1\nname\tLegacy\ntempo\t120.0\nkey\t8A\nalso_stems\t0\ntrack\t01010101010101010101010101010101\tOld\t/tmp/old.wav\t120.0\t8A\t0.0\nclip\t0\tdrums\t0\t4\t0\t1\t0\tIntro\t0.0\t\n";
        let legacy = from_text(v1).unwrap();
        assert_eq!(legacy.clips.len(), 1);
        assert_eq!(legacy.clips[0].pitch_st, 0.0);
        assert_eq!(legacy.clips[0].rate_override, None);
        assert_eq!(legacy.lane_gain_db(0, Stem::Drums), 0.0);
    }

    #[test]
    fn mashup_mix_applies_lane_gain_pitch_and_rate_override() {
        let (mut p, audio) = one_track_project(4.0);
        // Set clip on Vocals to constant PCM via flat, then attenuate lane_gain and shift pitch/rate
        let base_pcm = mix(&p, &audio, None);
        let base_peak = peak(&base_pcm);
        assert!(base_peak > 0.1);

        for s in Stem::ALL {
            p.set_lane_gain_db(0, s, -12.0);
        }
        for c in &mut p.clips {
            c.pitch_st = 3.0;
            c.rate_override = Some(1.25);
        }
        let quiet_pcm = mix(&p, &audio, None);
        let quiet_peak = peak(&quiet_pcm);
        assert!(quiet_peak < base_peak * 0.4, "expected -12dB lane gain to drop peak: {quiet_peak} vs {base_peak}");

        // Verify formant-preserving pitch tune preserves output length and energy
        let src = sine(440.0, 2.0);
        let shifted = retime_formant(&src, 1.0, 4.0, true);
        assert!((shifted.len() as isize - src.len() as isize).abs() <= 16, "len {} vs {}", shifted.len(), src.len());
        assert!(peak(&shifted) > 0.1);
    }

    #[test]
    fn canonical_four_stem_palette_matches_suite_spec() {
        assert_eq!(Stem::Drums.rgb(), [0xE8, 0x60, 0x48]);
        assert_eq!(Stem::Bass.rgb(), [0xE3, 0xB8, 0x4A]);
        assert_eq!(Stem::Vocals.rgb(), [0x5C, 0xC9, 0x8A]);
        assert_eq!(Stem::Other.rgb(), [0xB9, 0x8C, 0xF5]);
    }

    #[test]
    fn vocal_bass_compatibility_penalizes_semitone_harmonic_and_low_mid_spectral_clash() {
        let mk_audio = |vocal_freq: f64, bass_freq: f64| -> TrackAudio {
            let empty = std::sync::Arc::new(Vec::new());
            let v = std::sync::Arc::new(sine(vocal_freq, 1.5));
            let b = std::sync::Arc::new(sine(bass_freq, 1.5));
            let stems = [v, empty.clone(), b, empty];
            let env = stems.each_ref().map(|s| envelope(s));
            let profile = compute_stem_profile(&stems);
            TrackAudio { stems, first_beat: 0.0, env, profile }
        };
        let mk_clip = |track: usize, stem: Stem, pos: f64, len: f64| Clip {
            track,
            stem,
            src_bar: 0.0,
            len,
            pos,
            loops: 1,
            copy: false,
            label: String::new(),
            level_db: 0.0,
            points: Vec::new(),
            pitch_st: 0.0,
            formant_preserve: false,
            rate_override: None,
        };

        // Clean pairing: Track 0 Vocals (A5 = 880 Hz) + Track 1 Bass (A2 = 110 Hz), same key 8A, 124 BPM
        let mut p_clean = Project::new();
        p_clean.add_track(MTrack { uid: [1; 16], title: "A".into(), path: String::new(), bpm: 124.0, key: "8A".into(), first_beat: 0.0 });
        p_clean.add_track(MTrack { uid: [2; 16], title: "B".into(), path: String::new(), bpm: 124.0, key: "8A".into(), first_beat: 0.0 });
        p_clean.clips.push(mk_clip(0, Stem::Vocals, 0.0, 16.0));
        p_clean.clips.push(mk_clip(1, Stem::Bass, 0.0, 16.0));
        let au_clean = vec![Some(mk_audio(880.0, 110.0)), Some(mk_audio(880.0, 110.0))];
        let clean = score_project_compatibility(&p_clean, &au_clean).unwrap();
        assert_eq!(clean.severity, ClashSeverity::Clean, "{clean:?}");
        assert!(clean.score >= 76, "{clean:?}");

        // Clash pairing: Track 0 Vocals (Bb5 = 932.33 Hz) over Track 1 Bass (A2 = 110 Hz / 220 Hz) + clash key 3B
        let mut p_clash = Project::new();
        p_clash.add_track(MTrack { uid: [1; 16], title: "A".into(), path: String::new(), bpm: 124.0, key: "8A".into(), first_beat: 0.0 });
        p_clash.add_track(MTrack { uid: [2; 16], title: "B".into(), path: String::new(), bpm: 124.0, key: "3B".into(), first_beat: 0.0 });
        p_clash.clips.push(mk_clip(0, Stem::Vocals, 0.0, 16.0));
        p_clash.clips.push(mk_clip(1, Stem::Bass, 0.0, 16.0));
        let au_clash = vec![Some(mk_audio(932.33, 110.0)), Some(mk_audio(240.0, 220.0))];
        let clash = score_project_compatibility(&p_clash, &au_clash).unwrap();
        assert_ne!(clash.severity, ClashSeverity::Clean, "{clash:?}");
        assert!(clash.score < clean.score - 20, "clash {} vs clean {}", clash.score, clean.score);
        assert!(clash.hint.is_some());
    }

    #[test]
    fn metadata_compatibility_scores_camelot_tempo_and_energy_contour() {
        let good = score_metadata_compatibility(124.0, "8A", &[100; 90], 124.0, "9A", &[100; 90]).unwrap();
        let bad = score_metadata_compatibility(124.0, "8A", &[240; 90], 138.0, "3B", &[240; 90]).unwrap();
        assert_eq!(good.severity, ClashSeverity::Clean, "{good:?}");
        assert_eq!(bad.severity, ClashSeverity::Clash, "{bad:?}");
        assert!(good.score > bad.score + 30);
    }

    #[test]
    fn assist_smart_set_bundle_and_curve_preset_import_roundtrip() {
        // Exact bundle schema from apps/assist/src/drafts.rs (`SmartSetMashupPlanner`)
        let bundle_json = r#"{
            "schema": "combine.assist.bundle.v1",
            "db_path": "preview://SQLITE_OPEN_READ_ONLY",
            "read_only_enforced": true,
            "drafts": [
                {
                    "schema": "combine.assist.draft.v1",
                    "draft_id": "draft-smart-set-mashup-01b",
                    "pipeline": "smart_set_mashup_planner",
                    "title": "Smart Set & Mashup Planner (8A, 120-126 BPM)",
                    "read_only_verified": true,
                    "summary": "2 Gig Order tracks",
                    "operations": [],
                    "payload": {
                        "gig_order": [
                            { "slot": 1, "id": 10, "title": "Opening Groove", "artist": "Artist A", "bpm": 122.0, "key": "8A" },
                            { "slot": 2, "id": 11, "title": "Peak Driver", "artist": "Artist B", "bpm": 124.0, "key": "9A" }
                        ],
                        "mashup_presets": [
                            {
                                "preset_id": "mashup-10-11",
                                "name": "Vocal Duck & Bass Swap (Artist A -> Artist B)",
                                "transition_bars": 16,
                                "bass_swap_bar": 8.0,
                                "vocal_duck_db": -9.0,
                                "hpf_sweep_hz": 320.0,
                                "curve_points": [
                                    { "bar": 0.0, "deck_a_bass": 1.0, "deck_b_bass": 0.0, "deck_a_vocal": 1.0, "deck_b_vocal": 0.15, "crossfader": -1.0 },
                                    { "bar": 4.0, "deck_a_bass": 0.9, "deck_b_bass": 0.15, "deck_a_vocal": 0.65, "deck_b_vocal": 0.35, "crossfader": -0.45 },
                                    { "bar": 8.0, "deck_a_bass": 0.1, "deck_b_bass": 0.95, "deck_a_vocal": 0.2, "deck_b_vocal": 0.9, "crossfader": 0.0 },
                                    { "bar": 16.0, "deck_a_bass": 0.0, "deck_b_bass": 1.0, "deck_a_vocal": 0.0, "deck_b_vocal": 1.0, "crossfader": 1.0 }
                                ]
                            }
                        ]
                    }
                }
            ]
        }"#;

        let parsed = parse_assist_smart_set_json(bundle_json).expect("parse Assist bundle");
        assert_eq!(parsed.gig_order.len(), 2);
        assert_eq!(parsed.gig_order[0].title, "Opening Groove");
        assert_eq!(parsed.gig_order[1].key, "9A");
        assert_eq!(parsed.presets.len(), 1);
        assert_eq!(parsed.presets[0].transition_bars, 16);
        assert_eq!(parsed.presets[0].curve_points.len(), 4);

        let mut p = Project::new();
        p.add_track(MTrack { uid: [1; 16], title: "Opening Groove".into(), path: String::new(), bpm: 122.0, key: "8A".into(), first_beat: 0.0 });
        p.add_track(MTrack { uid: [2; 16], title: "Peak Driver".into(), path: String::new(), bpm: 124.0, key: "9A".into(), first_beat: 0.0 });
        p.add_whole_clips(0, 40.0, 0.0);
        p.add_whole_clips(1, 40.0, 0.0);

        let updated = apply_assist_curve_preset(&mut p, &parsed.presets[0], None);
        assert_eq!(updated, 4); // Deck A Bass + Vocals, Deck B Bass + Vocals
        let deck_a_bass = p.clips.iter().find(|c| c.track == 0 && c.stem == Stem::Bass).unwrap();
        let deck_b_bass = p.clips.iter().find(|c| c.track == 1 && c.stem == Stem::Bass).unwrap();
        assert!(deck_a_bass.db_at(0.0) > -0.5);
        assert!(deck_a_bass.db_at(1.0) <= -23.0);
        assert!(deck_b_bass.db_at(0.0) <= -23.0);
        assert!(deck_b_bass.db_at(1.0) > -0.5);

        // Standalone build_mashup_curve_preset JSON format
        let preset_only = r#"{
            "preset_id": "mashup-1-2",
            "name": "8-Bar Low Swap (A -> B)",
            "transition_bars": 8,
            "bass_swap_bar": 4.0,
            "vocal_duck_db": 0.0,
            "hpf_sweep_hz": 180.0,
            "curve_points": [
                { "bar": 0.0, "deck_a_bass": 1.0, "deck_b_bass": 0.0, "deck_a_vocal": 1.0, "deck_b_vocal": 0.15, "crossfader": -1.0 },
                { "bar": 8.0, "deck_a_bass": 0.0, "deck_b_bass": 1.0, "deck_a_vocal": 0.0, "deck_b_vocal": 1.0, "crossfader": 1.0 }
            ]
        }"#;
        let standalone = parse_assist_smart_set_json(preset_only).expect("parse standalone MashupCurvePreset");
        assert_eq!(standalone.presets.len(), 1);
        assert_eq!(standalone.presets[0].preset_id, "mashup-1-2");
    }
}
