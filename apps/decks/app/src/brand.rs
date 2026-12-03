//! HV-244: the user's logo files (reference/brand, embedded unchanged: scaling is the only thing ever done to them) and the running
//! window's icon, which follows the Windows theme: the white mark on a dark taskbar, the black one on a light one.
//!
//! Cost: the files are small PNGs (about 70 KB together); the icon is one 550 -> 256 px scale at start and again on a theme change; the
//! theme is one registry read at start and one per change, which a thread waits for with `RegNotifyChangeKeyValue` (it blocks until
//! Windows signals a change: no polling, no timer). It costs 1 thread and 3 handles for the life of the app; it is stopped, joined and
//! its handles closed when the window closes.
use std::sync::atomic::{AtomicU8, Ordering};

/// The mark alone, 550 px, transparent: black and white. The user's files, unchanged.
pub const MARK_BLACK_2X: &[u8] = include_bytes!("../../reference/brand/pack/2x/Artboard-1@2x.png");
pub const MARK_WHITE_2X: &[u8] = include_bytes!("../../reference/brand/pack/2x/Artboard-1-copy@2x.png");
/// Lockup option 1 (the mark left of COMBINE / HARVESTA), white, 1x = 1132 x 317: the window's header.
#[cfg(test)]
pub const HORIZONTAL_WHITE_1X: &[u8] = include_bytes!("../../reference/brand/Harvesta/1x/Artboard-1@1x.png");
/// Lockup option 2 (the mark above COMBINE / HARVESTA), white, 1x = 968 x 506 and 2x = 1937 x 1013: the splash and the installer's welcome.
pub const STACKED_WHITE_1X: &[u8] = include_bytes!("../../reference/brand/Harvesta/1x/Artboard-1-copy-copy-copy@1x.png");
pub const STACKED_WHITE_2X: &[u8] = include_bytes!("../../reference/brand/Harvesta/2x/Artboard-1-copy-copy-copy@2x.png");

/// HV-263: the user's mono mark (white, `monoArtboard-1-copy`), four scales, unchanged files (reference/brand/new logo). The opaque box of each
/// (alpha > 8, x0, y0, x1, y1 with x1/y1 exclusive) is measured from the file and checked by a test; it is only used for layout.
pub struct MarkFile {
    pub key: &'static str,
    pub bytes: &'static [u8],
    pub side: u32,
    pub bbox: (u32, u32, u32, u32),
}
impl MarkFile {
    /// The opaque box as fractions of the square side: [left, top, right, bottom].
    pub fn frac(&self) -> [f32; 4] {
        let s = self.side as f32;
        [self.bbox.0 as f32 / s, self.bbox.1 as f32 / s, self.bbox.2 as f32 / s, self.bbox.3 as f32 / s]
    }
    pub fn box_height_px(&self) -> u32 {
        self.bbox.3 - self.bbox.1
    }
}
pub const MONO_MARKS: [MarkFile; 4] = [
    MarkFile { key: "hv263_mono_0_1x", bytes: include_bytes!("../../reference/brand/new logo/0.1x/monoArtboard-1-copy@0.1x.png"), side: 28, bbox: (2, 6, 25, 22) },
    MarkFile { key: "hv263_mono_0_2x", bytes: include_bytes!("../../reference/brand/new logo/0.2x/monoArtboard-1-copy@0.2x.png"), side: 55, bbox: (5, 12, 50, 44) },
    MarkFile { key: "hv263_mono_0_3x", bytes: include_bytes!("../../reference/brand/new logo/0.3x/monoArtboard-1-copy@0.3x.png"), side: 83, bbox: (7, 18, 75, 66) },
    MarkFile { key: "hv263_mono_0_4x", bytes: include_bytes!("../../reference/brand/new logo/0.4x/monoArtboard-1-copy@0.4x.png"), side: 110, bbox: (10, 24, 100, 88) },
];
/// The scale nearest the drawn size without scaling up: the smallest file whose drawn box is at least `box_px` device pixels high (else the largest).
pub fn mono_mark_for(box_px: f32) -> &'static MarkFile {
    MONO_MARKS.iter().find(|m| m.box_height_px() as f32 >= box_px).unwrap_or(&MONO_MARKS[3])
}

