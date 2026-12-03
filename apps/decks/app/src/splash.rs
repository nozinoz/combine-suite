//! Splash screen: a plain Windows window shown the moment the program starts, while the app
//! loads behind it (settings, sound card, collection), closed by the first frame of the real
//! window. It runs on its own thread with GDI only, so it is on screen within milliseconds,
//! before the graphics stack or anything slow is set up.
//!
//! `step` names what is loading (shown on the splash) and times it; `close` writes the timings
//! to the health log as one "startup" event.

use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;

struct Steps {
    started: Instant,
    /// (what, when it started)
    list: Vec<(String, Instant)>,
}

static STEPS: Mutex<Option<Steps>> = Mutex::new(None);
static STATUS: Mutex<String> = Mutex::new(String::new());
static CLOSE: AtomicBool = AtomicBool::new(false);
static SHOWN: AtomicBool = AtomicBool::new(false);

/// HV-244: the user's old COMBINE / HARVESTA splash pictures and the installer banner cut from them are gone: the splash shows the
/// background below with the stacked lockup (`crate::brand`) on it.
/// HV-186 (user's background asset, 19 Nov): the splash scene without the lockup, shown as it is (the file is the user's, copied unchanged:
/// 1376 x 768 JPEG, sha256 cb35497f776eacf3280d0f692708f878b81b44e84829a4558e597f84d1dfbe22). Scaled to `BACKGROUND_LOGICAL` logical pixels
/// (half, so 100 % is a 688 x 384 window and 200 % shows it 1:1); the version and what is loading are drawn over it as text.
pub const BACKGROUND: Option<&[u8]> = Some(include_bytes!("../assets/splash/background-1376x768.jpg"));
pub const BACKGROUND_LOGICAL: (u32, u32) = (688, 384);
/// From this display scale up, the 2x lockup file is used (the 1x one below it).
pub const LOCKUP_2X_FROM_SCALE: f32 = 1.5;

/// A decoded splash picture: top-down premultiplied BGRA rows, ready for the screen.
pub struct Art {
    pub w: u32,
    pub h: u32,
    pub bgra: Vec<u8>,
}

/// Decodes one picture (PNG, JPEG ...): None for a broken or empty one.
pub fn decode_art(bytes: &[u8]) -> Option<Art> {
    let img = image::load_from_memory(bytes).ok()?.to_rgba8();
    let (w, h) = img.dimensions();
    if w == 0 || h == 0 {
        return None;
    }
    let mut bgra = Vec::with_capacity(img.len());
    for p in img.pixels() {
        let a = p[3] as u32;
        let pm = |c: u8| (c as u32 * a / 255) as u8;
        bgra.extend_from_slice(&[pm(p[2]), pm(p[1]), pm(p[0]), p[3]]);
    }
    Some(Art { w, h, bgra })
}

/// Show the splash screen (once, at the very start of `main`).
pub fn show() {
    if SHOWN.swap(true, Ordering::SeqCst) {
        return;
    }
    // test builds only: `HARVESTA_SPLASH_SHOT=<file.png>` (scale: HARVESTA_SPLASH_SCALE) draws the splash into that picture and exits
    #[cfg(windows)]
    if let Some(path) = crate::build_info::env_override("HARVESTA_SPLASH_SHOT") {
        let scale = crate::build_info::env_override("HARVESTA_SPLASH_SCALE").and_then(|v| v.parse::<f32>().ok()).unwrap_or(1.0);
        let status = crate::build_info::env_override("HARVESTA_SPLASH_STATUS").unwrap_or_else(|| "Loading your collection".to_string());
        if let Ok(mut s) = STATUS.lock() {
            *s = status;
        }
        win::shot(&path, scale);
        std::process::exit(0);
    }
    *STEPS.lock().unwrap() = Some(Steps { started: Instant::now(), list: Vec::new() });
    step("Starting");
    #[cfg(windows)]
    win::spawn();
}

/// What is loading now: shown on the splash, and timed for the health log.
pub fn step(what: &str) {
    if let Ok(mut s) = STATUS.lock() {
        *s = what.to_string();
    }
    if let Ok(mut st) = STEPS.lock()
        && let Some(st) = st.as_mut()
    {
        st.list.push((what.to_string(), Instant::now()));
    }
    #[cfg(windows)]
    win::repaint();
}

