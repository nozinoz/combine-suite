//! HV-148: the user's own gear is not named in what other users read. A scan of the string
//! literals in app/src: none may name the Xone:DB2, the Kontrol X1 or "four decks", except where
//! the name is not user-visible text (a device or driver name matched against, a file header or a
//! settings key, the health log) or is one of the allowed cases (a device list naming what is
//! connected, a mapping's own name). Each allowed case is listed in ALLOW with its reason.

/// The words that name the user's own rig.
const NAMES: &[&str] = &["DB2", "Xone", "Kontrol", "X1", "Four-deck", "four-deck", "four decks", "Allen & Heath"];

/// Paths into the repository are not for users either: a literal with one of these is a hit.
const PATHS: &[&str] = &["reference/"];

/// Backlog row ids are not for users either: "HV-050", "HV-032".
fn row_id(s: &str) -> bool {
    let b = s.as_bytes();
    (0..b.len().saturating_sub(3)).any(|i| &b[i..i + 3] == b"HV-" && b[i + 3].is_ascii_digit() && (i == 0 || !b[i - 1].is_ascii_alphanumeric()))
}

/// A line with one of these is matching or logging, not text for the user.
const NOT_TEXT: &[&str] = &[
    "include_str!(",
    "include_bytes!(",
    "CARGO_MANIFEST_DIR",
    "health::event(",
    "eprintln!(",
    "println!(",
    ".contains(",
    "starts_with(",
    "ends_with(",
    "eq_ignore_ascii_case(",
    "has(\"",
    "== \"",
    "!= \"",
    "env::var",
    "soak::",
    "#[",
];

/// (file, words in the literal, why it may stay).
const ALLOW: &[(&str, &str, &str)] = &[
    // the Rig page lists the devices that are connected by the name of the device (rig.rs KNOWN);
    // these names are also the keys of rig profiles
    ("rig.rs", "Xone:DB2", "device list: the connected device's name, and a profile key"),
    ("rig.rs", "Traktor Kontrol X1 MK1", "device list: the connected device's name, and a profile key"),
    // HV-281 (user, 28 Nov): the Your controllers table names the real model; this list only
    ("ui_addctl.rs", "Traktor Kontrol X1 MK1", "the Your controllers table: the real model name (HV-281)"),
    ("shotstate.rs", "X1 MK1", "screenshot-only sample rig for the trace-audit hooks (--shot-state)"),
    ("shotstate.rs", "Xone:DB2", "screenshot-only sample rig for the trace-audit hooks (--shot-state)"),
    ("ui_addctl.rs", "Xone:DB2", "HV-289: the Rig board's fixed note under a rig's views (Strategy, 3 Dec)"),
    ("rig.rs", "Allen & Heath", "device list: the connected device's maker"),
    // HV-282: the curated driver list names the real models and makers it links to
    ("driver_links.rs", "Traktor Kontrol X1 MK1", "curated driver list: the real model name"),
    ("driver_links.rs", "Xone:DB2", "curated driver list: the real model name"),
    ("driver_links.rs", "Allen & Heath", "curated driver list: the maker's name"),
    ("driver_links.rs", "Xone", "matching text of the driver list's own tests"),
    ("driver_links.rs", "Kontrol", "matching text of the driver list's own tests"),
    // saved files and Traktor's own settings keys and port names, read back by the app
    ("x1.rs", "# Harvesta Kontrol X1 MK1", "file header, parsed back"),
    ("x1.rs", "DeviceIO.KontrolX1", "Traktor settings key"),
    ("x1.rs", "Traktor.Kontrol X1", "Traktor's MIDI port name"),
    ("midi.rs", "Traktor.Kontrol X1", "Traktor's MIDI port name"),
    ("install.rs", "Reset Xone DB2", "Windows task name (old installs keep theirs)"),
    ("install.rs", "Xone:DB2 reset task", "an error that is never shown (Setup ignores it)"),
    ("audio.rs", "DB2_RESET", "test hook's environment variable"),
    ("db2.rs", "DB2_PORT_CYCLE", "environment variable"),
    ("main.rs", "--four-decks", "command-line switch"),
    ("crash.rs", "HV-080 crash test", "the deliberate panic of the --crash-test hook, never shown to a user"),
    // Traktor's names for two of its EQ and filter curves (not hardware)
    ("mixer.rs", "Xone", "Traktor's name of an EQ and a filter curve"),
    // a mapping's own name
    ("controllers.rs", "Numark", "mapping name"),
    // a connected four-deck controller's own mapping, described on the Rig page
    ("rig.rs", "four decks mapping", "a connected controller's own mapping"),
];

