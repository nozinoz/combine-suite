//! Centralized Win32 FFI declarations shared across DECKS modules so each
//! external symbol has a single canonical signature (avoiding `clashing_extern_declarations`).

#![allow(dead_code)]

use core::ffi::c_void;

#[link(name = "kernel32")]
unsafe extern "system" {
    pub fn CloseHandle(h: *mut c_void) -> i32;
}

#[link(name = "user32")]
unsafe extern "system" {
    pub fn IsWindowVisible(hwnd: *mut c_void) -> i32;
    pub fn PostMessageW(hwnd: *mut c_void, msg: u32, wparam: usize, lparam: isize) -> i32;
}

#[link(name = "version")]
unsafe extern "system" {
    pub fn GetFileVersionInfoSizeW(file: *const u16, handle: *mut u32) -> u32;
    pub fn GetFileVersionInfoW(file: *const u16, handle: u32, len: u32, data: *mut c_void) -> i32;
    pub fn VerQueryValueW(
        block: *const c_void,
        sub: *const u16,
        buf: *mut *mut c_void,
        len: *mut u32,
    ) -> i32;
}

/// Thin `isize` handle wrapper for `CloseHandle`.
///
/// # Safety
/// `h` must be a valid Windows handle (or null/invalid handle per Win32 semantics).
#[inline]
pub unsafe fn close_handle(h: isize) -> i32 {
    unsafe { CloseHandle(h as *mut c_void) }
}

/// Thin `isize` HWND wrapper for `IsWindowVisible`.
///
/// # Safety
/// `hwnd` must be a valid window handle or null.
#[inline]
pub unsafe fn is_window_visible(hwnd: isize) -> i32 {
    unsafe { IsWindowVisible(hwnd as *mut c_void) }
}

/// Thin `isize` HWND wrapper for `PostMessageW`.
///
/// # Safety
/// `hwnd`, `wparam`, and `lparam` must satisfy Win32 `PostMessageW` requirements.
#[inline]
pub unsafe fn post_message_w(hwnd: isize, msg: u32, wparam: usize, lparam: isize) -> i32 {
    unsafe { PostMessageW(hwnd as *mut c_void, msg, wparam, lparam) }
}
