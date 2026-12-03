//! The P1 probe and the three experiments of the HV-036 row, written against [`Usb`] so they run
//! the same on the real device and on the fake.
//!
//! - [`probe`]: P1 acceptance: handshake with SET_CUR x2, GET_CUR verifies 48 kHz, `'V'` reads
//!   1.2.0, a silent stream (3 minutes on hardware) with IN completion jitter within one packet.
//! - [`sweep`] (experiment 1): starve IN only, then OUT only, for 30/50/65/70/100/200 ms each and
//!   find the starvation that halts the device.
//! - [`deep_rings`] (experiment 2): host pauses of 100 and 200 ms with deeper rings (16, 8, 4
//!   transfers of 5 ms): does a deep ring keep the device fed through a pause that halts it at 4?
//! - [`recover`] (experiment 3): at a halt, try in-place recovery in order: abort and resubmit,
//!   SET_INTERFACE alt 0/1, SET_CONFIGURATION 0/1, then `'r'` (only if `'V'` answers). The port
//!   cycle (a cable pull) stays the fallback; WinUSB cannot send one.
//!
//! Each runner stops at the first halt (a halted device makes every later step meaningless) and
//! returns the stream, so a halt found by the sweep can go straight into the recovery ladder.

use crate::handshake::{self, HandshakeConfig, HandshakeError, HandshakeReport};
use crate::protocol::*;
use crate::stream::{jitter, Dir, Hold, Jitter, RunEnd, Stream, StreamConfig};
use crate::usb::{Usb, UsbError};
use std::fmt::Write as _;

#[derive(Clone, Copy, Debug)]
pub struct ExpConfig {
    pub stream: StreamConfig,
    pub handshake: HandshakeConfig,
    /// Clean streaming before the first induced pause.
    pub warmup_us: u64,
    /// How long to watch after a pause or a recovery step.
    pub watch_us: u64,
}

impl Default for ExpConfig {
    fn default() -> Self {
        ExpConfig {
            stream: StreamConfig::default(),
            handshake: HandshakeConfig::default(),
            warmup_us: 2_000_000,
            watch_us: 2_000_000,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ExpError {
    Handshake(HandshakeError),
    Stream(String),
}

impl std::fmt::Display for ExpError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ExpError::Handshake(e) => write!(f, "handshake failed: {e}"),
            ExpError::Stream(s) => write!(f, "stream failed: {s}"),
        }
    }
}

/// Alts, handshake, start streaming.
pub fn open_stream<U: Usb>(usb: &mut U, cfg: &ExpConfig) -> Result<(HandshakeReport, Stream), ExpError> {
    if !cfg.stream.geometry.valid() {
        return Err(ExpError::Stream("geometry must be a multiple of 40 frames".into()));
    }
    handshake::select_stream_alts(usb).map_err(ExpError::Handshake)?;
    let hs = handshake::run(usb, &cfg.handshake).map_err(ExpError::Handshake)?;
    let mut s = Stream::new(cfg.stream);
    s.start(usb).map_err(|e| ExpError::Stream(e.to_string()))?;
    Ok((hs, s))
}

/// Streams until `dir` is no longer held (bounded by 10 s).
fn run_until_released<U: Usb>(usb: &mut U, s: &mut Stream, dir: Dir) -> RunEnd {
    let end = usb.now_us() + 10_000_000;
    while s.is_held(dir) && usb.now_us() < end {
        match s.run(usb, 5_000, true) {
            RunEnd::Elapsed => {}
            other => return other,
        }
    }
    RunEnd::Elapsed
}

#[derive(Clone, Debug)]
pub struct Check {
    pub name: String,
    pub pass: bool,
    pub detail: String,
}

fn check(name: &str, pass: bool, detail: String) -> Check {
    Check { name: name.into(), pass, detail }
}

// ---- P1 probe ------------------------------------------------------------------------------

#[derive(Clone, Debug)]
pub struct ProbeResult {
    pub handshake: HandshakeReport,
    pub end: RunEnd,
    pub jitter_in: Jitter,
    pub jitter_out: Jitter,
    pub in_ok: u64,
    pub out_ok: u64,
    pub failed: u64,
    pub checks: Vec<Check>,
}