/// The real window has drawn its first frame: fade the splash out and log how long each step
/// took ("startup" in the health log).
pub fn close() {
    if CLOSE.swap(true, Ordering::SeqCst) {
        return;
    }
    #[cfg(windows)]
    win::close();
    let Some(st) = STEPS.lock().ok().and_then(|mut s| s.take()) else { return };
    let now = Instant::now();
    let mut parts = Vec::new();
    for (k, (what, t)) in st.list.iter().enumerate() {
        let end = st.list.get(k + 1).map(|n| n.1).unwrap_or(now);
        parts.push(format!("{what} {} ms", end.duration_since(*t).as_millis()));
    }
    let total = now.duration_since(st.started).as_millis();
    crate::health::event("startup", &format!("first frame after {total} ms: {}", parts.join(", ")));
}

#[cfg(windows)]
mod win {
    use super::{CLOSE, STATUS};
    use std::ffi::c_void;
    use std::sync::atomic::{AtomicPtr, AtomicU8, Ordering};
    use std::time::Instant;
    use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
    use windows_sys::Win32::Graphics::Gdi::*;
    use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows_sys::Win32::UI::HiDpi::{DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, GetDpiForSystem, SetProcessDpiAwarenessContext};
    use windows_sys::Win32::UI::WindowsAndMessaging::*;

    // logical size (scaled for the display)
    const W: i32 = 520;
    const H: i32 = 300;
    const WM_FADE: u32 = WM_APP + 1;
    const TIMER_ANIM: usize = 1;
    const TIMER_FADE: usize = 2;

    static HWND_: AtomicPtr<c_void> = AtomicPtr::new(std::ptr::null_mut());
    static ALPHA: AtomicU8 = AtomicU8::new(255);
    static mut SCALE: f32 = 1.0;
    /// The user's background, decoded once on the splash thread.
    static BG: std::sync::OnceLock<Option<super::Art>> = std::sync::OnceLock::new();