/// The string literals of a whole file: (the line it starts on, its text). A literal may span lines, a backslash at
/// the end of a line takes the next line's leading spaces with it (as Rust does), and the parts of one `concat!(...)`
/// are one literal. Comments are left out, and raw strings and char literals are stepped over (not looked into).
fn literals_in(text: &str) -> Vec<(usize, String)> {
    let cs: Vec<char> = text.chars().collect();
    let mut out: Vec<(usize, String)> = Vec::new();
    let (mut i, mut line) = (0usize, 1usize);
    // paren depths at which a concat!( was opened: the literals inside are joined
    let mut depth = 0i32;
    let mut concat: Vec<(i32, usize)> = Vec::new();
    while i < cs.len() {
        let c = cs[i];
        match c {
            '\n' => {
                line += 1;
                i += 1;
            }
            '/' if cs.get(i + 1) == Some(&'/') => {
                while i < cs.len() && cs[i] != '\n' {
                    i += 1;
                }
            }
            '/' if cs.get(i + 1) == Some(&'*') => {
                i += 2;
                while i + 1 < cs.len() && !(cs[i] == '*' && cs[i + 1] == '/') {
                    if cs[i] == '\n' {
                        line += 1;
                    }
                    i += 1;
                }
                i += 2;
            }
            // a raw string r"..." / r#"..."#: stepped over
            'r' if (i == 0 || !(cs[i - 1].is_alphanumeric() || cs[i - 1] == '_')) && matches!(cs.get(i + 1), Some('"' | '#')) => {
                let mut j = i + 1;
                let mut hashes = 0;
                while cs.get(j) == Some(&'#') {
                    hashes += 1;
                    j += 1;
                }
                if cs.get(j) != Some(&'"') {
                    i += 1;
                    continue;
                }
                j += 1;
                loop {
                    if j >= cs.len() {
                        break;
                    }
                    if cs[j] == '\n' {
                        line += 1;
                    }
                    if cs[j] == '"' && (0..hashes).all(|k| cs.get(j + 1 + k) == Some(&'#')) {
                        j += 1 + hashes;
                        break;
                    }
                    j += 1;
                }
                i = j;
            }
            // a char literal that is a quote or a backslash: '"' or '\\'
            '\'' if (cs.get(i + 1) == Some(&'"') && cs.get(i + 2) == Some(&'\'')) || (cs.get(i + 1) == Some(&'\\') && cs.get(i + 3) == Some(&'\'')) => {
                i += if cs.get(i + 1) == Some(&'\\') { 4 } else { 3 };
            }
            '"' => {
                let start = line;
                let mut s = String::new();
                i += 1;
                while i < cs.len() && cs[i] != '"' {
                    if cs[i] == '\\' {
                        i += 1;
                        match cs.get(i) {
                            // a continuation: the line break and the next line's leading spaces are not part of it
                            Some('\n') => {
                                line += 1;
                                i += 1;
                                while cs.get(i).is_some_and(|c| c.is_whitespace()) {
                                    if cs[i] == '\n' {
                                        line += 1;
                                    }
                                    i += 1;
                                }
                                continue;
                            }
                            Some(&e) => s.push(e),
                            None => {}
                        }
                        i += 1;
                        continue;
                    }
                    if cs[i] == '\n' {
                        line += 1;
                    }
                    s.push(cs[i]);
                    i += 1;
                }
                i += 1;
                match concat.last() {
                    Some(&(_, at)) if at < out.len() || out.len() == at => {
                        // inside a concat!: one literal with the first part's line
                        if out.len() > at {
                            let last = out.len() - 1;
                            out[last].1.push_str(&s);
                        } else {
                            out.push((start, s));
                        }
                    }
                    _ => out.push((start, s)),
                }
            }
            '(' => {
                depth += 1;
                if i >= 7 && cs[i - 7..i].iter().collect::<String>() == "concat!" {
                    concat.push((depth, out.len()));
                }
                i += 1;
            }
            ')' => {
                if concat.last().is_some_and(|&(d, _)| d == depth) {
                    concat.pop();
                }
                depth -= 1;
                i += 1;
            }
            _ => i += 1,
        }
    }
    out
}

