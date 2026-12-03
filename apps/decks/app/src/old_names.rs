//! Old names, used only to find and migrate existing installs (1.1.1 and older called themselves by another
//! name). Nothing here is shown to the user, and nothing the app creates carries these names: they are only
//! looked for (a running old copy, an old exe, shortcut, Settings > Apps entry, scheduled task, folder).
//! Every other file of the program is free of them; this is the one place.

pub const NAME: &str = "Harvesta PRO";
pub const EXE: &str = "harvesta_pro.exe";
pub const EXE_ASIDE: &str = "harvesta_pro.old.exe";
pub const SHORTCUT: &str = "Harvesta PRO.lnk";
pub const UNINSTALL_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall\HarvestaPRO";
pub const DB2_RESET_TASK: &str = r"\Harvesta PRO\Reset Xone DB2";
pub const RECORDINGS_FOLDER: &str = "Harvesta PRO Recordings";
pub const RIG_PROFILE_HEAD: &str = "# Harvesta PRO rig profile 1";
pub const WINDOW_TITLE_START: &str = "Harvesta PRO v";
pub const DEMO_ARTIST: &str = "Harvesta PRO demo";
pub const RECORDING_ARTIST: &str = "Harvesta PRO recording";

/// What an old copy carries inside its program file: its product name (plain and as UTF-16) and its exe name.
pub fn markers() -> Vec<Vec<u8>> {
    let utf16: Vec<u8> = NAME.encode_utf16().flat_map(|c| c.to_le_bytes()).collect();
    vec![NAME.as_bytes().to_vec(), EXE.trim_end_matches(".exe").as_bytes().to_vec(), utf16]
}
