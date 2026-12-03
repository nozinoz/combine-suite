//! HV-168 investigation: a trace of what a cue stab does, on both sides of the link, so a stab that sounded wrong or not at
//! all on a real machine can be followed. `HARVESTA_STAB_TRACE=1` turns it on; a final (non release-candidate, non 0.x) build
//! ignores it. The audio thread writes fixed-size records into a bounded ring with atomics (no lock, no allocation); the
//! user interface thread drains it every frame into the health log (`stab_trace`), with its own lines for the presses.

use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering::*};

const RING: usize = 4096;

static SLOTS: [[AtomicU64; 4]; RING] = [const { [const { AtomicU64::new(0) }; 4] }; RING];
static WRITE: AtomicUsize = AtomicUsize::new(0);
static READ: AtomicUsize = AtomicUsize::new(0);

/// Is the trace on: asked for, and this is a test build.
pub fn enabled() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| {
        let asked = std::env::var("HARVESTA_STAB_TRACE").ok().is_some_and(|v| v.trim() == "1");
        let on = on_from(asked, crate::build_info::test_build());
        if on {
            crate::health::event("stab_trace", "HARVESTA_STAB_TRACE: on (test build only)");
        }
        on
    })
}

pub fn on_from(asked: bool, test_build: bool) -> bool {
    asked && test_build
}

/// The audio thread's side: one record of a deck at the start of a block. Never blocks; a full ring drops the oldest.
pub fn audio(frames: u64, deck: usize, pos: f64, speed: f64, flags: u32) {
    let w = WRITE.load(Relaxed);
    let s = &SLOTS[w % RING];
    s[0].store(frames, Relaxed);
    s[1].store(deck as u64 | (flags as u64) << 8, Relaxed);
    s[2].store(pos.to_bits(), Relaxed);
    s[3].store(speed.to_bits(), Relaxed);
    WRITE.store(w.wrapping_add(1), Release);
}

pub const F_PLAYING: u32 = 1;
pub const F_HOLD: u32 = 2;
pub const F_JUST_STARTED: u32 = 4;
pub const F_DEFER_STOP: u32 = 8;
pub const F_UNALIGNED: u32 = 16;
pub const F_GLIDE: u32 = 32;
pub const F_SYNC: u32 = 64;
pub const F_DEFER_HOLD: u32 = 128;
pub const F_BEFORE: u32 = 256;
pub const F_AFTER: u32 = 512;

fn flag_text(f: u32) -> String {
    let mut v = Vec::new();
    for (b, n) in [(F_PLAYING, "playing"), (F_HOLD, "hold"), (F_JUST_STARTED, "just_started"), (F_DEFER_STOP, "defer_stop"), (F_DEFER_HOLD, "defer_hold_clear"), (F_UNALIGNED, "unaligned"), (F_GLIDE, "glide_on"), (F_SYNC, "sync")] {
        if f & b != 0 {
            v.push(n);
        }
    }
    format!("{} {}", if f & F_AFTER != 0 { "after block" } else { "start of block" }, v.join("+"))
}

/// The user interface thread's side: the audio records since the last call, into the health log (at most 400 a frame).
pub fn drain() {
    if !enabled() {
        return;
    }
    let w = WRITE.load(Acquire);
    let mut r = READ.load(Relaxed);
    if w.wrapping_sub(r) > RING {
        r = w.wrapping_sub(RING); // overrun: the oldest are gone
    }
    let mut n = 0;
    while r != w && n < 400 {
        let s = &SLOTS[r % RING];
        let (fr, dk, pos, sp) = (s[0].load(Relaxed), s[1].load(Relaxed), f64::from_bits(s[2].load(Relaxed)), f64::from_bits(s[3].load(Relaxed)));
        crate::health::event("stab_trace", &format!("audio deck {} frame {fr}: pos {pos:.0} speed {sp:.4} {}", dk & 0xff, flag_text((dk >> 8) as u32)));
        r = r.wrapping_add(1);
        n += 1;
    }
    READ.store(r, Relaxed);
}

/// The user interface thread's own line.
pub fn ui(what: &str, d: &crate::engine::Deck) {
    if !enabled() {
        return;
    }
    crate::health::event("stab_trace", &format!("ui {what}: pos {:.0} cue {:.0} playing {} hold {:?} sync {} unsent {} release_pending {}", d.pos, d.cue, d.playing, d.hold.map(|h| h as i64), d.sync, d.stab_unsent, d.stab_release_pending));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_is_on_only_when_asked_in_a_test_build() {
        assert!(on_from(true, true));
        assert!(!on_from(true, false));
        assert!(!on_from(false, true));
    }

    #[test]
    fn the_ring_takes_records_without_a_reader() {
        for i in 0..(RING * 2 + 7) as u64 {
            audio(i, 1, i as f64, 1.0, F_PLAYING);
        }
        assert!(WRITE.load(Relaxed) >= RING * 2);
    }
}