/// `name` stands as a word in `s` ("X1" in "X1s" or "the X1", not in "FX1" or "X1_PID").
fn names(s: &str, name: &str) -> bool {
    let b = s.as_bytes();
    let mut from = 0;
    while let Some(i) = s[from..].find(name) {
        let at = from + i;
        let end = at + name.len();
        let before = at.checked_sub(1).map(|j| b[j]);
        let after = b.get(end).copied();
        let word = |c: Option<u8>| c.is_some_and(|c| c.is_ascii_alphanumeric() || c == b'_');
        if !word(before) && (!word(after) || after == Some(b's')) {
            return true;
        }
        from = end;
    }
    false
}

/// Every user-visible literal that names the user's rig: (file:line, literal).
fn offenders(files: &[(String, String)]) -> Vec<(String, String)> {
    let mut out = Vec::new();
    for (name, text) in files {
        let lines: Vec<&str> = text.lines().collect();
        // the tests at the end of a file
        let tests_from = (0..lines.len()).find(|&n| lines[n].trim_start() == "#[cfg(test)]" && lines.get(n + 1).is_some_and(|l| l.contains("mod ") && l.trim_end().ends_with('{'))).map_or(usize::MAX, |n| n + 1);
        for (at, lit) in literals_in(text) {
            let line = lines.get(at - 1).copied().unwrap_or("");
            if at >= tests_from || NOT_TEXT.iter().any(|k| line.contains(k)) {
                continue;
            }
            if !NAMES.iter().any(|w| names(&lit, w)) && !PATHS.iter().any(|p| lit.contains(p)) && !row_id(&lit) {
                continue;
            }
            if ALLOW.iter().any(|(f, w, _)| f == name && lit.contains(w)) {
                continue;
            }
            out.push((format!("{name}:{at}"), lit));
        }
    }
    out
}

fn sources() -> Vec<(String, String)> {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut v: Vec<(String, String)> = std::fs::read_dir(&dir)
        .unwrap()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x == "rs"))
        .filter_map(|p| {
            let name = p.file_name()?.to_string_lossy().to_string();
            // test files, and this scan's own lists
            (!name.ends_with("_tests.rs") && name != "hv148_wording.rs").then(|| (name, std::fs::read_to_string(&p).unwrap_or_default()))
        })
        .collect();
    v.sort();
    v
}

/// HV-148 (1) and (4): no user-visible text names the DB2, the X1 or "four decks".
#[test]
fn no_visible_text_names_the_users_own_gear() {
    let found = offenders(&sources());
    let list: Vec<String> = found.iter().map(|(at, l)| format!("{at}: \"{l}\"")).collect();
    assert!(found.is_empty(), "{} literal(s) name the user's own gear:\n{}", found.len(), list.join("\n"));
}

