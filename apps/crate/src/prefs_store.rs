//! PRF-009..037: the Preferences the page keeps besides the key notation (which has its own file). One small text file `prefs.txt` in Crate's own
//! folder, one `key<TAB>value` line per setting. Nothing here touches the library or the music files.
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

pub const FILE: &str = "prefs.txt";

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Prefs {
    map: BTreeMap<String, String>,
    file: Option<PathBuf>,
}

impl Prefs {
    pub fn load(dir: &Path) -> Prefs {
        let file = dir.join(FILE);
        let mut map = BTreeMap::new();
        if let Ok(text) = std::fs::read_to_string(&file) {
            for l in text.lines() {
                if let Some((k, v)) = l.split_once('\t') {
                    map.insert(k.to_string(), v.to_string());
                }
            }
        }
        Prefs { map, file: Some(file) }
    }

    pub fn get<'a>(&'a self, key: &str, default: &'a str) -> &'a str {
        self.map.get(key).map(|s| s.as_str()).unwrap_or(default)
    }

    pub fn on(&self, key: &str, default: bool) -> bool {
        match self.map.get(key).map(|s| s.as_str()) {
            Some("1") => true,
            Some("0") => false,
            _ => default,
        }
    }

    pub fn set(&mut self, key: &str, value: &str) {
        let value: String = value.chars().filter(|c| *c != '\n' && *c != '\r' && *c != '\t').collect();
        self.map.insert(key.to_string(), value);
        self.save();
    }

    fn save(&self) {
        if let Some(f) = &self.file {
            let text: String = self.map.iter().map(|(k, v)| format!("{k}\t{v}\n")).collect();
            let _ = std::fs::write(f, text);
        }
    }
}

/// Free bytes on a drive ("C:\"), None when it cannot be asked.
#[cfg(windows)]
pub fn free_bytes(root: &str) -> Option<u64> {
    use std::os::windows::ffi::OsStrExt;
    extern "system" {
        fn GetDiskFreeSpaceExW(dir: *const u16, free_to_caller: *mut u64, total: *mut u64, total_free: *mut u64) -> i32;
    }
    let w: Vec<u16> = std::ffi::OsStr::new(root).encode_wide().chain(std::iter::once(0)).collect();
    let (mut free, mut total, mut tf) = (0u64, 0u64, 0u64);
    // SAFETY: the pointers are to live locals and the path is NUL-terminated
    let ok = unsafe { GetDiskFreeSpaceExW(w.as_ptr(), &mut free, &mut total, &mut tf) };
    (ok != 0).then_some(free)
}

#[cfg(not(windows))]
pub fn free_bytes(_root: &str) -> Option<u64> {
    None
}

/// The usual audio editors found on this computer: (name, path).
pub fn find_editors() -> Vec<(&'static str, String)> {
    let pf = std::env::var("ProgramFiles").unwrap_or_else(|_| "C:\\Program Files".into());
    let pf86 = std::env::var("ProgramFiles(x86)").unwrap_or_else(|_| "C:\\Program Files (x86)".into());
    let cands: [(&str, String); 6] = [
        ("Audacity", format!("{pf}\\Audacity\\audacity.exe")),
        ("Audacity", format!("{pf86}\\Audacity\\audacity.exe")),
        ("REAPER", format!("{pf}\\REAPER (x64)\\reaper.exe")),
        ("ocenaudio", format!("{pf}\\ocenaudio\\ocenaudio.exe")),
        ("WaveLab", format!("{pf}\\Steinberg\\WaveLab\\WaveLab.exe")),
        ("Adobe Audition", format!("{pf}\\Adobe\\Adobe Audition\\Adobe Audition.exe")),
    ];
    let mut out: Vec<(&'static str, String)> = Vec::new();
    for (n, p) in cands {
        if Path::new(&p).exists() && !out.iter().any(|(m, _)| *m == n) {
            out.push((n, p));
        }
    }
    out
}

/// A 2 s, 440 Hz test tone, stereo, 48 kHz, with 50 ms fades, for the "Play a test sound" button.
pub fn test_tone() -> crate::prelisten::Decoded {
    let (sr, secs) = (48_000u32, 2.0f64);
    let n = (sr as f64 * secs) as usize;
    let fade = (0.05 * sr as f64) as usize;
    let mut data = Vec::with_capacity(n * 2);
    for i in 0..n {
        let env = if i < fade { i as f64 / fade as f64 } else if i >= n - fade { (n - 1 - i) as f64 / fade as f64 } else { 1.0 };
        let v = (0.3 * env * (2.0 * std::f64::consts::PI * 440.0 * i as f64 / sr as f64).sin()) as f32;
        data.push(v);
        data.push(v);
    }
    crate::prelisten::Decoded { sr, truncated: false, data }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_setting_is_kept_across_a_reload_and_defaults_apply_otherwise() {
        let dir = std::env::temp_dir().join(format!("crate-prefs-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let mut p = Prefs::load(&dir);
        assert_eq!(p.get("stems_limit", "60 GB"), "60 GB");
        assert!(p.on("while_playing", true));
        p.set("stems_limit", "100 GB");
        p.set("while_playing", "0");
        let q = Prefs::load(&dir);
        assert_eq!(q.get("stems_limit", "60 GB"), "100 GB");
        assert!(!q.on("while_playing", true));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_test_tone_is_two_seconds_and_quiet() {
        let t = test_tone();
        assert_eq!(t.data.len(), 48_000 * 2 * 2);
        assert!(t.data.iter().all(|v| v.abs() <= 0.31));
    }
}
