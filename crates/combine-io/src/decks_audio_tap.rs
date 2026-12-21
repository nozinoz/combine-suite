//! Multi-Bus Lock-Free Shared-Memory PCM Tap (`DECKS -> Combine : Console`, Milestone 3).
//!
//! Exposes 9 simultaneous stereo buses per running DECKS instance (`instance 0..4`):
//! - `BUS_MASTER = 0`: Master Mix post-limiter output
//! - `BUS_DECK_BASE + 0..7 = 1..8`: Individual Deck A..H stereo buffers
//!
//! Named Win32 `CreateFileMappingW` / `OpenFileMappingW` (`Local\combine-decks-pcm-{instance}`)
//! lets `Combine : Console` subscribe to multiple running DECKS instances simultaneously or tap
//! individual decks without interfering with DECKS's real-time audio callback (zero allocations,
//! zero locks, zero blocking on the writer thread). Includes heap-backed test constructors.

use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::Arc;

pub const DECKS_TAP_MAGIC: u64 = 0x434D_4254_4150_3031; // "CMBTAP01"
pub const DECKS_TAP_MAX_BUSES: usize = 9; // 0 = Master Mix, 1..=8 = Deck A..H
pub const DECKS_TAP_SLOTS: usize = 8;
pub const DECKS_TAP_MAX_FRAMES: usize = 1024;
pub const BUS_MASTER: usize = 0;

pub fn decks_tap_shm_name(instance: u8) -> String {
    format!("Local\\combine-decks-pcm-{}", instance.min(7))
}

#[repr(C)]
struct TapHeader {
    magic: AtomicU64,
    instance_id: AtomicU32,
    sample_rate: AtomicU32,
    slots: AtomicU32,
    max_frames: AtomicU32,
    bus_count: AtomicU32,
    active_flags: AtomicU32, // bit 0 = writer alive
    write_seq: AtomicU64,
}

#[repr(C)]
struct SlotMeta {
    seq: AtomicU64,
    frames: AtomicU32,
    sample_rate: AtomicU32,
}

const HEADER_BYTES: usize = 64;
const SLOT_META_BYTES: usize = 16;

fn slot_stride_bytes() -> usize {
    SLOT_META_BYTES + DECKS_TAP_MAX_BUSES * DECKS_TAP_MAX_FRAMES * 2 * std::mem::size_of::<f32>()
}

fn total_shm_bytes() -> usize {
    HEADER_BYTES + DECKS_TAP_SLOTS * slot_stride_bytes()
}

enum TapBacking {
    #[cfg(windows)]
    Win32 {
        handle: *mut c_void,
        ptr: *mut u8,
        _name: String,
    },
    Heap {
        buf: Arc<std::cell::UnsafeCell<Vec<u8>>>,
    },
}

impl Drop for TapBacking {
    fn drop(&mut self) {
        match self {
            #[cfg(windows)]
            TapBacking::Win32 { handle, ptr, .. } => unsafe {
                use windows_sys::Win32::Foundation::CloseHandle;
                use windows_sys::Win32::System::Memory::{MEMORY_MAPPED_VIEW_ADDRESS, UnmapViewOfFile};
                if !ptr.is_null() {
                    let _ = UnmapViewOfFile(MEMORY_MAPPED_VIEW_ADDRESS {
                        Value: (*ptr).cast::<c_void>(),
                    });
                }
                if !handle.is_null() {
                    let _ = CloseHandle(*handle);
                }
            },
            TapBacking::Heap { .. } => {}
        }
    }
}

impl TapBacking {
    #[inline]
    fn base_ptr(&self) -> *mut u8 {
        match self {
            #[cfg(windows)]
            TapBacking::Win32 { ptr, .. } => *ptr,
            TapBacking::Heap { buf } => unsafe { (*buf.get()).as_mut_ptr() },
        }
    }
}

/// Real-time zero-allocation writer embedded in `apps/decks` `Engine`.
pub struct DecksMultiBusTapWriter {
    backing: TapBacking,
    instance: u8,
    seq: u64,
    dropped: Arc<AtomicU64>,
    alive: Arc<AtomicBool>,
}

unsafe impl Send for DecksMultiBusTapWriter {}