/// The scan itself: what it finds and what it leaves.
#[test]
fn the_scan_finds_names_in_text_and_leaves_matching_alone() {
    assert!(names("Reset the DB2", "DB2") && names("the X1s", "X1") && names("Kontrol X1 MK1", "X1"));
    assert!(!names("L.FX1", "X1") && !names("X1_PID", "X1") && !names("DB2_DRIVER_GOOD", "DB2"));
    assert_eq!(literals_in(r#"a("x \"q\" y", "z")"#), vec![(1, "x \"q\" y".to_string()), (1, "z".to_string())]);
    let f = |t: &str| vec![("ui_x.rs".to_string(), t.to_string())];
    assert_eq!(offenders(&f(r#"ui.label("Reset the DB2");"#)).len(), 1);
    assert_eq!(offenders(&f(r#"if name.contains("Xone:DB2") {"#)).len(), 0, "matching");
    assert_eq!(offenders(&f(r#"crate::health::event("db2", "Xone:DB2 reset");"#)).len(), 0, "logging");
    assert_eq!(offenders(&f("// the Xone:DB2")).len(), 0, "comment");
    assert_eq!(offenders(&f("#[cfg(test)]\nmod tests {\n    let x = \"Xone:DB2\";\n}")).len(), 0, "tests");
    assert_eq!(offenders(&f(r#"ui.label("Your mixer");"#)).len(), 0);
}

/// HV-148 follow-up: a literal that spans lines, continues after a backslash or is built by `concat!` is read as one
/// string, so gear named across a line break is found.
#[test]
fn the_scan_reads_multi_line_continued_and_concatenated_strings() {
    let f = |t: &str| vec![("ui_x.rs".to_string(), t.to_string())];
    // one literal across lines
    assert_eq!(offenders(&f("ui.label(\"first line\nstarts at +2.5 dB to match a DB2 with faders open\");")).len(), 1);
    // a backslash continuation: the name is on the second line
    assert_eq!(offenders(&f("ui.label(\"With External mixing the gain starts \\\n    to match a DB2 with the faders open\");")).len(), 1);
    // the name split by a continuation is still one word
    let t = "ui.label(\"to match an Xone:\\\n   DB2 mixer\");";
    assert_eq!(literals_in(t), vec![(1, "to match an Xone:DB2 mixer".to_string())]);
    assert_eq!(offenders(&f(t)).len(), 1);
    // concat! parts are one literal
    assert_eq!(offenders(&f("ui.label(concat!(\"for the \", \"Kontrol X1\", \" only\"));")).len(), 1);
    assert_eq!(literals_in("x(concat!(\"a\", \"b\"), \"c\")"), vec![(1, "ab".to_string()), (1, "c".to_string())]);
    // the line of the report is where the literal starts
    assert_eq!(offenders(&f("fn x() {\n    ui.label(\"a\nb DB2\");\n}"))[0].0, "ui_x.rs:2");
    // what is not text for the user stays out, whatever the line count
    assert_eq!(offenders(&f("crate::health::event(\"db2\", \"a\nXone:DB2 reset\");")).len(), 0, "logging");
    assert_eq!(offenders(&f("// \"a DB2\"\nlet x = 1; /* \"a DB2\" */")).len(), 0, "comments");
    assert_eq!(offenders(&f("let q = '\"'; ui.label(\"Your mixer\");")).len(), 0, "a quote char");
    assert_eq!(offenders(&f("ui.label(r#\"a DB2 \"raw\" string\"#);")).len(), 0, "raw strings are not looked into");
}

/// No user-visible text points at a path in the repository.
#[test]
fn the_scan_finds_repository_paths_in_text() {
    let f = |t: &str| vec![("ui_x.rs".to_string(), t.to_string())];
    assert_eq!(offenders(&f(r#"ui.label("see reference/handoff/x.md");"#)).len(), 1);
    assert_eq!(offenders(&f(r#"let t = include_str!("../../reference/parity/x.tsv");"#)).len(), 0, "a build-time include");
    assert_eq!(offenders(&f(r#"println!("see reference/fx-measure/FITTING.md");"#)).len(), 0, "a console line");
    assert_eq!(offenders(&f("ui.label(\"first part, see \
    reference/handoff/x.md\");")).len(), 1, "across a continuation");
}

/// No user-visible text carries a backlog row id.
#[test]
fn the_scan_finds_row_ids_in_text() {
    assert!(row_id("never writes tags (HV-050)") && row_id("HV-032") && row_id("see HV-7"));
    assert!(!row_id("HV-") && !row_id("HV-x") && !row_id("CHV-123") && !row_id("a hv-1"));
    let f = |t: &str| vec![("ui_x.rs".to_string(), t.to_string())];
    assert_eq!(offenders(&f(r#"ui.label("compare first (HV-032)");"#)).len(), 1);
    assert_eq!(offenders(&f("ui.label(\"compare first \\\n   (HV-032)\");")).len(), 1, "across a continuation");
    assert_eq!(offenders(&f(r#"crate::health::event("x", "HV-032 compare");"#)).len(), 0, "logging");
    assert_eq!(offenders(&f("// HV-032\nlet x = 1;")).len(), 0, "comment");
}
