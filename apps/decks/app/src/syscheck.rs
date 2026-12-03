//! The setup wizard's System check: what this computer has and what Harvesta needs, for any
//! computer and any hardware (HV-085): the sound devices and controllers found are listed as
//! information, never expected. A rig's own needs (the Xone:DB2's driver ...) are the pre-gig
//! check's (pregig.rs).

use std::path::Path;

use crate::install::reg::{self, Root};

/// How a check came out.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Level {
    Ok,
    /// Nothing to do; worth knowing.
    Info,
    /// Harvesta installs and runs, but something should be sorted out.
    Warn,
    /// Installing cannot go on.
    Block,
}

#[derive(Clone, Debug)]
pub struct Check {
    pub level: Level,
    pub title: &'static str,
    pub detail: String,
    /// A button: its text and the page it opens.
    pub link: Option<(&'static str, &'static str)>,
}

fn check(level: Level, title: &'static str, detail: impl Into<String>) -> Check {
    Check { level, title, detail: detail.into(), link: None }
}

/// Allen & Heath's USB vendor id (the Xone:DB2).
/// The Xone:DB2's USB id, as Windows lists it on the laptop: USB\VID_0A4A&PID_FFD2 (5 Nov 2026;
/// the System check had Allen & Heath's 0x22F0, which the DB2 does not use).
pub const DB2_VID: u16 = 0x0A4A;
pub const DB2_PID: u16 = 0xFFD2;
/// Allen & Heath's Xone:DB2 page (the Windows driver is in its downloads).
pub const DB2_DRIVER_PAGE: &str = "https://www.allen-heath.com/hardware/legacy-products/xonedb2/resources/";
/// Space a 3-hour mix recording takes (44.1 kHz, 16-bit stereo WAV, about 635 MB an hour).
const RECORDING_SPACE: u64 = 2_000_000_000;
const INSTALL_SPACE: u64 = 100_000_000;

/// Everything the System check page shows, slowest last. `graphics`: the adapter this window is
/// drawn with (the app draws the same way).
pub fn run_all(dir: &Path, graphics: Option<String>) -> Vec<Check> {
    let mut out = vec![windows(), memory(), disk(dir), screen(), graphics_check(graphics)];
    let usb = crate::sys::usb_instance_ids().unwrap_or_default();
    let outputs = sound_outputs();
    out.push(sound(&outputs));
    out.push(audio_devices(&asio_drivers(), &outputs));
    out.push(controllers(&usb, &crate::sys::midi_in_names()));
    out.push(runtime());
    out.push(updates());
    out
}

fn windows() -> Check {
    let key = r"SOFTWARE\Microsoft\Windows NT\CurrentVersion";
    let build: u32 = reg::get(Root::Machine, key, "CurrentBuildNumber").and_then(|b| b.parse().ok()).unwrap_or(0);
    let name = if build >= 22000 { "Windows 11" } else { "Windows 10" };
    let release = reg::get(Root::Machine, key, "DisplayVersion").unwrap_or_default();
    if build >= 17763 {
        check(Level::Ok, "Windows", format!("{name} {release} (build {build}), 64-bit."))
    } else {
        check(Level::Warn, "Windows", format!("Build {build} is older than Windows 10 version 1809, which Harvesta is tested on. It may still work."))
    }
}

#[cfg(windows)]
fn memory() -> Check {
    use windows_sys::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
    // SAFETY: the struct is zeroed with its size set, as the call requires.
    let total = unsafe {
        let mut m: MEMORYSTATUSEX = std::mem::zeroed();
        m.dwLength = std::mem::size_of::<MEMORYSTATUSEX>() as u32;
        if GlobalMemoryStatusEx(&mut m) == 0 { 0 } else { m.ullTotalPhys }
    };
    let gb = total as f64 / (1u64 << 30) as f64;
    if gb >= 7.5 {
        check(Level::Ok, "Memory", format!("{gb:.0} GB."))
    } else if gb >= 3.5 {
        check(Level::Warn, "Memory", format!("{gb:.0} GB. Enough for Harvesta, but close other programs during a set: 8 GB is recommended."))
    } else {
        check(Level::Warn, "Memory", format!("{gb:.1} GB is less than the 4 GB Harvesta needs to play smoothly."))
    }
}

