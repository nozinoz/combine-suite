//! A simulated DB2 for dry runs and unit tests. It runs on a virtual clock, so a "3-minute"
//! stream takes milliseconds.
//!
//! The model is deliberately simple and every behaviour that is not established is a setting:
//! - Each pipe fills (IN) or drains (OUT) one queued transfer at a time at 48 kHz, so a 240-frame
//!   transfer completes 5 ms after it reaches the head of its queue.
//! - **Halt rule** (unknown on the real device; that is what the experiments find out): when a
//!   pipe's queue has been empty for longer than `in_starve_halt_us` / `out_starve_halt_us` while
//!   streaming, the device "halts": IN transfers stay pending forever with no error, OUT completes
//!   slowly (one packet per 500 us, as in the traced 1.0.2 stall). An abort is an orderly stop and
//!   does not count as starvation.
//! - **Revive rule**: which recovery action brings a halted device back (`Revive`).
//! - It records protocol violations (control requests while PCM is pending or inside the 120 ms
//!   quiet window, SET_CUR while streaming) so tests can assert the harness keeps the rules.

use crate::protocol::*;
use crate::usb::{Completion, Status, Usb, UsbError};
use std::collections::VecDeque;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Revive {
    Never,
    AbortResubmit,
    AltCycle,
    ConfigCycle,
    SoftReset,
}

#[derive(Clone, Debug)]
pub struct FakeConfig {
    pub in_starve_halt_us: Option<u64>,
    pub out_starve_halt_us: Option<u64>,
    pub revive: Revive,
    /// Mimic WinUSB refusing to pass SET_CONFIGURATION.
    pub refuse_set_configuration: bool,
    /// Stall the first n control requests (exercises the retry path).
    pub stall_first_controls: u32,
    /// While halted, control requests hang until their guard expires.
    pub controls_hang_when_halted: bool,
    /// `'V'` bytes 0..3.
    pub version: [u8; 3],
    /// How long a re-enumeration after `'r'` takes.
    pub reenumerate_us: u64,
    /// How long one control request takes.
    pub control_us: u64,
}

impl Default for FakeConfig {
    fn default() -> Self {
        FakeConfig {
            in_starve_halt_us: Some(65_000),
            out_starve_halt_us: None,
            revive: Revive::AltCycle,
            refuse_set_configuration: false,
            stall_first_controls: 0,
            controls_hang_when_halted: false,
            version: [0x33, 0x01, 0x14],
            reenumerate_us: 1_500_000,
            control_us: 1_000,
        }
    }
}

#[derive(Default)]
struct Pipe {
    queue: VecDeque<(u64, usize)>,
    head_start: u64,
    empty_since: Option<u64>,
    armed: bool,
}

#[derive(Clone, Copy, PartialEq)]
enum Ev {
    In,
    Out,
    HaltIn,
    HaltOut,
}

pub struct FakeDb2 {
    pub cfg: FakeConfig,
    now: u64,
    next_tag: u64,
    ready: VecDeque<Completion>,
    inp: Pipe,
    outp: Pipe,
    halted: bool,
    alt: [u8; 2],
    in_idle_seen: bool,
    config_zero_seen: bool,
    rates: [u32; 2],
    input_byte: u8,
    gone: bool,
    streamed: bool,
    last_pcm_us: u64,
    /// Every request and pipe action, in order.
    pub log: Vec<String>,
    /// Rule breaks the harness must never commit.
    pub violations: Vec<String>,
    /// When the device halted, if it did.
    pub halted_at: Option<u64>,
}

impl FakeDb2 {
    pub fn new(cfg: FakeConfig) -> FakeDb2 {
        FakeDb2 {
            cfg,
            now: 0,
            next_tag: 1,
            ready: VecDeque::new(),
            inp: Pipe::default(),
            outp: Pipe::default(),
            halted: false,
            alt: [0, 0],
            in_idle_seen: false,
            config_zero_seen: false,
            rates: [0, 0],
            input_byte: 0x12,
            gone: false,
            streamed: false,
            last_pcm_us: 0,
            log: Vec::new(),
            violations: Vec::new(),
            halted_at: None,
        }
    }

    pub fn is_halted(&self) -> bool {
        self.halted
    }

    pub fn count(&self, prefix: &str) -> usize {
        self.log.iter().filter(|l| l.starts_with(prefix)).count()
    }

    pub fn pending(&self, ep: u8) -> usize {
        match ep {
            EP_PCM_IN => self.inp.queue.len(),
            EP_PCM_OUT => self.outp.queue.len(),
            _ => 0,
        }
    }

