//! Does the matcher's path rule agree with the rules Harvesta already uses?
//!
//! Harvesta (C:\Claude\ArtCraft\Harvesta at 14e14e11) has THREE private `path_key` functions, none of
//! them importable (private, in the app binary):
//!   * library.rs:368  - disk canonicalisation when the file exists, then separators unified, the
//!     verbatim prefix and verbatim UNC dropped, empty/`.` pieces dropped, `..` resolved, lower case.
//!     Used for the music folders and `inside_music_folder` (the richest, and the one whose comment
//!     states the intent). The matcher's `norm_path` is this rule's string part.
//!   * dropin.rs:146   - `/` to `\`, lower case. Used for "is this song already in the collection".
//!   * recorder.rs:123 - Path components lower-cased, `.`/`..` resolved, joined by `/`.
//! The two small ones are transcribed below (string-only, same logic) so the table can be checked.
//! Collection import itself compares `e.path == t.path` (collection.rs:3206), i.e. exact PathBuf
//! equality, which is a fourth, stricter rule (case-sensitive).

use combine_adapters::matcher::norm_path;
use std::path::Path;

fn lib_rule(s: &str) -> String {
    // library.rs:368-405 without the canonicalize step (transcribed independently of norm_path)
    let s = s.replace('\\', "/");
    let s = s.strip_prefix("//?/").unwrap_or(&s).to_string();
    let s = match s.get(..4) {
        Some(h) if h.eq_ignore_ascii_case("unc/") => s[4..].to_string(),
        _ => s,
    };
    let mut parts: Vec<&str> = Vec::new();
    for c in s.split('/') {
        match c {
            "" | "." => {}
            ".." => {
                parts.pop();
            }
            c => parts.push(c),
        }
    }
    parts.join("/").to_lowercase()
}

fn dropin_rule(s: &str) -> String {
    // dropin.rs:146-148
    Path::new(s).to_string_lossy().replace('/', "\\").to_lowercase()
}

fn recorder_rule(s: &str) -> String {
    // recorder.rs:123-137
    use std::path::Component;
    let mut parts: Vec<String> = Vec::new();
    for c in Path::new(s).components() {
        match c {
            Component::CurDir | Component::RootDir => {}
            Component::ParentDir => {
                if parts.len() > 1 {
                    parts.pop();
                }
            }
            other => parts.push(other.as_os_str().to_string_lossy().to_lowercase()),
        }
    }
    parts.join("/")
}

/// (label, a, b, library rule says same, dropin says same, recorder says same)
#[allow(clippy::type_complexity)]
const CASES: &[(&str, &str, &str, bool, bool, bool)] = &[
    ("case", "C:\\Music\\A.mp3", "c:\\music\\a.MP3", true, true, true),
    ("unicode case", "C:\\Music\\\u{c9}.mp3", "C:\\Music\\\u{e9}.mp3", true, true, true),
    ("separators", "C:/Music/a.mp3", "C:\\Music\\a.mp3", true, true, true),
    ("trailing separator", "C:\\Music\\", "C:\\Music", true, false, true),
    ("dot and dotdot", "C:\\Music\\x\\..\\a.mp3", "C:\\Music\\a.mp3", true, false, true),
    ("single dot", "C:\\Music\\.\\a.mp3", "C:\\Music\\a.mp3", true, false, true),
    ("verbatim prefix", "\\\\?\\C:\\Music\\a.mp3", "C:\\Music\\a.mp3", true, false, false),
    ("UNC slashes", "\\\\srv\\share\\a.mp3", "//srv/share/a.mp3", true, true, false),
    ("verbatim UNC vs plain UNC", "\\\\?\\UNC\\srv\\share\\a.mp3", "\\\\srv\\share\\a.mp3", true, false, false),
    ("UNC is not a drive path", "\\\\srv\\share\\a.mp3", "C:\\srv\\share\\a.mp3", false, false, false),
    ("trailing dot on the name", "C:\\Music\\a.mp3.", "C:\\Music\\a.mp3", false, false, false),
    ("NFC vs NFD (e-acute)", "C:\\Music\\caf\u{e9}.mp3", "C:\\Music\\cafe\u{301}.mp3", false, false, false),
    ("different folder", "C:\\Music\\a.mp3", "C:\\Other\\a.mp3", false, false, false),
];

#[test]
fn the_matcher_rule_is_the_library_rule_on_every_case() {
    for (label, a, b, lib_same, _, _) in CASES {
        assert_eq!(norm_path(a) == norm_path(b), *lib_same, "matcher on '{label}': {a} / {b}");
        assert_eq!(norm_path(a), lib_rule(a), "matcher key differs from the library rule on {a}");
        assert_eq!(lib_rule(a) == lib_rule(b), *lib_same, "library rule on '{label}'");
    }
}

#[cfg(windows)]
#[test]
fn where_harvestas_other_two_rules_differ_is_recorded() {
    // Not a pass/fail on the product: a tripwire. If Harvesta's small rules change, this table must
    // be looked at again. (recorder.rs uses std Path components, which only treat `\` and verbatim
    // prefixes the Windows way on Windows, hence the cfg.)
    let mut diffs = Vec::new();
    for (label, a, b, lib_same, drop_same, rec_same) in CASES {
        assert_eq!(dropin_rule(a) == dropin_rule(b), *drop_same, "dropin.rs on '{label}'");
        assert_eq!(recorder_rule(a) == recorder_rule(b), *rec_same, "recorder.rs on '{label}'");
        if lib_same != drop_same || lib_same != rec_same {
            diffs.push(*label);
        }
    }
    eprintln!("cases where the three Harvesta rules disagree: {diffs:?}");
    assert!(!diffs.is_empty());
}

#[test]
fn nfc_and_nfd_stay_different_on_purpose() {
    // NTFS keeps NFC and NFD names as two different files and none of Harvesta's rules folds them.
    // The matcher follows; the same song arriving in the other form is found by step (b) or (c).
    assert_ne!(norm_path("C:\\Music\\caf\u{e9}.mp3"), norm_path("C:\\Music\\cafe\u{301}.mp3"));
}
