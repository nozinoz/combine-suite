//! The LAST IMPORT card of Home (Main board): when the latest real import finished, "N of M, N skipped" and whether a backup was made first. It is worked out
//! from the library's import history (`grid_edit::import_history`: the Editor's own runs are left out) and the report each run was finished with.
use combine_library::api::ImportRunView;

#[derive(Debug, PartialEq)]
pub struct LastImport {
    /// when the run finished, milliseconds since 1970
    pub finished_ms: i64,
    /// songs the import has now (new, already there, matched by path or by name)
    pub done: u64,
    /// every song the import looked at: `done` plus the ones skipped
    pub of: u64,
    /// songs not imported because several songs fit
    pub skipped: u64,
    pub backup: bool,
}

/// The number after `"key":` in the report's flat json.
fn num(report: &str, key: &str) -> u64 {
    let k = format!("\"{key}\":");
    report.find(&k).map(|i| report[i + k.len()..].chars().take_while(|c| c.is_ascii_digit()).collect::<String>()).and_then(|n| n.parse().ok()).unwrap_or(0)
}

/// The latest finished import of `runs` (any order), with the Editor's runs and runs without an import report (the setup copy's) left out. None when nothing has been imported.
pub fn latest(runs: Vec<ImportRunView>) -> Option<LastImport> {
    let r = crate::grid_edit::import_history(runs).into_iter().filter(|r| r.finished.is_some() && r.report_json.as_deref().is_some_and(|j| j.contains("\"created\":"))).max_by_key(|r| r.finished)?;
    let report = r.report_json.unwrap_or_default();
    let done = num(&report, "created") + num(&report, "existing") + num(&report, "matched_path") + num(&report, "matched_name");
    let skipped = num(&report, "ambiguous");
    let backup = r.backup_id.is_some() || report.contains("\"backup\":\"");
    Some(LastImport { finished_ms: r.finished.unwrap_or(0), done, of: done + skipped, skipped, backup })
}

/// "27 Nov 13:02" in the local time of this laptop.
pub fn stamp(ms: i64) -> String {
    const MONTHS: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
    let (_, m, d, hh, mm) = local_parts(ms);
    format!("{d} {} {hh:02}:{mm:02}", MONTHS[(m as usize).clamp(1, 12) - 1])
}

/// (year, month, day, hour, minute) of `ms` in local time.
#[cfg(windows)]
fn local_parts(ms: i64) -> (i64, u32, u32, u32, u32) {
    // the test render of the sample import shows the board's time as written (27 Nov 13:02), not shifted to this laptop's zone
    if std::env::var_os("CRATE_SHOT_LASTIMPORT").is_some() || std::env::var_os("CRATE_SHOT_FOOTER").is_some() {
        return utc_parts(ms);
    }
    #[repr(C)]
    #[derive(Default, Clone, Copy)]
    struct SystemTime {
        year: u16,
        month: u16,
        day_of_week: u16,
        day: u16,
        hour: u16,
        minute: u16,
        second: u16,
        millis: u16,
    }
    #[repr(C)]
    struct FileTime {
        low: u32,
        high: u32,
    }
    extern "system" {
        fn FileTimeToSystemTime(ft: *const FileTime, st: *mut SystemTime) -> i32;
        fn SystemTimeToTzSpecificLocalTime(tz: *const u8, utc: *const SystemTime, local: *mut SystemTime) -> i32;
    }
    let ticks = (ms.max(0) as u64) * 10_000 + 116_444_736_000_000_000;
    let ft = FileTime { low: ticks as u32, high: (ticks >> 32) as u32 };
    let (mut utc, mut local) = (SystemTime::default(), SystemTime::default());
    // SAFETY: plain Win32 calls on local structs of the layout the API documents
    let ok = unsafe { FileTimeToSystemTime(&ft, &mut utc) != 0 && SystemTimeToTzSpecificLocalTime(std::ptr::null(), &utc, &mut local) != 0 };
    if ok {
        (local.year as i64, local.month as u32, local.day as u32, local.hour as u32, local.minute as u32)
    } else {
        utc_parts(ms)
    }
}

#[cfg(not(windows))]
fn local_parts(ms: i64) -> (i64, u32, u32, u32, u32) {
    utc_parts(ms)
}

fn utc_parts(ms: i64) -> (i64, u32, u32, u32, u32) {
    let secs = ms.div_euclid(1000);
    let days = secs.div_euclid(86_400);
    let rem = secs.rem_euclid(86_400);
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    let y = yoe + era * 400 + if m <= 2 { 1 } else { 0 };
    (y, m, d, (rem / 3600) as u32, (rem % 3600 / 60) as u32)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(id: i64, label: Option<&str>, finished: Option<i64>, report: &str, backup: Option<&str>) -> ImportRunView {
        ImportRunView { id, uid: [0; 16], source_app: "t".into(), label: label.map(String::from), started: 0, finished, report_json: Some(report.into()), undo_state: String::new(), backup_id: backup.map(String::from), undo_rows: 0 }
    }

    #[test]
    fn the_latest_real_import_gives_its_counts_and_the_editor_runs_and_unfinished_runs_are_left_out() {
        let r1 = "{\"created\":10,\"existing\":2,\"matched_path\":1,\"matched_name\":0,\"ambiguous\":3,\"backup\":\"C:\\\\b\"}";
        let r2 = "{\"created\":100,\"existing\":0,\"matched_path\":0,\"matched_name\":0,\"ambiguous\":0,\"backup\":\"C:\\\\b\"}";
        let runs = vec![run(1, Some("Traktor"), Some(1_000), r1, None), run(2, Some(crate::grid_edit::EDITOR_RUN), Some(9_000), "{}", None), run(3, None, None, r2, None)];
        let l = latest(runs).unwrap();
        assert_eq!((l.finished_ms, l.done, l.of, l.skipped, l.backup), (1_000, 13, 16, 3, true));
        assert!(latest(vec![run(2, Some(crate::grid_edit::EDITOR_RUN), Some(9_000), "{}", None)]).is_none(), "an Editor run is not an import");
        assert!(latest(Vec::new()).is_none());
        assert!(latest(vec![run(1, Some("Setup copy"), Some(7), "{}", None)]).is_none(), "a run with no import report is not an import");
        // no backup named in the report or the run: the line is not shown
        let l = latest(vec![run(1, None, Some(5), "{\"created\":1,\"ambiguous\":0}", None)]).unwrap();
        assert!(!l.backup);
    }

    #[test]
    fn the_stamp_reads_day_month_and_time() {
        // 2026-11-27 13:02:00 UTC
        let ms = 1_795_784_520_000i64;
        assert_eq!(utc_parts(ms), (2026, 11, 27, 13, 2));
        let s = stamp(ms);
        assert!(s.starts_with("27 Nov ") || s.starts_with("28 Nov "), "local time may roll the day: {s}");
    }
}