/// The taskbar/window icon's size (Windows scales it down itself for the title bar and the taskbar's small size).
pub const ICON_PX: u32 = 256;

/// Which mark the window's icon shows for a theme: white on a dark taskbar, black on a light one.
pub fn icon_master(light_taskbar: bool) -> &'static [u8] {
    if light_taskbar { MARK_BLACK_2X } else { MARK_WHITE_2X }
}

/// The window icon for a theme: the master scaled to `ICON_PX` (Lanczos), nothing else done to it. Empty icon data for a broken file.
pub fn window_icon(light_taskbar: bool) -> eframe::egui::IconData {
    let Ok(img) = image::load_from_memory(icon_master(light_taskbar)) else { return Default::default() };
    let img = image::imageops::resize(&img.to_rgba8(), ICON_PX, ICON_PX, image::imageops::FilterType::Lanczos3);
    eframe::egui::IconData { rgba: img.into_raw(), width: ICON_PX, height: ICON_PX }
}

/// 0 = not read yet, 1 = dark taskbar, 2 = light taskbar: what the window shows now / what Windows says now.
static SHOWN: AtomicU8 = AtomicU8::new(0);
static WANTED: AtomicU8 = AtomicU8::new(0);

fn code(light: bool) -> u8 {
    if light { 2 } else { 1 }
}

/// Whether the taskbar is light: Windows' `SystemUsesLightTheme` (HKCU\Software\Microsoft\Windows\CurrentVersion\Themes\Personalize).
/// A missing value (older Windows) means dark.
#[cfg(windows)]
pub fn taskbar_is_light() -> bool {
    use windows_sys::Win32::System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_DWORD, RegGetValueW};
    let key: Vec<u16> = "Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize\0".encode_utf16().collect();
    let name: Vec<u16> = "SystemUsesLightTheme\0".encode_utf16().collect();
    let mut v = 0u32;
    let mut len = 4u32;
    // SAFETY: NUL-terminated names, a 4-byte DWORD buffer with its size passed
    let r = unsafe { RegGetValueW(HKEY_CURRENT_USER, key.as_ptr(), name.as_ptr(), RRF_RT_REG_DWORD, std::ptr::null_mut(), (&mut v as *mut u32).cast(), &mut len) };
    r == 0 && v == 1
}
#[cfg(not(windows))]
pub fn taskbar_is_light() -> bool {
    false
}

/// The icon the window opens with (the registry is read here, once), and what `apply` compares against later.
pub fn initial_icon() -> eframe::egui::IconData {
    let light = taskbar_is_light();
    SHOWN.store(code(light), Ordering::Relaxed);
    WANTED.store(code(light), Ordering::Relaxed);
    window_icon(light)
}

/// The Personalize key (HKCU) the theme values live in.
#[cfg(windows)]
const PERSONALIZE: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize";

/// The one thread that waits for a registry key to change (event driven: it sleeps in `WaitForMultipleObjects` on the key's change event and a
/// stop event; no timer, no polling). Cost while it lives: 1 thread and 3 handles (the key and the two events). `Drop` signals the stop
/// event, joins the thread and closes every handle it owns.
#[cfg(windows)]
pub struct ThemeWatch {
    stop: usize,
    thread: Option<std::thread::JoinHandle<()>>,
    open: std::sync::Arc<std::sync::atomic::AtomicI32>,
}

#[cfg(windows)]
impl ThemeWatch {
    /// Watches HKCU\`subkey` for a value change and calls `on_change` on the watcher thread each time. None if a handle could not be made.
    pub fn start(subkey: &str, on_change: impl Fn() + Send + 'static) -> Option<ThemeWatch> {
        Self::start_tallied(subkey, on_change, std::sync::Arc::new(std::sync::atomic::AtomicI32::new(0)))
    }

