//! What the repo's notes establish about the DB2 on USB, audio firmware 1.2.0.
//!
//! Sources (repo only): `reference/handoff/db2-driver-plan.md` "Protocol facts to implement",
//! `reference/parity/db2-root-cause.md` sections 2 (Tier 1), 4.4 and 5/5.1, and the start
//! sequence Dev traced on 6 Nov (HV-032 row). Each constant says which fact it encodes.

use std::fmt;

/// `USB\VID_0A4A&PID_FFD2`, high speed, composite with two vendor-class interfaces.
pub const VID: u16 = 0x0A4A;
pub const PID: u16 = 0xFFD2;

/// Interface 0, alt 1: PCM OUT (EP 0x05), MIDI IN (0x83), bulk OUT (0x04), isoc OUT (0x02).
pub const IFACE_OUT: u8 = 0;
/// Interface 1, alt 1: PCM IN (EP 0x86). Reached through `WinUsb_GetAssociatedInterface`.
pub const IFACE_IN: u8 = 1;
/// The streaming alternate setting on both interfaces; alt 0 is the idle setting.
pub const ALT_STREAM: u8 = 1;
pub const ALT_IDLE: u8 = 0;

/// PCM OUT: interrupt, 512 B, bInterval 1 on 1.2.0 (bulk on 1.0.2).
pub const EP_PCM_OUT: u8 = 0x05;
/// PCM IN: interrupt, 512 B, bInterval 1 on 1.2.0 (bulk on 1.0.2). The pipe that hangs.
pub const EP_PCM_IN: u8 = 0x86;
/// MIDI IN (bulk) and the bulk OUT pipe: P5 only, the harness never opens them.
pub const EP_MIDI_IN: u8 = 0x83;
pub const EP_BULK_OUT: u8 = 0x04;
/// Isochronous OUT: unused on 1.2.0 (0 transfers in the traced baseline). Never opened.
pub const EP_ISO_OUT: u8 = 0x02;

/// Every PCM packet is 512 bytes; transfers must be whole packets.
pub const PACKET: usize = 512;
pub const RATE: u32 = 48_000;
pub const CHANNELS: usize = 8;
/// IN packet: 8 frames of 64 bytes.
pub const IN_FRAMES_PER_PACKET: usize = 8;
pub const IN_FRAME_BYTES: usize = 64;
/// OUT packet: 10 frames of 48 bytes, then the MIDI slot, the control byte and 30 bytes of pad.
pub const OUT_FRAMES_PER_PACKET: usize = 10;
pub const OUT_FRAME_BYTES: usize = 48;
pub const OUT_MIDI_SLOT: usize = 480;
pub const OUT_CONTROL: usize = 481;
pub const MIDI_IDLE: u8 = 0xFD;
pub const CONTROL_IDLE: u8 = 0xFF;

/// The "quiet rule": at least 120 ms with no PCM transfer before any control request after a
/// stop, and no SET_CUR while streaming.
pub const QUIET_US: u64 = 120_000;
/// Stalled control requests are retried at most 10 times, 20 ms apart.
pub const CONTROL_RETRIES: u32 = 10;
pub const CONTROL_RETRY_GAP_US: u64 = 20_000;
/// Every control request is bounded: WinUSB's pipe-0 timeout is set to this.
pub const CONTROL_GUARD_MS: u32 = 500;
/// After the `'I'` write the device is given 500 ms before the halts are cleared.
pub const HANDSHAKE_SETTLE_US: u64 = 500_000;
/// `'V'` answers 15 bytes.
pub const VERSION_LEN: u16 = 15;
/// `'I'` write value the stock driver sends at start (bits 0x10 and 0x20 set the capture
/// packing, bit 0x02 internal clock).
pub const INPUT_CONFIG: u16 = 0x0032;

/// A control request's setup packet.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Setup {
    pub request_type: u8,
    pub request: u8,
    pub value: u16,
    pub index: u16,
    pub length: u16,
}

impl Setup {
    /// Device-to-host (has an IN data stage).
    pub fn is_in(&self) -> bool {
        self.request_type & 0x80 != 0
    }
    /// A vendor or class request (bits 5-6 of bmRequestType not "standard").
    pub fn is_vendor_or_class(&self) -> bool {
        self.request_type & 0x60 != 0
    }
    pub fn is_rate_set(&self) -> bool {
        self.request_type == 0x22 && self.request == 0x01 && self.value == 0x0100
    }
    pub fn is_soft_reset(&self) -> bool {
        self.request_type == 0x40 && self.request == b'r'
    }
    pub fn is_set_configuration(&self) -> bool {
        self.request_type == 0x00 && self.request == 0x09
    }
}