impl DecksMultiBusTapWriter {
    /// Creates the named Win32 shared-memory multi-bus PCM ring for `instance` (`0..=3`).
    #[cfg(windows)]
    pub fn create_win32(instance: u8) -> Result<Self, String> {
        use std::ffi::OsStr;
        use std::os::windows::ffi::OsStrExt;
        use windows_sys::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE};
        use windows_sys::Win32::System::Memory::{
            CreateFileMappingW, FILE_MAP_ALL_ACCESS, MapViewOfFile, PAGE_READWRITE,
        };

        let name = decks_tap_shm_name(instance);
        let len = total_shm_bytes();
        let wide: Vec<u16> = OsStr::new(&name)
            .encode_wide()
            .chain(std::iter::once(0))
            .collect();
        let handle = unsafe {
            CreateFileMappingW(
                INVALID_HANDLE_VALUE,
                std::ptr::null(),
                PAGE_READWRITE,
                ((len as u64) >> 32) as u32,
                (len as u64 & 0xffff_ffff) as u32,
                wide.as_ptr(),
            )
        };
        if handle.is_null() {
            return Err(format!("CreateFileMappingW({name}) failed"));
        }
        let ptr = unsafe { MapViewOfFile(handle, FILE_MAP_ALL_ACCESS, 0, 0, len) }.Value as *mut u8;
        if ptr.is_null() {
            unsafe { CloseHandle(handle) };
            return Err(format!("MapViewOfFile({name}) failed"));
        }
        let slice = unsafe { std::slice::from_raw_parts_mut(ptr, len) };
        slice.fill(0);
        init_header(ptr, instance);
        Ok(Self {
            backing: TapBacking::Win32 {
                handle,
                ptr,
                _name: name,
            },
            instance,
            seq: 0,
            dropped: Arc::new(AtomicU64::new(0)),
            alive: Arc::new(AtomicBool::new(true)),
        })
    }

    /// Creates an in-memory `(Writer, Reader)` pair for headless unit tests.
    pub fn new_in_memory_pair(instance: u8) -> (Self, DecksMultiBusTapReader) {
        let mut raw = vec![0u8; total_shm_bytes()];
        init_header(raw.as_mut_ptr(), instance);
        let buf = Arc::new(std::cell::UnsafeCell::new(raw));
        let writer = Self {
            backing: TapBacking::Heap { buf: Arc::clone(&buf) },
            instance,
            seq: 0,
            dropped: Arc::new(AtomicU64::new(0)),
            alive: Arc::new(AtomicBool::new(true)),
        };
        let reader = DecksMultiBusTapReader {
            backing: TapBacking::Heap { buf },
            instance,
            next_seq: 1,
        };
        (writer, reader)
    }

    pub fn instance(&self) -> u8 {
        self.instance
    }

    pub fn dropped_blocks(&self) -> u64 {
        self.dropped.load(Ordering::Relaxed)
    }

    /// Zero-allocation RT push of `master` (bus 0) and `decks[0..]` (buses 1..=8).
    /// Chunks blocks > `DECKS_TAP_MAX_FRAMES` seamlessly without allocation.
    pub fn push_block(
        &mut self,
        sample_rate: u32,
        frames: usize,
        master: &[[f32; 2]],
        decks: &[Vec<[f32; 2]>],
    ) {
        if !self.alive.load(Ordering::Relaxed) || frames == 0 {
            return;
        }
        let mut offset = 0usize;
        while offset < frames {
            let chunk = (frames - offset).min(DECKS_TAP_MAX_FRAMES);
            self.push_chunk(sample_rate, offset, chunk, master, decks);
            offset += chunk;
        }
    }

    #[inline]
    fn push_chunk(
        &mut self,
        sample_rate: u32,
        offset: usize,
        frames: usize,
        master: &[[f32; 2]],
        decks: &[Vec<[f32; 2]>],
    ) {
        let base = self.backing.base_ptr();
        let hdr = unsafe { &*(base as *const TapHeader) };
        let next_seq = self.seq.wrapping_add(1);
        self.seq = next_seq;
        let slot_idx = ((next_seq - 1) as usize) % DECKS_TAP_SLOTS;
        let slot_ptr = unsafe { base.add(HEADER_BYTES + slot_idx * slot_stride_bytes()) };
        let meta = unsafe { &*(slot_ptr as *const SlotMeta) };
        let audio_base = unsafe { slot_ptr.add(SLOT_META_BYTES) as *mut [f32; 2] };

        // Write master -> bus 0
        for f in 0..frames {
            let val = master.get(offset + f).copied().unwrap_or([0.0, 0.0]);
            unsafe {
                *audio_base.add(f) = val;
            }
        }
        // Write decks -> buses 1..=8
        for d in 0..(DECKS_TAP_MAX_BUSES - 1) {
            let bus_off = (d + 1) * DECKS_TAP_MAX_FRAMES;
            let deck_slice = decks.get(d);
            for f in 0..frames {
                let val = deck_slice
                    .and_then(|v| v.get(offset + f))
                    .copied()
                    .unwrap_or([0.0, 0.0]);
                unsafe {
                    *audio_base.add(bus_off + f) = val;
                }
            }
        }

        meta.frames.store(frames as u32, Ordering::Relaxed);
        meta.sample_rate.store(sample_rate, Ordering::Relaxed);
        meta.seq.store(next_seq, Ordering::Release);
        hdr.sample_rate.store(sample_rate, Ordering::Relaxed);
        hdr.write_seq.store(next_seq, Ordering::Release);
    }
}

