//! Installing and removing Harvesta (the setup wizard is setup.rs).
//!
//! The setup is this same exe under another name (`Harvesta-Setup-v1.1.exe`; the 1.0.x name `the 1.0.x Setup-v1.0.2.exe` still works). Installing has
//! two halves:
//! - as administrator (one Windows permission prompt): create the folder, give the user who runs
//!   setup write access to it (so updates install without asking, update.rs) and copy the exe;
//! - as the user: Start menu and desktop shortcuts, and the entry in Settings > Apps (under the
//!   user's own registry, so an update can correct the version shown there).

use std::path::{Path, PathBuf};

/// The per-machine folder (HV-175: a non-default choice in Setup; asks Windows for permission).
pub const DEFAULT_DIR: &str = r"C:\Program Files\DECKS";
pub const EXE: &str = "decks.exe";
/// The name 1.0.x and 1.1.x installs run from: an update swaps new content into that file, and the new start renames it (`migrate_exe_name`).
use crate::old_names as old;
fn old_exe() -> String {
    old::EXE.to_string()
}
fn old_exe_aside() -> String {
    old::EXE_ASIDE.to_string()
}
fn old_shortcut() -> String {
    old::SHORTCUT.to_string()
}
fn old_uninstall_key() -> String {
    old::UNINSTALL_KEY.to_string()
}
fn old_db2_reset_task() -> String {
    old::DB2_RESET_TASK.to_string()
}
/// HV-175, TEST BUILDS ONLY (`HARVESTA_TEST_SANDBOX=<folder>`, ignored by a final build): the whole install, move and uninstall runs
/// inside that folder, never touching the real Program Files, the real Settings > Apps entry, the Start menu or the updates folder:
/// the "Program Files" is `<folder>\fake-pf`, the per-user folder is `<folder>\Programs\Harvesta`, the Settings > Apps entry is
/// `Harvesta-test` (the test makes a fake old one, `Harvesta-fakeold`, pointing into fake-pf), and no shortcuts are made.
///
/// The elevated halves get the sandbox on their command line (`--sandbox <folder>`, see `with_sandbox`) and never rely on the
/// environment, which a process started with Windows' permission prompt need not inherit.
pub fn sandbox() -> Option<PathBuf> {
    SANDBOX_ARG.get().cloned().or_else(|| crate::build_info::env_override("HARVESTA_TEST_SANDBOX").filter(|s| !s.trim().is_empty()).map(PathBuf::from))
}

/// The sandbox an elevated half was told on its command line.
static SANDBOX_ARG: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();

/// `--sandbox <folder>` from a command line: only a test build honours it (a final build ignores it, like the environment variable).
pub fn sandbox_from_args(args: &[String], test_build: bool) -> Option<PathBuf> {
    if !test_build {
        return None;
    }
    let i = args.iter().position(|a| a == "--sandbox")?;
    args.get(i + 1).filter(|s| !s.trim().is_empty()).map(PathBuf::from)
}

/// The command line of an elevated half, with the sandbox added when there is one.
pub fn with_sandbox(params: &str, sandbox: Option<&Path>) -> String {
    match sandbox {
        Some(s) => format!("{params} --sandbox {}", quoted(s)),
        None => params.to_string(),
    }
}

/// The per-machine folder: Program Files (in a test sandbox: its fake one).
pub fn machine_dir() -> PathBuf {
    machine_dir_in(sandbox().as_deref())
}

pub fn machine_dir_in(sandbox: Option<&Path>) -> PathBuf {
    sandbox.map(|s| s.join("fake-pf").join("Harvesta")).unwrap_or_else(|| PathBuf::from(DEFAULT_DIR))
}

/// HV-175: the default install folder, for the current Windows user only: no permission prompt on install, update or uninstall.
pub fn user_dir() -> PathBuf {
    user_dir_in(sandbox().as_deref())
}

pub fn user_dir_in(sandbox: Option<&Path>) -> PathBuf {
    if let Some(s) = sandbox {
        return s.join("Programs").join("Harvesta");
    }
    std::env::var_os("LOCALAPPDATA").map(|b| PathBuf::from(b).join("Programs").join("Harvesta")).unwrap_or_else(|| PathBuf::from(DEFAULT_DIR))
}

fn uninstall_key() -> &'static str {
    // HV-270: a unit test never reads or writes the machine's real Settings > Apps entry (a stale or live the old key key made tests
    // machine-dependent): without a sandbox, the test build uses a key of its own that nothing creates. Production is unchanged.
    #[cfg(test)]
    if sandbox().is_none() {
        return UNINSTALL_KEY_UNITTEST;
    }
    uninstall_key_in(sandbox().as_deref())
}

pub fn uninstall_key_in(sandbox: Option<&Path>) -> &'static str {
    if sandbox.is_some() { UNINSTALL_KEY_TEST } else { UNINSTALL_KEY }
}

/// HV-175: may a destructive step touch `p`? In a test sandbox: only what is inside it. Outside one: only what can be proved to be
/// Harvesta's own: an install folder that Settings > Apps, the per-machine default or the per-user default names, or a folder that holds
/// a Harvesta exe, or such an exe itself; never a parent folder (Program Files, a drive root, the user's home) or a path that only a
/// command line named. `known`: the install folders Harvesta itself recorded.
pub fn may_touch(sandbox: Option<&Path>, p: &Path, known: &[PathBuf]) -> bool {
    if let Some(s) = sandbox {
        return is_inside(p, &[s.to_path_buf()]);
    }
    // a drive root or an empty path has no name: never
    if p.file_name().is_none() {
        return false;
    }
    let ours = |d: &Path| known.iter().any(|k| same_path(k, d)) || d.join(EXE).is_file() && old_copies::is_harvesta_exe(&d.join(EXE));
    if p.is_dir() {
        return ours(p);
    }
    let name = p.file_name().map(|n| n.to_string_lossy().to_ascii_lowercase()).unwrap_or_default();
    if !((name.starts_with("harvesta") || name.starts_with("decks")) && name.ends_with(".exe")) {
        return false;
    }
    p.parent().is_some_and(|d| known.iter().any(|k| same_path(k, d))) || old_copies::is_harvesta_exe(p)
}

/// The install folders Harvesta itself recorded or defaults to (what `may_touch` accepts without looking inside).
pub fn known_dirs() -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = installed().map(|(d, _)| d).into_iter().collect();
    v.push(machine_dir());
    v.push(user_dir());
    v
}

/// `may_touch` for this process: the sandbox it runs in, if any, and the folders Harvesta recorded.
pub fn allowed(p: &Path) -> bool {
    may_touch(sandbox().as_deref(), p, &known_dirs())
}

/// `dir` lies inside one of `roots` (compared without case, trailing backslashes ignored).
pub fn is_inside(dir: &Path, roots: &[PathBuf]) -> bool {
    let d = dir.to_string_lossy().trim_end_matches('\\').to_ascii_lowercase();
    roots.iter().any(|r| {
        let r = r.to_string_lossy().trim_end_matches('\\').to_ascii_lowercase();
        !r.is_empty() && (d == r || d.starts_with(&format!("{r}\\")))
    })
}

/// The Program Files folders (each name Windows gives it).
fn program_files() -> Vec<PathBuf> {
    program_files_in(sandbox().as_deref())
}

pub fn program_files_in(sandbox: Option<&Path>) -> Vec<PathBuf> {
    if let Some(s) = sandbox {
        return vec![s.join("fake-pf")];
    }
    ["ProgramFiles", "ProgramFiles(x86)", "ProgramW6432"].iter().filter_map(|v| std::env::var_os(v)).map(PathBuf::from).collect()
}

/// Installing into `dir` needs administrator rights (Program Files); everywhere else the current user's own rights do.
pub fn needs_admin(dir: &Path) -> bool {
    is_inside(dir, &program_files()) || is_inside(dir, &[machine_dir()])
}

/// HV-175: one line per step of an install, update, rollback or uninstall: whether this process runs elevated, so a test can show
/// that nothing ran as administrator (except the optional, plainly worded prompts). In %TEMP%, because uninstall removes Harvesta's own folders.
pub fn log_elevation(stage: &str) {
    use std::io::Write;
    let secs = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    let (el, token) = match crate::sys::process_elevated() {
        Some(true) => ("yes", "1"),
        Some(false) => ("no", "0"),
        None => ("unknown", "unknown"),
    };
    // the token is the proof (a computer set to elevate administrators silently shows no prompt): TokenElevation and integrity level
    let line = format!("{secs} pid={} {stage}: elevated={el} TokenElevation={token} integrity={}\n", std::process::id(), crate::sys::process_integrity().unwrap_or("unknown"));
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(std::env::temp_dir().join("harvesta-elevation.log")) {
        let _ = f.write_all(line.as_bytes());
    }
}
/// The Settings > Apps key 1.1.1 and older made; the first start of the new version moves it (`migrate_exe_name`).
const UNINSTALL_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall\Harvesta";
const UNINSTALL_KEY_TEST: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall\Harvesta-test";
/// HV-270: what `uninstall_key()` is in a unit test without a sandbox (never created by anything, so `installed()` is None there).
#[cfg(test)]
const UNINSTALL_KEY_UNITTEST: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall\Harvesta-unittest-never-created";
const SHORTCUT: &str = "Harvesta.lnk";
/// The 1.0.x shortcut name: removed when the new one is made and on uninstall.
/// Windows' "don't open a console window" process flag.
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// This exe is the setup: its name says so ("Harvesta-Setup-v1.1.exe"; the old "the 1.0.x Setup-v1.0.2.exe" still works), or `--setup`.
pub fn is_setup(args: &[String]) -> bool {
    args.iter().any(|a| a == "--setup")
        || std::env::current_exe().ok().and_then(|p| p.file_stem().map(|s| s.to_string_lossy().into_owned())).is_some_and(|s| is_setup_name(&s))
}

/// HV-187: the file name (without ".exe") that makes this exe the setup: "Harvesta-Setup-v1.1" and, so older downloads still
/// work, "the 1.0.x Setup-v1.0.2"; any name with "setup" in it. An app exe ("harvesta", "the old exe name", "Harvesta-v1.1") is not.
pub fn is_setup_name(stem: &str) -> bool {
    stem.to_ascii_lowercase().contains("setup")
}

/// The installed copy: its folder and version, from Settings > Apps.
pub fn installed() -> Option<(PathBuf, String)> {
    let mut key = uninstall_key().to_string();
    // an install made by 1.1.1 or older has the earlier key until its first start of this version moves it
    if key == UNINSTALL_KEY && reg::get(reg::Root::User, &key, "InstallLocation").is_none() {
        key = old_uninstall_key();
    }
    let dir = reg::get(reg::Root::User, &key, "InstallLocation")?;
    let version = reg::get(reg::Root::User, &key, "DisplayVersion").unwrap_or_default();
    Some((PathBuf::from(dir), version))
}

/// The installed exe is open (Windows refuses to let anyone write to a running exe).
pub fn running_in(dir: &Path) -> bool {
    match std::fs::OpenOptions::new().write(true).open(dir.join(EXE)) {
        Err(e) => e.raw_os_error() == Some(32), // ERROR_SHARING_VIOLATION
        Ok(_) => false,
    }
}

/// The security id of the user running setup ("S-1-5-21-..."), from `whoami`.
pub fn user_sid() -> Option<String> {
    use std::os::windows::process::CommandExt;
    let out = std::process::Command::new("whoami").args(["/user", "/fo", "csv", "/nh"]).creation_flags(CREATE_NO_WINDOW).output().ok()?;
    let text = String::from_utf8_lossy(&out.stdout);
    let sid = text.trim().rsplit(',').next()?.trim_matches('"').to_string();
    valid_sid(&sid).then_some(sid)
}

fn valid_sid(s: &str) -> bool {
    s.starts_with("S-1-") && s.len() < 200 && s[4..].chars().all(|c| c.is_ascii_digit() || c == '-')
}

/// Runs the administrator half (`--elevated-install`) with Windows' permission prompt and waits
/// for it. Call it off the user interface thread. On success: what the half's clean-up of older
/// copies in Program Files removed (HV-022).
pub fn install_as_admin(dir: &Path, sid: &str, remove_old: bool, db2: bool) -> Result<old_copies::Report, String> {
    let result = std::env::temp_dir().join(format!("harvesta-setup-{}.txt", std::process::id()));
    let _ = std::fs::remove_file(&result);
    let registered = installed().map(|(d, _)| d);
    let flags = format!("{}{}", if remove_old { " --remove-old" } else { "" }, if db2 { " --db2" } else { "" });
    let params = format!("--elevated-install {} {sid} {}{}{flags}", quoted(dir), quoted(&result), registered.as_deref().map(|d| format!(" {}", quoted(d))).unwrap_or_default());
    let code = run_elevated(&params)?;
    let msg = std::fs::read_to_string(&result).unwrap_or_default();
    let _ = std::fs::remove_file(&result);
    match (code, msg.trim()) {
        (0, _) => Ok(old_copies::Report::from_lines(&msg)),
        (_, "") => Err(format!("installing stopped (code {code})")),
        (_, m) => Err(m.to_string()),
    }
}

/// HV-175 (V1+ REQ ruling): Windows' permission prompt is never the only consent. Each step that needs it is first asked in Harvesta's own
/// words, No is the default, and only a Yes leads to the step; No (or closing the window) leaves everything as it is and everything works.
pub mod consent {
    use std::path::PathBuf;

    pub const OLD_COPY_TITLE: &str = "Remove the old copy of Harvesta in Program Files?";
    pub const OLD_COPY_YES: &str = "Yes, remove it (Windows asks for permission once)";
    pub const DB2_SETUP_TITLE: &str = "Set up the sound card reset?";
    pub const DB2_SETUP_BODY: &str = "It restarts the mixer's sound card driver when it gets stuck, and only that device. Windows asks for permission once. If you say No, nothing is set up and everything else works.";
    pub const DB2_SETUP_YES: &str = "Yes, set it up";
    pub const DB2_REMOVE_YES: &str = "Also remove the sound card reset (Windows asks for permission once)";
    pub const DB2_REMOVE_NOTE: &str = "Left off, it stays: it can only restart the sound card.";
    pub const NO: &str = "No";
    /// What the Done page, the pre-gig check and Preferences say while an older copy is left in Program Files.
    pub const TWO_COPIES_NOTE: &str = "An older Harvesta is still in Program Files; you can remove it later in Preferences.";
    pub const TWO_COPIES_CHECK: &str = "An older Harvesta is still installed in Program Files";
    /// The uninstaller's data question (a tick box, off): what it deletes in plain words.
    pub const DATA_REMOVE_YES: &str = "Also delete my settings, Track Collection, playlists, loops and logs";
    pub const DATA_REMOVE_NOTE: &str = "Left off, they stay for a later install. This only ever deletes Harvesta's own data folder: your music files, your recordings and your music folders are never touched.";

    /// What the old-copy question says: where the old copy is, what Yes does, and that No keeps both copies working.
    pub fn old_copy_body(old: &[PathBuf]) -> String {
        let places = old.iter().filter_map(|p| p.parent()).map(|p| p.display().to_string()).collect::<Vec<_>>().join(", ");
        format!("Setup found an older copy in {places}. Removing it needs Windows' permission, which is asked once, only if you say Yes. If you say No it stays, both copies work, and Setup asks again next time.")
    }

    /// HV-257: the Welcome page's question when Setup finds settings from an earlier install in the data folder.
    pub const FRESH_TITLE: &str = "Your Harvesta settings were found";
    pub const FRESH_KEEP: &str = "Keep my settings";
    pub const FRESH_YES: &str = "Start fresh (ignore my old settings)";
    pub const FRESH_BODY: &str = "Start fresh puts your settings and window layout in a backup folder (settings-backup-DATE) inside Harvesta's data folder, deletes nothing, and opens the setup guide at the first start. Your Track Collection, playlists, history, music, keyboard and controller mappings stay either way.";
    /// The one line under the two answers (the full text above is the hover text: the Welcome page is small).
    pub const FRESH_LINE: &str = "Start fresh moves your settings to a backup folder in the data folder; nothing is deleted.";
    /// The Done page's line after a Start fresh that moved the settings.
    pub fn fresh_done_note(folder: &std::path::Path) -> String {
        format!("Your old settings are in {}.", folder.display())
    }
    /// The Done page's line when the move was not done (nothing was changed).
    pub fn fresh_skipped_note(why: &str) -> String {
        format!("Start fresh was not done: {why} Your settings are as they were.")
    }

    /// An answer: only a Yes ever counts. Not answered, closed or No are the same: nothing runs.
    pub fn yes(answer: Option<bool>) -> bool {
        answer == Some(true)
    }

    /// HV-257: does Start fresh run? Only when settings were found AND the answer is a clear Yes ("Keep my settings" is the default).
    pub fn fresh(found: bool, answer: Option<bool>) -> bool {
        found && yes(answer)
    }

    /// The steps that run with administrator rights, from the answers. Nothing is on by default.
    #[derive(Debug, PartialEq, Eq, Default)]
    pub struct Steps {
        pub remove_old_copy: bool,
        pub reset_task: bool,
    }

    /// `old_found`: Setup found an old copy that needs it; `db2_offer`: a mixer is present and the task is not set up.
    pub fn steps(old_found: bool, remove_old: Option<bool>, db2_offer: bool, db2: Option<bool>) -> Steps {
        Steps { remove_old_copy: old_found && yes(remove_old), reset_task: db2_offer && yes(db2) }
    }
}

/// HV-257: the files in the data folder that make up "my settings" (what Start fresh moves). settings.txt with its recovery copies
/// (safe_write: `.tmp`, `.bak`, `.bak.tmp`), the first-run guide's marker, the window and browser layout, the waveform look, the graphics
/// backend that worked, and the "asked about Traktor" note. Everything else in the data folder stays: collection.txt (+ .bak, Backup\,
/// History\), Analysis\, Stripes\, Stems\, Loops\, Covers\, Remix Sets\, models\, crashes, logs, Rigs\, keyboard.txt (keyboard and
/// controller mappings) and the handover file.
pub const SETTINGS_FILES: [&str; 10] = [
    "settings.txt",
    "settings.txt.tmp",
    "settings.txt.bak",
    "settings.txt.bak.tmp",
    "first-run.txt",
    "window.txt",
    "browser.txt",
    "wave_look.txt",
    "gpu_backend.txt",
    "traktor_offer_done",
];