/// Vendor `'V'` read: firmware version, 15 bytes.
pub fn version_read() -> Setup {
    Setup { request_type: 0xC0, request: b'V', value: 0, index: 0, length: VERSION_LEN }
}

/// Vendor `'I'` read: one status byte (the DB2 answers 0x12 before the start write).
pub fn input_read() -> Setup {
    Setup { request_type: 0xC0, request: b'I', value: 0, index: 0, length: 1 }
}

/// Vendor `'I'` write with no data stage; the value travels in wValue.
pub fn input_write(value: u16) -> Setup {
    Setup { request_type: 0x40, request: b'I', value, index: 0, length: 0 }
}

/// Class GET_CUR of the sampling rate on an endpoint (3 bytes, little endian).
pub fn rate_get(ep: u8) -> Setup {
    Setup { request_type: 0xA2, request: 0x81, value: 0x0100, index: ep as u16, length: 3 }
}

/// Class SET_CUR of the sampling rate on an endpoint (3 bytes, little endian).
pub fn rate_set(ep: u8) -> Setup {
    Setup { request_type: 0x22, request: 0x01, value: 0x0100, index: ep as u16, length: 3 }
}

/// Vendor `'r'` soft reset, no data: the stock driver's last resort. The device re-enumerates.
pub fn soft_reset() -> Setup {
    Setup { request_type: 0x40, request: b'r', value: 0, index: 0, length: 0 }
}

/// Standard SET_CONFIGURATION. WinUSB may refuse to pass it; the harness records that.
pub fn set_configuration(config: u8) -> Setup {
    Setup { request_type: 0x00, request: 0x09, value: config as u16, index: 0, length: 0 }
}

pub fn rate_bytes(rate: u32) -> [u8; 3] {
    [rate as u8, (rate >> 8) as u8, (rate >> 16) as u8]
}

pub fn rate_from(b: &[u8]) -> Option<u32> {
    (b.len() >= 3).then(|| b[0] as u32 | (b[1] as u32) << 8 | (b[2] as u32) << 16)
}

/// Audio firmware version from a `'V'` answer: byte 1 is the major, byte 2 holds minor*10+patch
/// (`33 01 14` = 1.2.0, `33 01 02` = 1.0.2).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Firmware {
    pub major: u8,
    pub minor: u8,
    pub patch: u8,
}

pub const FW_1_2_0: Firmware = Firmware { major: 1, minor: 2, patch: 0 };

impl Firmware {
    pub fn parse(v: &[u8]) -> Option<Firmware> {
        (v.len() >= 3).then(|| Firmware { major: v[1], minor: v[2] / 10, patch: v[2] % 10 })
    }
}

impl fmt::Display for Firmware {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}.{}.{}", self.major, self.minor, self.patch)
    }
}

/// Transfer geometry: frames per transfer and how many transfers are kept in flight per pipe.
/// The stock driver on 1.2.0 uses 240 frames (5 ms) with 4 in flight each way.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Geometry {
    pub frames: usize,
    pub in_depth: usize,
    pub out_depth: usize,
}

impl Default for Geometry {
    fn default() -> Self {
        Geometry { frames: 240, in_depth: 4, out_depth: 4 }
    }
}

impl Geometry {
    /// Frames must fill whole IN (8) and OUT (10) packets, so a multiple of 40.
    pub fn valid(&self) -> bool {
        self.frames > 0 && self.frames % 40 == 0 && self.in_depth > 0 && self.out_depth > 0
    }
    pub fn in_packets(&self) -> usize {
        self.frames / IN_FRAMES_PER_PACKET
    }
    pub fn out_packets(&self) -> usize {
        self.frames / OUT_FRAMES_PER_PACKET
    }
    pub fn in_bytes(&self) -> usize {
        self.in_packets() * PACKET
    }
    pub fn out_bytes(&self) -> usize {
        self.out_packets() * PACKET
    }
    /// Device time one transfer covers, in microseconds.
    pub fn transfer_us(&self) -> u64 {
        frames_us(self.frames)
    }
    /// What the IN ring covers if the host stops resubmitting.
    pub fn in_cover_us(&self) -> u64 {
        self.transfer_us() * self.in_depth as u64
    }
}

/// Duration of `frames` at 48 kHz in microseconds (rounded down).
pub fn frames_us(frames: usize) -> u64 {
    frames as u64 * 1_000_000 / RATE as u64
}