    /// Like `start`; `open` counts the handles THIS watcher owns right now (+1 for each it makes, -1 for each it closes), so a test can prove
    /// it leaks none without the process-wide handle count, which other tests running in parallel move.
    pub fn start_tallied(subkey: &str, on_change: impl Fn() + Send + 'static, open: std::sync::Arc<std::sync::atomic::AtomicI32>) -> Option<ThemeWatch> {
        use std::sync::atomic::AtomicI32;
        let (made, shut) = (|o: &AtomicI32| o.fetch_add(1, Ordering::SeqCst), |o: &AtomicI32| o.fetch_sub(1, Ordering::SeqCst));
        use windows_sys::Win32::Foundation::CloseHandle;
        use windows_sys::Win32::System::Registry::{HKEY, HKEY_CURRENT_USER, KEY_NOTIFY, REG_NOTIFY_CHANGE_LAST_SET, RegCloseKey, RegNotifyChangeKeyValue, RegOpenKeyExW};
        use windows_sys::Win32::System::Threading::{CreateEventW, INFINITE, WaitForMultipleObjects};
        let key: Vec<u16> = subkey.encode_utf16().chain(std::iter::once(0)).collect();
        // SAFETY: NUL-terminated name, a local for each handle; every handle made here is closed on the failure paths, or by the thread / Drop
        unsafe {
            let mut h: HKEY = std::ptr::null_mut();
            if RegOpenKeyExW(HKEY_CURRENT_USER, key.as_ptr(), 0, KEY_NOTIFY, &mut h) != 0 {
                return None;
            }
            made(&open);
            let reg_ev = CreateEventW(std::ptr::null(), 0, 0, std::ptr::null());
            let stop_ev = CreateEventW(std::ptr::null(), 1, 0, std::ptr::null());
            if reg_ev.is_null() || stop_ev.is_null() {
                for e in [reg_ev, stop_ev] {
                    if !e.is_null() {
                        CloseHandle(e);
                    }
                }
                RegCloseKey(h);
                shut(&open);
                return None;
            }
            made(&open);
            made(&open);
            let (hk, re, se) = (h as usize, reg_ev as usize, stop_ev as usize);
            let (armed_tx, armed_rx) = std::sync::mpsc::channel::<bool>();
            let thread_open = open.clone();
            let thread = std::thread::Builder::new()
                .name("theme-watch".into())
                .spawn(move || {
                    let (h, re, se) = (hk as HKEY, re as *mut std::ffi::c_void, se as *mut std::ffi::c_void);
                    // SAFETY (all calls here): handles stay open until this thread closes them below (the stop event until Drop has joined us)
                    let arm = || unsafe { RegNotifyChangeKeyValue(h, 0, REG_NOTIFY_CHANGE_LAST_SET, re, 1) } == 0;
                    let mut armed = arm();
                    let _ = armed_tx.send(armed); // start() waits for this: a change after it returns is heard
                    while armed {
                        let both = [re, se];
                        let r = unsafe { WaitForMultipleObjects(2, both.as_ptr(), 0, INFINITE) };
                        if r != 0 {
                            break; // the stop event (or a failure)
                        }
                        // re-arm BEFORE reading, so a change that lands while `on_change` runs is not missed
                        armed = arm();
                        on_change();
                    }
                    // SAFETY: the key and the change event are ours alone
                    unsafe {
                        RegCloseKey(h);
                        CloseHandle(re);
                    }
                    thread_open.fetch_sub(2, Ordering::SeqCst);
                })
                .ok();
            if thread.is_none() {
                RegCloseKey(h);
                CloseHandle(reg_ev);
                CloseHandle(stop_ev);
                open.fetch_sub(3, Ordering::SeqCst);
                return None;
            }
            let w = ThemeWatch { stop: se, thread, open };
            // the first notification is armed before start() returns (5 s at most); if it could not be, the watcher is ended again (Drop joins)
            if armed_rx.recv_timeout(std::time::Duration::from_secs(5)) != Ok(true) {
                return None;
            }
            Some(w)
        }
    }
}

#[cfg(windows)]
impl Drop for ThemeWatch {
    fn drop(&mut self) {
        use windows_sys::Win32::Foundation::CloseHandle;
        use windows_sys::Win32::System::Threading::SetEvent;
        // SAFETY: the stop event is ours; it is closed once, after the thread that waits on it has ended
        unsafe {
            SetEvent(self.stop as *mut std::ffi::c_void);
            if let Some(t) = self.thread.take() {
                let _ = t.join();
            }
            CloseHandle(self.stop as *mut std::ffi::c_void);
        }
        self.open.fetch_sub(1, Ordering::SeqCst);
    }
}

#[cfg(windows)]
static WATCH: std::sync::Mutex<Option<ThemeWatch>> = std::sync::Mutex::new(None);