/// HV-257: did an earlier install leave settings (settings.txt or the first-run marker) in this data folder?
pub fn settings_found(data: &Path) -> bool {
    data.join("settings.txt").is_file() || data.join("first-run.txt").is_file()
}

/// HV-257: what a Start fresh moved: the backup folder and the file names put in it (both empty when there was nothing to move).
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Moved {
    pub folder: PathBuf,
    pub files: Vec<String>,
}

/// The backup folder's date part from the local time (year, month, day, hour, minute, second): `2026-11-27-2210`.
pub fn backup_stamp(now: (u16, u16, u16, u16, u16, u16)) -> String {
    format!("{:04}-{:02}-{:02}-{:02}{:02}", now.0, now.1, now.2, now.3, now.4)
}

/// HV-257 Start fresh: MOVES the settings files (`SETTINGS_FILES`) from the data folder into the new folder
/// `<data>\settings-backup-<stamp>` (a name that is taken gets `-2`, `-3`: never overwritten, never merged). Rename only: nothing is
/// deleted, nothing is copied then deleted. All or nothing: if one rename fails, the ones already moved are put back and the error says
/// so; if even that fails, the error says plainly where each file is. Afterwards no settings.txt and no first-run.txt are in the data
/// folder, so the next start is a first start and the guide opens by itself (firstrun::start_rule). Only the data folder is touched.
pub fn backup_settings(data: &Path, stamp: &str) -> Result<Moved, String> {
    let present: Vec<&str> = SETTINGS_FILES.iter().copied().filter(|n| data.join(n).is_file()).collect();
    if present.is_empty() {
        return Ok(Moved::default());
    }
    let mut folder = data.join(format!("settings-backup-{stamp}"));
    let mut n = 1;
    while folder.exists() {
        n += 1;
        folder = data.join(format!("settings-backup-{stamp}-{n}"));
        if n > 99 {
            return Err("Too many backup folders with this name already exist.".into());
        }
    }
    std::fs::create_dir(&folder).map_err(|e| format!("Could not make the backup folder {}: {e}.", folder.display()))?;
    let mut done: Vec<&str> = Vec::new();
    for name in &present {
        if let Err(e) = std::fs::rename(data.join(name), folder.join(name)) {
            // put back what was moved
            let mut stuck = Vec::new();
            for m in done.iter().rev() {
                if std::fs::rename(folder.join(m), data.join(m)).is_err() {
                    stuck.push(*m);
                }
            }
            if stuck.is_empty() {
                let _ = std::fs::remove_dir(&folder);
                return Err(format!("Could not move {name}: {e}. Nothing was changed."));
            }
            return Err(format!("Could not move {name}: {e}. Putting the others back failed too: {} {} now in {} (everything else is in {}).", stuck.join(", "), if stuck.len() == 1 { "is" } else { "are" }, folder.display(), data.display()));
        }
        done.push(name);
    }
    Ok(Moved { folder, files: done.iter().map(|s| s.to_string()).collect() })
}

/// HV-175: `--setup-plan`: every path and registry key a Setup would read, write, ask about or delete, printed (and written to
/// `%TEMP%\harvesta-setup-plan.txt`) without doing anything. Each line starts with its kind: MODE, GUARD, READ, WRITE, DELETE, ASK, NONE.
pub fn setup_plan_lines(sandbox: Option<&Path>, installed: Option<&Path>, db2_present: bool, localappdata: Option<&Path>) -> Vec<String> {
    let old_shortcut = old_shortcut();
    let mut v = Vec::new();
    let user = user_dir_in(sandbox);
    let machine = machine_dir_in(sandbox);
    let key = uninstall_key_in(sandbox);
    match sandbox {
        Some(s) => {
            v.push(format!("MODE  test sandbox: {}", s.display()));
            v.push(format!("GUARD every destructive step refuses a path outside {}", s.display()));
        }
        None => {
            v.push("MODE  NO sandbox: the real paths".to_string());
            v.push("GUARD every destructive step touches only Harvesta's own folders: the install folder Settings > Apps, the per-machine default or the per-user default names, or a folder that holds a Harvesta exe; never a parent folder".to_string());
        }
    }
    v.push(format!("READ  HKCU\\{key} (the installed copy: {})", installed.map(|p| p.display().to_string()).unwrap_or_else(|| "none".into())));
    v.push(format!("WRITE folder {}", user.display()));
    v.push(format!("WRITE file {} (a copy of this exe; an existing one is moved aside to harvesta.old.exe; the exe of an earlier version is renamed or removed)", user.join(EXE).display()));
    v.push(format!("WRITE HKCU\\{key} (DisplayName, DisplayVersion, Publisher, InstallLocation={}, DisplayIcon, UninstallString, ...)", user.display()));
    if sandbox.is_some() {
        v.push("NONE  no Start menu or desktop shortcuts are made or removed in a sandbox".to_string());
    } else {
        v.push(format!("WRITE shortcut {SHORTCUT} in the user's Start menu (and the desktop, if ticked); the old {old_shortcut} is removed"));
    }
    v.push(format!("ASK   install for all users instead: {} (Windows' permission prompt; the elevated half is told --sandbox and refuses a folder outside it)", machine.display()));
    // where old copies are looked for, and what would go only after a Yes
    // always printed, whether the folder exists or not: a plan never hides a step (a missing folder is scanned for nothing, never replaced)
    let plan = old_copies::plan_for_in(sandbox, &user, true, vec![]);
    for pf in program_files_in(sandbox) {
        let exists = if pf.is_dir() { "" } else { " (folder does not exist: nothing to scan)" };
        v.push(format!("READ  look for old copies in {} (2 levels, folders named harvesta){exists}", pf.display()));
    }
    let user_plan = old_copies::plan_for_in(sandbox, &user, false, vec![]);
    for r in user_plan.roots.iter().filter(|r| !plan.roots.iter().any(|q| q.path == r.path)) {
        v.push(format!("READ  look for loose old copies in {} ({} levels)", r.path.display(), r.depth));
    }
    let found = old_copies_needing_admin_in(&user, installed, &program_files_in(sandbox), &machine);
    if found.is_empty() {
        v.push("NONE  no old copy in Program Files: no question, no Windows prompt".to_string());
    }
    for f in &found {
        v.push(format!("ASK   remove the old copy {} (Harvesta's own question, No by default; Windows' permission prompt only after a Yes)", f.display()));
        if let Some(d) = f.parent() {
            v.push(format!("DELETE (only after Yes) {} and its folder {}", f.display(), d.display()));
        }
    }
    match sandbox {
        Some(_) => v.push("DELETE (only after Yes) registry key HKCU\\...\\Uninstall\\Harvesta-fakeold: the only other key a sandbox may remove".to_string()),
        None => v.push("DELETE (only after Yes) Settings > Apps entries of older Harvesta copies, and Start menu shortcuts that lead to a removed copy".to_string()),
    }
    match (sandbox, localappdata) {
        (None, Some(l)) => v.push(format!("DELETE downloaded updates in {}", l.join("Harvesta").display())),
        (None, None) => v.push("NONE  no updates folder known".to_string()),
        (Some(_), _) => v.push("NONE  the updates folder is untouched in a sandbox".to_string()),
    }
    if db2_present {
        v.push(format!("ASK   set up the sound card reset task {DB2_RESET_TASK} (Harvesta's own question, No by default; Windows' permission prompt only after a Yes; it runs only Windows' pnputil on the mixer's hardware id)"));
    } else {
        v.push("NONE  no mixer found: no sound card reset question".to_string());
    }
    // HV-257: Start fresh (Harvesta's own question on the Welcome page, "Keep my settings" by default): settings are MOVED inside the data folder
    let data = crate::datafolder::current();
    if settings_found(&data) {
        v.push(format!("READ  data folder {} (settings.txt / first-run.txt found: the Welcome page asks Keep my settings / Start fresh)", data.display()));
        v.push(format!("MOVE  (only after Start fresh, never delete) {} into {}", SETTINGS_FILES.iter().filter(|n| data.join(n).is_file()).copied().collect::<Vec<_>>().join(", "), data.join("settings-backup-<date>").display()));
    } else {
        v.push(format!("NONE  no settings found in the data folder {}: no Start fresh question", data.display()));
    }
    v.push("NOTE  nothing above is done by --setup-plan".to_string());
    v
}

/// What an exe says about itself in its VERSIONINFO resource (Explorer's Details tab): the proof that Harvesta's exe, its setup and its
/// uninstaller (one exe) are named and described, and one more proof that a file is Harvesta's own.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VersionInfo {
    pub product: String,
    pub company: String,
    pub description: String,
    pub version: String,
}

/// The product name Harvesta's exe carries.
pub const PRODUCT_NAME: &str = "Harvesta";

/// Reads the VERSIONINFO of the exe at `path` (None: no resource, or not readable).
#[cfg(windows)]
pub fn version_info_of(path: &Path) -> Option<VersionInfo> {
    #[link(name = "version")]
    unsafe extern "system" {
        fn GetFileVersionInfoSizeW(file: *const u16, handle: *mut u32) -> u32;
        fn GetFileVersionInfoW(file: *const u16, handle: u32, len: u32, data: *mut std::ffi::c_void) -> i32;
        fn VerQueryValueW(block: *const std::ffi::c_void, sub: *const u16, buf: *mut *mut std::ffi::c_void, len: *mut u32) -> i32;
    }
    let file = wide(&path.to_string_lossy());
    // SAFETY: the buffer is as large as Windows said; the strings queried point into it and are copied out before it is dropped.
    unsafe {
        let mut h = 0u32;
        let size = GetFileVersionInfoSizeW(file.as_ptr(), &mut h);
        if size == 0 {
            return None;
        }
        let mut buf = vec![0u8; size as usize];
        if GetFileVersionInfoW(file.as_ptr(), 0, size, buf.as_mut_ptr().cast()) == 0 {
            return None;
        }
        let get = |name: &str| -> Option<String> {
            let sub = wide(&format!("\\StringFileInfo\\040904B0\\{name}"));
            let (mut p, mut n) = (std::ptr::null_mut(), 0u32);
            if VerQueryValueW(buf.as_ptr().cast(), sub.as_ptr(), &mut p, &mut n) == 0 || p.is_null() || n == 0 {
                return None;
            }
            let units = std::slice::from_raw_parts(p as *const u16, n as usize);
            Some(String::from_utf16_lossy(units).trim_end_matches('\0').to_string())
        };
        Some(VersionInfo { product: get("ProductName")?, company: get("CompanyName").unwrap_or_default(), description: get("FileDescription").unwrap_or_default(), version: get("ProductVersion").unwrap_or_default() })
    }
}

#[cfg(not(windows))]
pub fn version_info_of(_path: &Path) -> Option<VersionInfo> {
    None
}

/// `--version-info`: what this exe's own VERSIONINFO says, one `name=value` per line (for the tests of a built exe).
pub fn print_version_info() {
    match std::env::current_exe().ok().and_then(|p| version_info_of(&p)) {
        Some(v) => println!("product={}\ncompany={}\ndescription={}\nversion={}", v.product, v.company, v.description, v.version),
        None => println!("no version info"),
    }
}

/// HV-175: `--uninstall-plan`: every path and key an uninstall would read, delete or ask about, without doing anything. `ours`: whether the
/// folder passes `may_touch` (the uninstall refuses it when not); `data`: the data folder; `remove_data`/`remove_task`: the answers to ask
/// about (lines say what each would do).
pub fn uninstall_plan_lines(sandbox: Option<&Path>, installed: Option<&Path>, ours: bool, task_installed: bool, localappdata: Option<&Path>, data: &Path) -> Vec<String> {
    let old_shortcut = old_shortcut();
    let mut v = Vec::new();
    let key = uninstall_key_in(sandbox);
    match sandbox {
        Some(s) => {
            v.push(format!("MODE  test sandbox: {}", s.display()));
            v.push(format!("GUARD every destructive step refuses a path outside {}", s.display()));
        }
        None => {
            v.push("MODE  NO sandbox: the real paths".to_string());
            v.push("GUARD the folder is removed only if it is provably Harvesta's own: the one Settings > Apps names, a default, or a folder that holds a Harvesta exe; never a parent folder".to_string());
        }
    }
    v.push(format!("READ  HKCU\\{key} (the installed copy: {})", installed.map(|p| p.display().to_string()).unwrap_or_else(|| "none: nothing to uninstall".into())));
    let Some(dir) = installed else {
        v.push("NOTE  nothing above is done by --uninstall-plan".to_string());
        return v;
    };
    if !ours {
        v.push(format!("NONE  REFUSED: {} is outside the sandbox or not provably Harvesta's own: the uninstall stops with an error and deletes nothing", dir.display()));
        v.push("NOTE  nothing above is done by --uninstall-plan".to_string());
        return v;
    }
    v.push(format!("DELETE registry key HKCU\\{key} (the Settings > Apps entry)"));
    if sandbox.is_some() {
        v.push("NONE  no Start menu or desktop shortcuts are removed in a sandbox".to_string());
        v.push("NONE  the updates folder is untouched in a sandbox".to_string());
    } else {
        v.push(format!("DELETE shortcut {SHORTCUT} (and the old {old_shortcut}) in the Start menu and on the desktop (only those names)"));
        match localappdata {
            Some(l) => v.push(format!("DELETE downloaded updates {}", l.join("Harvesta").display())),
            None => v.push("NONE  no updates folder known".to_string()),
        }
    }
    if task_installed {
        v.push(format!("ASK   remove the sound card reset task {DB2_RESET_TASK} (a tick box, off: No is the default; Windows' permission prompt only after a Yes)"));
    } else {
        v.push("NONE  no sound card reset task: no question".to_string());
    }
    if data_removal_allowed(sandbox, data) {
        v.push(format!("DELETE (only if ticked: 'Also delete my settings ...', off by default) the data folder {} (settings, collection, playlists, logs; music and recordings are never deleted)", data.display()));
    } else {
        v.push(format!("NONE  the data folder {} (outside the test sandbox: not deleted, even if the box is ticked)", data.display()));
    }
    v.push(format!("WRITE a removal script %TEMP%\\harvesta-remove-<pid>.cmd, run after this process exits; it deletes only {} , {} and then the folder {} (everything inside it only if the folder is named Harvesta, else only if empty)", dir.join(EXE).display(), dir.join("harvesta.old.exe").display(), dir.display()));
    v.push("NOTE  nothing above is done by --uninstall-plan".to_string());
    v
}

/// The data folder may be deleted by an uninstall (when the user ticks the box): always, outside a test sandbox; in one, only if it lies inside it
/// (a data copy outside the sandbox is never deleted, ticked or not).
pub fn data_removal_allowed(sandbox: Option<&Path>, data: &Path) -> bool {
    sandbox.is_none_or(|s| is_inside(data, &[s.to_path_buf()]))
}

/// `--uninstall-plan` for this process: prints the plan and writes it to `%TEMP%\harvesta-uninstall-plan.txt`.
pub fn print_uninstall_plan() {
    let sb = sandbox();
    let inst = installed().map(|(d, _)| d);
    let ours = inst.as_deref().is_some_and(allowed);
    let local = std::env::var_os("LOCALAPPDATA").map(PathBuf::from);
    let data = crate::datafolder::new_dir(&crate::datafolder::base());
    let text = uninstall_plan_lines(sb.as_deref(), inst.as_deref(), ours, db2_reset_installed(), local.as_deref(), &data).join("\n") + "\n";
    print!("{text}");
    let _ = std::fs::write(std::env::temp_dir().join("harvesta-uninstall-plan.txt"), &text);
}

/// `--setup-plan` for this process: prints the plan and writes it to `%TEMP%\harvesta-setup-plan.txt`.
pub fn print_setup_plan() {
    let sb = sandbox();
    let inst = installed().map(|(d, _)| d);
    let local = std::env::var_os("LOCALAPPDATA").map(PathBuf::from);
    let text = setup_plan_lines(sb.as_deref(), inst.as_deref(), crate::syscheck::db2_present(), local.as_deref()).join("\n") + "\n";
    print!("{text}");
    let _ = std::fs::write(std::env::temp_dir().join("harvesta-setup-plan.txt"), &text);
}

/// A path as one quoted command-line argument. A trailing backslash ("D:\Apps\Harvesta\") would
/// escape the closing quote, so it is dropped (a drive root keeps one, doubled).
fn quoted(p: &Path) -> String {
    let s = p.to_string_lossy();
    let t = s.trim_end_matches('\\');
    if t.ends_with(':') { format!("\"{t}\\\\\"") } else { format!("\"{t}\"") }
}

#[cfg(windows)]
fn run_elevated(params: &str) -> Result<u32, String> {
    // the elevated half is told the sandbox on its command line: it never relies on inheriting the environment
    let params = &with_sandbox(params, sandbox().as_deref());
    use windows_sys::Win32::Foundation::{CloseHandle, GetLastError};
    use windows_sys::Win32::System::Threading::{GetExitCodeProcess, INFINITE, WaitForSingleObject};
    use windows_sys::Win32::UI::Shell::{SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW, ShellExecuteExW};
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let (verb, file, params) = (wide("runas"), wide(&exe.to_string_lossy()), wide(params));
    // SAFETY: the struct is zeroed (valid for every field) and filled with pointers to strings
    // that live until the call returns; the process handle is closed below.
    unsafe {
        let mut info: SHELLEXECUTEINFOW = std::mem::zeroed();
        info.cbSize = std::mem::size_of::<SHELLEXECUTEINFOW>() as u32;
        info.fMask = SEE_MASK_NOCLOSEPROCESS;
        info.lpVerb = verb.as_ptr();
        info.lpFile = file.as_ptr();
        info.lpParameters = params.as_ptr();
        info.nShow = 0;
        if ShellExecuteExW(&mut info) == 0 {
            return Err(if GetLastError() == 1223 {
                "Windows' permission prompt was answered No, so nothing was installed.".into()
            } else {
                format!("could not ask Windows for permission (error {})", GetLastError())
            });
        }
        if info.hProcess.is_null() {
            return Err("the installer did not start".into());
        }
        WaitForSingleObject(info.hProcess, INFINITE);
        let mut code = 1u32;
        GetExitCodeProcess(info.hProcess, &mut code);
        CloseHandle(info.hProcess);
        Ok(code)
    }
}

#[cfg(not(windows))]
fn run_elevated(_params: &str) -> Result<u32, String> {
    Err("installing needs Windows".into())
}