    fn bg() -> &'static Option<super::Art> {
        BG.get_or_init(|| super::BACKGROUND.and_then(super::decode_art))
    }

    /// The window's logical size: the picture's, or the plain splash's.
    fn logical_size(_scale: f32) -> (i32, i32) {
        if bg().is_some() {
            return (super::BACKGROUND_LOGICAL.0 as i32, super::BACKGROUND_LOGICAL.1 as i32);
        }
        (W, H)
    }
    static mut T0: Option<Instant> = None;

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }
    const fn rgb(r: u8, g: u8, b: u8) -> u32 {
        r as u32 | (g as u32) << 8 | (b as u32) << 16
    }

    pub fn spawn() {
        // the same awareness winit asks for later, set now so the splash is sharp
        unsafe { SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
        let _ = std::thread::Builder::new().name("splash".into()).spawn(run);
    }

    pub fn repaint() {
        let h = HWND_.load(Ordering::Acquire);
        if !h.is_null() {
            unsafe { InvalidateRect(h, std::ptr::null(), 0) };
        }
    }

    pub fn close() {
        let h = HWND_.load(Ordering::Acquire);
        if !h.is_null() {
            unsafe { PostMessageW(h, WM_FADE, 0, 0) };
        }
    }

    fn run() {
        unsafe {
            T0 = Some(Instant::now());
            SCALE = GetDpiForSystem() as f32 / 96.0;
            let inst = GetModuleHandleW(std::ptr::null());
            let class = wide("HarvestaSplash");
            let wc = WNDCLASSW {
                style: 0,
                lpfnWndProc: Some(proc_),
                cbClsExtra: 0,
                cbWndExtra: 0,
                hInstance: inst,
                hIcon: std::ptr::null_mut(),
                hCursor: LoadCursorW(std::ptr::null_mut(), IDC_APPSTARTING),
                hbrBackground: std::ptr::null_mut(),
                lpszMenuName: std::ptr::null(),
                lpszClassName: class.as_ptr(),
            };
            RegisterClassW(&wc);
            let (lw, lh) = logical_size(SCALE);
            let (w, h) = (px(lw), px(lh));
            // centred on the primary display, where the main window opens
            let x = (GetSystemMetrics(SM_CXSCREEN) - w) / 2;
            let y = (GetSystemMetrics(SM_CYSCREEN) - h) / 2;
            let title = wide("Harvesta"); // HV-263: the name only, like the main window
            let hwnd = CreateWindowExW(
                WS_EX_LAYERED | WS_EX_TOOLWINDOW,
                class.as_ptr(),
                title.as_ptr(),
                WS_POPUP,
                x,
                y,
                w,
                h,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                inst,
                std::ptr::null(),
            );
            if hwnd.is_null() {
                return;
            }
            SetLayeredWindowAttributes(hwnd, 0, 255, LWA_ALPHA);
            HWND_.store(hwnd, Ordering::Release);
            if CLOSE.load(Ordering::SeqCst) {
                // the app was faster than the splash
                DestroyWindow(hwnd);
            } else {
                ShowWindow(hwnd, SW_SHOWNORMAL);
                UpdateWindow(hwnd);
                SetTimer(hwnd, TIMER_ANIM, 33, None);
            }
            let mut msg: MSG = std::mem::zeroed();
            while GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) > 0 {
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
            HWND_.store(std::ptr::null_mut(), Ordering::Release);
        }
    }

    fn px(v: i32) -> i32 {
        (v as f32 * unsafe { SCALE }).round() as i32
    }

    unsafe extern "system" fn proc_(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
        unsafe {
            match msg {
                WM_ERASEBKGND => 1,
                WM_PAINT => {
                    let mut ps: PAINTSTRUCT = std::mem::zeroed();
                    let dc = BeginPaint(hwnd, &mut ps);
                    paint(dc);
                    EndPaint(hwnd, &ps);
                    0
                }
                WM_TIMER if wp == TIMER_ANIM => {
                    InvalidateRect(hwnd, std::ptr::null(), 0);
                    0
                }
                WM_FADE => {
                    SetTimer(hwnd, TIMER_FADE, 15, None);
                    0
                }
                WM_TIMER if wp == TIMER_FADE => {
                    let a = ALPHA.load(Ordering::Relaxed).saturating_sub(32);
                    ALPHA.store(a, Ordering::Relaxed);
                    if a == 0 {
                        DestroyWindow(hwnd);
                    } else {
                        SetLayeredWindowAttributes(hwnd, 0, a, LWA_ALPHA);
                    }
                    0
                }
                WM_DESTROY => {
                    PostQuitMessage(0);
                    0
                }
                _ => DefWindowProcW(hwnd, msg, wp, lp),
            }
        }
    }

    /// Draw the splash into an off-screen bitmap, then copy it to the window (no flicker).
    unsafe fn paint(dc: HDC) {
        unsafe {
            let (lw, lh) = logical_size(SCALE);
            let (w, h) = (px(lw), px(lh));
            let mem = CreateCompatibleDC(dc);
            let bmp = CreateCompatibleBitmap(dc, w, h);
            let old_bmp = SelectObject(mem, bmp);
            // the user's background, as it is; only text and the progress bar are drawn over it
            if let Some(a) = bg() {
                draw_art(mem, a, w, h);
                SetBkMode(mem, TRANSPARENT as _);
                let cx = w / 2;
                // HV-244: the user's stacked lockup (the mark above COMBINE / HARVESTA), white, scaled to LOCKUP_LOGICAL
                draw_lockup(mem, cx - px(LOCKUP_LOGICAL.0) / 2, px(LOCKUP_TOP));
                let commit = option_env!("HARVESTA_COMMIT").unwrap_or("unknown");
                text_c(mem, cx, px(194), &format!("Version {}   \u{00b7}   build {commit}", crate::version()), 14, 400, rgb(200, 205, 215), "Segoe UI");
                let status = STATUS.lock().map(|s| s.clone()).unwrap_or_default();
                text_c(mem, cx, px(222), &format!("{status}\u{2026}"), 14, 400, rgb(160, 166, 178), "Segoe UI");
                let bar_h = px(3);
                fill(mem, 0, h - bar_h, w, h, rgb(0x26, 0x26, 0x26));
                let t = T0.map(|t| t.elapsed().as_secs_f32()).unwrap_or(0.0);
                let seg = w / 4;
                let x = ((t / 1.4).fract() * (w + seg) as f32) as i32 - seg;
                fill(mem, x.max(0), h - bar_h, (x + seg).min(w), h, rgb(0x44, 0x8b, 0xf6));
                BitBlt(dc, 0, 0, w, h, mem, 0, 0, SRCCOPY);
                SelectObject(mem, old_bmp);
                DeleteObject(bmp);
                DeleteDC(mem);
                return;
            }
            fill(mem, 0, 0, w, h, rgb(0x16, 0x16, 0x16));
            // 1 px frame
            let frame = CreateSolidBrush(rgb(0x3a, 0x3a, 0x3a));
            FrameRect(mem, &RECT { left: 0, top: 0, right: w, bottom: h }, frame);
            DeleteObject(frame);
            SetBkMode(mem, TRANSPARENT as _);

            // the logo mark (reference/brand), then the wordmark
            draw_mark(mem, px(34), px(40), px(84));
            let x0 = px(134);
            text_face(mem, x0, px(52), crate::logo::LOGO_TEXT, 46, 400, rgb(255, 255, 255), LOGO_FACE_GDI);
            text(mem, x0, px(110), "DJ software", 17, 400, rgb(150, 150, 150));

            // details and what is loading
            let commit = option_env!("HARVESTA_COMMIT").unwrap_or("unknown");
            let ver = format!("Version {}   \u{00b7}   build {commit}", crate::version());
            text(mem, px(40), h - px(84), &ver, 14, 400, rgb(170, 170, 170));
            let status = STATUS.lock().map(|s| s.clone()).unwrap_or_default();
            text(mem, px(40), h - px(56), &format!("{status}\u{2026}"), 14, 400, rgb(120, 120, 120));

            // a sweeping bar along the bottom: still working
            let bar_h = px(3);
            fill(mem, 0, h - bar_h, w, h, rgb(0x26, 0x26, 0x26));
            let t = T0.map(|t| t.elapsed().as_secs_f32()).unwrap_or(0.0);
            let seg = w / 4;
            let x = ((t / 1.4).fract() * (w + seg) as f32) as i32 - seg;
            fill(mem, x.max(0), h - bar_h, (x + seg).min(w), h, rgb(0x44, 0x8b, 0xf6));

            BitBlt(dc, 0, 0, w, h, mem, 0, 0, SRCCOPY);
            SelectObject(mem, old_bmp);
            DeleteObject(bmp);
            DeleteDC(mem);
        }
    }

    /// The picture stretched over the whole window (the window has the picture's own shape, so the aspect ratio is kept).
    unsafe fn draw_art(dc: HDC, a: &super::Art, w: i32, h: i32) {
        unsafe {
            let mut bmi: BITMAPINFO = std::mem::zeroed();
            bmi.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
            bmi.bmiHeader.biWidth = a.w as i32;
            bmi.bmiHeader.biHeight = -(a.h as i32); // top-down rows
            bmi.bmiHeader.biPlanes = 1;
            bmi.bmiHeader.biBitCount = 32;
            bmi.bmiHeader.biCompression = BI_RGB;
            let mut bits: *mut c_void = std::ptr::null_mut();
            let dib = CreateDIBSection(dc, &bmi, DIB_RGB_COLORS, &mut bits, std::ptr::null_mut(), 0);
            if dib.is_null() || bits.is_null() || a.bgra.len() != (a.w * a.h * 4) as usize {
                return;
            }
            std::ptr::copy_nonoverlapping(a.bgra.as_ptr(), bits as *mut u8, a.bgra.len());
            let src = CreateCompatibleDC(dc);
            let old = SelectObject(src, dib);
            SetStretchBltMode(dc, HALFTONE as _);
            let blend = BLENDFUNCTION { BlendOp: AC_SRC_OVER as u8, BlendFlags: 0, SourceConstantAlpha: 255, AlphaFormat: AC_SRC_ALPHA as u8 };
            AlphaBlend(dc, 0, 0, w, h, src, 0, 0, a.w as i32, a.h as i32, blend);
            SelectObject(src, old);
            DeleteObject(dib);
            DeleteDC(src);
        }
    }

    /// The stacked lockup's size in logical pixels (its own 968 : 506 shape) and its top edge on the 688 x 384 splash.
    const LOCKUP_LOGICAL: (i32, i32) = (268, 140);
    const LOCKUP_TOP: i32 = 36;

    /// The white stacked lockup, scaled to `LOCKUP_LOGICAL` device pixels (from the 2x file on a high-DPI display), blended at (x, y).
    unsafe fn draw_lockup(dc: HDC, x: i32, y: i32) {
        let (w, h) = (px(LOCKUP_LOGICAL.0), px(LOCKUP_LOGICAL.1));
        static LOCKUP: std::sync::OnceLock<Option<Vec<u8>>> = std::sync::OnceLock::new();
        let Some(px_bgra) = LOCKUP.get_or_init(|| {
            let file = if unsafe { SCALE } >= super::LOCKUP_2X_FROM_SCALE { crate::brand::STACKED_WHITE_2X } else { crate::brand::STACKED_WHITE_1X };
            let img = image::load_from_memory(file).ok()?;
            let img = image::imageops::resize(&img.to_rgba8(), w as u32, h as u32, image::imageops::FilterType::Lanczos3);
            let mut out = Vec::with_capacity(img.len());
            for p in img.pixels() {
                let a = p[3] as u32;
                let pm = |c: u8| (c as u32 * a / 255) as u8;
                out.extend_from_slice(&[pm(p[2]), pm(p[1]), pm(p[0]), p[3]]);
            }
            Some(out)
        }) else {
            return;
        };
        unsafe {
            let mut bmi: BITMAPINFO = std::mem::zeroed();
            bmi.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
            bmi.bmiHeader.biWidth = w;
            bmi.bmiHeader.biHeight = -h;
            bmi.bmiHeader.biPlanes = 1;
            bmi.bmiHeader.biBitCount = 32;
            bmi.bmiHeader.biCompression = BI_RGB;
            let mut bits: *mut c_void = std::ptr::null_mut();
            let dib = CreateDIBSection(dc, &bmi, DIB_RGB_COLORS, &mut bits, std::ptr::null_mut(), 0);
            if dib.is_null() || bits.is_null() || px_bgra.len() != (w * h * 4) as usize {
                return;
            }
            std::ptr::copy_nonoverlapping(px_bgra.as_ptr(), bits as *mut u8, px_bgra.len());
            let src = CreateCompatibleDC(dc);
            let old = SelectObject(src, dib);
            let blend = BLENDFUNCTION { BlendOp: AC_SRC_OVER as u8, BlendFlags: 0, SourceConstantAlpha: 255, AlphaFormat: AC_SRC_ALPHA as u8 };
            AlphaBlend(dc, x, y, w, h, src, 0, 0, w, h, blend);
            SelectObject(src, old);
            DeleteObject(dib);
            DeleteDC(src);
        }
    }

    /// The white logo mark, `size` px square, blended onto `dc` at (x, y).
    unsafe fn draw_mark(dc: HDC, x: i32, y: i32, size: i32) {
        // premultiplied BGRA rows, made once from the embedded PNG at the size needed
        static MARK: std::sync::OnceLock<Option<Vec<u8>>> = std::sync::OnceLock::new();
        let Some(px_bgra) = MARK.get_or_init(|| {
            let img = image::load_from_memory(crate::brand::MARK_WHITE_2X).ok()?;
            let img = image::imageops::resize(&img.to_rgba8(), size as u32, size as u32, image::imageops::FilterType::Lanczos3);
            let mut out = Vec::with_capacity(img.len());
            for p in img.pixels() {
                let a = p[3] as u32;
                let pm = |c: u8| (c as u32 * a / 255) as u8;
                out.extend_from_slice(&[pm(p[2]), pm(p[1]), pm(p[0]), p[3]]);
            }
            Some(out)
        }) else {
            return;
        };
        unsafe {
            let mut bmi: BITMAPINFO = std::mem::zeroed();
            bmi.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
            bmi.bmiHeader.biWidth = size;
            bmi.bmiHeader.biHeight = -size; // top-down rows
            bmi.bmiHeader.biPlanes = 1;
            bmi.bmiHeader.biBitCount = 32;
            bmi.bmiHeader.biCompression = BI_RGB;
            let mut bits: *mut c_void = std::ptr::null_mut();
            let dib = CreateDIBSection(dc, &bmi, DIB_RGB_COLORS, &mut bits, std::ptr::null_mut(), 0);
            if dib.is_null() || bits.is_null() || px_bgra.len() != (size * size * 4) as usize {
                return;
            }
            std::ptr::copy_nonoverlapping(px_bgra.as_ptr(), bits as *mut u8, px_bgra.len());
            let src = CreateCompatibleDC(dc);
            let old = SelectObject(src, dib);
            let blend = BLENDFUNCTION { BlendOp: AC_SRC_OVER as u8, BlendFlags: 0, SourceConstantAlpha: 255, AlphaFormat: AC_SRC_ALPHA as u8 };
            AlphaBlend(dc, x, y, size, size, src, 0, 0, size, size, blend);
            SelectObject(src, old);
            DeleteObject(dib);
            DeleteDC(src);
        }
    }

    unsafe fn fill(dc: HDC, l: i32, t: i32, r: i32, b: i32, col: u32) {
        unsafe {
            let br = CreateSolidBrush(col);
            FillRect(dc, &RECT { left: l, top: t, right: r, bottom: b }, br);
            DeleteObject(br);
        }
    }

    /// Text centred on `cx` with a one-pixel dark shadow (readable on any part of the picture, which itself is not touched).
    unsafe fn text_c(dc: HDC, cx: i32, y: i32, s: &str, size: i32, weight: i32, col: u32, face: &str) {
        unsafe {
            let w = text_width(dc, s, size, weight, face);
            let x = cx - w / 2;
            let d = px(1).max(1);
            text_face(dc, x + d, y + d, s, size, weight, rgb(0, 0, 0), face);
            text_face(dc, x, y, s, size, weight, col, face);
        }
    }

    unsafe fn text_width(dc: HDC, s: &str, size: i32, weight: i32, face: &str) -> i32 {
        unsafe {
            load_logo_face();
            let face = wide(face);
            let font = CreateFontW(-px(size), 0, 0, 0, weight, 0, 0, 0, DEFAULT_CHARSET as _, OUT_DEFAULT_PRECIS as _, CLIP_DEFAULT_PRECIS as _, CLEARTYPE_QUALITY as _, DEFAULT_PITCH as _, face.as_ptr());
            let old = SelectObject(dc, font);
            let w: Vec<u16> = s.encode_utf16().collect();
            let mut size_out = std::mem::zeroed();
            GetTextExtentPoint32W(dc, w.as_ptr(), w.len() as i32, &mut size_out);
            SelectObject(dc, old);
            DeleteObject(font);
            size_out.cx
        }
    }

    /// Draws the splash into a PNG file (test builds, `HARVESTA_SPLASH_SHOT`), at the given display scale.
    pub fn shot(path: &str, scale: f32) {
        unsafe {
            SCALE = scale;
            T0 = Some(Instant::now());
            let (lw, lh) = logical_size(scale);
            let (w, h) = (px(lw), px(lh));
            let screen = GetDC(std::ptr::null_mut());
            let mem = CreateCompatibleDC(screen);
            let bmp = CreateCompatibleBitmap(screen, w, h);
            let old = SelectObject(mem, bmp);
            paint(mem);
            SelectObject(mem, old);
            let mut bmi: BITMAPINFO = std::mem::zeroed();
            bmi.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
            bmi.bmiHeader.biWidth = w;
            bmi.bmiHeader.biHeight = -h;
            bmi.bmiHeader.biPlanes = 1;
            bmi.bmiHeader.biBitCount = 32;
            bmi.bmiHeader.biCompression = BI_RGB;
            let mut buf = vec![0u8; (w * h * 4) as usize];
            GetDIBits(screen, bmp, 0, h as u32, buf.as_mut_ptr() as *mut c_void, &mut bmi, DIB_RGB_COLORS);
            for p in buf.chunks_exact_mut(4) {
                p.swap(0, 2);
                p[3] = 255;
            }
            if let Some(img) = image::RgbaImage::from_raw(w as u32, h as u32, buf) {
                let _ = img.save(path);
            }
            DeleteObject(bmp);
            DeleteDC(mem);
            ReleaseDC(std::ptr::null_mut(), screen);
        }
    }

    /// The logo's face (the user's Helvetica Light file, embedded), made available to this process only; once.
    const LOGO_FACE_GDI: &str = crate::logo::LOGO_FACE;
    fn load_logo_face() {
        static ONCE: std::sync::Once = std::sync::Once::new();
        ONCE.call_once(|| unsafe {
            let mut n = 0u32;
            AddFontMemResourceEx(crate::logo::LOGO_FONT_BYTES.as_ptr() as *const c_void, crate::logo::LOGO_FONT_BYTES.len() as u32, std::ptr::null(), &mut n);
        });
    }

    /// Text in Segoe UI at logical `size` px; returns the right edge.
    unsafe fn text(dc: HDC, x: i32, y: i32, s: &str, size: i32, weight: i32, col: u32) -> i32 {
        unsafe { text_face(dc, x, y, s, size, weight, col, "Segoe UI") }
    }

    /// Text in `face` at logical `size` px; returns the right edge.
    unsafe fn text_face(dc: HDC, x: i32, y: i32, s: &str, size: i32, weight: i32, col: u32, face: &str) -> i32 {
        unsafe {
            load_logo_face();
            let face = wide(face);
            let font = CreateFontW(
                -px(size),
                0,
                0,
                0,
                weight,
                0,
                0,
                0,
                DEFAULT_CHARSET as _,
                OUT_DEFAULT_PRECIS as _,
                CLIP_DEFAULT_PRECIS as _,
                CLEARTYPE_QUALITY as _,
                DEFAULT_PITCH as _,
                face.as_ptr(),
            );
            let old = SelectObject(dc, font);
            SetTextColor(dc, col);
            let w: Vec<u16> = s.encode_utf16().collect();
            TextOutW(dc, x, y, w.as_ptr(), w.len() as i32);
            let mut size_out = std::mem::zeroed();
            GetTextExtentPoint32W(dc, w.as_ptr(), w.len() as i32, &mut size_out);
            SelectObject(dc, old);
            DeleteObject(font);
            x + size_out.cx
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A test picture of our own, made in memory: it is neither committed nor shipped.
    fn png(w: u32, h: u32, alpha: u8) -> Vec<u8> {
        let img = image::RgbaImage::from_pixel(w, h, image::Rgba([200, 100, 50, alpha]));
        let mut out = std::io::Cursor::new(Vec::new());
        img.write_to(&mut out, image::ImageFormat::Png).unwrap();
        out.into_inner()
    }

    #[test]
    fn a_picture_is_decoded_into_premultiplied_bgra_rows_and_a_broken_one_is_refused() {
        let a = decode_art(&png(4, 2, 255)).unwrap();
        assert_eq!((a.w, a.h, a.bgra.len()), (4, 2, 32));
        assert_eq!(&a.bgra[0..4], &[50, 100, 200, 255], "BGRA, an opaque pixel unchanged");
        let t = decode_art(&png(1, 1, 128)).unwrap();
        assert_eq!(t.bgra[3], 128);
        assert!(t.bgra[2] <= 101, "premultiplied: red 200 at half alpha is about 100");
        assert!(decode_art(b"not a picture").is_none() && decode_art(&[]).is_none());
        assert!(decode_art(&png(4, 2, 255)[..20]).is_none(), "a cut-off file");
    }

    fn sha256_hex(b: &[u8]) -> String {
        use sha2::{Digest, Sha256};
        Sha256::digest(b).iter().map(|x| format!("{x:02x}")).collect()
    }

    /// The user's background (19 Nov) is embedded unchanged and is the splash's window picture at half size.
    #[test]
    fn the_background_is_the_users_file_unchanged_and_keeps_its_shape() {
        let b = BACKGROUND.expect("embedded");
        assert_eq!(sha256_hex(b), "cb35497f776eacf3280d0f692708f878b81b44e84829a4558e597f84d1dfbe22");
        assert_eq!(b.len(), 453184);
        let a = decode_art(b).expect("decodes");
        assert_eq!((a.w, a.h), (1376, 768));
        assert_eq!((a.w, a.h), (BACKGROUND_LOGICAL.0 * 2, BACKGROUND_LOGICAL.1 * 2));
        // the repo's brand copy is the same file
        assert_eq!(include_bytes!("../../reference/brand/pack/background/harvesta-background-1376x768.jpg").as_slice(), b);
    }
}
