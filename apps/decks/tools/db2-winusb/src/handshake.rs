//! The start-up sequence on EP0, as the repo's notes give it (driver plan "Handshake"; the start
//! sequence Dev traced on 6 Nov, identical on 1.0.2 and 1.2.0):
//!
//! SET_INTERFACE alt 1 on interfaces 0 and 1 (SET_CONFIGURATION 1 is done by Windows at
//! enumeration); `'V'` read; `'I'` read; GET_CUR rate on 0x86; SET_CUR 48000 alternating 0x86 /
//! 0x05 (the stock driver sends 5, the plan says 2 are known to work); GET_CUR on both to verify;
//! `'I'` write 0x0032; wait 500 ms; clear the halt on 0x86 then 0x05. There is no start request:
//! streaming is "transfers in flight".
//!
//! Every request is bounded (500 ms guard). A stall is retried up to 10 times, 20 ms apart. A
//! guard expiry is never retried: the run stops and says so.

use crate::protocol::*;
use crate::usb::{Usb, UsbError};
use std::fmt;

#[derive(Clone, Copy, Debug)]
pub struct HandshakeConfig {
    /// Total SET_CUR requests, alternating 0x86, 0x05, 0x86, ... (P1 acceptance: 2).
    pub set_cur_count: u32,
    pub settle_us: u64,
}

impl Default for HandshakeConfig {
    fn default() -> Self {
        HandshakeConfig { set_cur_count: 2, settle_us: HANDSHAKE_SETTLE_US }
    }
}

#[derive(Clone, Debug, Default)]
pub struct HandshakeReport {
    pub version_raw: Vec<u8>,
    pub firmware: Option<Firmware>,
    pub input_before: u8,
    pub rate_before: u32,
    pub rate_after_in: u32,
    pub rate_after_out: u32,
    pub set_cur_sent: u32,
    pub stalls_retried: u32,
}

impl HandshakeReport {
    pub fn rate_verified(&self) -> bool {
        self.rate_after_in == RATE && self.rate_after_out == RATE
    }
}