impl ProbeResult {
    pub fn pass(&self) -> bool {
        self.checks.iter().all(|c| c.pass)
    }
}

pub fn probe<U: Usb>(usb: &mut U, cfg: &ExpConfig, seconds: u64) -> Result<ProbeResult, ExpError> {
    let (hs, mut s) = open_stream(usb, cfg)?;
    let end = s.run(usb, seconds * 1_000_000, true);
    s.stop(usb);
    let g = cfg.stream.geometry;
    let jin = jitter(&s.stats.in_intervals, g.transfer_us(), in_packet_us(), g.in_depth);
    let jout = jitter(&s.stats.out_intervals, g.transfer_us(), frames_us(OUT_FRAMES_PER_PACKET), g.out_depth);
    let raw: Vec<String> = hs.version_raw.iter().take(3).map(|b| format!("{b:02x}")).collect();
    let checks = vec![
        check(
            "'V' reads audio firmware 1.2.0",
            hs.firmware == Some(FW_1_2_0),
            format!("{} ({})", raw.join(" "), hs.firmware.map(|f| f.to_string()).unwrap_or_else(|| "?".into())),
        ),
        check(
            "SET_CUR sent the configured number of times",
            hs.set_cur_sent == cfg.handshake.set_cur_count,
            format!("{} sent", hs.set_cur_sent),
        ),
        check(
            "GET_CUR reads 48000 Hz on 0x86 and 0x05",
            hs.rate_verified(),
            format!("0x86={} 0x05={}", hs.rate_after_in, hs.rate_after_out),
        ),
        check("stream ran the full time without an IN halt", end == RunEnd::Elapsed, format!("{end:?}")),
        check(
            "IN completion interval within one packet of nominal",
            jin.pass(),
            format!(
                "n={} min={} max={} mean={:.1} us, nominal {} +- {} us, outside={}",
                jin.n, jin.min_us, jin.max_us, jin.mean_us, jin.nominal_us, jin.tol_us, jin.outside
            ),
        ),
        check("no failed transfers", s.stats.failed == 0, format!("{} failed", s.stats.failed)),
    ];
    Ok(ProbeResult {
        handshake: hs,
        end,
        jitter_in: jin,
        jitter_out: jout,
        in_ok: s.stats.in_ok,
        out_ok: s.stats.out_ok,
        failed: s.stats.failed,
        checks,
    })
}

// ---- Experiment 1: starvation sweep --------------------------------------------------------

#[derive(Clone, Debug)]
pub struct SweepConfig {
    pub exp: ExpConfig,
    pub dirs: Vec<Dir>,
    /// Starvation targets: time the ring stands empty, after it has drained.
    pub starve_ms: Vec<u32>,
}