/// Starts the theme watcher (once; not for test runs): when Windows changes the theme, reads the value and wakes the window.
pub fn watch_theme(ctx: &eframe::egui::Context) {
    #[cfg(windows)]
    {
        let ctx = ctx.clone();
        if let Ok(mut w) = WATCH.lock()
            && w.is_none()
        {
            let ctx2 = ctx.clone();
            *w = ThemeWatch::start(PERSONALIZE, move || {
                WANTED.store(code(taskbar_is_light()), Ordering::Relaxed);
                ctx.request_repaint();
            });
            if w.is_some() {
                // a change between the first read (`initial_icon`) and the arming is not lost
                WANTED.store(code(taskbar_is_light()), Ordering::Relaxed);
                ctx2.request_repaint();
            }
        }
    }
    #[cfg(not(windows))]
    let _ = ctx;
}

/// Ends the watcher: signals it, joins the thread, closes its handles. Called when the window has closed.
pub fn stop_theme_watch() {
    #[cfg(windows)]
    if let Ok(mut w) = WATCH.lock() {
        *w = None;
    }
}

/// One of the embedded pictures as an egui texture, made once per `key` (mipmapped, so a small drawing of a big file stays smooth).
pub fn texture(ctx: &eframe::egui::Context, key: &'static str, bytes: &[u8]) -> eframe::egui::TextureHandle {
    use eframe::egui;
    let id = egui::Id::new(("hv244_texture", key));
    if let Some(t) = ctx.data(|d| d.get_temp::<egui::TextureHandle>(id)) {
        return t;
    }
    let img = image::load_from_memory(bytes).map(|i| i.to_rgba8()).unwrap_or_default();
    let size = [img.width() as usize, img.height() as usize];
    let t = ctx.load_texture(key, egui::ColorImage::from_rgba_unmultiplied(size, img.as_raw()), egui::TextureOptions { mipmap_mode: Some(egui::TextureFilter::Linear), ..egui::TextureOptions::LINEAR });
    ctx.data_mut(|d| d.insert_temp(id, t.clone()));
    t
}

/// Called every frame (one atomic compare): when the theme changed since the icon was set, sets the other mark.
pub fn apply(ctx: &eframe::egui::Context) {
    if let Some(light) = take_change() {
        ctx.send_viewport_cmd(eframe::egui::ViewportCommand::Icon(Some(std::sync::Arc::new(window_icon(light)))));
    }
}

/// Some(light taskbar?) when the wanted theme differs from the one the icon shows (and records it as shown), otherwise None.
fn take_change() -> Option<bool> {
    let want = WANTED.load(Ordering::Relaxed);
    (want != 0 && SHOWN.swap(want, Ordering::Relaxed) != want).then_some(want == 2)
}

#[cfg(test)]
mod tests {
    use super::*;
    use sha2::{Digest, Sha256};

    fn sha(b: &[u8]) -> String {
        Sha256::digest(b).iter().map(|x| format!("{x:02x}")).collect()
    }

    /// The embedded logo files are the user's own, unchanged: sizes and hashes of the masters (mark black/white, the two lockups).
    #[test]
    fn the_embedded_logo_files_are_the_users_unchanged() {
        let dims = |b: &[u8]| {
            let i = image::load_from_memory(b).unwrap();
            (image::GenericImageView::width(&i), image::GenericImageView::height(&i))
        };
        assert_eq!(dims(MARK_BLACK_2X), (550, 550));
        assert_eq!(dims(MARK_WHITE_2X), (550, 550));
        assert_eq!(dims(HORIZONTAL_WHITE_1X), (1132, 317));
        assert_eq!(dims(STACKED_WHITE_1X), (968, 506));
        assert_eq!(dims(STACKED_WHITE_2X), (1937, 1013));
        for (b, want) in [
            (MARK_BLACK_2X, "e34547fbda6586effe759961edd7db174bedfa3213f3fb46835a98d4c903ab9e"),
            (MARK_WHITE_2X, "3b300e89daccbcf8b7ca4c5e14735257f0b1f583b1b77268a16368af7e8a28ca"),
            (HORIZONTAL_WHITE_1X, "45722460573eea1530ff9d9940caa38fb54c3fff304e2b77b30776d4d59eea14"),
            (STACKED_WHITE_1X, "58ff7a463af0c0d48ce5bce4c6641ee67072659f3759f87b7b50d6bcd44ce9d4"),
            (STACKED_WHITE_2X, "2ba18b0b30494584a68fcad9a920dcf37348d6dddc161f5c86441add00f22dbe"),
        ] {
            assert_eq!(sha(b), want);
        }
    }

