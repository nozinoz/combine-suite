//! Write speed of an export target, measured from Crate's own copies (the Export page's "Time" row). Nothing is guessed: until a copy to that
//! drive has been logged, or the running export has been measured for a few seconds, the row shows a dash.
use std::path::{Path, PathBuf};

/// The file the speeds are kept in, beside the library.
pub fn file(library: &Path) -> PathBuf {
    library.join("export-speeds.txt")
}

/// A target's key: its drive ("E:") when it has one, else the path itself, lower case.
pub fn key(dest: &Path) -> String {
    use std::path::Component;
    match dest.components().next() {
        Some(Component::Prefix(p)) => p.as_os_str().to_string_lossy().to_lowercase(),
        _ => dest.to_string_lossy().to_lowercase(),
    }
}

/// Logs a finished copy: `bytes` in `secs` to `dest`. Copies too small or too quick to tell are not logged.
pub fn record(library: &Path, dest: &Path, bytes: u64, secs: f64) {
    if bytes < 10_000_000 || secs < 0.5 {
        return;
    }
    let line = format!("{}\t{}\n", key(dest), (bytes as f64 / secs) as u64);
    let f = file(library);
    let mut all: Vec<String> = std::fs::read_to_string(&f).unwrap_or_default().lines().filter(|l| !l.starts_with(&format!("{}\t", key(dest)))).map(|l| l.to_string()).collect();
    all.push(line.trim_end().to_string());
    let _ = std::fs::write(f, all.join("\n") + "\n");
}

/// Bytes a second of the last logged copy to this target.
pub fn lookup(library: &Path, dest: &Path) -> Option<f64> {
    let k = key(dest);
    std::fs::read_to_string(file(library)).ok()?.lines().find_map(|l| {
        let (a, b) = l.split_once('\t')?;
        (a == k).then(|| b.trim().parse::<f64>().ok()).flatten().filter(|v| *v > 0.0)
    })
}

/// "under a minute", "about 8 min", "about 1 h 20 min".
pub fn time_text(bytes: u64, speed: f64) -> String {
    let mins = (bytes as f64 / speed / 60.0).round() as u64;
    match mins {
        0 => "under a minute".to_string(),
        1..=89 => format!("about {mins} min"),
        _ => format!("about {} h {:02} min", mins / 60, mins % 60),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_logged_copy_gives_the_target_its_speed_and_nothing_else_does() {
        let d = std::env::temp_dir().join(format!("crate-speed-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let usb = Path::new(r"E:\Gig");
        assert_eq!(lookup(&d, usb), None);
        record(&d, usb, 480_000_000, 8.0);
        assert_eq!(lookup(&d, Path::new(r"E:\")), Some(60_000_000.0));
        assert_eq!(lookup(&d, Path::new(r"D:\x")), None);
        // a tiny copy says nothing about the speed
        record(&d, Path::new(r"D:\x"), 1_000, 1.0);
        assert_eq!(lookup(&d, Path::new(r"D:\x")), None);
        // a later copy replaces the earlier figure
        record(&d, usb, 100_000_000, 10.0);
        assert_eq!(lookup(&d, usb), Some(10_000_000.0));
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn the_time_reads_as_minutes_or_hours() {
        assert_eq!(time_text(100_000_000, 60_000_000.0), "under a minute");
        assert_eq!(time_text(28_800_000_000, 60_000_000.0), "about 8 min");
        assert_eq!(time_text(432_000_000_000, 60_000_000.0), "about 2 h 00 min");
    }
}