impl Drop for DecksMultiBusTapWriter {
    fn drop(&mut self) {
        let hdr = unsafe { &*(self.backing.base_ptr() as *const TapHeader) };
        hdr.active_flags.store(0, Ordering::Release);
    }
}

/// Reader side hosted by `Combine : Console` (`ConsoleApp` / `LiveVirtualIoCoordinator`).
pub struct DecksMultiBusTapReader {
    backing: TapBacking,
    instance: u8,
    next_seq: u64,
}

unsafe impl Send for DecksMultiBusTapReader {}

impl DecksMultiBusTapReader {
    #[cfg(windows)]
    pub fn open_win32(instance: u8) -> Result<Self, String> {
        use std::ffi::OsStr;
        use std::os::windows::ffi::OsStrExt;
        use windows_sys::Win32::Foundation::CloseHandle;
        use windows_sys::Win32::System::Memory::{
            FILE_MAP_ALL_ACCESS, MapViewOfFile, OpenFileMappingW,
        };

        let name = decks_tap_shm_name(instance);
        let len = total_shm_bytes();
        let wide: Vec<u16> = OsStr::new(&name)
            .encode_wide()
            .chain(std::iter::once(0))
            .collect();
        let handle = unsafe { OpenFileMappingW(FILE_MAP_ALL_ACCESS, 0, wide.as_ptr()) };
        if handle.is_null() {
            return Err(format!("OpenFileMappingW({name}) not found"));
        }
        let ptr = unsafe { MapViewOfFile(handle, FILE_MAP_ALL_ACCESS, 0, 0, len) }.Value as *mut u8;
        if ptr.is_null() {
            unsafe { CloseHandle(handle) };
            return Err(format!("MapViewOfFile({name}) failed"));
        }
        let hdr = unsafe { &*(ptr as *const TapHeader) };
        if hdr.magic.load(Ordering::Acquire) != DECKS_TAP_MAGIC {
            let backing = TapBacking::Win32 {
                handle,
                ptr,
                _name: name,
            };
            drop(backing);
            return Err("Invalid DECKS tap header magic".into());
        }
        let cur = hdr.write_seq.load(Ordering::Acquire);
        Ok(Self {
            backing: TapBacking::Win32 {
                handle,
                ptr,
                _name: name,
            },
            instance,
            next_seq: cur.saturating_add(1).max(1),
        })
    }

    pub fn is_writer_alive(&self) -> bool {
        let hdr = unsafe { &*(self.backing.base_ptr() as *const TapHeader) };
        hdr.magic.load(Ordering::Acquire) == DECKS_TAP_MAGIC
            && (hdr.active_flags.load(Ordering::Acquire) & 1) != 0
    }

    pub fn instance(&self) -> u8 {
        self.instance
    }