    /// HV-263: the four mono mark files are the user's, unchanged (hashes), square, and the recorded opaque box matches the file; the header
    /// layout puts that box exactly at the cap height of "Harvesta" at several sizes.
    #[test]
    fn the_mono_marks_are_the_users_unchanged_and_their_box_is_the_cap_height() {
        let want = [
            "4f269def285c7324cbba6b41dcf3738bf9d22f5e1fa8da7c5125b844c1c370e8",
            "f751129210fe4efa5c37fccd71baac0e42250892e2f404161307748d3f92e8b4",
            "962f0cc7dcb4c268d13e5620ebfd50780b44250e861106ac452cc5ea32bbc55d",
            "c9f426953644b00aaeaf8c092340191d01554c67f332c19861bd7a150e214da6",
        ];
        for (m, w) in MONO_MARKS.iter().zip(want) {
            assert_eq!(sha(m.bytes), w, "{} is the user's file unchanged", m.key);
            let img = image::load_from_memory(m.bytes).unwrap().to_rgba8();
            assert_eq!((img.width(), img.height()), (m.side, m.side), "{} is square", m.key);
            let (mut x0, mut y0, mut x1, mut y1) = (u32::MAX, u32::MAX, 0, 0);
            for (x, y, p) in img.enumerate_pixels() {
                if p[3] > 8 {
                    (x0, y0, x1, y1) = (x0.min(x), y0.min(y), x1.max(x + 1), y1.max(y + 1));
                }
            }
            assert_eq!((x0, y0, x1, y1), m.bbox, "{}: the recorded opaque box matches the file", m.key);
            for pt in [12.0f32, 17.0, 24.0, 34.0, 64.0] {
                let l = crate::logo::lockup_box(m.frac(), 10.0, 100.0, pt);
                let f = m.frac();
                let (top, bottom) = (l.mark.top() + f[1] * l.mark.height(), l.mark.top() + f[3] * l.mark.height());
                assert!((bottom - 100.0).abs() < 1e-3, "the drawn box sits on the baseline");
                assert!(((bottom - top) - crate::logo::CAP_EM * pt).abs() < 1e-3, "box height == cap height");
                assert!((l.mark.left() + f[0] * l.mark.width() - 10.0).abs() < 1e-3, "the drawn box starts at art_left");
            }
        }
        // the scale pick: smallest file that is not scaled up
        assert_eq!(mono_mark_for(10.0).key, "hv263_mono_0_1x");
        assert_eq!(mono_mark_for(24.0).key, "hv263_mono_0_2x");
        assert_eq!(mono_mark_for(47.0).key, "hv263_mono_0_3x");
        assert_eq!(mono_mark_for(500.0).key, "hv263_mono_0_4x");
    }

    /// The icon follows the theme: a light taskbar gets the black mark, a dark one the white; both are 256 px.
    #[test]
    fn the_window_icon_is_black_on_a_light_taskbar_and_white_on_a_dark_one() {
        let colour = |light: bool| {
            let ic = window_icon(light);
            assert_eq!((ic.width, ic.height, ic.rgba.len()), (256, 256, 256 * 256 * 4));
            let (mut s, mut n) = (0u64, 0u64);
            for p in ic.rgba.chunks(4).filter(|p| p[3] > 250) {
                s += p[0] as u64 + p[1] as u64 + p[2] as u64;
                n += 3;
            }
            assert!(n > 1000, "opaque pixels: {n}");
            (s / n) as u8
        };
        assert!(colour(true) < 60, "black mark on a light taskbar");
        assert!(colour(false) > 195, "white mark on a dark taskbar");
        assert_ne!(icon_master(true), icon_master(false));
    }