impl Default for SweepConfig {
    fn default() -> Self {
        SweepConfig { exp: ExpConfig::default(), dirs: vec![Dir::In, Dir::Out], starve_ms: vec![30, 50, 65, 70, 100, 200] }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SweepStep {
    pub dir: Dir,
    pub target_ms: u32,
    /// Measured: how long the ring actually stood empty.
    pub starved_us: u64,
    pub survived: bool,
    /// For OUT steps: OUT completions came back after the starvation.
    pub out_resumed: bool,
}

#[derive(Clone, Debug)]
pub struct SweepResult {
    pub handshake: HandshakeReport,
    pub steps: Vec<SweepStep>,
    /// The first starvation that halted the device (the stream is left halted).
    pub halted_on: Option<(Dir, u32)>,
}

/// One controlled starvation of `dir`, then a watch. Returns the step.
pub fn starve_once<U: Usb>(usb: &mut U, s: &mut Stream, cfg: &ExpConfig, dir: Dir, ms: u32) -> SweepStep {
    s.reset_stats();
    s.hold(dir, Hold::Starve { us: ms as u64 * 1000, drained_at: None });
    let mut end = run_until_released(usb, s, dir);
    if end == RunEnd::Elapsed {
        end = s.run(usb, cfg.watch_us, true);
    }
    let starved_us = match dir {
        Dir::In => s.stats.starved_in_max_us,
        Dir::Out => s.stats.starved_out_max_us,
    };
    let out_resumed = s.stats.out_ok > 0;
    let survived = end == RunEnd::Elapsed && (dir == Dir::In || out_resumed);
    SweepStep { dir, target_ms: ms, starved_us, survived, out_resumed }
}

pub fn sweep<U: Usb>(usb: &mut U, cfg: &SweepConfig) -> Result<(SweepResult, Stream), ExpError> {
    let (hs, mut s) = open_stream(usb, &cfg.exp)?;
    if s.run(usb, cfg.exp.warmup_us, true) != RunEnd::Elapsed {
        return Err(ExpError::Stream("halted during the warm-up, before any pause".into()));
    }
    let mut steps = Vec::new();
    let mut halted_on = None;
    let mut targets = cfg.starve_ms.clone();
    targets.sort_unstable();
    'outer: for &dir in &cfg.dirs {
        for &ms in &targets {
            let st = starve_once(usb, &mut s, &cfg.exp, dir, ms);
            let survived = st.survived;
            steps.push(st);
            if !survived {
                halted_on = Some((dir, ms));
                break 'outer;
            }
        }
    }
    Ok((SweepResult { handshake: hs, steps, halted_on }, s))
}

// ---- Experiment 2: deep rings --------------------------------------------------------------

#[derive(Clone, Debug)]
pub struct DeepConfig {
    pub exp: ExpConfig,
    /// Ring depths, tried deepest first.
    pub depths: Vec<usize>,
    /// Host pauses (both pipes frozen), tried shortest first.
    pub freeze_ms: Vec<u32>,
}

impl Default for DeepConfig {
    fn default() -> Self {
        DeepConfig { exp: ExpConfig::default(), depths: vec![16, 8, 4], freeze_ms: vec![100, 200] }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DeepStep {
    pub depth: usize,
    pub freeze_ms: u32,
    pub cover_ms: u64,
    pub starved_in_us: u64,
    pub starved_out_us: u64,
    pub survived: bool,
}

#[derive(Clone, Debug)]
pub struct DeepResult {
    pub handshake: HandshakeReport,
    pub steps: Vec<DeepStep>,
    pub halted_on: Option<(usize, u32)>,
}

pub fn deep_rings<U: Usb>(usb: &mut U, cfg: &DeepConfig) -> Result<(DeepResult, Stream), ExpError> {
    let (hs, mut s) = open_stream(usb, &cfg.exp)?;
    if s.run(usb, cfg.exp.warmup_us, true) != RunEnd::Elapsed {
        return Err(ExpError::Stream("halted during the warm-up, before any pause".into()));
    }
    let mut depths = cfg.depths.clone();
    depths.sort_unstable_by(|a, b| b.cmp(a));
    let mut freezes = cfg.freeze_ms.clone();
    freezes.sort_unstable();
    let mut steps = Vec::new();
    let mut halted_on = None;
    'outer: for &ms in &freezes {
        for &d in &depths {
            s.set_depth(d, d);
            // let the ring settle at the new depth
            if s.run(usb, 500_000, true) != RunEnd::Elapsed {
                halted_on = Some((d, ms));
                break 'outer;
            }
            s.reset_stats();
            let until = usb.now_us() + ms as u64 * 1000;
            s.hold(Dir::In, Hold::Until(until));
            s.hold(Dir::Out, Hold::Until(until));
            let mut end = run_until_released(usb, &mut s, Dir::In);
            if end == RunEnd::Elapsed {
                end = s.run(usb, cfg.exp.watch_us, true);
            }
            let survived = end == RunEnd::Elapsed;
            let mut g = cfg.exp.stream.geometry;
            g.in_depth = d;
            steps.push(DeepStep {
                depth: d,
                freeze_ms: ms,
                cover_ms: g.in_cover_us() / 1000,
                starved_in_us: s.stats.starved_in_max_us,
                starved_out_us: s.stats.starved_out_max_us,
                survived,
            });
            if !survived {
                halted_on = Some((d, ms));
                break 'outer;
            }
        }
    }
    Ok((DeepResult { handshake: hs, steps, halted_on }, s))
}

// ---- Experiment 3: in-place recovery -------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Rung {
    /// Abort both PCM pipes, reset them, resubmit (the stock driver's own mid-stall try).
    AbortResubmit,
    /// SET_INTERFACE alt 0 then alt 1 on both streaming interfaces, handshake, resubmit.
    AltCycle,
    /// SET_CONFIGURATION 0 then 1, alt 1, handshake, resubmit (WinUSB may refuse it).
    ConfigCycle,
    /// `'V'` must answer first; then `'r'`, wait for re-enumeration, reopen, handshake.
    SoftReset,
}

pub const ALL_RUNGS: [Rung; 4] = [Rung::AbortResubmit, Rung::AltCycle, Rung::ConfigCycle, Rung::SoftReset];

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Outcome {
    /// IN completions came back, the first one `after_us` after the rung started.
    Revived { after_us: u64 },
    NoEffect,
    Refused(String),
    /// A request's guard expired: the ladder stops (pull the cable, never retry).
    GuardExpired(String),
    /// The device left and did not come back in time.
    DeviceGone,
    Failed(String),
}

#[derive(Clone, Debug)]
pub struct RungResult {
    pub rung: Rung,
    pub outcome: Outcome,
}

#[derive(Clone, Debug)]
pub struct RecoverConfig {
    pub exp: ExpConfig,
    /// Starve this pipe for this long to induce the halt (None: the stream is already halted).
    pub induce: Option<(Dir, u32)>,
    pub rungs: Vec<Rung>,
    /// How long to wait for the device to come back after `'r'`.
    pub reenumerate_us: u64,
}

impl Default for RecoverConfig {
    fn default() -> Self {
        RecoverConfig { exp: ExpConfig::default(), induce: Some((Dir::In, 200)), rungs: ALL_RUNGS.to_vec(), reenumerate_us: 5_000_000 }
    }
}

#[derive(Clone, Debug)]
pub struct RecoverResult {
    pub induced: Option<SweepStep>,
    pub halt_confirmed: bool,
    pub rungs: Vec<RungResult>,
    pub revived_by: Option<Rung>,
    pub advice: String,
}

pub const PORT_CYCLE_ADVICE: &str = "fallback: the port cycle. Pull the DB2's USB cable for 2 s and plug it back in \
     (WinUSB cannot send a port cycle; Device Manager disable/enable is the other option).";

fn hs_outcome(e: HandshakeError) -> Outcome {
    match e {
        HandshakeError::Guard(s) => Outcome::GuardExpired(s.into()),
        HandshakeError::Usb(_, UsbError::Gone) => Outcome::DeviceGone,
        other => Outcome::Failed(other.to_string()),
    }
}

fn usb_outcome(what: &str, e: UsbError) -> Outcome {
    match e {
        UsbError::Timeout => Outcome::GuardExpired(what.into()),
        UsbError::Gone => Outcome::DeviceGone,
        UsbError::Refused(s) => Outcome::Refused(format!("{what}: {s}")),
        other => Outcome::Failed(format!("{what}: {other}")),
    }
}

fn restart_device<U: Usb>(usb: &mut U, hc: &HandshakeConfig) -> Result<(), Outcome> {
    handshake::select_stream_alts(usb).map_err(hs_outcome)?;
    handshake::run(usb, hc).map_err(hs_outcome)?;
    Ok(())
}

/// The rung's own actions. The stream is stopped and 120 ms of quiet have passed.
fn do_rung<U: Usb>(usb: &mut U, rung: Rung, cfg: &RecoverConfig) -> Result<(), Outcome> {
    let hc = &cfg.exp.handshake;
    match rung {
        Rung::AbortResubmit => {
            usb.clear_halt(EP_PCM_IN).map_err(|e| usb_outcome("reset pipe 0x86", e))?;
            usb.clear_halt(EP_PCM_OUT).map_err(|e| usb_outcome("reset pipe 0x05", e))?;
            Ok(())
        }
        Rung::AltCycle => {
            usb.set_alt(IFACE_OUT, ALT_IDLE).map_err(|e| usb_outcome("SET_INTERFACE 0 alt 0", e))?;
            usb.set_alt(IFACE_IN, ALT_IDLE).map_err(|e| usb_outcome("SET_INTERFACE 1 alt 0", e))?;
            usb.sleep_us(50_000);
            restart_device(usb, hc)
        }
        Rung::ConfigCycle => {
            usb.control(set_configuration(0), &mut []).map_err(|e| usb_outcome("SET_CONFIGURATION 0", e))?;
            usb.sleep_us(50_000);
            usb.control(set_configuration(1), &mut []).map_err(|e| usb_outcome("SET_CONFIGURATION 1", e))?;
            restart_device(usb, hc)
        }
        Rung::SoftReset => {
            let mut v = [0u8; VERSION_LEN as usize];
            match usb.control(version_read(), &mut v) {
                Ok(_) => {}
                Err(UsbError::Timeout) => return Err(Outcome::GuardExpired("'V' read before 'r'".into())),
                Err(e) => return Err(Outcome::Refused(format!("'V' did not answer ({e}), so 'r' was not sent"))),
            }
            match usb.control(soft_reset(), &mut []) {
                // the device may leave before the status stage completes
                Ok(_) | Err(UsbError::Gone) | Err(UsbError::Os(_)) | Err(UsbError::Stall) => {}
                Err(e) => return Err(usb_outcome("'r'", e)),
            }
            usb.reopen(cfg.reenumerate_us).map_err(|_| Outcome::DeviceGone)?;
            restart_device(usb, hc)
        }
    }
}

/// Runs the ladder. `existing`: a stream left halted by [`sweep`] (then `cfg.induce` is ignored).
pub fn recover<U: Usb>(usb: &mut U, cfg: &RecoverConfig, existing: Option<Stream>) -> Result<RecoverResult, ExpError> {
    let mut induced = None;
    let mut s = match existing {
        Some(s) => s,
        None => {
            let (_, mut s) = open_stream(usb, &cfg.exp)?;
            if s.run(usb, cfg.exp.warmup_us, true) != RunEnd::Elapsed {
                return Err(ExpError::Stream("halted during the warm-up, before any pause".into()));
            }
            if let Some((dir, ms)) = cfg.induce {
                let st = starve_once(usb, &mut s, &cfg.exp, dir, ms);
                induced = Some(st);
            }
            s
        }
    };
    // confirm: the watchdog must fire
    let halt_us = cfg.exp.stream.halt_us;
    let halt_confirmed = matches!(s.run(usb, halt_us + 200_000, true), RunEnd::Halted { .. });
    let mut result = RecoverResult { induced, halt_confirmed, rungs: Vec::new(), revived_by: None, advice: String::new() };
    if !halt_confirmed {
        s.stop(usb);
        result.advice = "the device did not halt, so there was nothing to recover; raise the starvation or wait for a real stall".into();
        return Ok(result);
    }

    for &rung in &cfg.rungs {
        let t0 = usb.now_us();
        if !s.stop(usb) {
            result.rungs.push(RungResult { rung, outcome: Outcome::Failed("transfers still pending 1 s after the abort".into()) });
            result.advice = format!("stopped: pipes would not drain. {PORT_CYCLE_ADVICE}");
            return Ok(result);
        }
        usb.sleep_us(QUIET_US);
        let outcome = match do_rung(usb, rung, cfg) {
            Err(o) => o,
            Ok(()) => {
                s.reset_stats();
                match s.start(usb) {
                    Err(e) => usb_outcome("resubmit", e),
                    Ok(()) => match s.run(usb, cfg.exp.watch_us, true) {
                        RunEnd::Elapsed if s.stats.in_ok > 0 => {
                            Outcome::Revived { after_us: s.stats.first_in_at.unwrap_or(t0).saturating_sub(t0) }
                        }
                        RunEnd::Gone => Outcome::DeviceGone,
                        _ => Outcome::NoEffect,
                    },
                }
            }
        };
        let stop_ladder = matches!(outcome, Outcome::GuardExpired(_) | Outcome::DeviceGone);
        let revived = matches!(outcome, Outcome::Revived { .. });
        result.rungs.push(RungResult { rung, outcome });
        if revived {
            result.revived_by = Some(rung);
            result.advice = format!("{rung:?} brought the IN stream back in place");
            s.stop(usb);
            return Ok(result);
        }
        if stop_ladder {
            result.advice = format!("ladder stopped at {rung:?}. {PORT_CYCLE_ADVICE}");
            s.stop(usb);
            return Ok(result);
        }
    }
    s.stop(usb);
    result.advice = format!("no in-place rung revived the device. {PORT_CYCLE_ADVICE}");
    Ok(result)
}

// ---- Reports -------------------------------------------------------------------------------

pub fn probe_report(r: &ProbeResult) -> String {
    let mut o = String::new();
    let _ = writeln!(o, "P1 probe: {}", if r.pass() { "PASS" } else { "FAIL" });
    let _ = writeln!(o, "  handshake: {}", r.handshake);
    for c in &r.checks {
        let _ = writeln!(o, "  [{}] {}: {}", if c.pass { "ok" } else { "FAIL" }, c.name, c.detail);
    }
    let j = &r.jitter_out;
    let _ = writeln!(
        o,
        "  OUT (not judged): n={} min={} max={} mean={:.1} us; completions IN={} OUT={} failed={}",
        j.n, j.min_us, j.max_us, j.mean_us, r.in_ok, r.out_ok, r.failed
    );
    o
}

pub fn sweep_report(r: &SweepResult) -> String {
    let mut o = String::new();
    let _ = writeln!(o, "Experiment 1, starvation sweep (handshake: {})", r.handshake);
    for st in &r.steps {
        let _ = writeln!(
            o,
            "  {:<3} starve {:>3} ms: ring empty {:>6.1} ms -> {}{}",
            st.dir.name(),
            st.target_ms,
            st.starved_us as f64 / 1000.0,
            if st.survived { "survived" } else { "HALTED" },
            if st.dir == Dir::Out && !st.out_resumed { " (OUT did not resume)" } else { "" }
        );
    }
    match r.halted_on {
        Some((d, ms)) => {
            let _ = writeln!(o, "  result: starving {} for {ms} ms halts the device", d.name());
        }
        None => {
            let _ = writeln!(o, "  result: no starvation in the list halted the device");
        }
    }
    o
}

pub fn deep_report(r: &DeepResult) -> String {
    let mut o = String::new();
    let _ = writeln!(o, "Experiment 2, deep rings (handshake: {})", r.handshake);
    for st in &r.steps {
        let _ = writeln!(
            o,
            "  freeze {:>3} ms, depth {:>2} (covers {:>3} ms): IN empty {:>6.1} ms, OUT empty {:>6.1} ms -> {}",
            st.freeze_ms,
            st.depth,
            st.cover_ms,
            st.starved_in_us as f64 / 1000.0,
            st.starved_out_us as f64 / 1000.0,
            if st.survived { "survived" } else { "HALTED" }
        );
    }
    match r.halted_on {
        Some((d, ms)) => {
            let _ = writeln!(o, "  result: a {ms} ms host pause halts the device at depth {d}");
        }
        None => {
            let _ = writeln!(o, "  result: every depth survived every pause");
        }
    }
    o
}

pub fn recover_report(r: &RecoverResult) -> String {
    let mut o = String::new();
    let _ = writeln!(o, "Experiment 3, in-place recovery");
    if let Some(st) = &r.induced {
        let _ = writeln!(
            o,
            "  induced: {} starved {:.1} ms -> {}",
            st.dir.name(),
            st.starved_us as f64 / 1000.0,
            if st.survived { "survived" } else { "halted" }
        );
    }
    let _ = writeln!(o, "  halt confirmed by the IN watchdog: {}", r.halt_confirmed);
    for rr in &r.rungs {
        let _ = writeln!(o, "  {:?}: {:?}", rr.rung, rr.outcome);
    }
    let _ = writeln!(o, "  {}", r.advice);
    o
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fake::{FakeConfig, FakeDb2, Revive};

    fn quick() -> ExpConfig {
        ExpConfig { warmup_us: 500_000, watch_us: 1_000_000, ..ExpConfig::default() }
    }

    #[test]
    fn probe_passes_on_a_healthy_1_2_0_device() {
        let mut f = FakeDb2::new(FakeConfig::default());
        let r = probe(&mut f, &quick(), 180).unwrap();
        assert!(r.pass(), "{}", probe_report(&r));
        assert_eq!(r.jitter_in.n as u64, r.in_ok - 1 - 4);
        assert!(r.in_ok >= 35_990, "3 minutes at 200 transfers/s");
        assert!(f.violations.is_empty(), "{:?}", f.violations);
    }

    #[test]
    fn probe_fails_on_1_0_2_firmware() {
        let mut f = FakeDb2::new(FakeConfig { version: [0x33, 0x01, 0x02], ..FakeConfig::default() });
        let r = probe(&mut f, &quick(), 2).unwrap();
        assert!(!r.pass());
        assert!(!r.checks[0].pass);
        assert!(r.checks[1..].iter().all(|c| c.pass));
    }

    #[test]
    fn a_halt_after_the_start_is_seen_by_the_watchdog() {
        let mut f = FakeDb2::new(FakeConfig::default());
        let (_, mut s) = open_stream(&mut f, &quick()).unwrap();
        s.run(&mut f, 100_000, true);
        f.force_halt();
        assert!(matches!(s.run(&mut f, 2_000_000, true), RunEnd::Halted { .. }));
    }

    #[test]
    fn sweep_finds_the_in_starvation_threshold() {
        let mut f = FakeDb2::new(FakeConfig { in_starve_halt_us: Some(65_000), ..FakeConfig::default() });
        let cfg = SweepConfig { exp: quick(), ..SweepConfig::default() };
        let (r, _) = sweep(&mut f, &cfg).unwrap();
        assert_eq!(r.halted_on, Some((Dir::In, 70)), "{}", sweep_report(&r));
        let ok: Vec<u32> = r.steps.iter().filter(|s| s.survived).map(|s| s.target_ms).collect();
        assert_eq!(ok, vec![30, 50, 65]);
        for st in &r.steps {
            assert!(st.starved_us.abs_diff(st.target_ms as u64 * 1000) <= 1_000, "{st:?}");
        }
        assert!(f.is_halted());
        assert!(f.violations.is_empty());
    }

    #[test]
    fn sweep_moves_on_to_out_when_in_survives() {
        let mut f = FakeDb2::new(FakeConfig {
            in_starve_halt_us: None,
            out_starve_halt_us: Some(90_000),
            ..FakeConfig::default()
        });
        let cfg = SweepConfig { exp: quick(), ..SweepConfig::default() };
        let (r, _) = sweep(&mut f, &cfg).unwrap();
        assert_eq!(r.halted_on, Some((Dir::Out, 100)));
        assert_eq!(r.steps.iter().filter(|s| s.dir == Dir::In).count(), 6);
        assert!(r.steps.iter().filter(|s| s.dir == Dir::Out && s.survived).all(|s| s.out_resumed));
    }

    #[test]
    fn sweep_reports_no_halt_when_the_device_tolerates_everything() {
        let mut f = FakeDb2::new(FakeConfig { in_starve_halt_us: None, ..FakeConfig::default() });
        let cfg = SweepConfig { exp: quick(), ..SweepConfig::default() };
        let (r, _) = sweep(&mut f, &cfg).unwrap();
        assert_eq!(r.halted_on, None);
        assert_eq!(r.steps.len(), 12);
    }

    #[test]
    fn deep_rings_survive_a_pause_that_halts_depth_four() {
        let mut f = FakeDb2::new(FakeConfig { in_starve_halt_us: Some(65_000), ..FakeConfig::default() });
        let cfg = DeepConfig { exp: quick(), ..DeepConfig::default() };
        let (r, _) = deep_rings(&mut f, &cfg).unwrap();
        // 100 ms: depth 16 covers 80 (20 empty), 8 covers 40 (60 empty) -> survive; 4 covers 20 (80) -> halt
        assert_eq!(r.halted_on, Some((4, 100)), "{}", deep_report(&r));
        assert_eq!(r.steps.len(), 3);
        assert!(r.steps[0].survived && r.steps[1].survived && !r.steps[2].survived);
        assert!(r.steps[0].starved_in_us.abs_diff(20_000) <= 1_000, "{:?}", r.steps[0]);
        assert!(f.violations.is_empty());
    }

    #[test]
    fn deep_rings_with_a_tolerant_device_run_every_step() {
        let mut f = FakeDb2::new(FakeConfig { in_starve_halt_us: None, ..FakeConfig::default() });
        let cfg = DeepConfig { exp: quick(), ..DeepConfig::default() };
        let (r, _) = deep_rings(&mut f, &cfg).unwrap();
        assert_eq!(r.halted_on, None);
        assert_eq!(r.steps.len(), 6);
    }

    fn ladder(revive: Revive, refuse_config: bool) -> (RecoverResult, FakeDb2) {
        let mut f = FakeDb2::new(FakeConfig { revive, refuse_set_configuration: refuse_config, ..FakeConfig::default() });
        let cfg = RecoverConfig { exp: quick(), ..RecoverConfig::default() };
        let r = recover(&mut f, &cfg, None).unwrap();
        (r, f)
    }

    #[test]
    fn ladder_stops_at_the_alt_cycle_when_that_revives() {
        let (r, f) = ladder(Revive::AltCycle, false);
        assert!(r.halt_confirmed);
        assert_eq!(r.revived_by, Some(Rung::AltCycle), "{}", recover_report(&r));
        assert_eq!(r.rungs[0].outcome, Outcome::NoEffect);
        assert!(matches!(r.rungs[1].outcome, Outcome::Revived { after_us } if after_us < 1_000_000));
        assert_eq!(r.rungs.len(), 2);
        assert!(f.violations.is_empty(), "{:?}", f.violations);
        assert_eq!(f.count("control 40 72"), 0, "'r' never sent");
    }

    #[test]
    fn ladder_reaches_the_config_cycle_and_skips_a_refusal() {
        let (r, _) = ladder(Revive::ConfigCycle, false);
        assert_eq!(r.revived_by, Some(Rung::ConfigCycle));
        let (r, f) = ladder(Revive::SoftReset, true);
        assert!(matches!(r.rungs[2].outcome, Outcome::Refused(_)), "{:?}", r.rungs[2]);
        assert_eq!(r.revived_by, Some(Rung::SoftReset));
        assert_eq!(f.count("control c0 56"), 4, "'V' at start, in the alt cycle's handshake, before 'r', after reopen");
        assert!(f.violations.is_empty(), "{:?}", f.violations);
    }

    #[test]
    fn ladder_falls_back_to_the_port_cycle() {
        let (r, _) = ladder(Revive::Never, false);
        assert_eq!(r.revived_by, None);
        assert_eq!(r.rungs.len(), 4);
        assert!(r.advice.contains("port cycle"));
    }

    #[test]
    fn ladder_stops_on_a_guard_expiry() {
        let mut f = FakeDb2::new(FakeConfig { revive: Revive::Never, controls_hang_when_halted: true, ..FakeConfig::default() });
        let cfg = RecoverConfig { exp: quick(), ..RecoverConfig::default() };
        let r = recover(&mut f, &cfg, None).unwrap();
        assert!(matches!(r.rungs.last().unwrap().outcome, Outcome::GuardExpired(_)), "{}", recover_report(&r));
        assert_eq!(r.rungs.len(), 2, "abort+resubmit (no control request), then the alt cycle's handshake hangs");
        assert!(r.advice.contains("Pull the DB2's USB cable"));
    }

    #[test]
    fn ladder_continues_from_a_sweep_halt() {
        let mut f = FakeDb2::new(FakeConfig { revive: Revive::AbortResubmit, ..FakeConfig::default() });
        let (sw, s) = sweep(&mut f, &SweepConfig { exp: quick(), ..SweepConfig::default() }).unwrap();
        assert!(sw.halted_on.is_some());
        let r = recover(&mut f, &RecoverConfig { exp: quick(), ..RecoverConfig::default() }, Some(s)).unwrap();
        assert!(r.induced.is_none());
        assert_eq!(r.revived_by, Some(Rung::AbortResubmit));
    }

    #[test]
    fn recover_says_so_when_no_halt_could_be_induced() {
        let mut f = FakeDb2::new(FakeConfig { in_starve_halt_us: None, ..FakeConfig::default() });
        let r = recover(&mut f, &RecoverConfig { exp: quick(), ..RecoverConfig::default() }, None).unwrap();
        assert!(!r.halt_confirmed);
        assert!(r.rungs.is_empty());
    }
}