    /// Forces the halted state (a "natural" stall for the recovery experiment).
    pub fn force_halt(&mut self) {
        self.halt();
    }

    fn halt(&mut self) {
        if !self.halted {
            self.halted = true;
            self.halted_at = Some(self.now);
            self.log.push(format!("halt at {}", self.now));
        }
    }

    fn revive(&mut self, by: Revive) {
        if self.halted && self.cfg.revive == by {
            self.halted = false;
            self.inp.head_start = self.now;
            self.outp.head_start = self.now;
            self.log.push(format!("revived by {by:?}"));
        }
    }

    fn in_us(len: usize) -> u64 {
        frames_us(len / PACKET * IN_FRAMES_PER_PACKET)
    }

    fn out_us(&self, len: usize) -> u64 {
        if self.halted {
            (len / PACKET) as u64 * 500
        } else {
            frames_us(len / PACKET * OUT_FRAMES_PER_PACKET)
        }
    }

    fn next_event(&self) -> Option<(u64, Ev)> {
        if self.gone {
            return None;
        }
        let mut best: Option<(u64, Ev)> = None;
        let mut take = |t: u64, e: Ev| {
            if best.is_none_or(|(b, _)| t < b) {
                best = Some((t, e));
            }
        };
        if !self.halted && self.alt[1] == ALT_STREAM {
            if let Some(&(_, len)) = self.inp.queue.front() {
                take(self.inp.head_start + Self::in_us(len), Ev::In);
            }
        }
        if self.alt[0] == ALT_STREAM {
            if let Some(&(_, len)) = self.outp.queue.front() {
                take(self.outp.head_start + self.out_us(len), Ev::Out);
            }
        }
        if !self.halted {
            if let (true, Some(s), Some(thr)) = (self.inp.armed, self.inp.empty_since, self.cfg.in_starve_halt_us) {
                take(s + thr + 1, Ev::HaltIn);
            }
            if let (true, Some(s), Some(thr)) = (self.outp.armed, self.outp.empty_since, self.cfg.out_starve_halt_us) {
                take(s + thr + 1, Ev::HaltOut);
            }
        }
        best
    }

    fn apply(&mut self, t: u64, e: Ev) {
        self.now = self.now.max(t);
        match e {
            Ev::In | Ev::Out => {
                let (ep, pipe) = if e == Ev::In { (EP_PCM_IN, &mut self.inp) } else { (EP_PCM_OUT, &mut self.outp) };
                let (tag, len) = pipe.queue.pop_front().expect("event implies a queued transfer");
                pipe.head_start = t;
                if pipe.queue.is_empty() {
                    pipe.empty_since = Some(t);
                }
                let data = if ep == EP_PCM_IN { vec![0u8; len] } else { Vec::new() };
                self.last_pcm_us = t;
                self.ready.push_back(Completion { tag, ep, status: Status::Ok, data, at_us: t });
            }
            Ev::HaltIn | Ev::HaltOut => self.halt(),
        }
    }

    fn advance_to(&mut self, t: u64) {
        while let Some((e_t, e)) = self.next_event() {
            if e_t > t {
                break;
            }
            self.apply(e_t, e);
        }
        self.now = self.now.max(t);
    }

    fn cancel(&mut self, ep: u8) {
        let now = self.now;
        let pipe = if ep == EP_PCM_IN { &mut self.inp } else { &mut self.outp };
        let tags: Vec<u64> = pipe.queue.drain(..).map(|(t, _)| t).collect();
        pipe.empty_since = None;
        pipe.armed = false;
        if !tags.is_empty() {
            self.last_pcm_us = now;
        }
        for tag in tags {
            self.ready.push_back(Completion { tag, ep, status: Status::Cancelled, data: Vec::new(), at_us: now });
        }
    }

    fn pcm_pending(&self) -> usize {
        self.inp.queue.len() + self.outp.queue.len()
    }
}

impl Usb for FakeDb2 {
    fn now_us(&mut self) -> u64 {
        self.now
    }

    fn sleep_us(&mut self, us: u64) {
        let t = self.now + us;
        self.advance_to(t);
    }

