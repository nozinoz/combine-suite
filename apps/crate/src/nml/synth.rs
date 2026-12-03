//! A made-up Traktor collection of any size, for speed and memory checks (the 100,000-entry case of the plan). Made-up songs and paths
//! only; nothing here names a real file. Written as a stream, so 100,000 entries never sit in memory at once.
use std::io::{self, Write};

const WORDS: [&str; 16] = ["Night", "Drive", "Velvet", "Echo", "Signal", "Harbor", "Neon", "Ritual", "Slow", "Fire", "Glass", "Pulse", "Summer", "Rain", "Gold", "Static"];

/// Write `n` entries on drive `drive` (for example "E:") and a few playlists that list some of them.
pub fn write_synthetic_nml(mut w: impl Write, n: usize, drive: &str) -> io::Result<()> {
    writeln!(w, "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"no\" ?>")?;
    write!(w, "<NML VERSION=\"19\"><HEAD COMPANY=\"synthetic\" PROGRAM=\"Traktor\"></HEAD>\n<COLLECTION ENTRIES=\"{n}\">")?;
    let mut x: u64 = 0x2545F4914F6CDD1D;
    let mut next = || {
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        x
    };
    for i in 0..n {
        let (a, b) = (next() as usize, next() as usize);
        let artist = format!("{} {}", WORDS[a % 16], WORDS[(a / 16) % 16]);
        let title = format!("{} {} {}", WORDS[b % 16], WORDS[(b / 16) % 16], i);
        let folder = WORDS[b % 16];
        let bpm = 80.0 + (next() % 1000) as f64 / 10.0;
        write!(
            w,
            "<ENTRY MODIFIED_DATE=\"2026/10/19\" LOCK=\"0\" TITLE=\"{title}\" ARTIST=\"{artist}\"><LOCATION DIR=\"/:Music/:{folder}/:\" FILE=\"{artist} - {title}.mp3\" VOLUME=\"{drive}\" VOLUMEID=\"synth\"></LOCATION>\
<ALBUM TITLE=\"{} Sessions\"></ALBUM><INFO BITRATE=\"320000\" GENRE=\"House\" KEY=\"{}m\" PLAYCOUNT=\"{}\" PLAYTIME_FLOAT=\"{}.5\" RANKING=\"{}\" IMPORT_DATE=\"2021/11/3\"></INFO>\
<TEMPO BPM=\"{bpm:.6}\" BPM_QUALITY=\"100.000000\"></TEMPO><MUSICAL_KEY VALUE=\"{}\"></MUSICAL_KEY>\
<CUE_V2 NAME=\"AutoGrid\" DISPL_ORDER=\"0\" TYPE=\"4\" START=\"53.5\" LEN=\"0.0\" REPEATS=\"-1\" HOTCUE=\"0\"></CUE_V2>\
<CUE_V2 NAME=\"n.n.\" DISPL_ORDER=\"0\" TYPE=\"0\" START=\"34339.2\" LEN=\"0.0\" REPEATS=\"-1\" HOTCUE=\"1\"></CUE_V2></ENTRY>\n",
            WORDS[a % 16],
            1 + next() % 12,
            next() % 50,
            120 + next() % 400,
            (next() % 6) * 51,
            next() % 24,
        )?;
    }
    write!(w, "</COLLECTION><PLAYLISTS><NODE TYPE=\"FOLDER\" NAME=\"$ROOT\"><SUBNODES COUNT=\"2\">")?;
    for p in 0..2 {
        write!(w, "<NODE TYPE=\"PLAYLIST\" NAME=\"synthetic {p}\"><PLAYLIST ENTRIES=\"0\" TYPE=\"LIST\">")?;
        write!(w, "</PLAYLIST></NODE>")?;
    }
    write!(w, "</SUBNODES></NODE></PLAYLISTS></NML>")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::nml::reader::read_nml;

    #[test]
    fn a_100k_synthetic_collection_reads_in_one_pass_and_is_timed_for_the_record() {
        let mut buf = Vec::new();
        write_synthetic_nml(&mut buf, 100_000, "E:").unwrap();
        let t0 = std::time::Instant::now();
        let mut n = 0u64;
        let (_, rep) = read_nml(&buf[..], |t| {
            n += 1;
            assert!(t.path.starts_with("E:\\Music\\"));
        });
        let took = t0.elapsed();
        assert_eq!((n, rep.tracks, rep.duplicates), (100_000, 100_000, 0));
        assert!(rep.error.is_none());
        // INDICATIVE ONLY: any machine but the Yoga with the user present is not a measurement
        eprintln!("100k entries, {} MB: read in {took:?} (indicative, not measured on the Yoga)", buf.len() / 1_000_000);
    }

    /// Writes the file where CRATE_SYNTH_OUT says (an empty folder of the user's choice); run with --ignored.
    #[test]
    #[ignore]
    fn write_the_100k_file() {
        let out = std::env::var("CRATE_SYNTH_OUT").expect("CRATE_SYNTH_OUT=<file to write>");
        let f = std::io::BufWriter::new(std::fs::File::create(out).unwrap());
        write_synthetic_nml(f, 100_000, "E:").unwrap();
    }

    /// Q-3 figure: a synthetic file of CRATE_SYNTH_MB megabytes (default 300) written to CRATE_SYNTH_OUT (a scratch file, deleted after),
    /// read from disk in one streaming pass; prints time and the process's peak memory. Run alone with --ignored.
    #[test]
    #[ignore]
    fn read_a_300mb_synthetic_file_and_report_time_and_peak_memory() {
        let out = std::path::PathBuf::from(std::env::var("CRATE_SYNTH_OUT").expect("CRATE_SYNTH_OUT=<scratch file to write>"));
        let mb: usize = std::env::var("CRATE_SYNTH_MB").ok().and_then(|v| v.parse().ok()).unwrap_or(300);
        let mut probe = Vec::new();
        write_synthetic_nml(&mut probe, 1000, "E:").unwrap();
        let n = mb * 1_000_000 / (probe.len() / 1000 + 1);
        write_synthetic_nml(std::io::BufWriter::new(std::fs::File::create(&out).unwrap()), n, "E:").unwrap();
        let size = std::fs::metadata(&out).unwrap().len();
        let before = crate::import_run::tests::peak_working_set_mb();
        let t0 = std::time::Instant::now();
        let mut got = 0u64;
        let f = std::io::BufReader::with_capacity(1 << 20, std::fs::File::open(&out).unwrap());
        let (_, rep) = read_nml(f, |_| got += 1);
        let took = t0.elapsed();
        let _ = std::fs::remove_file(&out);
        assert_eq!((got, rep.tracks), (n as u64, n as u64));
        assert!(rep.error.is_none());
        eprintln!("Q3 FIGURE: {} entries, {} MB: read in {took:?}, peak memory {:.0} MB (before the read: {before:.0} MB; indicative, mini PC, not the Yoga)", n, size / 1_000_000, crate::import_run::tests::peak_working_set_mb());
    }
}