/// In a test sandbox a folder an elevated half is given must lie inside it; outside a sandbox every folder is accepted here (the steps that
/// delete are guarded one by one, by `may_touch`).
pub fn confine_dir(sandbox: Option<&Path>, dir: &Path) -> Result<(), &'static str> {
    match sandbox {
        Some(s) if !is_inside(dir, &[s.to_path_buf()]) => Err("refused: the folder is outside the test sandbox"),
        _ => Ok(()),
    }
}

/// The administrator halves the one exe can be started as (by `run_elevated`, with Windows' permission prompt).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Elevated {
    Install,
    Cleanup,
    Db2,
    Uninstall,
}

/// Which administrator half an argument list asks for: the first flag found, in this order; None for an ordinary start.
pub fn elevated_arm(args: &[String]) -> Option<Elevated> {
    [("--elevated-install", Elevated::Install), ("--elevated-cleanup", Elevated::Cleanup), ("--elevated-db2", Elevated::Db2), ("--elevated-uninstall", Elevated::Uninstall)]
        .into_iter()
        .find(|(flag, _)| args.iter().any(|a| a == flag))
        .map(|(_, arm)| arm)
}

/// Runs that half and returns the exit code.
pub fn run_elevated_arm(arm: Elevated, args: &[String]) -> i32 {
    // a test sandbox named on the command line holds for this whole process (test builds only)
    if let Some(s) = sandbox_from_args(args, crate::build_info::test_build()) {
        let _ = SANDBOX_ARG.set(s);
    }
    match arm {
        Elevated::Install => elevated_install(args),
        Elevated::Cleanup => elevated_cleanup(args),
        Elevated::Db2 => elevated_db2(args),
        Elevated::Uninstall => elevated_uninstall(),
    }
}

/// The administrator half: `--elevated-install <dir> <sid> <result file> [<folder Settings > Apps
/// named before>]`. Returns the exit code; a failure's reason goes to the result file, and on
/// success the list of older copies it removed (old_copies).
pub fn elevated_install(args: &[String]) -> i32 {
    let i = args.iter().position(|a| a == "--elevated-install").unwrap_or(0);
    let (Some(dir), Some(sid), Some(result)) = (args.get(i + 1), args.get(i + 2), args.get(i + 3)) else { return 2 };
    log_elevation("setup: per-machine install (the permission prompt the user chose)");
    // in a test sandbox the folder must lie inside it
    if let Err(e) = confine_dir(sandbox().as_deref(), Path::new(dir)) {
        let _ = std::fs::write(result, e);
        return 3;
    }
    // the old copies go, and the reset task is made, ONLY when the user said Yes to those questions (Harvesta's own, before this prompt)
    let (remove_old, db2) = (args.iter().any(|a| a == "--remove-old"), args.iter().any(|a| a == "--db2"));
    match copy_in(Path::new(dir), sid, db2) {
        Ok(()) => {
            // older copies in Program Files and machine-wide shortcuts need administrator rights;
            // a failure here never fails the install
            let registered = args.get(i + 4).filter(|a| !a.starts_with("--")).map(PathBuf::from);
            let rep = if remove_old { old_copies::clean_up(Path::new(dir), registered.as_deref(), true) } else { old_copies::Report::default() };
            let _ = std::fs::write(result, rep.to_lines());
            0
        }
        Err(e) => {
            let _ = std::fs::write(result, e);
            1
        }
    }
}

/// HV-175: the per-user install: the folder, the exe (an installed, running copy is moved aside as an update does). No Windows
/// permission, no folder rights to hand out, no scheduled task: the folder is under the user's own profile.
pub fn install_per_user(dir: &Path) -> Result<(), String> {
    log_elevation("setup: per-user install");
    std::fs::create_dir_all(dir).map_err(|e| format!("could not make {}: {e}. Choose a folder of your own, or install for all users", dir.display()))?;
    let me = std::env::current_exe().map_err(|e| e.to_string())?;
    let target = dir.join(EXE);
    if target.exists() {
        crate::update::swap(&target, &me)?;
    } else {
        std::fs::copy(&me, &target).map(|_| ()).map_err(|e| format!("could not copy Harvesta: {e}"))?;
    }
    Ok(())
}

/// The copies in Program Files that only an administrator can remove: install folders Settings > Apps or the default named, and
/// loose Harvesta exes in Program Files. Empty: no prompt is needed.
pub fn old_copies_needing_admin(new_dir: &Path, registered: Option<&Path>) -> Vec<PathBuf> {
    old_copies_needing_admin_in(new_dir, registered, &program_files(), &machine_dir())
}

/// The older copies in Program Files, seen from the copy that is running now (None found when this copy is the one in Program Files).
pub fn old_copies_here() -> Vec<PathBuf> {
    let Some(here) = std::env::current_exe().ok().and_then(|p| p.parent().map(Path::to_path_buf)) else { return Vec::new() };
    let registered = installed().map(|(d, _)| d);
    old_copies_needing_admin(&here, registered.as_deref())
}

/// `old_copies_needing_admin` with the Program Files folders and the per-machine default given (the tests use folders of their own).
fn old_copies_needing_admin_in(new_dir: &Path, registered: Option<&Path>, pf: &[PathBuf], machine: &Path) -> Vec<PathBuf> {
    let mut dirs: Vec<PathBuf> = registered.into_iter().map(Path::to_path_buf).collect();
    dirs.push(machine.to_path_buf());
    let mut found: Vec<PathBuf> = dirs.into_iter().filter(|d| is_inside(d, pf) && !same_path(d, new_dir) && d.join(EXE).is_file()).map(|d| d.join(EXE)).collect();
    // HV-270: the loose copies are looked for in the SAME Program Files folders as the registered ones above (`pf`), never in the real ones
    // behind the caller's back (production: `pf` is `program_files()`, the folders `plan_for` always used)
    let plan = old_copies::plan_with_pf(sandbox().as_deref(), pf, new_dir, true, vec![]);
    found.extend(old_copies::find_loose(&plan));
    found.sort();
    found.dedup();
    found
}

/// HV-175: the ONE prompt of a move out of Program Files: Windows asks once so that Setup can remove the old copy. Declined: the old
/// copy stays and nothing breaks (the new copy works); the message says so.
pub fn remove_old_as_admin(new_dir: &Path, registered: Option<&Path>) -> Result<old_copies::Report, String> {
    let result = std::env::temp_dir().join(format!("harvesta-setup-{}.txt", std::process::id()));
    let _ = std::fs::remove_file(&result);
    let params = format!("--elevated-cleanup {} {} {}", quoted(new_dir), quoted(&result), registered.map(quoted).unwrap_or_default());
    let code = run_elevated(&params)?;
    let msg = std::fs::read_to_string(&result).unwrap_or_default();
    let _ = std::fs::remove_file(&result);
    if code == 0 { Ok(old_copies::Report::from_lines(&msg)) } else { Err("the old copy could not be removed".into()) }
}

/// `--elevated-cleanup <dir> <result file> [<registered folder>]`: the administrator half of the move.
pub fn elevated_cleanup(args: &[String]) -> i32 {
    let i = args.iter().position(|a| a == "--elevated-cleanup").unwrap_or(0);
    let (Some(dir), Some(result)) = (args.get(i + 1), args.get(i + 2)) else { return 2 };
    log_elevation("setup: removing the old copy (the one permission prompt of the move)");
    if let Err(e) = confine_dir(sandbox().as_deref(), Path::new(dir)) {
        let _ = std::fs::write(result, e);
        return 3;
    }
    let registered = args.get(i + 3).filter(|s| !s.is_empty() && !s.starts_with("--")).map(PathBuf::from);
    let rep = old_copies::clean_up(Path::new(dir), registered.as_deref(), true);
    let _ = std::fs::write(result, rep.to_lines());
    0
}

/// HV-175: set up the Xone:DB2 reset task after the install, on request: ONE Windows permission prompt, then the task exists.
/// Used by Setup (a tick box) and by Devices (a button). It restarts the DB2's driver when it gets stuck, and only that device.
pub fn setup_db2_reset() -> Result<(), String> {
    setup_db2_reset_with(user_sid(), &run_elevated)
}

/// A name for a scratch file that no other call in this process shares.
fn scratch(stem: &str, ext: &str) -> PathBuf {
    static N: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    std::env::temp_dir().join(format!("{stem}-{}-{}.{ext}", std::process::id(), N.fetch_add(1, std::sync::atomic::Ordering::Relaxed)))
}

/// `setup_db2_reset` with the user id and the elevation given: the tests pass a stand-in that records the command line
/// instead of asking Windows, so no task is ever created by them.
fn setup_db2_reset_with(sid: Option<String>, elevate: &dyn Fn(&str) -> Result<u32, String>) -> Result<(), String> {
    let sid = sid.ok_or("could not find out which Windows user you are")?;
    let result = scratch("harvesta-db2", "txt");
    let _ = std::fs::remove_file(&result);
    let code = elevate(&format!("--elevated-db2 {sid} {}", quoted(&result)))?;
    let msg = std::fs::read_to_string(&result).unwrap_or_default();
    let _ = std::fs::remove_file(&result);
    if code == 0 { Ok(()) } else if msg.trim().is_empty() { Err("the reset could not be set up".into()) } else { Err(msg.trim().to_string()) }
}

/// `--elevated-db2 <sid> <result file>`: the administrator half.
pub fn elevated_db2(args: &[String]) -> i32 {
    elevated_db2_with(args, &run_schtasks)
}

/// `elevated_db2` with the schtasks call given (the arguments in, whether it worked out).
fn elevated_db2_with(args: &[String], run: &dyn Fn(&[String]) -> bool) -> i32 {
    let i = args.iter().position(|a| a == "--elevated-db2").unwrap_or(0);
    let (Some(sid), Some(result)) = (args.get(i + 1), args.get(i + 2)) else { return 2 };
    log_elevation("sound card reset task (the optional permission prompt)");
    if !valid_sid(sid) {
        let _ = std::fs::write(result, "setup was given an invalid user id");
        return 1;
    }
    match register_db2_reset_with(sid, run) {
        Ok(()) => 0,
        Err(e) => {
            let _ = std::fs::write(result, e);
            1
        }
    }
}

fn copy_in(dir: &Path, sid: &str, db2: bool) -> Result<(), String> {
    use std::os::windows::process::CommandExt;
    if !valid_sid(sid) {
        return Err("setup was given an invalid user id".into());
    }
    std::fs::create_dir_all(dir).map_err(|e| format!("could not make {}: {e}", dir.display()))?;
    // the user may change the folder (updates); new files inherit it
    let grant = format!("*{sid}:(OI)(CI)M");
    let ok = std::process::Command::new("icacls").arg(dir).args(["/grant", &grant, "/Q"]).creation_flags(CREATE_NO_WINDOW).status().map(|s| s.success()).unwrap_or(false);
    if !ok {
        return Err(format!("could not give your user write access to {}", dir.display()));
    }
    let me = std::env::current_exe().map_err(|e| e.to_string())?;
    let target = dir.join(EXE);
    if target.exists() {
        // the installed version may be running: it is moved aside (and removed at its next start)
        // Setup run from the installed copy: the copy source is the target itself, so there is nothing to swap
        if needs_swap(&me, &target) {
            crate::update::swap(&target, &me)?;
        }
    } else {
        std::fs::copy(&me, &target).map(|_| ()).map_err(|e| format!("could not copy Harvesta: {e}"))?;
    }
    // an earlier version's the old exe name.exe in this folder: removed, or moved aside if it is still running
    let (legacy, aside) = (dir.join(old_exe()), dir.join(old_exe_aside()));
    if legacy.exists() {
        let _ = std::fs::remove_file(&aside);
        if std::fs::remove_file(&legacy).is_err() {
            let _ = std::fs::rename(&legacy, &aside);
        }
    }
    // the stuck Xone:DB2 reset (HV-023), only on a computer with a DB2 (plugged in, or its
    // driver installed; HV-085); Harvesta works without it, so a failure is not fatal
    if db2 && crate::syscheck::db2_present() {
        let _ = register_db2_reset(sid);
    }
    Ok(())
}

/// The scheduled task that restarts a stuck Xone:DB2 (HV-023, reference/requirements/
/// HV-023-db2-reset-design.md): it runs as SYSTEM, its action is Windows' own pnputil restarting
/// only the DB2's hardware id, and the installing user may run it but not change it. Nothing of
/// Harvesta's runs with administrator rights (Harvesta's folder is writable by the user).
pub const DB2_RESET_TASK: &str = r"\Harvesta\Reset Xone DB2";
/// The name 1.1.1 and older registered it under. The app never writes it: it keeps working until Setup
/// (the user's yes) creates the new one and deletes it, and Uninstall removes whichever exists.

fn db2_reset_task_xml(sid: &str) -> String {
    format!(
        r#"<?xml version="1.0" encoding="UTF-16"?>
<Task version="1.2" xmlns="http://schemas.microsoft.com/windows/2004/02/mit/task">
  <RegistrationInfo>
    <Description>Harvesta: restarts the Allen &amp; Heath Xone:DB2 (USB\VID_0A4A&amp;PID_FFD2) when it stops sending audio. Only that device.</Description>
    <SecurityDescriptor>D:(A;;FA;;;SY)(A;;FA;;;BA)(A;;GRGX;;;{sid})</SecurityDescriptor>
  </RegistrationInfo>
  <Principals><Principal id="System"><UserId>S-1-5-18</UserId><RunLevel>HighestAvailable</RunLevel></Principal></Principals>
  <Settings>
    <MultipleInstancesPolicy>IgnoreNew</MultipleInstancesPolicy>
    <DisallowStartIfOnBatteries>false</DisallowStartIfOnBatteries>
    <StopIfGoingOnBatteries>false</StopIfGoingOnBatteries>
    <AllowStartOnDemand>true</AllowStartOnDemand>
    <ExecutionTimeLimit>PT1M</ExecutionTimeLimit>
    <Enabled>true</Enabled>
  </Settings>
  <Actions Context="System"><Exec><Command>C:\Windows\System32\pnputil.exe</Command><Arguments>/restart-device /deviceid "USB\VID_0A4A&amp;PID_FFD2"</Arguments></Exec></Actions>
</Task>
"#
    )
}

/// The schtasks arguments that create the reset task from the XML file `xml` (replacing one that exists).
fn db2_task_args(xml: &Path) -> Vec<String> {
    ["/create", "/tn", DB2_RESET_TASK, "/xml", &xml.to_string_lossy(), "/f"].iter().map(|s| s.to_string()).collect()
}

fn run_schtasks(args: &[String]) -> bool {
    use std::os::windows::process::CommandExt;
    std::process::Command::new("schtasks").args(args).creation_flags(CREATE_NO_WINDOW).status().map(|s| s.success()).unwrap_or(false)
}

/// Setup's administrator half: create (or replace) the DB2 reset task for this user.
fn register_db2_reset(sid: &str) -> Result<(), String> {
    register_db2_reset_with(sid, &run_schtasks)?;
    // the earlier name goes (best effort: there may be none)
    run_schtasks(&["/delete".to_string(), "/tn".to_string(), old_db2_reset_task(), "/f".to_string()]);
    Ok(())
}

fn register_db2_reset_with(sid: &str, run: &dyn Fn(&[String]) -> bool) -> Result<(), String> {
    let xml = db2_reset_task_xml(sid);
    let f = scratch("harvesta-db2-reset", "xml");
    let mut bytes = vec![0xFF, 0xFE];
    bytes.extend(xml.encode_utf16().flat_map(|c| c.to_le_bytes()));
    std::fs::write(&f, bytes).map_err(|e| e.to_string())?;
    let ok = run(&db2_task_args(&f));
    let _ = std::fs::remove_file(&f);
    if ok { Ok(()) } else { Err("could not create the Xone:DB2 reset task".into()) }
}

/// Whether Setup created the DB2 reset task (the user may read it).
pub fn db2_reset_installed() -> bool {
    live_db2_task().is_some()
}

/// The reset task that exists: the new name, else the one an earlier version registered.
fn live_db2_task() -> Option<String> {
    use std::os::windows::process::CommandExt;
    [DB2_RESET_TASK.to_string(), old_db2_reset_task()].into_iter().find(|t| {
        std::process::Command::new("schtasks").args(["/query", "/tn", t]).creation_flags(CREATE_NO_WINDOW).output().map(|o| o.status.success()).unwrap_or(false)
    })
}

/// Ask Windows to restart the Xone:DB2 through the reset task, as the normal user: no prompt.
/// Blocks until the task has finished (up to 30 s) and says what pnputil did: Windows restarts
/// the device only when no program has it open, and otherwise puts it off until a reboot (3010).
pub fn reset_db2() -> Result<String, String> {
    let t0 = std::time::Instant::now();
    let said = run_task_and_wait(&live_db2_task().unwrap_or_else(|| DB2_RESET_TASK.to_string()))?;
    let secs = t0.elapsed().as_secs_f64();
    match said.as_str() {
        "0" => Ok(format!("Windows restarted it ({secs:.1} s)")),
        "3010" => Err(format!("Windows put the restart off until a reboot: something still had it open ({secs:.1} s)")),
        "not started" => Err("the reset task did not start".into()),
        "timeout" => Err("the reset task did not finish within 30 s".into()),
        other => Err(format!("pnputil ended with {other:?} ({secs:.1} s)")),
    }
}

/// Run a scheduled task and wait for it to end: its result code as PowerShell prints it, or
/// "not started" / "timeout".
fn run_task_and_wait(task: &str) -> Result<String, String> {
    use std::os::windows::process::CommandExt;
    let (path, name) = task.rsplit_once('\\').unwrap_or(("", task));
    let script = format!(
        "$p='{path}\\'; $n='{name}'; $before=(Get-ScheduledTaskInfo -TaskPath $p -TaskName $n -ErrorAction SilentlyContinue).LastRunTime; \
         schtasks /run /tn '{task}' 2>$null | Out-Null; if ($LASTEXITCODE -ne 0) {{ 'not started'; exit }}; \
         $end=(Get-Date).AddSeconds(30); \
         do {{ Start-Sleep -Milliseconds 250; $i=Get-ScheduledTaskInfo -TaskPath $p -TaskName $n; $s=(Get-ScheduledTask -TaskPath $p -TaskName $n).State }} \
         while ((Get-Date) -lt $end -and ($i.LastRunTime -eq $before -or $s -eq 'Running')); \
         if ($i.LastRunTime -eq $before -or $s -eq 'Running') {{ 'timeout' }} else {{ $i.LastTaskResult }}"
    );
    let out = std::process::Command::new("powershell")
        .args(["-NoProfile", "-NonInteractive", "-Command", &script])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .map_err(|e| e.to_string())?;
    Ok(String::from_utf8_lossy(&out.stdout).trim().to_string())
}