impl fmt::Display for HandshakeReport {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let v: Vec<String> = self.version_raw.iter().take(3).map(|b| format!("{b:02x}")).collect();
        write!(
            f,
            "V={} (firmware {}), I before={:#04x}, rate before={} Hz, SET_CUR x{}, GET_CUR after: 0x86={} Hz 0x05={} Hz, stalls retried={}",
            v.join(" "),
            self.firmware.map(|x| x.to_string()).unwrap_or_else(|| "?".into()),
            self.input_before,
            self.rate_before,
            self.set_cur_sent,
            self.rate_after_in,
            self.rate_after_out,
            self.stalls_retried
        )
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum HandshakeError {
    /// A request's guard expired: stop; on hardware, pull the cable rather than retry.
    Guard(&'static str),
    /// Still stalling after the retries.
    Stalled(&'static str),
    Usb(&'static str, UsbError),
}

impl fmt::Display for HandshakeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            HandshakeError::Guard(s) => write!(f, "{s}: guard expired (stop; no retry)"),
            HandshakeError::Stalled(s) => write!(f, "{s}: still stalled after {CONTROL_RETRIES} retries"),
            HandshakeError::Usb(s, e) => write!(f, "{s}: {e}"),
        }
    }
}

/// One control request with the stall-retry rule.
pub fn request<U: Usb>(
    usb: &mut U,
    what: &'static str,
    s: Setup,
    data: &mut [u8],
    stalls: &mut u32,
) -> Result<usize, HandshakeError> {
    let mut tries = 0;
    loop {
        match usb.control(s, data) {
            Ok(n) => return Ok(n),
            Err(UsbError::Stall) if tries < CONTROL_RETRIES => {
                tries += 1;
                *stalls += 1;
                usb.sleep_us(CONTROL_RETRY_GAP_US);
            }
            Err(UsbError::Stall) => return Err(HandshakeError::Stalled(what)),
            Err(UsbError::Timeout) => return Err(HandshakeError::Guard(what)),
            Err(e) => return Err(HandshakeError::Usb(what, e)),
        }
    }
}

/// SET_INTERFACE alt 1 on both streaming interfaces.
pub fn select_stream_alts<U: Usb>(usb: &mut U) -> Result<(), HandshakeError> {
    usb.set_alt(IFACE_OUT, ALT_STREAM).map_err(|e| HandshakeError::Usb("SET_INTERFACE 0 alt 1", e))?;
    usb.set_alt(IFACE_IN, ALT_STREAM).map_err(|e| HandshakeError::Usb("SET_INTERFACE 1 alt 1", e))?;
    Ok(())
}

/// The EP0 handshake. The caller must have selected alt 1 and must have no PCM transfer pending
/// (and, after a stop, must have kept 120 ms of quiet).
pub fn run<U: Usb>(usb: &mut U, cfg: &HandshakeConfig) -> Result<HandshakeReport, HandshakeError> {
    let mut r = HandshakeReport::default();
    let mut stalls = 0;

    let mut v = [0u8; VERSION_LEN as usize];
    let n = request(usb, "'V' read", version_read(), &mut v, &mut stalls)?;
    r.version_raw = v[..n].to_vec();
    r.firmware = Firmware::parse(&r.version_raw);

    let mut i = [0u8; 1];
    request(usb, "'I' read", input_read(), &mut i, &mut stalls)?;
    r.input_before = i[0];

    let mut rate = [0u8; 3];
    request(usb, "GET_CUR rate 0x86", rate_get(EP_PCM_IN), &mut rate, &mut stalls)?;
    r.rate_before = rate_from(&rate).unwrap_or(0);

    for k in 0..cfg.set_cur_count {
        let ep = if k % 2 == 0 { EP_PCM_IN } else { EP_PCM_OUT };
        let mut d = rate_bytes(RATE);
        request(usb, "SET_CUR rate", rate_set(ep), &mut d, &mut stalls)?;
        r.set_cur_sent += 1;
    }

    let mut a = [0u8; 3];
    request(usb, "GET_CUR rate 0x86", rate_get(EP_PCM_IN), &mut a, &mut stalls)?;
    r.rate_after_in = rate_from(&a).unwrap_or(0);
    let mut b = [0u8; 3];
    request(usb, "GET_CUR rate 0x05", rate_get(EP_PCM_OUT), &mut b, &mut stalls)?;
    r.rate_after_out = rate_from(&b).unwrap_or(0);

    request(usb, "'I' write", input_write(INPUT_CONFIG), &mut [], &mut stalls)?;
    usb.sleep_us(cfg.settle_us);
    usb.clear_halt(EP_PCM_IN).map_err(|e| HandshakeError::Usb("clear halt 0x86", e))?;
    usb.clear_halt(EP_PCM_OUT).map_err(|e| HandshakeError::Usb("clear halt 0x05", e))?;
    r.stalls_retried = stalls;
    Ok(r)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fake::{FakeConfig, FakeDb2};

    #[test]
    fn handshake_sends_set_cur_twice_and_verifies_48k() {
        let mut f = FakeDb2::new(FakeConfig::default());
        select_stream_alts(&mut f).unwrap();
        let r = run(&mut f, &HandshakeConfig::default()).unwrap();
        assert_eq!(r.firmware, Some(FW_1_2_0));
        assert_eq!(r.input_before, 0x12);
        assert_eq!(r.set_cur_sent, 2);
        assert!(r.rate_verified());
        assert_eq!(f.count("control 22 01 v=0100 i=0086"), 1);
        assert_eq!(f.count("control 22 01 v=0100 i=0005"), 1);
        assert_eq!(f.count("clear_halt"), 2);
        assert!(f.violations.is_empty());
        // 'I' write comes after the verification and before the halts are cleared
        let iw = f.log.iter().position(|l| l.starts_with("control 40 49 v=0032")).unwrap();
        let ch = f.log.iter().position(|l| l.starts_with("clear_halt 0x86")).unwrap();
        assert!(iw < ch);
    }

    #[test]
    fn stalls_are_retried_up_to_ten_times() {
        let mut f = FakeDb2::new(FakeConfig { stall_first_controls: 3, ..FakeConfig::default() });
        select_stream_alts(&mut f).unwrap();
        let r = run(&mut f, &HandshakeConfig::default()).unwrap();
        assert_eq!(r.stalls_retried, 3);

        let mut g = FakeDb2::new(FakeConfig { stall_first_controls: 11, ..FakeConfig::default() });
        select_stream_alts(&mut g).unwrap();
        assert_eq!(run(&mut g, &HandshakeConfig::default()).unwrap_err(), HandshakeError::Stalled("'V' read"));
    }

    #[test]
    fn a_guard_expiry_is_not_retried() {
        let mut f = FakeDb2::new(FakeConfig { controls_hang_when_halted: true, ..FakeConfig::default() });
        select_stream_alts(&mut f).unwrap();
        f.force_halt();
        assert_eq!(run(&mut f, &HandshakeConfig::default()).unwrap_err(), HandshakeError::Guard("'V' read"));
        assert_eq!(f.count("control c0 56"), 1);
    }

    #[test]
    fn set_cur_count_is_configurable_and_alternates() {
        let mut f = FakeDb2::new(FakeConfig::default());
        select_stream_alts(&mut f).unwrap();
        let r = run(&mut f, &HandshakeConfig { set_cur_count: 5, ..HandshakeConfig::default() }).unwrap();
        assert_eq!(r.set_cur_sent, 5);
        assert_eq!(f.count("control 22 01 v=0100 i=0086"), 3);
        assert_eq!(f.count("control 22 01 v=0100 i=0005"), 2);
    }
}