    fn control(&mut self, s: Setup, data: &mut [u8]) -> Result<usize, UsbError> {
        self.advance_to(self.now);
        if self.gone {
            return Err(UsbError::Gone);
        }
        self.log.push(format!("control {:02x} {:02x} v={:04x} i={:04x}", s.request_type, s.request, s.value, s.index));
        if s.is_vendor_or_class() && self.streamed {
            if self.pcm_pending() > 0 {
                self.violations.push(format!("request {:02x} sent with PCM transfers pending", s.request));
            } else if self.now < self.last_pcm_us + QUIET_US {
                self.violations.push(format!("request {:02x} inside the 120 ms quiet window", s.request));
            }
        }
        if self.cfg.stall_first_controls > 0 {
            self.cfg.stall_first_controls -= 1;
            self.sleep_us(self.cfg.control_us);
            return Err(UsbError::Stall);
        }
        if self.halted && self.cfg.controls_hang_when_halted {
            self.sleep_us(CONTROL_GUARD_MS as u64 * 1000);
            return Err(UsbError::Timeout);
        }
        let n = match (s.request_type, s.request) {
            (0xC0, b'V') => {
                let mut v = [0u8; 15];
                v[..3].copy_from_slice(&self.cfg.version);
                let n = data.len().min(15);
                data[..n].copy_from_slice(&v[..n]);
                n
            }
            (0xC0, b'I') => {
                data[0] = self.input_byte;
                1
            }
            (0x40, b'I') => {
                self.input_byte = s.value as u8;
                0
            }
            (0xA2, 0x81) => {
                let r = if s.index as u8 == EP_PCM_IN { self.rates[1] } else { self.rates[0] };
                data[..3].copy_from_slice(&rate_bytes(r));
                3
            }
            (0x22, 0x01) => {
                let r = rate_from(data).unwrap_or(0);
                if s.index as u8 == EP_PCM_IN {
                    self.rates[1] = r
                } else {
                    self.rates[0] = r
                }
                3
            }
            (0x40, b'r') => {
                self.cancel(EP_PCM_IN);
                self.cancel(EP_PCM_OUT);
                self.revive(Revive::SoftReset);
                self.gone = true;
                0
            }
            (0x00, 0x09) => {
                if self.cfg.refuse_set_configuration {
                    return Err(UsbError::Refused("SET_CONFIGURATION".into()));
                }
                if s.value == 0 {
                    self.cancel(EP_PCM_IN);
                    self.cancel(EP_PCM_OUT);
                    self.alt = [0, 0];
                    self.config_zero_seen = true;
                } else if self.config_zero_seen {
                    self.revive(Revive::ConfigCycle);
                }
                0
            }
            _ => return Err(UsbError::Stall),
        };
        self.sleep_us(self.cfg.control_us);
        Ok(n)
    }

    fn set_alt(&mut self, iface: u8, alt: u8) -> Result<(), UsbError> {
        self.advance_to(self.now);
        if self.gone {
            return Err(UsbError::Gone);
        }
        self.log.push(format!("set_alt {iface} {alt}"));
        let i = (iface as usize).min(1);
        if alt == ALT_IDLE {
            self.cancel(if iface == IFACE_IN { EP_PCM_IN } else { EP_PCM_OUT });
            if iface == IFACE_IN {
                self.in_idle_seen = true;
            }
        } else if iface == IFACE_IN && self.in_idle_seen {
            self.revive(Revive::AltCycle);
        }
        self.alt[i] = alt;
        self.sleep_us(self.cfg.control_us);
        Ok(())
    }

    fn submit(&mut self, ep: u8, buf: Vec<u8>) -> Result<u64, UsbError> {
        self.advance_to(self.now);
        if self.gone {
            return Err(UsbError::Gone);
        }
        if buf.is_empty() || buf.len() % PACKET != 0 {
            return Err(UsbError::Refused(format!("{} bytes is not whole 512-byte packets", buf.len())));
        }
        let iface = match ep {
            EP_PCM_IN => 1,
            EP_PCM_OUT => 0,
            _ => return Err(UsbError::Refused(format!("endpoint {ep:#04x} is never opened"))),
        };
        if self.alt[iface] != ALT_STREAM {
            return Err(UsbError::Refused(format!("interface {iface} is not on alt 1")));
        }
        let pipe = if ep == EP_PCM_IN { &mut self.inp } else { &mut self.outp };
        if pipe.queue.is_empty() {
            pipe.head_start = self.now;
        }
        pipe.empty_since = None;
        pipe.armed = true;
        let tag = self.next_tag;
        self.next_tag += 1;
        pipe.queue.push_back((tag, buf.len()));
        self.streamed = true;
        self.last_pcm_us = self.now;
        Ok(tag)
    }