/// Uninstall's administrator half (`--elevated-uninstall`): delete the DB2 reset task.
pub fn elevated_uninstall() -> i32 {
    use std::os::windows::process::CommandExt;
    log_elevation("uninstall: removing the sound card reset task (the optional permission prompt)");
    let del = |t: &str| std::process::Command::new("schtasks").args(["/delete", "/tn", t, "/f"]).creation_flags(CREATE_NO_WINDOW).status().map(|s| s.success()).unwrap_or(false);
    // both names, so none is left whichever version made it; one deleted is success
    let (new, old) = (del(DB2_RESET_TASK), del(&old_db2_reset_task()));
    if new || old { 0 } else { 1 }
}

/// The user's half: shortcuts and the Settings > Apps entry.
pub fn register(dir: &Path, start_menu: bool, desktop: bool) -> Result<(), String> {
    let exe = dir.join(EXE);
    let e = exe.to_string_lossy();
    // a test sandbox makes no shortcuts (the real Start menu and desktop stay as they are): decided BEFORE any is made
    let (start_menu, desktop) = if sandbox().is_some() { (false, false) } else { (start_menu, desktop) };
    if start_menu || desktop {
        shortcuts(&exe, start_menu, desktop)?;
    }
    let key = uninstall_key();
    let size_kb = std::fs::metadata(&exe).map(|m| (m.len() / 1024) as u32).unwrap_or(0);
    let r = reg::Root::User;
    let ok = reg::set(r, key, "DisplayName", "Harvesta")
        && reg::set(r, key, "DisplayVersion", crate::version())
        && reg::set(r, key, "Publisher", "Harvesta")
        && reg::set(r, key, "InstallLocation", &dir.to_string_lossy())
        && reg::set(r, key, "DisplayIcon", &format!("{e},0"))
        && reg::set(r, key, "UninstallString", &format!("\"{e}\" --uninstall"))
        && reg::set(r, key, "URLInfoAbout", crate::update::RELEASES_PAGE)
        && reg::set_dword(r, key, "EstimatedSize", size_kb)
        && reg::set_dword(r, key, "NoModify", 1)
        && reg::set_dword(r, key, "NoRepair", 1);
    if ok { Ok(()) } else { Err("could not add Harvesta to Settings > Apps".into()) }
}

/// At each start of an installed copy: Settings > Apps shows this version (after an update).
pub fn refresh_registration() {
    let (Some((dir, version)), Ok(exe)) = (installed(), std::env::current_exe()) else { return };
    migrate_exe_name(&dir, &exe);
    if version != crate::version() && exe.parent().is_some_and(|p| same_path(p, &dir)) {
        reg::set(reg::Root::User, uninstall_key(), "DisplayVersion", crate::version());
    }
}

/// 1.1.1 and older run from the old exe name.exe, and an update swaps the new content into that same file: the
/// first start of the new version renames it to harvesta.exe (Windows lets a running exe be renamed in its
/// own folder) and points Settings > Apps and the shortcuts that exist at the new name. Nothing else changes.
fn migrate_exe_name(dir: &Path, exe: &Path) {
    let old_shortcut = old_shortcut();
    let named_old = exe.file_name().is_some_and(|n| n.to_string_lossy().eq_ignore_ascii_case(&old_exe()));
    let new = dir.join(EXE);
    if !named_old {
        let _ = std::fs::remove_file(dir.join(old_exe_aside())); // left by Setup or the last update; no-op while it runs
    }
    if !named_old || !exe.parent().is_some_and(|p| same_path(p, dir)) || new.exists() || std::fs::rename(exe, &new).is_err() {
        return;
    }
    let _ = std::fs::remove_file(dir.join(old_exe_aside()));
    let found = powershell_out(&format!(
        "foreach ($p in 'Programs','Desktop') {{ $d = [Environment]::GetFolderPath($p); if ((Test-Path -LiteralPath (Join-Path $d '{SHORTCUT}')) -or (Test-Path -LiteralPath (Join-Path $d '{old_shortcut}'))) {{ $p }} }}"
    ))
    .unwrap_or_default();
    let ok = register(dir, found.contains("Programs"), found.contains("Desktop")).is_ok();
    if ok {
        reg::delete(reg::Root::User, &old_uninstall_key());
    }
    crate::health::event("exe_rename", &format!("{} is now harvesta.exe; Settings > Apps and shortcuts updated: {ok}", old_exe()));
}

/// A swap moves the installed exe aside and copies the source over it; when the source is that
/// same installed exe (Setup run from the install folder) the move would leave nothing to copy.
fn needs_swap(source: &Path, target: &Path) -> bool {
    !same_path(source, target)
}

fn same_path(a: &Path, b: &Path) -> bool {
    a.to_string_lossy().trim_end_matches('\\').eq_ignore_ascii_case(b.to_string_lossy().trim_end_matches('\\'))
}

/// Start menu and desktop shortcuts, made (or removed, `exe` None) with PowerShell's WScript.Shell.
fn shortcuts(exe: &Path, start_menu: bool, desktop: bool) -> Result<(), String> {
    let old_shortcut = old_shortcut();
    let q = |s: &str| s.replace('\'', "''");
    let e = q(&exe.to_string_lossy());
    let d = q(&exe.parent().map(|p| p.to_string_lossy().into_owned()).unwrap_or_default());
    // the 1.0.x shortcut name goes first, so one Harvesta shortcut is left, not two
    let mut script = format!("$w = New-Object -ComObject WScript.Shell; foreach ($p in 'Programs','Desktop') {{ Remove-Item -LiteralPath (Join-Path ([Environment]::GetFolderPath($p)) '{old_shortcut}') -ErrorAction SilentlyContinue }} ");
    let mut places = Vec::new();
    if start_menu {
        places.push("Programs");
    }
    if desktop {
        places.push("Desktop");
    }
    for p in places {
        script.push_str(&format!(
            "$s = $w.CreateShortcut((Join-Path ([Environment]::GetFolderPath('{p}')) '{SHORTCUT}')); $s.TargetPath = '{e}'; $s.WorkingDirectory = '{d}'; $s.IconLocation = '{e},0'; $s.Description = 'Harvesta'; $s.Save(); "
        ));
    }
    powershell(&script).map_err(|e| format!("could not make the shortcuts: {e}"))
}

fn remove_shortcuts() {
    let old_shortcut = old_shortcut();
    if sandbox().is_some() {
        return;
    }
    let _ = powershell(&format!(
        "foreach ($p in 'Programs','Desktop') {{ foreach ($n in '{SHORTCUT}','{old_shortcut}') {{ Remove-Item -LiteralPath (Join-Path ([Environment]::GetFolderPath($p)) $n) -ErrorAction SilentlyContinue }} }}"
    ));
}

fn powershell(script: &str) -> Result<(), String> {
    use std::os::windows::process::CommandExt;
    let out = std::process::Command::new("powershell")
        .args(["-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass", "-Command", script])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .map_err(|e| e.to_string())?;
    if out.status.success() { Ok(()) } else { Err(String::from_utf8_lossy(&out.stderr).lines().next().unwrap_or("PowerShell failed").to_string()) }
}

/// A PowerShell script's output, or None if it could not run.
fn powershell_out(script: &str) -> Option<String> {
    use std::os::windows::process::CommandExt;
    let out = std::process::Command::new("powershell")
        .args(["-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass", "-Command", script])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .ok()?;
    Some(String::from_utf8_lossy(&out.stdout).into_owned())
}

/// Starts the installed copy (as the user, not as administrator).
pub fn launch(dir: &Path) {
    let _ = std::process::Command::new(dir.join(EXE)).current_dir(dir).spawn();
}

/// Removes Harvesta: shortcuts, the Settings > Apps entry, downloaded updates and, once this
/// exe has exited, the installed files and folder. `remove_data` also deletes the settings,
/// collection and logs. Harvesta must not be open (`app_running`): Uninstall asks to close it first.
pub fn uninstall(remove_data: bool, remove_task: bool) -> Result<(), String> {
    let (dir, _) = installed().ok_or("Harvesta is not installed")?;
    log_elevation("uninstall");
    // only a folder that is provably Harvesta's own (inside the test sandbox, in a test): never a parent folder or a stray path
    if !allowed(&dir) {
        return Err("a test sandbox only removes what is inside it, and the uninstaller only removes a folder that is provably Harvesta's own".into());
    }
    if app_running() {
        return Err("Harvesta is open. Close it first, then uninstall.".into());
    }
    // the sound card reset task needs administrator rights to delete: only when the user said Yes to Harvesta's own question first
    // (then one Windows prompt); otherwise the task stays (it can only restart the sound card) and nothing else changes
    if remove_task && db2_reset_installed() {
        let _ = run_elevated("--elevated-uninstall");
    }
    remove_shortcuts();
    reg::delete(reg::Root::User, uninstall_key());
    if uninstall_key() == UNINSTALL_KEY {
        reg::delete(reg::Root::User, &old_uninstall_key());
    }
    // a test sandbox leaves the real updates folder alone
    if let Some(updates) = std::env::var_os("LOCALAPPDATA").map(|b| PathBuf::from(b).join("Harvesta")).filter(|_| sandbox().is_none()) {
        let _ = std::fs::remove_dir_all(updates);
    }
    let base_dir = crate::datafolder::base();
    if remove_data && data_removal_allowed(sandbox().as_deref(), &crate::datafolder::new_dir(&base_dir)) && data_removal_allowed(sandbox().as_deref(), &crate::datafolder::legacy_dir(&base_dir)) {
        let base = base_dir;
        let _ = std::fs::remove_dir_all(crate::datafolder::new_dir(&base));
        // a leftover folder under the old name only if it is empty (it may hold files a move
        // could not take)
        let _ = std::fs::remove_dir(crate::datafolder::legacy_dir(&base));
    }
    // the installed files and the folder, once nothing holds them (this exe runs until the
    // uninstall window is closed)
    let script = std::env::temp_dir().join(format!("harvesta-remove-{}.cmd", std::process::id()));
    std::fs::write(&script, removal_script(&dir)).map_err(|e| format!("could not prepare the removal: {e}"))?;
    use std::os::windows::process::CommandExt;
    std::process::Command::new("cmd").arg("/c").arg(&script).current_dir(std::env::temp_dir()).creation_flags(CREATE_NO_WINDOW).spawn().map_err(|e| e.to_string())?;
    Ok(())
}

/// Another Harvesta is open (it holds the single-instance mutex, single.rs). This process
/// (Setup, the uninstaller) never takes that mutex, so any holder is another copy.
pub fn app_running() -> bool {
    crate::single::acquire_named(crate::single::MUTEX_NAME, std::time::Duration::ZERO, true, || false).is_none()
}

/// Asks the open Harvesta to close the way a normal quit does (it saves first) and waits up
/// to `wait` for it to be gone (HV-027).
pub fn close_app(wait: std::time::Duration) -> Result<(), String> {
    let t0 = std::time::Instant::now();
    let mut last_ask = None::<std::time::Instant>;
    while app_running() {
        if t0.elapsed() >= wait {
            return Err("Harvesta did not close (it may be asking whether to save, or a recording is running). Close it yourself, then uninstall again.".into());
        }
        // ask again now and then: its window may not have existed yet (still starting up)
        if last_ask.is_none_or(|t| t.elapsed() >= std::time::Duration::from_secs(3)) {
            crate::single::request_close_running();
            last_ask = Some(std::time::Instant::now());
        }
        std::thread::sleep(std::time::Duration::from_millis(200));
    }
    Ok(())
}

/// The batch file that removes the installed files once nothing holds them: it retries for up to
/// ten minutes, because the uninstaller (this very exe) keeps running until its window is closed
/// and Windows will not delete a running exe. Then the folder: all of it when it is Harvesta's
/// own ("...\Harvesta"), otherwise only if empty. The batch file deletes itself last.
fn removal_script(dir: &Path) -> String {
    let own = dir.file_name().is_some_and(|n| n.to_string_lossy().eq_ignore_ascii_case("Harvesta"));
    let (exe, old) = (dir.join(EXE), dir.join("harvesta.old.exe"));
    let flags = if own { "/s /q " } else { "/q " };
    // an install not yet renamed (1.1.1 and older) runs from the old exe name.exe: it is waited for and removed the same way
    let (lexe, lold) = (dir.join(old_exe()), dir.join(old_exe_aside()));
    let (exe, old, lexe, lold, dir) = (exe.display(), old.display(), lexe.display(), lold.display(), dir.display());
    format!(
        "@echo off\r\nfor /l %%i in (1,1,600) do if exist \"{exe}\" (del /f /q \"{exe}\" \"{old}\" >nul 2>&1 & ping -n 2 127.0.0.1 >nul)\r\nfor /l %%i in (1,1,600) do if exist \"{lexe}\" (del /f /q \"{lexe}\" \"{lold}\" >nul 2>&1 & ping -n 2 127.0.0.1 >nul)\r\ndel /f /q \"{old}\" \"{lold}\" >nul 2>&1\r\nrmdir {flags}\"{dir}\" >nul 2>&1\r\n(goto) 2>nul & del \"%~f0\"\r\n"
    )
}

/// HV-022: after an install or update, Setup removes every other copy of Harvesta so exactly
/// one remains: other install folders, loose copies of the exe (Desktop, Downloads, Documents,
/// old build folders), old Setup exes, stale shortcuts, other Settings > Apps entries and
/// leftover update downloads. The user gave a standing permission for this, so it does not ask;
/// the Done page lists what was removed. A file is deleted for good (never the Recycle Bin).
///
/// Never touched: the exe that is running or being installed, the music folders, Traktor's files,
/// and any project checkout (a folder with a Cargo.toml or .git above it, or a `target` folder).
/// A file counts as Harvesta by its contents (the product name inside the exe), not only its name.
pub mod old_copies {
    use super::{EXE, old_exe, old_exe_aside, powershell_out, reg, same_path};
    use crate::old_names as old;
    use std::io::Read;
    use std::path::{Path, PathBuf};

    /// What a clean-up did.
    #[derive(Default, Debug, Clone, PartialEq)]
    pub struct Report {
        /// Paths that were deleted.
        pub removed: Vec<String>,
        /// Paths that could not be deleted, with the reason.
        pub kept: Vec<String>,
    }

    impl Report {
        pub fn merge(&mut self, o: Report) {
            self.removed.extend(o.removed);
            self.kept.extend(o.kept);
        }
        /// One line per path, for the result file the administrator half writes: `R<path>` removed,
        /// `K<path>` kept.
        pub fn to_lines(&self) -> String {
            self.removed.iter().map(|p| format!("R{p}\n")).chain(self.kept.iter().map(|p| format!("K{p}\n"))).collect()
        }
        pub fn from_lines(text: &str) -> Report {
            let mut r = Report::default();
            for l in text.lines() {
                match l.split_at_checked(1) {
                    Some(("R", p)) => r.removed.push(p.to_string()),
                    Some(("K", p)) => r.kept.push(p.to_string()),
                    _ => {}
                }
            }
            r
        }
    }

    /// A place to look for loose copies.
    pub struct Root {
        pub path: PathBuf,
        /// How many folder levels to look at, this one included.
        pub depth: usize,
        /// Only go into sub-folders with "harvesta" in their name (Program Files).
        pub named_dirs_only: bool,
    }

    /// Everything one clean-up works from; tests build their own.
    pub struct Plan {
        pub roots: Vec<Root>,
        /// Exes that stay: the one just installed and the one running.
        pub keep: Vec<PathBuf>,
        /// Install folders other than the new one (as Settings > Apps named it, the default).
        pub other_dirs: Vec<PathBuf>,
        /// The folder of the copy that stays.
        pub keep_dir: PathBuf,
    }

    /// Paths no clean-up may touch.
    pub fn is_protected(p: &Path, keep: &[PathBuf]) -> bool {
        if keep.iter().any(|k| same_path(p, k)) {
            return true;
        }
        for c in p.components() {
            let c = c.as_os_str().to_string_lossy().to_ascii_lowercase();
            if c == "music" || c == ".claude" || c == "target" || c.starts_with("target-") || c.contains("traktor") || c.contains("native instruments") {
                return true;
            }
        }
        // a project checkout: a Cargo.toml or .git in a folder above
        p.ancestors().skip(1).take(8).any(|a| a.join("Cargo.toml").exists() || a.join(".git").exists())
    }

    
    /// A Windows program (an exe) with Harvesta's name inside it.
    pub fn is_harvesta_exe(p: &Path) -> bool {
        let name = p.file_name().map(|n| n.to_string_lossy().to_ascii_lowercase()).unwrap_or_default();
        if !name.ends_with(".exe") || (!name.contains("harvesta") && !name.contains("decks")) {
            return false;
        }
        // one more proof: the exe's own VERSIONINFO names the product (Setup and the app are one exe, so both carry it)
        if super::version_info_of(p).is_some_and(|v| v.product == super::PRODUCT_NAME || v.product == old::NAME) {
            return true;
        }
        let Ok(mut f) = std::fs::File::open(p) else { return false };
        match f.metadata() {
            Ok(m) if m.len() > 2 && m.len() < 400 << 20 => {}
            _ => return false,
        }
        let markers = old::markers();
        let (mut buf, mut tail, mut first) = (vec![0u8; 1 << 20], Vec::<u8>::new(), true);
        loop {
            let n = match f.read(&mut buf) {
                Ok(0) | Err(_) => return false,
                Ok(n) => n,
            };
            if first {
                if n < 2 || &buf[..2] != b"MZ" {
                    return false;
                }
                first = false;
            }
            // the end of the last block is searched again together with the start of this one
            tail.extend_from_slice(&buf[..n]);
            if markers.iter().any(|m| tail.windows(m.len()).any(|w| w == m.as_slice())) {
                return true;
            }
            let keep_from = tail.len().saturating_sub(32);
            tail.drain(..keep_from);
        }
    }

    #[cfg(windows)]
    fn is_reparse_point(p: &Path) -> bool {
        use std::os::windows::fs::MetadataExt;
        std::fs::symlink_metadata(p).map(|m| m.file_attributes() & 0x400 != 0).unwrap_or(true)
    }