    pub fn sample_rate(&self) -> u32 {
        let hdr = unsafe { &*(self.backing.base_ptr() as *const TapHeader) };
        hdr.sample_rate.load(Ordering::Relaxed).max(44_100)
    }

    /// Reads the newest unseen block across `buses_out` (up to `DECKS_TAP_MAX_BUSES` slices) and
    /// advances sequence cursor. Returns number of frames read (0 if no new block since last call).
    pub fn poll_buses(&mut self, bus_outs: &mut [Vec<[f32; 2]>]) -> usize {
        let base = self.backing.base_ptr();
        let hdr = unsafe { &*(base as *const TapHeader) };
        let latest = hdr.write_seq.load(Ordering::Acquire);
        if latest == 0 || latest < self.next_seq {
            return 0;
        }
        // If consumer fell behind more than ring depth, snap forward cleanly
        if latest.saturating_sub(self.next_seq) >= DECKS_TAP_SLOTS as u64 {
            self.next_seq = latest;
        }
        let seq = self.next_seq;
        let slot_idx = ((seq - 1) as usize) % DECKS_TAP_SLOTS;
        let slot_ptr = unsafe { base.add(HEADER_BYTES + slot_idx * slot_stride_bytes()) };
        let meta = unsafe { &*(slot_ptr as *const SlotMeta) };
        let slot_seq = meta.seq.load(Ordering::Acquire);
        if slot_seq != seq {
            return 0;
        }
        let frames = (meta.frames.load(Ordering::Relaxed) as usize).min(DECKS_TAP_MAX_FRAMES);
        let audio_base = unsafe { slot_ptr.add(SLOT_META_BYTES) as *const [f32; 2] };

        let n_buses = bus_outs.len().min(DECKS_TAP_MAX_BUSES);
        for b in 0..n_buses {
            bus_outs[b].clear();
            let bus_off = b * DECKS_TAP_MAX_FRAMES;
            for f in 0..frames {
                let sample = unsafe { *audio_base.add(bus_off + f) };
                bus_outs[b].push(sample);
            }
        }
        self.next_seq = seq.saturating_add(1);
        frames
    }
}

fn init_header(ptr: *mut u8, instance: u8) {
    let hdr = unsafe { &*(ptr as *const TapHeader) };
    hdr.instance_id.store(instance as u32, Ordering::Relaxed);
    hdr.sample_rate.store(48_000, Ordering::Relaxed);
    hdr.slots.store(DECKS_TAP_SLOTS as u32, Ordering::Relaxed);
    hdr.max_frames.store(DECKS_TAP_MAX_FRAMES as u32, Ordering::Relaxed);
    hdr.bus_count.store(DECKS_TAP_MAX_BUSES as u32, Ordering::Relaxed);
    hdr.write_seq.store(0, Ordering::Relaxed);
    hdr.active_flags.store(1, Ordering::Release);
    hdr.magic.store(DECKS_TAP_MAGIC, Ordering::Release);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn multibus_tap_writes_master_and_8_decks_independently() {
        let (mut writer, mut reader) = DecksMultiBusTapWriter::new_in_memory_pair(0);
        assert!(reader.is_writer_alive());

        let master = vec![[0.6, -0.6], [0.4, -0.4]];
        let decks: Vec<Vec<[f32; 2]>> = (0..8)
            .map(|d| {
                let v = (d + 1) as f32 * 0.1;
                vec![[v, -v], [v * 0.5, -v * 0.5]]
            })
            .collect();

        writer.push_block(48_000, 2, &master, &decks);

        let mut out: Vec<Vec<[f32; 2]>> = (0..9).map(|_| Vec::with_capacity(1024)).collect();
        let n = reader.poll_buses(&mut out);
        assert_eq!(n, 2);
        assert!((out[0][0][0] - 0.6).abs() < 1e-6);
        assert!((out[1][0][0] - 0.1).abs() < 1e-6); // Deck A
        assert!((out[2][0][0] - 0.2).abs() < 1e-6); // Deck B
        assert!((out[8][0][0] - 0.8).abs() < 1e-6); // Deck H
        assert_eq!(reader.poll_buses(&mut out), 0);
    }
}