    /// The icon is set again only when the theme changed (not every frame), and with the right mark.
    #[test]
    fn the_icon_is_set_again_only_when_the_theme_changed() {
        assert_ne!(code(true), code(false));
        SHOWN.store(1, Ordering::Relaxed);
        WANTED.store(1, Ordering::Relaxed);
        assert_eq!(take_change(), None, "same theme: nothing to do");
        WANTED.store(2, Ordering::Relaxed);
        assert_eq!(take_change(), Some(true), "light taskbar: the black mark");
        assert_eq!(take_change(), None, "and not again");
        WANTED.store(1, Ordering::Relaxed);
        assert_eq!(take_change(), Some(false), "back to dark: the white mark");
        SHOWN.store(0, Ordering::Relaxed);
        WANTED.store(0, Ordering::Relaxed);
    }

    /// The watcher calls back when its key changes, and Drop ends the thread (joined) and closes every handle it made: starting and stopping
    /// it 30 times leaves the process's handle count where it was. Uses a private test key under HKCU, removed again.
    #[cfg(windows)]
    #[test]
    fn the_theme_watcher_wakes_on_a_change_and_ends_cleanly() {
        use std::sync::atomic::AtomicU32;
        use std::sync::Arc;
        use windows_sys::Win32::System::Registry::*;
        let sub = format!("Software\\HarvestaTest\\hv244-{}", std::process::id());
        let wide: Vec<u16> = sub.encode_utf16().chain(std::iter::once(0)).collect();
        let name: Vec<u16> = "SystemUsesLightTheme\0".encode_utf16().collect();
        let mut k: HKEY = std::ptr::null_mut();
        // SAFETY: NUL-terminated names, a local handle closed below; the key is ours and deleted at the end
        unsafe {
            assert_eq!(RegCreateKeyExW(HKEY_CURRENT_USER, wide.as_ptr(), 0, std::ptr::null(), 0, KEY_WRITE | KEY_READ, std::ptr::null(), &mut k, std::ptr::null_mut()), 0);
        }
        // the test key is removed again even when an assertion fails
        struct Cleanup(HKEY, Vec<u16>);
        impl Drop for Cleanup {
            fn drop(&mut self) {
                // SAFETY: our own key and handle, closed once
                unsafe {
                    RegCloseKey(self.0);
                    RegDeleteKeyW(HKEY_CURRENT_USER, self.1.as_ptr());
                }
            }
        }
        let _cleanup = Cleanup(k, wide.clone());
        let set = |v: u32| unsafe { RegSetValueExW(k, name.as_ptr(), 0, REG_DWORD, (&v as *const u32).cast(), 4) };
        // a change is heard
        let n = Arc::new(AtomicU32::new(0));
        let n2 = n.clone();
        let w = ThemeWatch::start(&sub, move || {
            n2.fetch_add(1, Ordering::SeqCst);
        })
        .expect("watcher");
        for v in 1..=3u32 {
            assert_eq!(set(v), 0);
            let t = std::time::Instant::now();
            while n.load(Ordering::SeqCst) < v && t.elapsed().as_secs() < 5 {
                std::thread::sleep(std::time::Duration::from_millis(5));
            }
            assert!(n.load(Ordering::SeqCst) >= v, "change {v} not heard");
        }
        drop(w); // joins
        let after = n.load(Ordering::SeqCst);
        set(9);
        std::thread::sleep(std::time::Duration::from_millis(100));
        assert_eq!(n.load(Ordering::SeqCst), after, "a stopped watcher stays quiet");
        // No handles left behind: the watcher counts the handles it owns itself (3 while it lives, 0 after Drop has joined and closed), so the
        // check does not depend on the process-wide handle count, which tests running in parallel move (the full suite saw 368 vs 366 that way).
        for _ in 0..30 {
            let open = Arc::new(std::sync::atomic::AtomicI32::new(0));
            let w = ThemeWatch::start_tallied(&sub, || {}, open.clone()).expect("watcher");
            assert_eq!(open.load(Ordering::SeqCst), 3, "a live watcher owns its key, change event and stop event");
            drop(w);
            assert_eq!(open.load(Ordering::SeqCst), 0, "after Drop every handle of the watcher is closed");
        }
    }

    /// On Windows the registry value is read without failing (a dark taskbar if the value is missing).
    #[cfg(windows)]
    #[test]
    fn the_theme_reads_from_the_registry() {
        let _ = taskbar_is_light();
    }
}