    #[cfg(not(windows))]
    fn is_reparse_point(p: &Path) -> bool {
        std::fs::symlink_metadata(p).map(|m| m.file_type().is_symlink()).unwrap_or(true)
    }

    /// Harvesta exes below the roots that are not protected and not in the folder that stays.
    pub fn find_loose(plan: &Plan) -> Vec<PathBuf> {
        let (mut out, mut seen) = (Vec::new(), 0usize);
        for root in &plan.roots {
            walk(&root.path, root.depth, root.named_dirs_only, plan, &mut seen, &mut out);
        }
        out.sort();
        out.dedup();
        out
    }

    fn walk(dir: &Path, depth: usize, named_only: bool, plan: &Plan, seen: &mut usize, out: &mut Vec<PathBuf>) {
        let Ok(rd) = std::fs::read_dir(dir) else { return };
        for e in rd.flatten() {
            *seen += 1;
            if *seen > 60_000 {
                return;
            }
            let p = e.path();
            let Ok(t) = e.file_type() else { continue };
            if t.is_dir() {
                let named = p.file_name().is_some_and(|n| n.to_string_lossy().to_ascii_lowercase().contains("harvesta"));
                if depth > 1 && (named || !named_only) && !is_reparse_point(&p) && !is_protected(&p, &plan.keep) {
                    walk(&p, depth - 1, false, plan, seen, out);
                }
            } else if t.is_file() && !named_only && !is_protected(&p, &plan.keep) && !same_path(dir, &plan.keep_dir) && is_harvesta_exe(&p) {
                out.push(p);
            }
        }
    }

    /// Deletes one file for good; a failure goes into the report with its reason.
    fn delete(p: &Path, rep: &mut Report) -> bool {
        // HV-175: only what is provably Harvesta's own (and inside the test sandbox, in a test): never an arbitrary path
        delete_if(p, super::allowed(p), rep)
    }

    /// A Start menu or desktop shortcut named for Harvesta: never in a test sandbox (which makes none and must not touch the real ones).
    fn delete_shortcut(p: &Path, rep: &mut Report) -> bool {
        let name = p.file_name().map(|n| n.to_string_lossy().to_ascii_lowercase()).unwrap_or_default();
        delete_if(p, super::sandbox().is_none() && name.ends_with(".lnk") && name.contains("harvesta"), rep)
    }