/// Free space on the drive of `dir` (or its nearest folder that exists).
#[cfg(windows)]
pub fn free_space(dir: &Path) -> Option<u64> {
    use windows_sys::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;
    let existing = dir.ancestors().find(|p| p.exists())?;
    let w: Vec<u16> = existing.to_string_lossy().encode_utf16().chain(std::iter::once(0)).collect();
    let mut free = 0u64;
    // SAFETY: valid string; the other outputs may be null.
    (unsafe { GetDiskFreeSpaceExW(w.as_ptr(), &mut free, std::ptr::null_mut(), std::ptr::null_mut()) } != 0).then_some(free)
}

fn disk(dir: &Path) -> Check {
    let drive = dir.components().next().map(|c| c.as_os_str().to_string_lossy().trim_end_matches(':').to_string()).unwrap_or_default();
    match free_space(dir) {
        Some(f) if f < INSTALL_SPACE => check(Level::Block, "Disk space", format!("Only {} MB free on drive {drive}; Harvesta needs 100 MB.", f / 1_000_000)),
        Some(f) if f < RECORDING_SPACE => {
            check(Level::Warn, "Disk space", format!("{:.1} GB free on drive {drive}. Enough to install, but recording a 3-hour mix needs about 2 GB.", f as f64 / 1e9))
        }
        Some(f) => check(Level::Ok, "Disk space", format!("{:.0} GB free on drive {drive}.", f as f64 / 1e9)),
        None => check(Level::Warn, "Disk space", format!("Could not read the free space on drive {drive}.")),
    }
}

#[cfg(windows)]
fn screen() -> Check {
    use windows_sys::Win32::UI::HiDpi::GetDpiForSystem;
    use windows_sys::Win32::UI::WindowsAndMessaging::{GetSystemMetrics, SM_CXSCREEN, SM_CYSCREEN};
    // SAFETY: plain queries.
    let (w, h, dpi) = unsafe { (GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN), GetDpiForSystem().max(96)) };
    let scale = dpi as f32 / 96.0;
    let (lw, lh) = ((w as f32 / scale) as i32, (h as f32 / scale) as i32);
    let text = format!("{w} × {h} at {:.0} % scale ({lw} × {lh} for apps).", scale * 100.0);
    if lw >= 1280 && lh >= 800 {
        check(Level::Ok, "Screen", text)
    } else if lw >= 1100 && lh >= 700 {
        check(Level::Info, "Screen", format!("{text} Harvesta fits; the 4-deck layouts are tight."))
    } else {
        check(Level::Warn, "Screen", format!("{text} Harvesta needs at least 1100 × 700: lower the scale in Windows Settings > Display."))
    }
}

fn graphics_check(adapter: Option<String>) -> Check {
    match adapter {
        Some(a) => check(Level::Ok, "Graphics", format!("{a}. This window is drawn the same way as Harvesta. Should Harvesta's first start fail with it, the next start uses another way of drawing by itself.")),
        None => check(Level::Info, "Graphics", "This window is drawn the same way as Harvesta, so it will display."),
    }
}

/// The Windows sound outputs (WASAPI) and the default one.
fn sound_outputs() -> (Vec<String>, Option<String>) {
    use cpal::traits::{DeviceTrait, HostTrait};
    let host = cpal::default_host();
    let names = host.output_devices().map(|ds| ds.filter_map(|d| d.description().ok().map(|d| d.name().to_string())).collect()).unwrap_or_default();
    let default = host.default_output_device().and_then(|d| d.description().ok().map(|d| d.name().to_string()));
    (names, default)
}

fn sound((names, default): &(Vec<String>, Option<String>)) -> Check {
    match (names.len(), default) {
        (0, _) => check(Level::Warn, "Sound output", "No sound output found. Connect speakers, headphones or the mixer before playing."),
        (n, Some(d)) => check(Level::Ok, "Sound output", format!("{n} found; the default is {d}.")),
        (n, None) => check(Level::Ok, "Sound output", format!("{n} found.")),
    }
}

/// The ASIO drivers installed (each registers a key under HKLM\SOFTWARE\ASIO).
pub fn asio_drivers() -> Vec<String> {
    reg::subkeys(Root::Machine, r"SOFTWARE\ASIO")
}

/// A name that is the Xone:DB2's (an ASIO driver or a sound output).
pub fn is_db2(name: &str) -> bool {
    let n = name.to_ascii_lowercase();
    n.contains("db2") || n.contains("xone")
}

/// A Xone:DB2 is plugged in, or its ASIO driver is installed: Setup then adds the DB2 reset task
/// (HV-023); a computer without either gets nothing DB2-specific (HV-085).
pub fn db2_present() -> bool {
    let usb = crate::sys::usb_instance_ids().unwrap_or_default();
    crate::sys::count_usb_ids(&usb, DB2_VID, DB2_PID) > 0 || asio_drivers().iter().any(|d| is_db2(d))
}

