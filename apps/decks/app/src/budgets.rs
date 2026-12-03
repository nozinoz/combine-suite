//! Efficiency budgets that are counts and sizes, as suite tests (HV-215; the numbers are Strategy's, planning
//! ROADMAP 25 Nov, commit 4ca7a74). Nothing here reads a clock or a CPU load: a loaded machine cannot fail them.
//! CPU, frame, working-set, thread-count, handle-count, first-frame and stems-peak figures are read once per
//! candidate on an unloaded mini PC by tools/candidate-gate.ps1 (medians of three).
//!
//! Budgets enforced elsewhere in the suite (kept there, named here so the list is whole):
//! - audio thread: 0 allocations: `keylock_tests::render_does_not_allocate_with_key_lock_on`,
//!   `fx::tests::effects_do_not_allocate_while_processing`, and the stream probe (audioprobe.rs);
//! - health log: at most 2 MB an hour = under 555 bytes a line:
//!   `health::tests::the_line_carries_the_temperature_and_level_and_stays_small`;
//! - the health log folder is pruned: `health::tests::old_and_surplus_health_logs_are_pruned_and_nothing_else`.

/// UNIT of the two CPU ceilings: CYCLE TIME as a share of one core at the processor's NOMINAL clock (QueryProcessCycleTime / nominal MHz), a
/// median of 5 windows of 20 s; it is about 15 % higher than a time-based percentage and must not be compared with a Task Manager figure.
/// The ceilings of the candidate gate (Strategy, 25 Nov 2026, after the int.58 measurements): measured WITH an audio stream open (the
/// machine's default device); the figures are read once per candidate by tools/candidate-gate.ps1, never in the suite. The gate script
/// holds the same numbers: `the_gate_script_holds_the_same_ceilings` reads it and compares.
pub const CEILINGS: &[(&str, &str)] = &[
    ("StillCpu", "4.0"),           // still screen, % of one core (measured 3.1 at int.58)
    ("StillFps", "2.0"),           // frames a second on a still screen
    ("DeckCpu", "12.5"),           // one deck playing, window behind (measured 11.0-11.6 in the cycle-time unit)
    ("UiMsPerFrame", "4.0"),       // the UI thread's CPU per frame
    ("Threads", "25"),             // at start, nothing loaded
    ("Handles", "600"),
    ("WorkingSetMB", "260"),
    ("BusiestIdleThread", "3.5"),  // the audio callback thread (2.7)
    ("StemsPeakGB", "2.0"),        // the separation child, a 5-minute song
    ("HealthMBperHour", "2.0"),
    ("FirstFrameMs", "900"),
    ("FirstFrameLaunches", "6"),   // launches for the first-frame row: launch 1 reported alone, the median of 2..6 is judged
];

use crate::screen_rate::{Inputs, Sources, fps, wait};
use std::time::Duration;

/// A still screen, nothing playing: at most 2 frames a second, whether or not the window is in front and
/// at every heat level; a still tick is at least half a second apart.
#[test]
fn a_still_screen_draws_at_most_two_frames_a_second() {
    assert!(!Sources::default().any(), "no source of motion means a still screen");
    for focused in [true, false] {
        for heat in 0..=5u8 {
            let i = Inputs { playing: false, focused, active: false, moving: false, heat };
            let f = fps(&i);
            assert!(f <= 2, "still screen at {f} fps (focused {focused}, heat {heat})");
            assert!(wait(f).is_some_and(|d| d >= Duration::from_millis(500)), "the next frame comes too soon at {f} fps");
        }
    }
}

/// Playing tiers stay at the figures the one-deck budget was set with (60 in use, 45 hot, 40 behind).
#[test]
fn the_playing_tiers_are_the_ones_the_budgets_were_set_with() {
    let base = Inputs { playing: true, focused: true, active: false, moving: true, heat: 0 };
    assert_eq!(fps(&base), 60);
    assert_eq!(fps(&Inputs { heat: 2, ..base }), 45);
    assert_eq!(fps(&Inputs { focused: false, ..base }), 40);
}

/// The reader the gate and the budgets use: this process's thread and handle counts.
/// Returns (threads, handles); handles is None off Windows.
pub fn process_counts() -> (usize, Option<u32>) {
    (crate::sys::thread_ids().len(), crate::sys::process_handles())
}

/// The reader works (a test process has threads and handles); the budget itself (at most 25 threads and 600 handles
/// at start, nothing loaded) is read on the running app by the gate, because a test process runs many tests at once.
#[test]
fn the_thread_and_handle_reader_reads_this_process() {
    let (threads, handles) = process_counts();
    assert!(threads >= 1, "no threads read");
    assert!(handles.is_some_and(|h| h >= 1), "no handles read: {handles:?}");
}

/// Accounted bytes of a deck: a whole song is held as stereo f32 and nothing else of its size (no second copy
/// of the samples): 8 bytes a frame, so a 5-minute 44.1 kHz song stays at 106 MB and the budget is 110 MB.
#[test]
fn a_five_minute_deck_accounts_for_its_samples_and_nothing_more() {
    let frames = 44_100 * 300;
    let t = crate::track::Track {
        title: String::new(),
        artist: String::new(),
        sr: 44_100,
        data: vec![0.0; frames * 2],
        frames,
        bpm: 120.0,
        grid_offset: 0.0,
        auto_bpm: 120.0,
        auto_grid: 0.0,
        stream: None,
        wave: Vec::new(),
        key: None,
    };
    let bytes = t.sample_bytes();
    assert_eq!(bytes, frames as u64 * 8, "a deck holds more than its stereo f32 samples");
    assert!(bytes <= 110 * 1_000_000, "a 5-minute deck is {} MB, over the 110 MB budget", bytes / 1_000_000);
}

/// The gate script's `$Budget` table and the numbers above are one set: a change in either must be made in both.
#[test]
fn the_gate_script_holds_the_same_ceilings() {
    let script = include_str!("../../tools/candidate-gate.ps1");
    for (name, value) in CEILINGS {
        let want = format!("{name} = {value}");
        assert!(script.contains(&want), "tools/candidate-gate.ps1 does not say \"{want}\"");
    }
    assert!(script.contains("NoStreamData"), "the information-only row without a stream is in the gate");
    assert!(script.contains("audio callback running (callbacks a second)") && script.contains("CbPerSec"), "the gate fails when the audio callback does not run (an open but silent stream proves nothing)");
}