    pub fn delete_if(p: &Path, ok: bool, rep: &mut Report) -> bool {
        if !ok {
            rep.kept.push(format!("{} (refused: not provably Harvesta's own, or outside the test sandbox)", p.display()));
            return false;
        }
        match std::fs::remove_file(p) {
            Ok(()) => {
                rep.removed.push(p.display().to_string());
                true
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => true,
            Err(e) => {
                let why = match e.raw_os_error() {
                    Some(32) => "it is open: close that copy of Harvesta".to_string(),
                    Some(5) => "access denied".to_string(),
                    _ => e.to_string(),
                };
                rep.kept.push(format!("{} ({why})", p.display()));
                false
            }
        }
    }

    /// An old install folder: the exe, the exe an update moved aside, and the folder if that
    /// leaves it empty.
    fn remove_install_dir(dir: &Path, plan: &Plan, rep: &mut Report) {
        // only a folder that is provably Harvesta's own (and inside the test sandbox, in a test)
        if !super::allowed(dir) {
            return;
        }
        if same_path(dir, &plan.keep_dir) || is_protected(dir, &plan.keep) {
            return;
        }
        for name in [EXE.to_string(), "harvesta.old.exe".to_string(), old_exe(), old_exe_aside()] {
            let f = dir.join(name);
            if f.is_file() {
                delete(&f, rep);
            }
        }
        let _ = std::fs::remove_dir(dir);
    }

    /// Deletes the install folders and loose copies the plan finds, and the folders they leave empty.
    pub fn remove_copies(plan: &Plan) -> Report {
        let mut rep = Report::default();
        for d in &plan.other_dirs {
            remove_install_dir(d, plan, &mut rep);
        }
        for f in find_loose(plan) {
            if delete(&f, &mut rep) {
                if let Some(dir) = f.parent().filter(|d| d.file_name().is_some_and(|n| n.to_string_lossy().to_ascii_lowercase().contains("harvesta"))) {
                    remove_install_dir(dir, plan, &mut rep);
                }
            }
        }
        rep
    }

    /// A shortcut is stale when it does not lead to the copy that stays (nor into a protected
    /// place such as a project checkout).
    pub fn shortcut_is_stale(target: &str, keep: &[PathBuf]) -> bool {
        let t = Path::new(target.trim());
        target.trim().is_empty() || (!keep.iter().any(|k| same_path(t, k)) && !is_protected(t, keep))
    }

    /// Start menu and desktop shortcuts named for Harvesta that lead somewhere else.
    pub fn remove_stale_shortcuts(keep: &[PathBuf], machine_wide: bool, user: bool, rep: &mut Report) {
        let mut folders = Vec::new();
        if machine_wide {
            folders.extend(["CommonPrograms", "CommonDesktopDirectory"]);
        }
        if user {
            folders.extend(["Programs", "Desktop"]);
        }
        if folders.is_empty() {
            return;
        }
        let list = folders.iter().map(|f| format!("'{f}'")).collect::<Vec<_>>().join(",");
        let script = format!(
            "$w = New-Object -ComObject WScript.Shell; foreach ($f in {list}) {{ $d = [Environment]::GetFolderPath($f); if ($d) {{ \
             Get-ChildItem -LiteralPath $d -Filter '*.lnk' -Recurse -ErrorAction SilentlyContinue | Where-Object {{ $_.Name -like '*Harvesta*' }} | \
             ForEach-Object {{ '' + $_.FullName + '|' + $w.CreateShortcut($_.FullName).TargetPath }} }} }}"
        );
        let Some(text) = powershell_out(&script) else { return };
        for line in text.lines() {
            let Some((lnk, target)) = line.rsplit_once('|') else { continue };
            if shortcut_is_stale(target, keep) {
                delete_shortcut(Path::new(lnk), rep);
            }
        }
    }

    /// Settings > Apps entries for Harvesta other than `keep_name`: the install folder each names
    /// goes, and the entry.
    pub fn purge_uninstall_entries(root: reg::Root, base: &str, keep_name: Option<&str>, plan: &Plan, rep: &mut Report) {
        for sub in reg::subkeys(root, base) {
            if keep_name.is_some_and(|k| k.eq_ignore_ascii_case(&sub)) {
                continue;
            }
            // a test sandbox looks only at its fake old entry, never at the real Settings > Apps entries
            if super::sandbox().is_some() && !sub.eq_ignore_ascii_case("Harvesta-fakeold") {
                continue;
            }
            let key = format!(r"{base}\{sub}");
            let name = reg::get(root, &key, "DisplayName").unwrap_or_default();
            if !name.to_ascii_lowercase().starts_with("harvesta") {
                continue;
            }
            if let Some(loc) = reg::get(root, &key, "InstallLocation").filter(|l| !l.trim().is_empty()) {
                remove_install_dir(Path::new(&loc), plan, rep);
            }
            reg::delete(root, &key);
            rep.removed.push(format!("Settings > Apps entry: {name}"));
        }
    }

    const UNINSTALL: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall";
    const UNINSTALL_32: &str = r"Software\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall";

    fn env_dir(name: &str) -> Option<PathBuf> {
        std::env::var_os(name).map(PathBuf::from).filter(|p| p.is_dir())
    }

    /// The plan for this machine. `elevated`: the administrator half looks only in the
    /// machine-wide places; the user half looks everywhere (and finishes what was still locked).
    pub fn plan_for(new_dir: &Path, elevated: bool, other_dirs: Vec<PathBuf>) -> Plan {
        plan_for_in(super::sandbox().as_deref(), new_dir, elevated, other_dirs)
    }

    /// `plan_for` with the test sandbox given: its roots are inside the sandbox and nowhere else.
    pub fn plan_for_in(sandbox: Option<&Path>, new_dir: &Path, elevated: bool, other_dirs: Vec<PathBuf>) -> Plan {
        plan_with_pf(sandbox, &super::program_files_in(sandbox), new_dir, elevated, other_dirs)
    }

    /// `plan_for_in` with the Program Files folders given too (HV-270: the old-copy lookup looks in the folders it was told about, so a test
    /// that gives a fake Program Files never sees the machine's real one; production passes exactly what `plan_for_in` always used).
    pub fn plan_with_pf(sandbox: Option<&Path>, program_files: &[PathBuf], new_dir: &Path, elevated: bool, other_dirs: Vec<PathBuf>) -> Plan {
        let mut keep = vec![new_dir.join(EXE)];
        if let Ok(me) = std::env::current_exe() {
            keep.push(me);
        }
        let mut roots = Vec::new();
        for p in program_files.iter().cloned() {
            if p.is_dir() {
                roots.push(Root { path: p, depth: 2, named_dirs_only: true });
            }
        }
        if !elevated && sandbox.is_none() {
            if let Some(p) = env_dir("LOCALAPPDATA") {
                roots.push(Root { path: p.join("Programs"), depth: 2, named_dirs_only: true });
            }
            let mut homes = Vec::new();
            homes.extend(env_dir("USERPROFILE"));
            homes.extend(env_dir("OneDrive"));
            for h in homes {
                for sub in ["Desktop", "Downloads", "Documents"] {
                    roots.push(Root { path: h.join(sub), depth: 3, named_dirs_only: false });
                }
            }
        }
        Plan { roots, keep, other_dirs, keep_dir: new_dir.to_path_buf() }
    }

    /// The whole clean-up after an install into `new_dir`. `registered`: the folder Settings > Apps
    /// named before this install, if any.
    pub fn clean_up(new_dir: &Path, registered: Option<&Path>, elevated: bool) -> Report {
        let mut other: Vec<PathBuf> = registered.into_iter().map(Path::to_path_buf).collect();
        other.push(super::machine_dir());
        let plan = plan_for(new_dir, elevated, other);
        let mut rep = remove_copies(&plan);
        if super::sandbox().is_none() {
            remove_stale_shortcuts(&plan.keep, true, !elevated, &mut rep);
        }
        // entries under another name; our own key is rewritten by the install
        for base in [UNINSTALL, UNINSTALL_32] {
            if elevated {
                purge_uninstall_entries(reg::Root::Machine, base, None, &plan, &mut rep);
            } else {
                purge_uninstall_entries(reg::Root::User, base, (base == UNINSTALL).then_some("Harvesta"), &plan, &mut rep);
            }
        }
        if !elevated && super::sandbox().is_none() {
            crate::update::clear_downloads();
        }
        rep
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        fn temp(tag: &str) -> PathBuf {
            let d = std::env::temp_dir().join(format!("hv_oldcopies_{tag}_{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&d);
            std::fs::create_dir_all(&d).unwrap();
            d
        }

        /// A file that looks like a Harvesta exe (or not).
        fn fake_exe(p: &Path, harvesta: bool) {
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            let mut b = b"MZ\x90\0".to_vec();
            b.extend(vec![0u8; 3000]);
            b.extend(if harvesta { &b"...Harvesta PRO..."[..] } else { &b"...something else..."[..] });
            std::fs::write(p, b).unwrap();
        }

        fn plan(root: &Path, keep_dir: &Path) -> Plan {
            Plan { roots: vec![Root { path: root.to_path_buf(), depth: 3, named_dirs_only: false }], keep: vec![keep_dir.join(EXE)], other_dirs: vec![], keep_dir: keep_dir.to_path_buf() }
        }

        #[test]
        fn harvesta_is_recognised_by_content_and_name() {
            let d = temp("ident");
            fake_exe(&d.join("harvesta.exe"), true);
            fake_exe(&d.join("Harvesta-PRO-Setup-v0.3.exe"), true);
            fake_exe(&d.join("harvesta_other.exe"), false);
            fake_exe(&d.join("notes.exe"), true);
            std::fs::write(d.join("harvesta_notes.exe"), "Harvesta PRO but not a program").unwrap();
            assert!(is_harvesta_exe(&d.join("harvesta.exe")));
            assert!(is_harvesta_exe(&d.join("Harvesta-PRO-Setup-v0.3.exe")));
            assert!(!is_harvesta_exe(&d.join("harvesta_other.exe")), "no product name inside");
            assert!(!is_harvesta_exe(&d.join("notes.exe")), "not named for Harvesta");
            assert!(!is_harvesta_exe(&d.join("harvesta_notes.exe")), "not a program (no MZ)");
            let _ = std::fs::remove_dir_all(&d);
        }

        #[test]
        fn the_marker_is_found_across_a_read_boundary() {
            let d = temp("boundary");
            let p = d.join("harvesta_big.exe");
            let mut b = b"MZ".to_vec();
            b.extend(vec![0u8; (1 << 20) - 8]);
            b.extend(b"Harvesta PRO");
            b.extend(vec![0u8; 100]);
            std::fs::write(&p, b).unwrap();
            assert!(is_harvesta_exe(&p));
            let _ = std::fs::remove_dir_all(&d);
        }

        #[test]
        fn old_copies_go_and_the_new_one_music_and_projects_stay() {
            let root = temp("sweep");
            let keep_dir = root.join("Programs").join("Harvesta");
            fake_exe(&keep_dir.join(EXE), true);
            // loose copies and old setups
            fake_exe(&root.join("Desktop").join("harvesta.exe"), true);
            fake_exe(&root.join("Downloads").join("Harvesta-PRO-Setup-v0.3.exe"), true);
            fake_exe(&root.join("Downloads").join("old builds").join("harvesta (1).exe"), true);
            // another install folder
            fake_exe(&root.join("Other").join("Harvesta").join(EXE), true);
            fake_exe(&root.join("Other").join("Harvesta").join("harvesta.old.exe"), true);
            // must stay
            fake_exe(&root.join("Music").join("harvesta.exe"), true);
            fake_exe(&root.join("Traktor Pro 4").join("harvesta.exe"), true);
            fake_exe(&root.join("Documents").join("harvesta_unrelated.exe"), false);
            let dev = root.join("Documents").join("harvesta-dev");
            std::fs::create_dir_all(&dev).unwrap();
            std::fs::write(dev.join("Cargo.toml"), "[package]").unwrap();
            fake_exe(&dev.join("out").join("harvesta.exe"), true);
            fake_exe(&root.join("Documents").join("proj").join("target").join("release").join("harvesta.exe"), true);
            let mut p = plan(&root, &keep_dir);
            p.other_dirs = vec![root.join("Other").join("Harvesta")];
            let rep = remove_copies(&p);
            assert!(keep_dir.join(EXE).exists(), "the new copy stays");
            assert!(!root.join("Desktop").join("harvesta.exe").exists());
            assert!(!root.join("Downloads").join("Harvesta-PRO-Setup-v0.3.exe").exists());
            assert!(!root.join("Downloads").join("old builds").join("harvesta (1).exe").exists());
            assert!(!root.join("Other").join("Harvesta").exists(), "the old install folder is gone entirely");
            assert!(root.join("Music").join("harvesta.exe").exists(), "music folders are never touched");
            assert!(root.join("Traktor Pro 4").join("harvesta.exe").exists(), "Traktor's folder is never touched");
            assert!(root.join("Documents").join("harvesta_unrelated.exe").exists());
            assert!(dev.join("out").join("harvesta.exe").exists(), "a project checkout stays");
            assert!(root.join("Documents").join("proj").join("target").join("release").join("harvesta.exe").exists(), "build outputs stay");
            assert!(rep.removed.len() >= 5 && rep.kept.is_empty(), "{rep:?}");
            let _ = std::fs::remove_dir_all(&root);
        }

        #[test]
        fn the_running_exe_is_never_deleted() {
            let root = temp("running");
            let keep_dir = root.join("New");
            let running = root.join("Downloads").join("Harvesta-PRO-Setup-v0.4.exe");
            fake_exe(&running, true);
            fake_exe(&root.join("Downloads").join("Harvesta-PRO-Setup-v0.3.exe"), true);
            let mut p = plan(&root, &keep_dir);
            p.keep.push(running.clone());
            remove_copies(&p);
            assert!(running.exists());
            assert!(!root.join("Downloads").join("Harvesta-PRO-Setup-v0.3.exe").exists());
            let _ = std::fs::remove_dir_all(&root);
        }

        #[cfg(windows)]
        #[test]
        fn a_copy_that_is_open_is_reported_not_forced() {
            use std::os::windows::fs::OpenOptionsExt;
            let root = temp("busy");
            let busy = root.join("Desktop").join("harvesta.exe");
            fake_exe(&busy, true);
            let _held = std::fs::OpenOptions::new().read(true).share_mode(1).open(&busy).unwrap();
            let rep = remove_copies(&plan(&root, &root.join("New")));
            assert!(busy.exists());
            assert_eq!(rep.removed.len(), 0);
            assert!(rep.kept.len() == 1 && rep.kept[0].contains("open"), "{rep:?}");
            drop(_held);
            let _ = std::fs::remove_dir_all(&root);
        }

        #[test]
        fn shortcuts_to_the_kept_copy_or_a_project_stay() {
            let keep = vec![PathBuf::from(r"C:\Program Files\Harvesta\harvesta.exe")];
            assert!(!shortcut_is_stale(r"c:\program files\harvesta\HARVESTA.exe", &keep));
            assert!(shortcut_is_stale(r"C:\Users\x\Desktop\harvesta.exe", &keep));
            assert!(shortcut_is_stale(r"D:\Apps\Harvesta\harvesta.exe", &keep));
            assert!(shortcut_is_stale("", &keep), "a shortcut with no target");
            assert!(!shortcut_is_stale(r"C:\Dev\app\target\release\harvesta.exe", &keep), "build output");
        }

        #[test]
        fn other_apps_entries_go_and_ours_stays() {
            let base = format!(r"Software\HarvestaPROTest\Uninstall{}", std::process::id());
            let root = temp("reg");
            let old_dir = root.join("OldHarvesta");
            fake_exe(&old_dir.join(EXE), true);
            let r = reg::Root::User;
            for (sub, name, loc) in [("HarvestaPRO", "Harvesta PRO", old_dir.to_string_lossy().into_owned()), ("HarvestaPRO_old", "Harvesta PRO", old_dir.to_string_lossy().into_owned()), ("Other", "Other App", String::new())] {
                let k = format!(r"{base}\{sub}");
                assert!(reg::set(r, &k, "DisplayName", name));
                reg::set(r, &k, "InstallLocation", &loc);
            }
            let p = Plan { roots: vec![], keep: vec![root.join("New").join(EXE)], other_dirs: vec![], keep_dir: root.join("New") };
            let mut rep = Report::default();
            purge_uninstall_entries(r, &base, Some("HarvestaPRO"), &p, &mut rep);
            let subs = reg::subkeys(r, &base);
            assert!(subs.iter().any(|s| s == "HarvestaPRO"), "our own entry stays");
            assert!(subs.iter().any(|s| s == "Other"));
            assert!(!subs.iter().any(|s| s == "HarvestaPRO_old"), "the extra Harvesta entry goes");
            assert!(!old_dir.exists(), "and the folder it named");
            reg::delete(r, &base);
            reg::delete(r, r"Software\HarvestaPROTest");
            let _ = std::fs::remove_dir_all(&root);
        }

        #[test]
        fn a_report_survives_the_result_file() {
            let r = Report { removed: vec![r"C:\a b\x.exe".into()], kept: vec![r"C:\y.exe (access denied)".into()] };
            assert_eq!(Report::from_lines(&r.to_lines()), r);
        }
    }
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

/// Small registry helpers (Win32 registry API).
pub mod reg {
    use super::wide;
    use windows_sys::Win32::System::Registry::*;

    #[derive(Clone, Copy)]
    pub enum Root {
        User,
        Machine,
    }

    fn root(r: Root) -> HKEY {
        match r {
            Root::User => HKEY_CURRENT_USER,
            Root::Machine => HKEY_LOCAL_MACHINE,
        }
    }

    fn set_raw(r: Root, key: &str, name: &str, kind: REG_VALUE_TYPE, data: &[u8]) -> bool {
        let (k, n) = (wide(key), wide(name));
        // SAFETY: the strings and data outlive the calls; the key handle is closed.
        unsafe {
            let mut h: HKEY = std::ptr::null_mut();
            if RegCreateKeyExW(root(r), k.as_ptr(), 0, std::ptr::null(), REG_OPTION_NON_VOLATILE, KEY_WRITE, std::ptr::null(), &mut h, std::ptr::null_mut()) != 0 {
                return false;
            }
            let ok = RegSetValueExW(h, n.as_ptr(), 0, kind, data.as_ptr(), data.len() as u32) == 0;
            RegCloseKey(h);
            ok
        }
    }

    pub fn set(r: Root, key: &str, name: &str, value: &str) -> bool {
        let bytes: Vec<u8> = wide(value).iter().flat_map(|c| c.to_le_bytes()).collect();
        set_raw(r, key, name, REG_SZ, &bytes)
    }

    pub fn set_dword(r: Root, key: &str, name: &str, value: u32) -> bool {
        set_raw(r, key, name, REG_DWORD, &value.to_le_bytes())
    }

    /// A text value.
    pub fn get(r: Root, key: &str, name: &str) -> Option<String> {
        let (k, n) = (wide(key), wide(name));
        let mut buf = vec![0u16; 1024];
        let mut len = (buf.len() * 2) as u32;
        // SAFETY: the buffer's size in bytes is passed with it.
        let err = unsafe { RegGetValueW(root(r), k.as_ptr(), n.as_ptr(), RRF_RT_REG_SZ, std::ptr::null_mut(), buf.as_mut_ptr().cast(), &mut len) };
        if err != 0 {
            return None;
        }
        let n = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
        Some(String::from_utf16_lossy(&buf[..n]))
    }

    /// The names of a key's subkeys.
    pub fn subkeys(r: Root, key: &str) -> Vec<String> {
        let k = wide(key);
        let mut out = Vec::new();
        // SAFETY: the handle is opened, enumerated with a sized buffer and closed.
        unsafe {
            let mut h: HKEY = std::ptr::null_mut();
            if RegOpenKeyExW(root(r), k.as_ptr(), 0, KEY_READ, &mut h) != 0 {
                return out;
            }
            for i in 0.. {
                let mut buf = [0u16; 256];
                let mut len = buf.len() as u32;
                if RegEnumKeyExW(h, i, buf.as_mut_ptr(), &mut len, std::ptr::null(), std::ptr::null_mut(), std::ptr::null_mut(), std::ptr::null_mut()) != 0 {
                    break;
                }
                out.push(String::from_utf16_lossy(&buf[..len as usize]));
            }
            RegCloseKey(h);
        }
        out
    }

    pub fn delete(r: Root, key: &str) {
        let k = wide(key);
        // SAFETY: plain call with a valid string.
        unsafe {
            RegDeleteTreeW(root(r), k.as_ptr());
            // RegDeleteTreeW empties the key; the key itself goes with RegDeleteKeyW
            RegDeleteKeyW(root(r), k.as_ptr());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn setup_from_the_installed_copy_does_not_swap_it_with_itself() {
        // the running installed exe is its own source: swapping would move it away and copy from nothing
        let target = Path::new(r"C:\Users\x\AppData\Local\Programs\Harvesta\harvesta.exe");
        assert!(!needs_swap(target, target), "same file: nothing to swap");
        assert!(!needs_swap(Path::new(r"C:\Users\x\AppData\Local\Programs\Harvesta\HARVESTA.EXE"), target), "same file, other case");
        assert!(needs_swap(Path::new(r"C:\Users\x\Downloads\harvesta-setup.exe"), target), "a copy from elsewhere is swapped in");
    }

    #[test]
    fn a_task_that_is_not_there_is_said_not_started() {
        assert_eq!(run_task_and_wait(r"\Harvesta PRO\No such task").as_deref(), Ok("not started"));
    }

    /// Makes a task of the user's own for a moment (`cargo test -- --ignored`).
    #[test]
    #[ignore]
    fn a_task_is_waited_for_and_its_result_read() {
        use std::os::windows::process::CommandExt;
        let task = format!(r"\HarvestaTest\exit7-{}", std::process::id());
        let made = std::process::Command::new("schtasks")
            .args(["/create", "/tn", &task, "/tr", "cmd /c ping -n 3 127.0.0.1 >nul & exit 7", "/sc", "once", "/st", "23:59", "/f"])
            .creation_flags(CREATE_NO_WINDOW)
            .status()
            .unwrap();
        assert!(made.success());
        let said = run_task_and_wait(&task);
        let _ = std::process::Command::new("schtasks").args(["/delete", "/tn", &task, "/f"]).creation_flags(CREATE_NO_WINDOW).status();
        assert_eq!(said.as_deref(), Ok("7"));
    }

    fn run_script(script: &Path) -> std::process::Child {
        use std::os::windows::process::CommandExt;
        std::process::Command::new("cmd").arg("/c").arg(script).creation_flags(CREATE_NO_WINDOW).spawn().unwrap()
    }

    #[test]
    fn removal_leaves_no_folder_behind() {
        let base = std::env::temp_dir().join(format!("hv_uninstall_{}", std::process::id()));
        let dir = base.join("Harvesta");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join(EXE), "x").unwrap();
        std::fs::write(dir.join("harvesta.old.exe"), "y").unwrap();
        std::fs::write(dir.join("left over.txt"), "z").unwrap();
        let script = base.join("remove.cmd");
        std::fs::write(&script, removal_script(&dir)).unwrap();
        assert!(run_script(&script).wait().unwrap().success());
        assert!(!dir.exists(), "the Harvesta folder is gone completely");
        assert!(!script.exists(), "the batch file removes itself");
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn removal_waits_for_a_running_exe() {
        use std::os::windows::fs::OpenOptionsExt;
        let base = std::env::temp_dir().join(format!("hv_uninstall_wait_{}", std::process::id()));
        let dir = base.join("Harvesta");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join(EXE), "x").unwrap();
        // a running exe cannot be deleted: hold it open without delete sharing for a while
        let held = std::fs::OpenOptions::new().read(true).share_mode(1).open(dir.join(EXE)).unwrap();
        let script = base.join("remove.cmd");
        std::fs::write(&script, removal_script(&dir)).unwrap();
        let mut child = run_script(&script);
        std::thread::sleep(std::time::Duration::from_millis(2500));
        assert!(dir.join(EXE).exists(), "still there while the exe is in use");
        drop(held);
        assert!(child.wait().unwrap().success());
        assert!(!dir.exists(), "gone once the exe is let go");
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn a_folder_not_named_harvesta_is_removed_only_if_empty() {
        assert!(removal_script(Path::new(r"D:\Apps\Mine")).contains("rmdir /q \"D:\\Apps\\Mine\""));
        assert!(removal_script(Path::new(r"C:\Program Files\Harvesta")).contains("rmdir /s /q \"C:\\Program Files\\Harvesta\""));
    }

    #[test]
    fn sids_are_checked() {
        assert!(valid_sid("S-1-5-21-123-456-789-1001"));
        assert!(!valid_sid("S-1-5-21 & del x"));
        assert!(!valid_sid("Administrators"));
    }

    #[test]
    fn registry_round_trip() {
        let key = r"Software\HarvestaPROTest";
        assert!(reg::set(reg::Root::User, key, "Name", "Harvesta PRO"));
        assert!(reg::set_dword(reg::Root::User, key, "Size", 42));
        assert_eq!(reg::get(reg::Root::User, key, "Name").as_deref(), Some("Harvesta PRO"));
        assert!(reg::subkeys(reg::Root::User, "Software").iter().any(|k| k == "HarvestaPROTest"));
        reg::delete(reg::Root::User, key);
        assert_eq!(reg::get(reg::Root::User, key, "Name"), None);
    }

    #[test]
    fn the_db2_reset_task_runs_only_pnputil_on_the_db2() {
        let x = db2_reset_task_xml("S-1-5-21-1-2-3-1001");
        assert!(x.contains(r"<Command>C:\Windows\System32\pnputil.exe</Command>"));
        assert!(x.contains(r#"<Arguments>/restart-device /deviceid "USB\VID_0A4A&amp;PID_FFD2"</Arguments>"#));
        assert!(x.contains("<UserId>S-1-5-18</UserId>"), "runs as SYSTEM");
        assert!(x.contains("(A;;GRGX;;;S-1-5-21-1-2-3-1001)"), "the user may read and run it, not change it");
        assert!(!x.contains("harvesta.exe"), "nothing from Harvesta's user-writable folder runs elevated");
        assert!(!x.contains("<Triggers>"), "only on demand");
    }

    #[test]
    fn paths_are_quoted_without_escaping_the_quote() {
        assert_eq!(quoted(Path::new(r"C:\Program Files\Harvesta")), r#""C:\Program Files\Harvesta""#);
        assert_eq!(quoted(Path::new(r"D:\Apps\Harvesta\")), r#""D:\Apps\Harvesta""#);
        assert_eq!(quoted(Path::new(r"E:\")), r#""E:\\""#);
    }

    #[test]
    fn paths_compare_without_case_or_trailing_slash() {
        assert!(same_path(Path::new(r"C:\Program Files\Harvesta\"), Path::new(r"c:\program files\harvesta")));
        assert!(!same_path(Path::new(r"C:\Harvesta"), Path::new(r"C:\Program Files\Harvesta")));
    }
}

#[cfg(test)]
mod peruser_tests {
    use super::*;

    #[test]
    fn the_default_folder_is_the_users_own_and_needs_no_admin() {
        let d = user_dir();
        assert!(d.to_string_lossy().to_ascii_lowercase().contains("programs"), "{}", d.display());
        assert!(d.ends_with("Harvesta"));
        if std::env::var_os("LOCALAPPDATA").is_some() {
            assert!(!needs_admin(&d), "{}", d.display());
        }
    }

    #[test]
    fn program_files_needs_admin_and_nothing_else_does() {
        assert!(needs_admin(Path::new(DEFAULT_DIR)));
        assert!(needs_admin(Path::new(r"c:\program files\harvesta\")));
        assert!(!needs_admin(Path::new(r"C:\Users\Someone\AppData\Local\Programs\Harvesta")));
        assert!(!needs_admin(Path::new(r"D:\Apps\Harvesta")));
        // a folder that only starts with the same letters is not inside Program Files
        assert!(!is_inside(Path::new(r"C:\Program Files Extra\Harvesta"), &[PathBuf::from(r"C:\Program Files")]));
        assert!(is_inside(Path::new(r"C:\Program Files\Harvesta"), &[PathBuf::from(r"C:\Program Files\")]));
    }

    #[test]
    fn a_per_user_install_copies_the_exe_and_asks_for_nothing() {
        let d = std::env::temp_dir().join(format!("hv175_peruser_{}", std::process::id())).join("Programs").join("Harvesta");
        let _ = std::fs::remove_dir_all(d.parent().unwrap().parent().unwrap());
        install_per_user(&d).unwrap();
        assert!(d.join(EXE).is_file());
        // a second install (an update) moves the first aside and puts the new one in place
        install_per_user(&d).unwrap();
        assert!(d.join(EXE).is_file());
        let _ = std::fs::remove_dir_all(d.parent().unwrap().parent().unwrap());
    }

    #[test]
    fn a_copy_outside_program_files_never_needs_the_permission_prompt() {
        let base = std::env::temp_dir().join(format!("hv175_old_{}", std::process::id()));
        let old = base.join("Old").join("Harvesta");
        std::fs::create_dir_all(&old).unwrap();
        std::fs::write(old.join(EXE), b"MZ").unwrap();
        let new = base.join("New").join("Harvesta");
        let found = old_copies_needing_admin(&new, Some(&old));
        assert!(!found.iter().any(|p| p.starts_with(&old)), "{found:?}");
        let _ = std::fs::remove_dir_all(&base);
    }

    /// A file that looks like a Harvesta exe (the content the ownership check looks for).
    fn fake_exe_at(p: &Path) {
        let mut b = b"MZ\x90\0".to_vec();
        b.extend(vec![0u8; 3000]);
        b.extend(b"...Harvesta PRO...");
        std::fs::write(p, b).unwrap();
    }

    fn fake_old_install(tag: &str) -> (PathBuf, PathBuf, PathBuf) {
        let base = std::env::temp_dir().join(format!("hv175_move_{tag}_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let old = base.join("fake-pf").join("Harvesta");
        std::fs::create_dir_all(&old).unwrap();
        let mut b = b"MZ\x90\0".to_vec();
        b.extend(vec![0u8; 3000]);
        b.extend(b"...Harvesta PRO...");
        std::fs::write(old.join(EXE), b).unwrap();
        (base.clone(), old, base.join("Programs").join("Harvesta"))
    }

    #[test]
    fn a_move_finds_the_old_copy_in_program_files_and_asks_once() {
        let (base, old, new) = fake_old_install("find");
        let pf = [base.join("fake-pf")];
        let found = old_copies_needing_admin_in(&new, Some(&old), &pf, &old);
        assert_eq!(found, vec![old.join(EXE)], "the registered and the default folder are the same copy: one entry, so one prompt");
        // nothing in Program Files: no prompt at all
        // (HV-270: the lookup now looks only in the Program Files it is given, so "nothing in Program Files" is an empty fake one)
        let empty_pf = [base.join("empty-pf")];
        std::fs::create_dir_all(&empty_pf[0]).unwrap();
        let none = old_copies_needing_admin_in(&new, Some(&base.join("elsewhere")), &empty_pf, &base.join("empty-pf").join("Nothing"));
        assert!(none.is_empty(), "{none:?}");
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn a_kept_old_copy_is_offered_again_on_the_next_setup_and_never_removed_silently() {
        // case G: the prompt was declined, the new copy is installed and registered; the old copy is still there
        let (base, old, new) = fake_old_install("again");
        std::fs::create_dir_all(&new).unwrap();
        std::fs::write(new.join(EXE), b"MZ").unwrap();
        let pf = [base.join("fake-pf")];
        // the second Setup: Settings > Apps now names the NEW folder; the old copy is found by the per-machine default
        let found = old_copies_needing_admin_in(&new, Some(&new), &pf, &old);
        assert_eq!(found, vec![old.join(EXE)], "the old copy is offered for removal again (one prompt), never removed without it");
        assert!(old.join(EXE).is_file(), "finding it removes nothing");
        // the user-level half of the clean-up (no prompt) leaves a copy in Program Files alone
        let mut plan = old_copies::plan_for(&new, false, vec![]);
        plan.roots = vec![old_copies::Root { path: base.join("Programs"), depth: 2, named_dirs_only: true }];
        old_copies::remove_copies(&plan);
        assert!(old.join(EXE).is_file());
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn the_move_removes_the_old_copy_and_keeps_the_data_beside_it() {
        let (base, old, new) = fake_old_install("data");
        // data a user could have kept next to the exe, and the new copy
        fake_exe_at(&old.join("harvesta.old.exe"));
        std::fs::create_dir_all(&new).unwrap();
        std::fs::write(new.join(EXE), b"MZ").unwrap();
        let data = base.join("Documents").join("Harvesta");
        std::fs::create_dir_all(&data).unwrap();
        std::fs::write(data.join("settings.txt"), b"kept").unwrap();
        let mut plan = old_copies::plan_for(&new, true, vec![old.clone()]);
        plan.roots = vec![old_copies::Root { path: base.join("fake-pf"), depth: 2, named_dirs_only: true }];
        let rep = old_copies::remove_copies(&plan);
        assert!(!old.join(EXE).exists() && !old.exists(), "the old copy and its folder go: {rep:?}");
        assert!(new.join(EXE).is_file(), "the new copy stays");
        assert_eq!(std::fs::read(data.join("settings.txt")).unwrap(), b"kept", "data is never touched");
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn an_old_copy_that_is_still_running_is_kept_and_said_so() {
        use std::os::windows::fs::OpenOptionsExt;
        let (base, old, new) = fake_old_install("running");
        // the old exe is open: Windows will not delete it
        let held = std::fs::OpenOptions::new().read(true).share_mode(1).open(old.join(EXE)).unwrap();
        // HV-270: the places looked in are the fake Program Files only (plan_for alone would also list the machine's real Program Files)
        let mut plan = old_copies::plan_for(&new, true, vec![old.clone()]);
        plan.roots = vec![old_copies::Root { path: base.join("fake-pf"), depth: 2, named_dirs_only: true }];
        let rep = old_copies::remove_copies(&plan);
        drop(held);
        assert!(old.join(EXE).exists(), "a running copy is not removed");
        assert!(rep.kept.iter().any(|k| k.contains("it is open")), "{rep:?}");
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn a_test_sandbox_never_reaches_outside_itself() {
        let src = include_str!("install.rs");
        for t in ["HARVESTA_TEST_SANDBOX", "Harvesta-test", "Harvesta-fakeold", "a test sandbox only removes what is inside it"] {
            assert!(src.contains(t), "{t}");
        }
        // honoured in a test build only: it goes through env_override, which a final build ignores
        assert!(src.contains(r#"env_override("HARVESTA_TEST_SANDBOX")"#));
    }

    fn args(v: &[&str]) -> Vec<String> {
        v.iter().map(|s| s.to_string()).collect()
    }

    const SID: &str = "S-1-5-21-1111111111-2222222222-3333333333-1001";

    #[test]
    fn each_elevated_flag_routes_to_its_own_arm_and_only_that_arm() {
        assert_eq!(elevated_arm(&args(&["harvesta.exe", "--elevated-db2", SID, r"C:\t\r.txt"])), Some(Elevated::Db2));
        assert_eq!(elevated_arm(&args(&["x", "--elevated-install", r"C:\d", SID, r"C:\t\r.txt"])), Some(Elevated::Install));
        assert_eq!(elevated_arm(&args(&["x", "--elevated-cleanup", r"C:\d", r"C:\t\r.txt"])), Some(Elevated::Cleanup));
        assert_eq!(elevated_arm(&args(&["x", "--elevated-uninstall"])), Some(Elevated::Uninstall));
        // an ordinary start, the setup, the uninstaller and a near miss are none of them
        for a in [vec!["x"], vec!["x", "--setup"], vec!["x", "--uninstall"], vec!["x", "--elevated"], vec!["x", "--elevated-db"], vec!["x", "--elevated-db22"], vec!["x", "elevated-db2"]] {
            assert_eq!(elevated_arm(&args(&a)), None, "{a:?}");
        }
        // the flag decides, wherever it stands in the list
        assert_eq!(elevated_arm(&args(&["--elevated-db2"])), Some(Elevated::Db2));
    }

    #[test]
    fn the_db2_arm_with_missing_arguments_or_a_bad_user_id_creates_nothing() {
        let ran = std::cell::Cell::new(0);
        let run = |_: &[String]| {
            ran.set(ran.get() + 1);
            true
        };
        assert_eq!(elevated_db2_with(&args(&["x", "--elevated-db2"]), &run), 2, "no user id and no result file");
        assert_eq!(elevated_db2_with(&args(&["x", "--elevated-db2", SID]), &run), 2, "no result file");
        let result = scratch("hv175-bad-sid", "txt");
        assert_eq!(elevated_db2_with(&args(&["x", "--elevated-db2", "not-a-sid; calc", result.to_str().unwrap()]), &run), 1);
        assert!(std::fs::read_to_string(&result).unwrap().contains("invalid user id"));
        let _ = std::fs::remove_file(&result);
        assert_eq!(ran.get(), 0, "schtasks was never called");
    }

    #[test]
    fn the_db2_arm_builds_the_exact_task_and_schtasks_command_without_creating_one() {
        let seen = std::cell::RefCell::new(Vec::<(Vec<String>, String)>::new());
        let run = |a: &[String]| {
            // the XML file the command names, read while it still exists (UTF-16 with a byte order mark)
            let bytes = std::fs::read(&a[4]).unwrap();
            assert_eq!(&bytes[..2], &[0xFF, 0xFE]);
            let units: Vec<u16> = bytes[2..].chunks(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
            seen.borrow_mut().push((a.to_vec(), String::from_utf16(&units).unwrap()));
            true
        };
        let result = scratch("hv175-ok", "txt");
        assert_eq!(elevated_db2_with(&args(&["x", "--elevated-db2", SID, result.to_str().unwrap()]), &run), 0);
        let seen = seen.into_inner();
        assert_eq!(seen.len(), 1, "one schtasks call");
        let (a, xml) = &seen[0];
        assert_eq!(&a[..4], &["/create".to_string(), "/tn".to_string(), DB2_RESET_TASK.to_string(), "/xml".to_string()]);
        assert_eq!(a[5], "/f");
        assert_eq!(a.len(), 6);
        // the task: runs as SYSTEM, only Windows' pnputil, only the DB2's hardware id, this user may run it and not change it
        assert!(xml.contains("<UserId>S-1-5-18</UserId>"));
        assert!(xml.contains(&format!("(A;;GRGX;;;{SID})")), "{xml}");
        assert!(xml.contains(r"<Command>C:\Windows\System32\pnputil.exe</Command>"));
        assert!(xml.contains("/restart-device /deviceid") && xml.contains("USB\\VID_0A4A&amp;PID_FFD2"));
        assert!(!xml.to_ascii_lowercase().contains("harvesta.exe"), "nothing of Harvesta's own runs with administrator rights");
        assert!(!std::path::Path::new(&a[4]).exists(), "the XML file is removed afterwards");
        // a failed schtasks says so in the result file and exits 1
        let fail = |_: &[String]| false;
        assert_eq!(elevated_db2_with(&args(&["x", "--elevated-db2", SID, result.to_str().unwrap()]), &fail), 1);
        assert!(std::fs::read_to_string(&result).unwrap().contains("could not create"));
        let _ = std::fs::remove_file(&result);
    }

    #[test]
    fn setting_up_the_reset_asks_windows_for_exactly_the_db2_arm_and_reports_its_answer() {
        let asked = std::cell::RefCell::new(Vec::<String>::new());
        // exit code 0: set up
        let ok = |p: &str| {
            asked.borrow_mut().push(p.to_string());
            Ok(0)
        };
        assert!(setup_db2_reset_with(Some(SID.into()), &ok).is_ok());
        let asked = asked.into_inner();
        assert_eq!(asked.len(), 1, "one permission prompt");
        let parts: Vec<String> = std::iter::once("harvesta.exe".to_string()).chain(asked[0].split(' ').map(str::to_string)).collect();
        assert_eq!(elevated_arm(&parts), Some(Elevated::Db2), "{}", asked[0]);
        assert!(asked[0].starts_with(&format!("--elevated-db2 {SID} \"")) && asked[0].ends_with(".txt\""), "{}", asked[0]);
        // the half failed and left its reason in the result file: that reason is what the user is told
        let fail = |p: &str| {
            let file = p.rsplit(' ').next().unwrap().trim_matches('"');
            std::fs::write(file, "could not create the Xone:DB2 reset task").unwrap();
            Ok(1)
        };
        assert_eq!(setup_db2_reset_with(Some(SID.into()), &fail).unwrap_err(), "could not create the Xone:DB2 reset task");
        // failed without a reason: a plain sentence
        assert_eq!(setup_db2_reset_with(Some(SID.into()), &|_: &str| Ok(1)).unwrap_err(), "the reset could not be set up");
        // the prompt answered No, or Windows could not be asked: its own words come through, and nothing else runs
        assert_eq!(setup_db2_reset_with(Some(SID.into()), &|_: &str| Err("Windows' permission prompt was answered No, so nothing was installed.".into())).unwrap_err(), "Windows' permission prompt was answered No, so nothing was installed.");
        assert!(setup_db2_reset_with(None, &|_: &str| panic!("Windows is not asked without a user id")).is_err());
    }

    fn sandbox_dir(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("hv175_sb_{tag}_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(d.join("fake-pf").join("Harvesta")).unwrap();
        d
    }

    #[test]
    fn with_a_sandbox_every_resolver_stays_inside_it() {
        let sb = sandbox_dir("resolve");
        let sbs = Some(sb.as_path());
        assert!(is_inside(&user_dir_in(sbs), &[sb.clone()]));
        assert!(is_inside(&machine_dir_in(sbs), &[sb.clone()]));
        assert!(program_files_in(sbs).iter().all(|p| is_inside(p, &[sb.clone()])), "no real Program Files in the list");
        assert_eq!(uninstall_key_in(sbs), UNINSTALL_KEY_TEST);
        assert_ne!(uninstall_key_in(sbs), UNINSTALL_KEY, "never the real Settings > Apps entry");
        assert_eq!(uninstall_key_in(None), UNINSTALL_KEY);
        for elevated in [true, false] {
            let plan = old_copies::plan_for_in(sbs, &user_dir_in(sbs), elevated, vec![]);
            assert!(!plan.roots.is_empty() || !elevated);
            assert!(plan.roots.iter().all(|r| is_inside(&r.path, &[sb.clone()])), "every place looked in is inside the sandbox: {:?}", plan.roots.iter().map(|r| &r.path).collect::<Vec<_>>());
        }
        // the old-copy search sees only the sandbox's fake Program Files, never the real one
        let found = old_copies_needing_admin_in(&user_dir_in(sbs), None, &program_files_in(sbs), &machine_dir_in(sbs));
        assert!(found.iter().all(|f| is_inside(f, &[sb.clone()])), "{found:?}");
        let _ = std::fs::remove_dir_all(&sb);
    }

    #[test]
    fn a_sandbox_refuses_every_path_outside_it_even_a_harvesta_folder() {
        let sb = sandbox_dir("may");
        let inside = sb.join("fake-pf").join("Harvesta");
        fake_exe_at(&inside.join(EXE));
        assert!(may_touch(Some(&sb), &inside.join(EXE), &[]));
        assert!(may_touch(Some(&sb), &inside, &[]));
        // the real Program Files copy, a parent of the sandbox and the real Start menu are all outside
        for outside in [r"C:\Program Files\Harvesta", r"C:\Program Files\Harvesta\harvesta.exe", r"C:\Users", r"C:\", r"C:\Windows\System32"] {
            assert!(!may_touch(Some(&sb), Path::new(outside), &[PathBuf::from(r"C:\Program Files\Harvesta")]), "{outside}");
        }
        assert!(!may_touch(Some(&sb), sb.parent().unwrap(), &[]), "the sandbox's parent folder");
        // a path that only looks like the sandbox (same start) is outside
        let sneaky = PathBuf::from(format!("{}-other", sb.display()));
        assert!(!may_touch(Some(&sb), &sneaky, &[]));
        let _ = std::fs::remove_dir_all(&sb);
    }

    #[test]
    fn without_a_sandbox_only_what_is_provably_harvestas_own_may_be_touched() {
        let base = std::env::temp_dir().join(format!("hv175_own_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let ours = base.join("Apps").join("Harvesta");
        let theirs = base.join("Apps").join("Other");
        std::fs::create_dir_all(&ours).unwrap();
        std::fs::create_dir_all(&theirs).unwrap();
        fake_exe_at(&ours.join(EXE));
        std::fs::write(theirs.join("other.exe"), b"MZ something else").unwrap();
        std::fs::write(ours.join("notes.txt"), b"data").unwrap();
        let known = [ours.clone()];
        assert!(may_touch(None, &ours, &known), "the folder the Apps key names");
        assert!(may_touch(None, &ours.join(EXE), &known));
        assert!(!may_touch(None, ours.parent().unwrap(), &known), "never the parent of the install folder");
        assert!(!may_touch(None, &base, &known), "never a folder above it");
        assert!(!may_touch(None, &theirs, &known), "another program's folder");
        assert!(!may_touch(None, &theirs.join("other.exe"), &known));
        assert!(!may_touch(None, &ours.join("notes.txt"), &known), "a file that is not Harvesta's exe, even beside it");
        assert!(!may_touch(None, Path::new(r"C:\"), &known) && !may_touch(None, Path::new(r"C:\Program Files"), &known) && !may_touch(None, Path::new(r"C:\Windows"), &known));
        // a folder nobody recorded is Harvesta's own only if it holds a Harvesta exe (an old copy found loose)
        let loose = base.join("Downloads").join("Harvesta-old");
        std::fs::create_dir_all(&loose).unwrap();
        assert!(!may_touch(None, &loose, &known));
        fake_exe_at(&loose.join(EXE));
        assert!(may_touch(None, &loose, &known));
        // a path a command line named but that is not any of the above is refused by the clean-up itself
        let mut rep = old_copies::Report::default();
        assert!(!old_copies::delete_if(&theirs.join("other.exe"), may_touch(None, &theirs.join("other.exe"), &known), &mut rep));
        assert!(theirs.join("other.exe").exists() && rep.kept.iter().any(|k| k.contains("refused")), "{rep:?}");
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn the_elevated_halves_get_the_sandbox_on_their_command_line_and_refuse_a_folder_outside_it() {
        let sb = sandbox_dir("elev");
        assert_eq!(with_sandbox("--elevated-cleanup \"D:\\a\"", Some(&sb)), format!("--elevated-cleanup \"D:\\a\" --sandbox \"{}\"", sb.display()));
        assert_eq!(with_sandbox("--elevated-db2 S-1-5-21-1", None), "--elevated-db2 S-1-5-21-1");
        // read back by the elevated process: only a test build honours it
        let a = args(&["x", "--elevated-cleanup", r"D:\a", "--sandbox", sb.to_str().unwrap()]);
        assert_eq!(sandbox_from_args(&a, true), Some(sb.clone()));
        assert_eq!(sandbox_from_args(&a, false), None, "a final build ignores it");
        assert_eq!(sandbox_from_args(&args(&["x", "--sandbox"]), true), None);
        // the folder the half is given must be inside the sandbox
        assert!(confine_dir(Some(&sb), &sb.join("Programs").join("Harvesta")).is_ok());
        assert!(confine_dir(Some(&sb), Path::new(r"C:\Program Files\Harvesta")).unwrap_err().contains("outside the test sandbox"));
        assert!(confine_dir(Some(&sb), Path::new(r"C:\")).is_err());
        assert!(confine_dir(None, Path::new(r"C:\Program Files\Harvesta")).is_ok(), "no sandbox: no confinement of the argument (the deletes are guarded one by one)");
        // the flags of the all-users install reach the half, which reads them
        let params = format!("--elevated-install {} {SID} \"r.txt\" --remove-old --db2", quoted(&sb));
        let split = args(&params.split(' ').collect::<Vec<_>>());
        assert!(split.iter().any(|a| a == "--remove-old") && split.iter().any(|a| a == "--db2"));
        let _ = std::fs::remove_dir_all(&sb);
    }

    #[test]
    fn the_setup_plan_lists_every_path_and_key_and_in_a_sandbox_none_outside_it() {
        let sb = sandbox_dir("plan");
        let old = sb.join("fake-pf").join("Harvesta");
        fake_exe_at(&old.join(EXE));
        let lines = setup_plan_lines(Some(&sb), Some(&old), true, Some(Path::new(r"C:\Users\x\AppData\Local")));
        let text = lines.join("\n");
        assert!(lines[0].starts_with("MODE") && lines[0].contains("test sandbox"), "{text}");
        assert!(text.contains("Harvesta-test") && !text.contains(r"Uninstall\HarvestaPRO (") && text.contains("fakeold"));
        assert!(text.contains("NONE  no Start menu or desktop shortcuts") && text.contains("the updates folder is untouched"));
        assert!(text.contains("ASK   remove the old copy") && text.contains("Windows' permission prompt only after a Yes"));
        assert!(text.contains("ASK   set up the sound card reset task") && text.contains("No by default"));
        assert!(text.contains("nothing above is done by --setup-plan"));
        // every line that writes or deletes a path names one inside the sandbox
        for l in lines.iter().filter(|l| l.starts_with("WRITE folder") || l.starts_with("WRITE file") || l.starts_with("DELETE (only after Yes) C")) {
            assert!(l.contains(sb.to_str().unwrap()), "{l}");
        }
        assert!(!text.contains(r"C:\Program Files"), "the real Program Files is not in a sandbox plan: {text}");
        // outside a sandbox the plan says so and names the guard
        let real = setup_plan_lines(None, None, false, Some(Path::new(r"C:\Users\x\AppData\Local"))).join("\n");
        assert!(real.starts_with("MODE  NO sandbox") && real.contains("never a parent folder") && real.contains("no sound card reset question"));
        let _ = std::fs::remove_dir_all(&sb);
    }

    #[test]
    fn the_uninstall_plan_lists_what_it_would_delete_and_in_a_sandbox_nothing_outside_it() {
        let sb = sandbox_dir("unplan");
        let dir = sb.join("Programs").join("Harvesta");
        let data_in = sb.join("data").join("Harvesta");
        let lines = uninstall_plan_lines(Some(&sb), Some(&dir), true, true, Some(Path::new(r"C:\Users\x\AppData\Local")), &data_in).join("\n");
        assert!(lines.contains("Harvesta-test") && lines.contains("no Start menu or desktop shortcuts") && lines.contains("the updates folder is untouched"), "{lines}");
        assert!(lines.contains("ASK   remove the sound card reset task") && lines.contains("No is the default"));
        assert!(lines.contains("the data folder") && lines.contains("only if ticked"));
        assert!(lines.contains(dir.join(EXE).to_str().unwrap()) && lines.contains("nothing above is done by --uninstall-plan"));
        assert!(!lines.contains(r"C:\Program Files"), "{lines}");
        // a data folder outside the sandbox is left alone, even if the box is ticked
        let out = uninstall_plan_lines(Some(&sb), Some(&dir), true, false, None, Path::new(r"C:\HvTest\hv175-data")).join("\n");
        assert!(out.contains("(outside the test sandbox: not deleted, even if the box is ticked)") && out.contains("no sound card reset task"), "{out}");
        assert!(!out.lines().any(|l| l.starts_with("DELETE") && l.contains("data folder")), "no data delete line for a folder outside the sandbox: {out}");
        // the rule itself: outside a sandbox always; inside one only for a folder inside it; a look-alike name is outside
        assert!(data_removal_allowed(None, Path::new(r"C:\Users\x\AppData\Roaming\Harvesta")));
        assert!(data_removal_allowed(Some(&sb), &sb.join("data").join("Harvesta")));
        assert!(!data_removal_allowed(Some(&sb), Path::new(r"C:\HvTest\hv175-data\Harvesta")));
        assert!(!data_removal_allowed(Some(&sb), Path::new(&format!("{}-copy\\Harvesta", sb.display()))));
        // a folder that is not the sandbox's own: refused, nothing deleted
        let bad = uninstall_plan_lines(Some(&sb), Some(Path::new(r"C:\Program Files\Harvesta")), false, false, None, &data_in).join("\n");
        assert!(bad.contains("REFUSED") && !bad.contains("DELETE"), "{bad}");
        // nothing installed: nothing to do
        assert!(uninstall_plan_lines(Some(&sb), None, false, false, None, &data_in).join("\n").contains("nothing to uninstall"));
        let _ = std::fs::remove_dir_all(&sb);
    }

    #[test]
    fn the_setup_plan_always_lists_the_fake_program_files_scan_even_when_the_folder_is_missing() {
        let sb = std::env::temp_dir().join(format!("hv175_noexist_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&sb);
        std::fs::create_dir_all(&sb).unwrap();
        // fake-pf does not exist: the READ line is still there, says so, and no other place is scanned instead
        let text = setup_plan_lines(Some(&sb), None, false, None).join("\n");
        let fake = sb.join("fake-pf");
        assert!(text.contains(&format!("READ  look for old copies in {} (2 levels, folders named harvesta) (folder does not exist: nothing to scan)", fake.display())), "{text}");
        assert_eq!(text.matches("look for old copies in").count(), 1, "one place, never a fallback to the real Program Files: {text}");
        assert!(!text.contains(r"C:\Program Files"));
        // and when it exists the line has no such remark
        std::fs::create_dir_all(&fake).unwrap();
        let text = setup_plan_lines(Some(&sb), None, false, None).join("\n");
        assert!(text.contains("look for old copies in") && !text.contains("does not exist"), "{text}");
        let _ = std::fs::remove_dir_all(&sb);
    }

    #[test]
    fn the_uninstall_plan_lists_no_music_or_library_path_and_the_data_box_is_off_and_plain() {
        let sb = sandbox_dir("nomusic");
        let dir = sb.join("Programs").join("Harvesta");
        let data = sb.join("data").join("Harvesta");
        let music = crate::library::user_music_folder();
        let lines = uninstall_plan_lines(Some(&sb), Some(&dir), true, true, None, &data);
        for l in &lines {
            let low = l.to_lowercase();
            assert!(!low.contains(&music.to_string_lossy().to_lowercase()) || music.as_os_str().is_empty(), "{l}");
            if l.starts_with("WRITE") || l.starts_with("DELETE") {
                // the path part of the line (the sentence in brackets after it may say what is never deleted)
                let path_part = low.split(" (").next().unwrap_or("");
                assert!(!path_part.contains("\\music") && !path_part.contains("recordings") && !path_part.contains("stems"), "a deleting line names a music, recordings or stems path: {l}");
            }
        }
        // the data box: off, and it says in plain words what it deletes and what it never touches
        assert!(consent::DATA_REMOVE_YES.contains("settings") && consent::DATA_REMOVE_YES.contains("Track Collection") && consent::DATA_REMOVE_YES.contains("loops"));
        for t in ["Left off, they stay", "Harvesta's own data folder", "music files", "never touched"] {
            assert!(consent::DATA_REMOVE_NOTE.contains(t), "{t}");
        }
        let _ = std::fs::remove_dir_all(&sb);
    }

    #[test]
    fn the_exe_carries_a_version_resource_and_the_reader_reads_one_back() {
        // the build puts it in: product, company, description, the version of Cargo.toml (build.rs)
        let b = include_str!("../build.rs");
        for t in ["1 VERSIONINFO", "VALUE \\\"ProductName\\\", \\\"Harvesta\\\"", "VALUE \\\"CompanyName\\\", \\\"Harvesta\\\"", "VALUE \\\"FileDescription\\\"", "CARGO_PKG_VERSION", "VALUE \\\"ProductVersion\\\", \\\"{ver}\\\""] {
            assert!(b.contains(t), "build.rs lacks {t}");
        }
        assert_eq!(PRODUCT_NAME, "Harvesta");
        // the reader reads a real resource back (a Windows program that has one), and None where there is none
        let cmd = Path::new(r"C:\Windows\System32\cmd.exe");
        if cmd.is_file() {
            let v = version_info_of(cmd).expect("cmd.exe has version info");
            assert!(!v.product.is_empty() && !v.company.is_empty() && !v.version.is_empty(), "{v:?}");
        }
        let none = std::env::temp_dir().join(format!("hv175_nover_{}.exe", std::process::id()));
        std::fs::write(&none, b"MZ nothing").unwrap();
        assert!(version_info_of(&none).is_none());
        let _ = std::fs::remove_file(&none);
    }

    #[test]
    fn both_copies_notes_say_the_same_plain_thing_everywhere() {
        assert_eq!(consent::TWO_COPIES_NOTE, "An older Harvesta is still in Program Files; you can remove it later in Preferences.");
        assert!(consent::TWO_COPIES_CHECK.starts_with("An older Harvesta is still installed in Program Files"));
        let note = crate::pregig::old_copy_item(&[PathBuf::from(r"C:\Program Files\Harvesta\harvesta.exe")]).expect("an old copy gives a NOTE");
        assert_eq!(note.level, crate::pregig::Level::Note);
        assert!(note.detail.contains(consent::TWO_COPIES_CHECK) && note.detail.contains(r"C:\Program Files\Harvesta"), "{}", note.detail);
        assert!(note.fixable.is_none(), "never offered by Fix it for me: the removal asks first, in Preferences");
        assert!(crate::pregig::old_copy_item(&[]).is_none());
        // the Done page and Preferences use the same words
        let setup = include_str!("setup.rs");
        assert!(setup.matches("install::consent::TWO_COPIES_NOTE").count() >= 2);
        assert!(include_str!("ui_oldcopy.rs").contains("consent::TWO_COPIES_CHECK"));
    }

    #[test]
    fn no_and_closing_the_window_run_no_administrator_step_and_only_a_yes_does() {
        use consent::*;
        // not answered (the window was closed), No, and nothing offered: no step
        assert_eq!(steps(true, None, true, None), Steps::default());
        assert_eq!(steps(true, Some(false), true, Some(false)), Steps::default());
        assert_eq!(steps(false, Some(true), false, Some(true)), Steps::default(), "a Yes to something that was not offered does nothing");
        // Yes leads to exactly that step
        assert_eq!(steps(true, Some(true), true, Some(false)), Steps { remove_old_copy: true, reset_task: false });
        assert_eq!(steps(true, Some(false), true, Some(true)), Steps { remove_old_copy: false, reset_task: true });
        assert!(!yes(None) && !yes(Some(false)) && yes(Some(true)));
    }

    #[test]
    fn the_questions_say_what_happens_in_plain_words_and_no_is_safe() {
        use consent::*;
        assert!(OLD_COPY_TITLE.ends_with('?') && DB2_SETUP_TITLE.ends_with('?'));
        let body = old_copy_body(&[PathBuf::from(r"C:\Program Files\Harvesta\harvesta.exe")]);
        for t in [r"C:\Program Files\Harvesta", "Windows' permission", "only if you say Yes", "If you say No it stays, both copies work", "asks again next time"] {
            assert!(body.contains(t), "{t}: {body}");
        }
        for t in ["restarts the mixer's sound card driver", "only that device", "Windows asks for permission once", "If you say No, nothing is set up and everything else works"] {
            assert!(DB2_SETUP_BODY.to_lowercase().contains(&t.to_lowercase()), "{t}");
        }
        assert!(OLD_COPY_YES.starts_with("Yes") && DB2_SETUP_YES.starts_with("Yes") && DB2_REMOVE_YES.contains("Windows asks for permission once") && NO == "No");
        assert!(DB2_REMOVE_NOTE.contains("stays"));
        // no brand or hardware name in what a user reads (HV-148)
        for t in [OLD_COPY_TITLE, OLD_COPY_YES, DB2_SETUP_TITLE, DB2_SETUP_BODY, DB2_SETUP_YES, DB2_REMOVE_YES, DB2_REMOVE_NOTE] {
            for n in ["DB2", "Xone", "Allen"] {
                assert!(!t.contains(n), "{t}");
            }
        }
    }

    #[test]
    fn the_manifest_runs_as_the_invoking_user_and_never_asks_for_admin() {
        let m = include_str!("../assets/harvesta.manifest");
        assert!(m.contains(r#"level="asInvoker""#));
        assert!(!m.contains("requireAdministrator") && !m.contains("highestAvailable"));
        let b = include_str!("../build.rs");
        assert!(b.contains("harvesta.manifest") && b.contains("1 24 "), "build.rs must put the manifest into the exe");
    }

    #[test]
    fn the_elevation_log_gets_a_line_that_says_whether_the_process_is_elevated() {
        log_elevation("test stage");
        let text = std::fs::read_to_string(std::env::temp_dir().join("harvesta-elevation.log")).unwrap_or_default();
        assert!(text.lines().any(|l| l.contains("test stage: elevated=")), "{text}");
        let last = text.lines().rev().find(|l| l.contains("test stage")).unwrap_or("");
        assert!(!last.contains("elevated=yes"), "the test run is not elevated");
        assert!(last.contains("TokenElevation=0") && last.contains("integrity=medium"), "the line records the token: {last}");
    }

    #[test]
    fn the_admin_prompts_are_plain_and_name_no_hardware() {
        let setup = include_str!("setup.rs");
        for t in ["Windows asks for permission once", "for your Windows user. Windows does not ask for permission", "if you say No, the old copy stays and both work"] {
            assert!(setup.contains(t), "{t}");
        }
        let ui = include_str!("ui_devices.rs");
        assert!(ui.contains("Windows asks for permission once to set it up. Harvesta works without it."));
    }

    /// HV-187: the new and the old Setup file names make a setup; no app exe name does.
    #[test]
    fn setup_mode_follows_both_file_names_and_nothing_else() {
        for n in ["Harvesta-Setup-v1.1", "Harvesta-PRO-Setup-v1.0.2", "harvesta-setup-v1.1.0-splash.1", "Harvesta-Setup-v1.1 (1)"] {
            assert!(super::is_setup_name(n), "{n}");
        }
        for n in ["harvesta", "harvesta_pro", "harvesta_pro.old", "Harvesta-v1.1", "Harvesta-PRO-v1.2.0-heat.7", "Harvesta"] {
            assert!(!super::is_setup_name(n), "{n}");
        }
    }

    /// HV-187: what release.ps1 publishes (the release title, the tag message, the Setup asset name, what it prints) has no PRO in it.
    #[test]
    fn release_script_publishes_nothing_that_says_pro() {
        let s = include_str!("../../tools/release.ps1");
        for (n, line) in s.lines().enumerate() {
            let l = line.trim_start();
            if l.starts_with('#') {
                continue;
            }
            let words: Vec<&str> = l.split(|c: char| !c.is_ascii_alphanumeric()).collect();
            assert!(!words.contains(&"PRO"), "release.ps1:{} still says PRO: {l}", n + 1);
        }
        let names = include_str!("../../tools/release-manifest.ps1");
        assert!(names.contains(r#"function Get-HvSetupName([string]$Tag) { "Harvesta-Setup-$Tag.exe" }"#));
        assert!(!names.lines().filter(|l| !l.trim_start().starts_with('#')).any(|l| l.split(|c: char| !c.is_ascii_alphanumeric()).any(|w| w == "PRO")), "release-manifest.ps1 says PRO");
    }

    // ---- HV-257: Start fresh (settings moved to a dated backup folder, never deleted) -----------------------------------------------

    /// A temp data folder holding settings, a collection and other things that must stay; returns it and the settings names present.
    fn fresh_data(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("hv257_{tag}_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(d.join("Analysis")).unwrap();
        std::fs::create_dir_all(d.join("Backup")).unwrap();
        std::fs::create_dir_all(d.join("Rigs")).unwrap();
        for (i, n) in SETTINGS_FILES.iter().enumerate() {
            std::fs::write(d.join(n), format!("settings file {n} #{i}")).unwrap();
        }
        for n in ["collection.txt", "collection.txt.bak", "keyboard.txt", "handover.txt", "Analysis\\a.bin", "Backup\\c.bak", "Rigs\\r.txt"] {
            std::fs::write(d.join(n), format!("keep {n}")).unwrap();
        }
        d
    }

    fn file_list(d: &Path) -> Vec<(String, Vec<u8>)> {
        fn walk(base: &Path, dir: &Path, out: &mut Vec<(String, Vec<u8>)>) {
            for e in std::fs::read_dir(dir).unwrap().flatten() {
                let p = e.path();
                if p.is_dir() {
                    walk(base, &p, out);
                } else {
                    out.push((p.strip_prefix(base).unwrap().to_string_lossy().replace('\\', "/"), std::fs::read(&p).unwrap()));
                }
            }
        }
        let mut v = Vec::new();
        walk(d, d, &mut v);
        v.sort();
        v
    }

    #[test]
    fn start_fresh_moves_exactly_the_settings_files_keeps_everything_else_and_deletes_nothing() {
        let d = fresh_data("move");
        assert!(settings_found(&d));
        let before = file_list(&d);
        let m = backup_settings(&d, "2026-11-27-2210").unwrap();
        assert_eq!(m.folder, d.join("settings-backup-2026-11-27-2210"));
        assert_eq!(m.files.len(), SETTINGS_FILES.len());
        // the moved files: originals gone, identical bytes in the backup folder
        for n in SETTINGS_FILES {
            assert!(!d.join(n).exists(), "{n} is still in the data folder");
            assert_eq!(std::fs::read(m.folder.join(n)).unwrap(), before.iter().find(|(p, _)| p == n).unwrap().1, "{n} bytes");
        }
        // everything that is not a settings file is untouched, and no byte of anything was lost
        for (p, bytes) in before.iter().filter(|(p, _)| !SETTINGS_FILES.contains(&p.as_str())) {
            assert_eq!(&std::fs::read(d.join(p)).unwrap(), bytes, "{p} changed");
        }
        let after = file_list(&d);
        assert_eq!(after.len(), before.len(), "no file was created or deleted, only moved");
        assert!(!settings_found(&d), "no settings.txt and no first-run.txt left: the next start is a first start");
        // and then the guide opens by itself (firstrun::start_rule: no settings file, no marker)
        assert_eq!(crate::firstrun::start_rule(settings_found(&d), None), crate::firstrun::Start::Open);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn start_fresh_with_nothing_to_move_does_nothing_and_a_taken_name_gets_a_number() {
        let d = std::env::temp_dir().join(format!("hv257_none_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(d.join("collection.txt"), "keep").unwrap();
        assert!(!settings_found(&d));
        assert_eq!(backup_settings(&d, "x").unwrap(), Moved::default());
        assert_eq!(std::fs::read_dir(&d).unwrap().count(), 1, "no backup folder was made for nothing");
        // the same minute twice: -2, never overwritten or merged
        std::fs::write(d.join("settings.txt"), "one").unwrap();
        let a = backup_settings(&d, "2026-11-27-2210").unwrap();
        std::fs::write(d.join("settings.txt"), "two").unwrap();
        let b = backup_settings(&d, "2026-11-27-2210").unwrap();
        assert_eq!(a.folder, d.join("settings-backup-2026-11-27-2210"));
        assert_eq!(b.folder, d.join("settings-backup-2026-11-27-2210-2"));
        assert_eq!(std::fs::read_to_string(a.folder.join("settings.txt")).unwrap(), "one");
        assert_eq!(std::fs::read_to_string(b.folder.join("settings.txt")).unwrap(), "two");
        let _ = std::fs::remove_dir_all(&d);
    }

    /// A file another program holds open cannot be renamed: the move stops, what was moved goes back, nothing is lost or left half way.
    #[cfg(windows)]
    #[test]
    fn start_fresh_stops_and_puts_everything_back_when_one_file_is_locked() {
        use std::os::windows::fs::OpenOptionsExt;
        let d = fresh_data("lock");
        let before = file_list(&d);
        // browser.txt is held open without sharing (the files before it in the list were already moved when it fails)
        let _held = std::fs::OpenOptions::new().read(true).share_mode(0).open(d.join("browser.txt")).unwrap();
        let err = backup_settings(&d, "2026-11-27-2210").unwrap_err();
        assert!(err.contains("browser.txt") && err.contains("Nothing was changed"), "{err}");
        drop(_held);
        assert_eq!(file_list(&d), before, "every file is exactly where it was, with the same bytes");
        assert!(!d.join("settings-backup-2026-11-27-2210").exists(), "the empty backup folder is removed again");
        let _ = std::fs::remove_dir_all(&d);
    }

    // ---- HV-270: the install tests do not depend on the machine's real Settings > Apps entry or real Program Files ------------------

    /// A stale the old key key (or a live install) on the machine changes nothing in a unit test: the key a test build reads is its own,
    /// `installed()` is None, and the old-copy lookup looks only in the Program Files folders it is given.
    #[test]
    fn a_unit_test_ignores_the_real_settings_apps_entry_and_the_real_program_files() {
        assert_eq!(uninstall_key(), UNINSTALL_KEY_UNITTEST);
        assert_ne!(uninstall_key(), UNINSTALL_KEY, "never the real entry");
        // whatever the real key holds on this machine (nothing, a stale entry or a live install), the test build does not see it
        let real = reg::get(reg::Root::User, UNINSTALL_KEY, "InstallLocation");
        assert!(installed().is_none(), "installed() read something although the test key does not exist (the real key holds {real:?})");
        // the old-copy lookup uses the Program Files it is given: a fake one with a copy in it finds that copy and no other
        let (base, old, new) = fake_old_install("hv270");
        let pf = [base.join("fake-pf")];
        let found = old_copies_needing_admin_in(&new, None, &pf, &base.join("fake-pf").join("Nothing"));
        assert_eq!(found, vec![old.join(EXE)], "only the copy in the given Program Files: {found:?}");
        // and the plan behind it lists exactly the given folders
        let plan = old_copies::plan_with_pf(None, &pf, &new, true, vec![]);
        assert_eq!(plan.roots.iter().map(|r| r.path.clone()).collect::<Vec<_>>(), pf.to_vec(), "no real Program Files in the plan");
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn the_backup_folder_name_and_the_start_fresh_wording_and_plan() {
        assert_eq!(backup_stamp((2026, 11, 7, 9, 5, 59)), "2026-11-07-0905");
        assert!(consent::FRESH_YES.starts_with("Start fresh") && consent::FRESH_KEEP == "Keep my settings");
        assert!(consent::FRESH_LINE.contains("nothing is deleted") && consent::FRESH_BODY.contains("deletes nothing") && consent::FRESH_BODY.contains("keyboard and controller mappings"));
        assert!(!consent::FRESH_BODY.contains("PRO") && !consent::FRESH_TITLE.contains("PRO"));
        assert!(consent::fresh_done_note(Path::new(r"C:\d\settings-backup-x")).contains("settings-backup-x"));
        let text = setup_plan_lines(None, None, false, None).join("\n");
        assert!(text.contains("MOVE  (only after Start fresh, never delete)") || text.contains("no Start fresh question"), "{text}");
    }
}