/// HV-085 (the user, 12 Nov 2026: the check "should be agnostic in checking/validating general /
/// any hardware"): the sound devices found, as information. Nothing is expected, so nothing here
/// warns or blocks.
fn audio_devices(asio: &[String], (outputs, _): &(Vec<String>, Option<String>)) -> Check {
    let asio_text = if asio.is_empty() {
        "No ASIO driver is installed; Harvesta plays through Windows sound. An audio interface's own ASIO driver gives lower latency.".to_string()
    } else {
        format!("ASIO drivers: {}.", asio.join(", "))
    };
    check(Level::Info, "Audio devices", format!("{asio_text} Windows sound outputs: {}.", outputs.len()))
}

/// The controllers found, as information: MIDI inputs, and the USB controllers Harvesta drives
/// itself. None found is fine.
fn controllers(usb: &[String], midi: &[String]) -> Check {
    use crate::ui_controller::{X1_PID, X1_VID};
    let mut found: Vec<String> = midi.iter().map(|m| format!("{m} (MIDI)")).collect();
    match crate::sys::count_usb_ids(usb, X1_VID, X1_PID) {
        0 => {}
        1 => found.push("a controller Harvesta drives directly".into()),
        n => found.push(format!("{n} controllers Harvesta drives directly")),
    }
    if found.is_empty() {
        check(Level::Info, "Controllers", "None connected. MIDI controllers can be added later in Preferences > Controller Manager.")
    } else {
        check(Level::Info, "Controllers", format!("{}.", found.join(", ")))
    }
}

/// What Harvesta needs besides itself: nothing (it is one self-contained program).
fn runtime() -> Check {
    check(Level::Ok, "Runtime", "Nothing extra to install: Harvesta is one self-contained program (no Visual C++ runtime needed). Stems, where they are made, bring their own files.")
}

fn updates() -> Check {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .tls_config(ureq::tls::TlsConfig::builder().provider(ureq::tls::TlsProvider::NativeTls).build())
        .timeout_global(Some(std::time::Duration::from_secs(6)))
        .http_status_as_error(false)
        .build()
        .into();
    match agent.head(crate::update::LATEST_URL).call() {
        Ok(_) => check(Level::Ok, "Updates", "GitHub can be reached: Harvesta will keep itself up to date (Preferences > Global Settings > Updates)."),
        Err(_) => check(Level::Info, "Updates", "GitHub cannot be reached now. Harvesta checks for updates whenever it is online."),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_hardware_is_expected_whatever_is_or_is_not_there() {
        // HV-085: the DB2 and X1 are the user's rig, not a requirement: none, any or all of them
        // give information only
        let none = (Vec::new(), None);
        let outs = (vec!["Speakers (Xone:DB2)".to_string(), "Headphones".to_string()], None);
        for asio in [vec![], vec!["Xone:DB2 USB ASIO driver".to_string()], vec!["Focusrite USB ASIO".to_string(), "ASIO4ALL v2".to_string()]] {
            for o in [&none, &outs] {
                let c = audio_devices(&asio, o);
                assert_eq!(c.level, Level::Info, "{c:?}");
                assert!(c.link.is_none());
            }
        }
        assert!(audio_devices(&["ASIO4ALL v2".to_string()], &outs).detail.contains("ASIO4ALL v2"));
        let x1s = vec!["USB\\VID_17CC&PID_2305\\A".to_string(), "USB\\VID_17CC&PID_2305\\B".to_string()];
        for (usb, midi) in [(vec![], vec![]), (x1s.clone(), vec![]), (vec![], vec!["DDJ-400".to_string()])] {
            assert_eq!(controllers(&usb, &midi).level, Level::Info);
        }
        assert!(controllers(&[], &["DDJ-400".to_string()]).detail.contains("DDJ-400 (MIDI)"));
        assert_eq!(runtime().level, Level::Ok);
    }

    #[test]
    fn the_checks_run_on_this_pc() {
        let c = run_all(Path::new(r"C:\Program Files\Harvesta"), None);
        assert_eq!(c.len(), 10);
        assert!(c.iter().all(|c| c.level != Level::Block), "{c:?}");
        assert!(c.iter().all(|c| !c.title.contains("Xone") && !c.title.contains("X1")), "no rig-specific rows");
    }
}