    fn wait(&mut self, timeout_us: u64) -> Option<Completion> {
        if let Some(c) = self.ready.pop_front() {
            return Some(c);
        }
        let deadline = self.now + timeout_us;
        while let Some((t, e)) = self.next_event() {
            if t > deadline {
                break;
            }
            self.apply(t, e);
            if let Some(c) = self.ready.pop_front() {
                return Some(c);
            }
        }
        self.now = self.now.max(deadline);
        self.ready.pop_front()
    }

    fn abort(&mut self, ep: u8) -> Result<(), UsbError> {
        self.advance_to(self.now);
        self.log.push(format!("abort {ep:#04x}"));
        self.cancel(ep);
        if ep == EP_PCM_IN {
            self.revive(Revive::AbortResubmit);
        }
        Ok(())
    }

    fn clear_halt(&mut self, ep: u8) -> Result<(), UsbError> {
        if self.gone {
            return Err(UsbError::Gone);
        }
        self.log.push(format!("clear_halt {ep:#04x}"));
        Ok(())
    }

    fn reopen(&mut self, within_us: u64) -> Result<(), UsbError> {
        self.log.push("reopen".into());
        if !self.gone {
            return Ok(());
        }
        if within_us < self.cfg.reenumerate_us {
            self.sleep_us(within_us);
            return Err(UsbError::Gone);
        }
        self.sleep_us(self.cfg.reenumerate_us);
        self.gone = false;
        self.alt = [0, 0];
        self.rates = [0, 0];
        self.input_byte = 0x12;
        self.in_idle_seen = false;
        self.config_zero_seen = false;
        self.streamed = false;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn streaming() -> FakeDb2 {
        let mut f = FakeDb2::new(FakeConfig::default());
        f.set_alt(IFACE_OUT, 1).unwrap();
        f.set_alt(IFACE_IN, 1).unwrap();
        f
    }

    #[test]
    fn in_transfers_complete_every_5_ms_in_order() {
        let mut f = streaming();
        let t0 = f.now_us();
        let a = f.submit(EP_PCM_IN, vec![0; 15_360]).unwrap();
        let b = f.submit(EP_PCM_IN, vec![0; 15_360]).unwrap();
        let c1 = f.wait(100_000).unwrap();
        let c2 = f.wait(100_000).unwrap();
        assert_eq!((c1.tag, c2.tag), (a, b));
        assert_eq!(c1.at_us - t0, 5_000);
        assert_eq!(c2.at_us - c1.at_us, 5_000);
        assert_eq!(c1.data.len(), 15_360);
    }

    #[test]
    fn starving_in_past_the_threshold_halts_and_abort_does_not_count() {
        let mut f = streaming();
        f.submit(EP_PCM_IN, vec![0; 15_360]).unwrap();
        f.wait(10_000).unwrap();
        f.sleep_us(60_000);
        assert!(!f.is_halted());
        f.sleep_us(10_000);
        assert!(f.is_halted());
        // a halted IN never completes
        f.submit(EP_PCM_IN, vec![0; 15_360]).unwrap();
        assert!(f.wait(1_000_000).is_none());

        let mut g = streaming();
        g.submit(EP_PCM_IN, vec![0; 15_360]).unwrap();
        g.abort(EP_PCM_IN).unwrap();
        assert_eq!(g.wait(0).unwrap().status, Status::Cancelled);
        g.sleep_us(1_000_000);
        assert!(!g.is_halted(), "an orderly stop is not starvation");
    }

    #[test]
    fn alt_cycle_revives_when_configured() {
        let mut f = streaming();
        f.force_halt();
        f.set_alt(IFACE_IN, 0).unwrap();
        f.set_alt(IFACE_IN, 1).unwrap();
        assert!(!f.is_halted());
    }

    #[test]
    fn soft_reset_makes_the_device_leave_until_reopened() {
        let mut f = streaming();
        f.control(soft_reset(), &mut []).unwrap();
        assert_eq!(f.submit(EP_PCM_IN, vec![0; 512]), Err(UsbError::Gone));
        assert_eq!(f.reopen(100_000), Err(UsbError::Gone));
        f.reopen(5_000_000).unwrap();
        assert_eq!(f.submit(EP_PCM_IN, vec![0; 512]).unwrap_err(), UsbError::Refused("interface 1 is not on alt 1".into()));
    }

    #[test]
    fn records_requests_sent_while_pcm_is_pending() {
        let mut f = streaming();
        f.submit(EP_PCM_OUT, vec![0; 512]).unwrap();
        let mut b = [0u8; 3];
        f.control(rate_get(EP_PCM_IN), &mut b).unwrap();
        assert_eq!(f.violations.len(), 1);
    }
}
