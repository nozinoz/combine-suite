//! The first-tone test material: a 2 s, 440 Hz sine at -30 dBFS (48 kHz, 16-bit, 50 ms fades) and a private library holding that one song,
//! imported through the real import path (a one-entry NML, the way a Traktor collection comes in). Made by the ignored test below into a
//! folder of its own; nothing of the user's is read, no sound device is opened.

/// The WAV file's bytes.
pub fn tone_wav() -> Vec<u8> {
    let (sr, secs, hz, dbfs) = (48_000u32, 2.0f64, 440.0f64, -30.0f64);
    let n = (sr as f64 * secs) as usize;
    let amp = 10f64.powf(dbfs / 20.0) * 32767.0;
    let fade = (0.05 * sr as f64) as usize;
    let mut data: Vec<u8> = Vec::with_capacity(n * 2);
    for i in 0..n {
        let env = if i < fade {
            i as f64 / fade as f64
        } else if i >= n - fade {
            (n - 1 - i) as f64 / fade as f64
        } else {
            1.0
        };
        let v = (amp * env * (2.0 * std::f64::consts::PI * hz * i as f64 / sr as f64).sin()).round() as i16;
        data.extend(v.to_le_bytes());
    }
    let mut w: Vec<u8> = Vec::new();
    w.extend(b"RIFF");
    w.extend((36 + data.len() as u32).to_le_bytes());
    w.extend(b"WAVEfmt ");
    w.extend(16u32.to_le_bytes());
    w.extend([1, 0, 1, 0]); // PCM, mono
    w.extend(sr.to_le_bytes());
    w.extend((sr * 2).to_le_bytes());
    w.extend([2, 0, 16, 0]);
    w.extend(b"data");
    w.extend((data.len() as u32).to_le_bytes());
    w.extend(data);
    w
}

/// A one-entry Traktor collection whose location is `wav`.
pub fn tone_nml(wav: &std::path::Path) -> String {
    let w = wav.display().to_string().replace('\\', "/:");
    let (vol, rest) = w.split_at(2);
    let (dir, file) = rest.rsplit_once("/:").expect("a folder in the path");
    format!(
        "<NML VERSION=\"19\"><COLLECTION ENTRIES=\"1\"><ENTRY TITLE=\"Crate first tone (440 Hz, 2 s, -30 dBFS)\" ARTIST=\"Synthetic\"><LOCATION DIR=\"{dir}/:\" FILE=\"{file}\" VOLUME=\"{vol}\"></LOCATION>\
<INFO PLAYTIME_FLOAT=\"2.000000\" GENRE=\"Test tone\"></INFO><TEMPO BPM=\"120.000000\"></TEMPO></ENTRY></COLLECTION></NML>"
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::nml::map::PathMap;
    use std::path::PathBuf;
    use std::sync::atomic::AtomicU64;
    use std::sync::Mutex;

    /// The tone is what the plan says: 2 s at 48 kHz, peak -30 dBFS, silent at both ends (the fades), mono 16-bit.
    #[test]
    fn the_tone_is_two_seconds_of_440_hz_at_minus_30_dbfs_with_fades() {
        let dir = std::env::temp_dir().join(format!("crate-tone-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join("tone.wav");
        std::fs::write(&p, tone_wav()).unwrap();
        let d = crate::prelisten::decode(&p).unwrap();
        assert_eq!(d.sr, 48_000);
        assert_eq!(d.data.len() / 2, 96_000, "2 s");
        let peak = d.data.iter().fold(0.0f32, |m, v| m.max(v.abs()));
        let dbfs = 20.0 * peak.log10();
        assert!((dbfs + 30.0).abs() < 0.2, "peak {dbfs:.2} dBFS");
        assert!(d.data[0].abs() < 1e-4 && d.data[d.data.len() - 2].abs() < 1e-3, "faded in and out");
        assert!(!d.truncated);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Writes the tone and the private library into the (new) folder CRATE_TONE_DIR names (does nothing when it is not set). Opens no sound device.
    #[test]
    fn make_the_first_tone_library() {
        let Some(dir) = std::env::var_os("CRATE_TONE_DIR") else { return };
        let base = PathBuf::from(dir);
        let (tone_dir, lib_dir) = (base.join("tone"), base.join("library"));
        assert!(!lib_dir.exists(), "the library folder must be new");
        std::fs::create_dir_all(&tone_dir).unwrap();
        let wav = tone_dir.join("crate-first-tone.wav");
        std::fs::write(&wav, tone_wav()).unwrap();
        let nml = tone_dir.join("tone.nml");
        std::fs::write(&nml, tone_nml(&wav)).unwrap();
        let mut lib = crate::library::Library::open(&lib_dir).unwrap();
        let (done, phase) = (AtomicU64::new(0), Mutex::new(String::new()));
        let s = crate::import_run::write_import(&lib.handle, &lib.dir, &nml, &PathMap::new(), &done, &phase).unwrap();
        assert_eq!((s.created, s.existing), (1, 0));
        assert_eq!(lib.handle.status().unwrap().records, 1);
        lib.close();
        eprintln!("FIRST TONE LIBRARY: {} (song {})", lib_dir.display(), wav.display());
    }
}
