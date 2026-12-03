//! The streaming engine: keeps `in_depth` IN and `out_depth` OUT transfers in flight, resubmits
//! one for one on completion, measures completion intervals, and watches IN completions only
//! (OUT keeps completing on a dead device, so it proves nothing).
//!
//! For the experiments a pipe can be "held": no resubmission until a time (`Hold::Until`, a host
//! hiccup) or until the ring has drained and then stayed empty for a set time (`Hold::Starve`,
//! controlled starvation of the device). The time each ring actually stood empty is measured.

use crate::codec;
use crate::protocol::*;
use crate::usb::{Completion, Status, Usb, UsbError};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Dir {
    In,
    Out,
}

impl Dir {
    pub fn name(self) -> &'static str {
        match self {
            Dir::In => "IN",
            Dir::Out => "OUT",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hold {
    None,
    /// No resubmission until this time.
    Until(u64),
    /// No resubmission until the ring has drained and then stayed empty for `us`.
    Starve { us: u64, drained_at: Option<u64> },
}

#[derive(Clone, Copy, Debug)]
pub struct StreamConfig {
    pub geometry: Geometry,
    /// Log when no IN completion arrived for this long.
    pub warn_us: u64,
    /// Declare the device halted after this long without an IN completion.
    pub halt_us: u64,
}

impl Default for StreamConfig {
    fn default() -> Self {
        StreamConfig { geometry: Geometry::default(), warn_us: 100_000, halt_us: 500_000 }
    }
}

#[derive(Clone, Debug, Default)]
pub struct Stats {
    pub in_ok: u64,
    pub out_ok: u64,
    /// When the first IN completion of this stats period arrived.
    pub first_in_at: Option<u64>,
    pub cancelled: u64,
    pub failed: u64,
    pub last_os_error: Option<u32>,
    pub in_intervals: Vec<u32>,
    pub out_intervals: Vec<u32>,
    pub frames_in: u64,
    pub peak_in: i32,
    pub max_in_gap_us: u64,
    /// Longest time the IN / OUT ring stood empty before the next submission.
    pub starved_in_max_us: u64,
    pub starved_out_max_us: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RunEnd {
    Elapsed,
    /// No IN completion for `silent_us` while IN was expected.
    Halted { at_us: u64, silent_us: u64 },
    Gone,
    SubmitFailed(UsbError),
}

pub struct Stream {
    pub cfg: StreamConfig,
    in_flight_in: usize,
    in_flight_out: usize,
    hold_in: Hold,
    hold_out: Hold,
    last_in_at: Option<u64>,
    last_out_at: Option<u64>,
    /// IN completions are expected from this time on (last IN completion or release of a hold).
    watch_from: u64,
    in_empty_since: Option<u64>,
    out_empty_since: Option<u64>,
    warned: bool,
    pub stats: Stats,
    /// Timestamped notes for the run log.
    pub events: Vec<String>,
    silence: Vec<u8>,
}

impl Stream {
    pub fn new(cfg: StreamConfig) -> Stream {
        let silence = codec::silent_out_transfer(cfg.geometry.out_packets());
        Stream {
            cfg,
            in_flight_in: 0,
            in_flight_out: 0,
            hold_in: Hold::None,
            hold_out: Hold::None,
            last_in_at: None,
            last_out_at: None,
            watch_from: 0,
            in_empty_since: None,
            out_empty_since: None,
            warned: false,
            stats: Stats::default(),
            events: Vec::new(),
            silence,
        }
    }

    pub fn in_flight(&self, dir: Dir) -> usize {
        match dir {
            Dir::In => self.in_flight_in,
            Dir::Out => self.in_flight_out,
        }
    }

    /// Changes the ring depths; deeper rings fill at the next top-up, shallower ones shrink as
    /// transfers complete.
    pub fn set_depth(&mut self, in_depth: usize, out_depth: usize) {
        self.cfg.geometry.in_depth = in_depth.max(1);
        self.cfg.geometry.out_depth = out_depth.max(1);
    }

    pub fn hold(&mut self, dir: Dir, h: Hold) {
        let h = match h {
            Hold::Starve { us, .. } => {
                let drained = (self.in_flight(dir) == 0).then(|| self.empty_since(dir)).flatten();
                Hold::Starve { us, drained_at: drained }
            }
            other => other,
        };
        match dir {
            Dir::In => self.hold_in = h,
            Dir::Out => self.hold_out = h,
        }
    }

    pub fn is_held(&self, dir: Dir) -> bool {
        match dir {
            Dir::In => self.hold_in != Hold::None,
            Dir::Out => self.hold_out != Hold::None,
        }
    }

    fn empty_since(&self, dir: Dir) -> Option<u64> {
        match dir {
            Dir::In => self.in_empty_since,
            Dir::Out => self.out_empty_since,
        }
    }

    pub fn reset_stats(&mut self) {
        self.stats = Stats::default();
        self.last_in_at = None;
        self.last_out_at = None;
    }

    /// Starts (or restarts) streaming: IN is expected from now on.
    pub fn start<U: Usb>(&mut self, usb: &mut U) -> Result<(), UsbError> {
        self.watch_from = usb.now_us();
        self.warned = false;
        self.last_in_at = None;
        self.last_out_at = None;
        self.in_empty_since = None;
        self.out_empty_since = None;
        self.top_up(usb)
    }

    fn release_time(h: Hold) -> Option<u64> {
        match h {
            Hold::None => None,
            Hold::Until(t) => Some(t),
            Hold::Starve { us, drained_at } => drained_at.map(|d| d + us),
        }
    }

    fn top_up<U: Usb>(&mut self, usb: &mut U) -> Result<(), UsbError> {
        let now = usb.now_us();
        if Self::release_time(self.hold_in).is_some_and(|t| now >= t) {
            self.hold_in = Hold::None;
            self.watch_from = now;
            self.warned = false;
        }
        if Self::release_time(self.hold_out).is_some_and(|t| now >= t) {
            self.hold_out = Hold::None;
        }
        if self.hold_in == Hold::None {
            while self.in_flight_in < self.cfg.geometry.in_depth {
                if let Some(s) = self.in_empty_since.take() {
                    self.stats.starved_in_max_us = self.stats.starved_in_max_us.max(now.saturating_sub(s));
                }
                usb.submit(EP_PCM_IN, vec![0u8; self.cfg.geometry.in_bytes()])?;
                self.in_flight_in += 1;
            }
        }
        if self.hold_out == Hold::None {
            while self.in_flight_out < self.cfg.geometry.out_depth {
                if let Some(s) = self.out_empty_since.take() {
                    self.stats.starved_out_max_us = self.stats.starved_out_max_us.max(now.saturating_sub(s));
                }
                usb.submit(EP_PCM_OUT, self.silence.clone())?;
                self.in_flight_out += 1;
            }
        }
        Ok(())
    }

    fn on_completion(&mut self, c: Completion) {
        let dir = if c.ep == EP_PCM_IN { Dir::In } else { Dir::Out };
        match dir {
            Dir::In => self.in_flight_in = self.in_flight_in.saturating_sub(1),
            Dir::Out => self.in_flight_out = self.in_flight_out.saturating_sub(1),
        }
        match c.status {
            Status::Ok => match dir {
                Dir::In => {
                    self.stats.in_ok += 1;
                    self.stats.first_in_at.get_or_insert(c.at_us);
                    if let Some(p) = self.last_in_at {
                        let gap = c.at_us.saturating_sub(p);
                        self.stats.in_intervals.push(gap.min(u32::MAX as u64) as u32);
                        self.stats.max_in_gap_us = self.stats.max_in_gap_us.max(gap);
                    }
                    self.last_in_at = Some(c.at_us);
                    self.watch_from = c.at_us;
                    self.warned = false;
                    let (frames, peak) = codec::scan_in_transfer(&c.data);
                    self.stats.frames_in += frames as u64;
                    self.stats.peak_in = self.stats.peak_in.max(peak);
                }
                Dir::Out => {
                    self.stats.out_ok += 1;
                    if let Some(p) = self.last_out_at {
                        self.stats.out_intervals.push(c.at_us.saturating_sub(p).min(u32::MAX as u64) as u32);
                    }
                    self.last_out_at = Some(c.at_us);
                }
            },
            Status::Cancelled => self.stats.cancelled += 1,
            Status::Failed(e) => {
                self.stats.failed += 1;
                self.stats.last_os_error = Some(e);
                self.events.push(format!("{} {} transfer failed: error {e}", c.at_us / 1000, dir.name()));
            }
        }
        if self.in_flight(dir) == 0 {
            match dir {
                Dir::In => self.in_empty_since = Some(c.at_us),
                Dir::Out => self.out_empty_since = Some(c.at_us),
            }
            let h = match dir {
                Dir::In => &mut self.hold_in,
                Dir::Out => &mut self.hold_out,
            };
            if let Hold::Starve { us, drained_at: None } = *h {
                *h = Hold::Starve { us, drained_at: Some(c.at_us) };
            }
        }
    }

    /// Streams for `dur_us`. With `stop_on_halt`, returns as soon as the IN watchdog fires.
    pub fn run<U: Usb>(&mut self, usb: &mut U, dur_us: u64, stop_on_halt: bool) -> RunEnd {
        let end = usb.now_us() + dur_us;
        let mut halted: Option<RunEnd> = None;
        loop {
            match self.top_up(usb) {
                Ok(()) => {}
                Err(UsbError::Gone) => return RunEnd::Gone,
                Err(e) => return RunEnd::SubmitFailed(e),
            }
            let now = usb.now_us();
            if now >= end {
                return halted.unwrap_or(RunEnd::Elapsed);
            }
            let mut timeout = (end - now).min(10_000);
            if self.hold_in == Hold::None {
                let silent = now.saturating_sub(self.watch_from);
                if silent > self.cfg.warn_us && !self.warned {
                    self.warned = true;
                    self.events.push(format!("{} no IN completion for {} ms", now / 1000, silent / 1000));
                }
                if silent > self.cfg.halt_us && halted.is_none() {
                    self.events.push(format!("{} HALT: no IN completion for {} ms", now / 1000, silent / 1000));
                    let h = RunEnd::Halted { at_us: now, silent_us: silent };
                    if stop_on_halt {
                        return h;
                    }
                    halted = Some(h);
                }
                let next = if self.warned { self.cfg.halt_us } else { self.cfg.warn_us };
                let deadline = self.watch_from + next + 1;
                if deadline > now {
                    timeout = timeout.min(deadline - now);
                }
            }
            for h in [self.hold_in, self.hold_out] {
                if let Some(t) = Self::release_time(h) {
                    timeout = timeout.min(t.saturating_sub(now));
                }
            }
            if let Some(c) = usb.wait(timeout) {
                self.on_completion(c);
                while let Some(c) = usb.wait(0) {
                    self.on_completion(c);
                }
            }
        }
    }

    /// Orderly stop: abort both pipes and collect every cancelled transfer (bounded, 1 s).
    /// Returns false if transfers were still pending after that.
    pub fn stop<U: Usb>(&mut self, usb: &mut U) -> bool {
        let _ = usb.abort(EP_PCM_IN);
        let _ = usb.abort(EP_PCM_OUT);
        let end = usb.now_us() + 1_000_000;
        while self.in_flight_in + self.in_flight_out > 0 {
            let now = usb.now_us();
            if now >= end {
                break;
            }
            match usb.wait(end - now) {
                Some(c) => self.on_completion(c),
                None => break,
            }
        }
        self.hold_in = Hold::None;
        self.hold_out = Hold::None;
        self.in_empty_since = None;
        self.out_empty_since = None;
        self.in_flight_in + self.in_flight_out == 0
    }
}

/// Completion-interval statistics against a nominal period.
#[derive(Clone, Debug, PartialEq)]
pub struct Jitter {
    pub n: usize,
    pub min_us: u32,
    pub max_us: u32,
    pub mean_us: f64,
    pub nominal_us: u64,
    pub tol_us: u64,
    /// Intervals further than `tol_us` from nominal.
    pub outside: usize,
}

impl Jitter {
    pub fn pass(&self) -> bool {
        self.n > 0 && self.outside == 0
    }
}

/// `skip` drops the first intervals (the ring filling up).
pub fn jitter(intervals: &[u32], nominal_us: u64, tol_us: u64, skip: usize) -> Jitter {
    let v = intervals.get(skip..).unwrap_or(&[]);
    let n = v.len();
    let min_us = v.iter().copied().min().unwrap_or(0);
    let max_us = v.iter().copied().max().unwrap_or(0);
    let mean_us = if n == 0 { 0.0 } else { v.iter().map(|&x| x as f64).sum::<f64>() / n as f64 };
    let outside = v.iter().filter(|&&x| (x as i64 - nominal_us as i64).unsigned_abs() > tol_us).count();
    Jitter { n, min_us, max_us, mean_us, nominal_us, tol_us, outside }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fake::{FakeConfig, FakeDb2};
    use crate::handshake;

    fn started(cfg: FakeConfig) -> (FakeDb2, Stream) {
        let mut f = FakeDb2::new(cfg);
        handshake::select_stream_alts(&mut f).unwrap();
        let mut s = Stream::new(StreamConfig::default());
        s.start(&mut f).unwrap();
        (f, s)
    }

    #[test]
    fn keeps_four_in_flight_and_completes_every_5_ms() {
        let (mut f, mut s) = started(FakeConfig::default());
        assert_eq!(f.pending(EP_PCM_IN), 4);
        assert_eq!(f.pending(EP_PCM_OUT), 4);
        assert_eq!(s.run(&mut f, 1_000_000, true), RunEnd::Elapsed);
        let j = jitter(&s.stats.in_intervals, 5_000, in_packet_us(), 4);
        assert!(j.pass(), "{j:?}");
        assert!(s.stats.in_ok >= 199);
        assert_eq!(s.stats.frames_in, s.stats.in_ok * 240);
        assert_eq!(f.pending(EP_PCM_IN), 4);
    }

    #[test]
    fn starve_hold_measures_the_empty_time() {
        let (mut f, mut s) = started(FakeConfig { in_starve_halt_us: None, ..FakeConfig::default() });
        s.run(&mut f, 100_000, true);
        s.hold(Dir::In, Hold::Starve { us: 50_000, drained_at: None });
        assert_eq!(s.run(&mut f, 300_000, true), RunEnd::Elapsed);
        assert_eq!(s.stats.starved_in_max_us, 50_000);
        assert!(!s.is_held(Dir::In));
    }

    #[test]
    fn until_hold_starves_by_pause_minus_cover() {
        let (mut f, mut s) = started(FakeConfig { in_starve_halt_us: None, ..FakeConfig::default() });
        s.run(&mut f, 100_000, true);
        let now = f.now_us();
        s.hold(Dir::In, Hold::Until(now + 100_000));
        s.run(&mut f, 300_000, true);
        // 4 x 5 ms in flight covers 20 ms of the 100 ms pause (give or take the phase)
        let st = s.stats.starved_in_max_us;
        assert!((75_000..=85_000).contains(&st), "{st}");
    }

    #[test]
    fn watchdog_fires_on_a_halt_and_ignores_out() {
        let (mut f, mut s) = started(FakeConfig::default());
        s.run(&mut f, 100_000, true);
        f.force_halt();
        let t = f.now_us();
        match s.run(&mut f, 2_000_000, true) {
            RunEnd::Halted { at_us, silent_us } => {
                assert!(silent_us > 500_000 && silent_us < 520_000, "{silent_us}");
                assert!(at_us - t < 520_000);
            }
            e => panic!("{e:?}"),
        }
        assert!(s.stats.out_ok > 0, "OUT kept completing on the halted device");
        assert!(s.events.iter().any(|e| e.contains("no IN completion for 100 ms")));
    }

    #[test]
    fn stop_collects_every_cancelled_transfer() {
        let (mut f, mut s) = started(FakeConfig::default());
        s.run(&mut f, 50_000, true);
        assert!(s.stop(&mut f));
        assert_eq!(s.in_flight(Dir::In) + s.in_flight(Dir::Out), 0);
        assert_eq!(s.stats.cancelled, 8);
    }

    #[test]
    fn deeper_rings_take_effect_live() {
        let (mut f, mut s) = started(FakeConfig::default());
        s.set_depth(16, 16);
        s.run(&mut f, 50_000, true);
        assert_eq!(f.pending(EP_PCM_IN), 16);
    }

    #[test]
    fn jitter_counts_outliers() {
        let j = jitter(&[5000, 5000, 5100, 5300, 4800], 5000, 166, 0);
        assert_eq!(j.outside, 2);
        assert!(!j.pass());
        assert_eq!(j.max_us, 5300);
    }
}
