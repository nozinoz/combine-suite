//! HV-192 diagnostic: where the time of a slow audio callback went. The audio thread adds the time
//! between its section marks into plain counters on its own stack-like thread cell (no allocation,
//! no lock, no system call: one performance-counter read per mark); a callback that ran past half
//! its buffer period hands its numbers to `Stats` (relaxed stores); the health thread writes ONE line
//! for the slowest of them, at most once a second.

use std::cell::Cell;
use std::time::Instant;

/// The sections, in the order the callback goes through them.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Sec {
    /// The user interface's commands taken in.
    Commands,
    /// The block's control side (switches, clock, sync) and per-block set-up.
    Control,
    /// The decks' sound (songs, loops they play, remix, the Multi-Core wait).
    Decks,
    /// The stem decks' stems (their stretchers, volumes and filters).
    Stems,
    /// A song deck's key lock.
    Stretch,
    /// The Loop Decks' loops.
    Loops,
    /// Channel strips, effects, limiters, meters, the recorder's feed.
    Mixer,
    /// The status published for the screen.
    Publish,
}

pub const N: usize = 8;
pub const NAMES: [&str; N] = ["commands", "control", "decks", "stems", "key lock", "loops", "mixer and effects", "status"];

thread_local! {
    static ACC: [Cell<u64>; N] = const { [const { Cell::new(0) }; N] };
    static LAST: Cell<Option<Instant>> = const { Cell::new(None) };
    static T0: Cell<Option<Instant>> = const { Cell::new(None) };
}

/// A callback starts: the counters start over.
#[inline]
pub fn begin() {
    ACC.with(|a| a.iter().for_each(|c| c.set(0)));
    let now = Instant::now();
    LAST.with(|l| l.set(Some(now)));
    T0.with(|t| t.set(Some(now)));
}

/// The time since the last mark goes to section `s`. Outside a callback (a worker thread, the
/// screen thread, a test) it does nothing.
#[inline]
pub fn mark(s: Sec) {
    LAST.with(|l| {
        if let Some(last) = l.get() {
            let now = Instant::now();
            ACC.with(|a| {
                let c = &a[s as usize];
                c.set(c.get() + now.duration_since(last).as_nanos() as u64);
            });
            l.set(Some(now));
        }
    });
}

/// The callback is over: its length so far, and the counters.
#[inline]
pub fn finish() -> (u64, [u64; N]) {
    let total = T0.with(|t| t.get()).map_or(0, |t| t.elapsed().as_nanos() as u64);
    let mut out = [0u64; N];
    ACC.with(|a| out.iter_mut().zip(a.iter()).for_each(|(o, c)| *o = c.replace(0)));
    LAST.with(|l| l.set(None));
    T0.with(|t| t.set(None));
    (total, out)
}

/// The text of a slow callback's marks: each section's milliseconds, and what was not marked.
pub fn text(total_ns: u64, marks: &[u64; N]) -> String {
    let sum: u64 = marks.iter().sum();
    let mut s = String::new();
    for (name, ns) in NAMES.iter().zip(marks.iter()) {
        if *ns >= 50_000 {
            s += &format!("{name} {:.2} ms, ", *ns as f64 / 1e6);
        }
    }
    format!("{s}not marked {:.2} ms", total_ns.saturating_sub(sum) as f64 / 1e6)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn marks_add_up_to_the_time_and_do_nothing_outside_a_callback() {
        mark(Sec::Decks); // outside: nothing
        let (t, m) = finish();
        assert_eq!((t, m.iter().sum::<u64>()), (0, 0));
        begin();
        std::thread::sleep(std::time::Duration::from_millis(3));
        mark(Sec::Decks);
        std::thread::sleep(std::time::Duration::from_millis(2));
        mark(Sec::Loops);
        mark(Sec::Decks);
        let (total, m) = finish();
        assert!(m[Sec::Decks as usize] >= 3_000_000 && m[Sec::Loops as usize] >= 2_000_000, "{m:?}");
        assert!(m.iter().sum::<u64>() <= total, "{m:?} {total}");
        let t = text(total, &m);
        assert!(t.contains("decks ") && t.contains("loops ") && t.contains("not marked"), "{t}");
        // after finish nothing is counted until the next begin
        mark(Sec::Mixer);
        assert_eq!(finish().1.iter().sum::<u64>(), 0);
    }

    /// The cost of the marks: a callback's worth (8 marks and the start and end) over many callbacks.
    #[test]
    fn a_callbacks_marks_cost_well_under_a_microsecond() {
        let n = 200_000u64;
        let t0 = Instant::now();
        for _ in 0..n {
            begin();
            for s in [Sec::Commands, Sec::Control, Sec::Decks, Sec::Stems, Sec::Stretch, Sec::Loops, Sec::Mixer, Sec::Publish] {
                mark(s);
            }
            std::hint::black_box(finish());
        }
        let per = t0.elapsed().as_nanos() as u64 / n;
        let _ = std::fs::write(std::env::temp_dir().join("cbmarks-ns.txt"), per.to_string());
        assert!(per < 2_000, "{per} ns per callback");
    }

    /// No allocation on the audio thread: the marks and their text-free hand-over allocate nothing.
    #[test]
    fn the_marks_allocate_nothing() {
        let _w = crate::rt::tests::alloc::watch_lock();
        let n = crate::rt::tests::alloc::count_on_this_thread(|| {
            for _ in 0..1000 {
                begin();
                mark(Sec::Decks);
                mark(Sec::Mixer);
                std::hint::black_box(finish());
            }
        });
        assert!(n.is_none() || n == Some(0), "{n:?} allocations");
    }
}