/// One IN packet (8 frames) in microseconds: the P1 jitter tolerance ("about 0.2 ms").
pub fn in_packet_us() -> u64 {
    frames_us(IN_FRAMES_PER_PACKET)
}

/// Parses a GUID written as `{8-4-4-4-12}` (braces optional).
pub fn parse_guid(s: &str) -> Option<(u32, u16, u16, [u8; 8])> {
    let s = s.trim().trim_start_matches('{').trim_end_matches('}');
    let parts: Vec<&str> = s.split('-').collect();
    let lens = [8, 4, 4, 4, 12];
    if parts.len() != 5 || parts.iter().zip(lens).any(|(p, l)| p.len() != l) {
        return None;
    }
    let d1 = u32::from_str_radix(parts[0], 16).ok()?;
    let d2 = u16::from_str_radix(parts[1], 16).ok()?;
    let d3 = u16::from_str_radix(parts[2], 16).ok()?;
    let tail = format!("{}{}", parts[3], parts[4]);
    let mut d4 = [0u8; 8];
    for (i, b) in d4.iter_mut().enumerate() {
        *b = u8::from_str_radix(&tail[i * 2..i * 2 + 2], 16).ok()?;
    }
    Some((d1, d2, d3, d4))
}

/// True for a device-level interface path of the DB2 (not a composite child `&MI_xx`).
pub fn is_db2_device_path(path: &str) -> bool {
    let p = path.to_ascii_lowercase();
    p.contains(&format!("vid_{VID:04x}&pid_{PID:04x}")) && !p.contains("&mi_")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_geometry_matches_the_traced_stock_baseline() {
        let g = Geometry::default();
        assert!(g.valid());
        assert_eq!(g.in_packets(), 30);
        assert_eq!(g.in_bytes(), 15_360);
        assert_eq!(g.out_packets(), 24);
        assert_eq!(g.out_bytes(), 12_288);
        assert_eq!(g.transfer_us(), 5_000);
        assert_eq!(g.in_cover_us(), 20_000);
    }

    #[test]
    fn geometry_rejects_partial_packets() {
        assert!(!Geometry { frames: 100, ..Geometry::default() }.valid());
        assert!(Geometry { frames: 80, ..Geometry::default() }.valid());
    }

    #[test]
    fn firmware_parses_both_known_versions() {
        assert_eq!(Firmware::parse(&[0x33, 0x01, 0x14]), Some(FW_1_2_0));
        assert_eq!(Firmware::parse(&[0x33, 0x01, 0x02]).unwrap().to_string(), "1.0.2");
        assert_eq!(Firmware::parse(&[0x33]), None);
    }

    #[test]
    fn rate_round_trips_as_80_bb_00() {
        assert_eq!(rate_bytes(48_000), [0x80, 0xBB, 0x00]);
        assert_eq!(rate_from(&[0x80, 0xBB, 0x00]), Some(48_000));
    }

    #[test]
    fn requests_have_the_noted_shapes() {
        assert_eq!(version_read(), Setup { request_type: 0xC0, request: 0x56, value: 0, index: 0, length: 15 });
        assert_eq!(input_write(INPUT_CONFIG).value, 0x32);
        assert!(rate_set(EP_PCM_IN).is_rate_set());
        assert_eq!(rate_get(EP_PCM_OUT).index, 0x05);
        assert!(soft_reset().is_soft_reset() && !soft_reset().is_in());
        assert!(set_configuration(1).is_set_configuration());
        assert!(!set_configuration(1).is_vendor_or_class() && input_read().is_vendor_or_class());
    }

    #[test]
    fn packet_tolerance_is_one_in_packet() {
        assert_eq!(in_packet_us(), 166);
    }

    #[test]
    fn guid_and_path_parsing() {
        let g = parse_guid("{A5DCBF10-6530-11D2-901F-00C04FB951ED}").unwrap();
        assert_eq!(g.0, 0xA5DCBF10);
        assert_eq!(g.3, [0x90, 0x1F, 0x00, 0xC0, 0x4F, 0xB9, 0x51, 0xED]);
        assert!(parse_guid("not-a-guid").is_none());
        assert!(is_db2_device_path(r"\\?\usb#vid_0a4a&pid_ffd2#5&1&0&9#{a5dcbf10-6530-11d2-901f-00c04fb951ed}"));
        assert!(!is_db2_device_path(r"\\?\usb#vid_0a4a&pid_ffd2&mi_00#6&2#{x}"));
        assert!(!is_db2_device_path(r"\\?\usb#vid_17cc&pid_2305#1#{x}"));
    }
}
