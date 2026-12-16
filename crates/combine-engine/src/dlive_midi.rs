//! Pure-Rust Allen & Heath dLive MIDI-over-TCP encoder, streaming parser, and console-language
//! event formatter.
//!
//! Covers Channel/DCA/Mix Faders (NRPN / SysEx), Mutes (Note On), HPF (NRPN), Aux/FX Sends
//! (dLive SysEx & NRPN), and Scene Recall (Bank Select + Program Change).
//!
//! Boundary rule: zero `egui`, `eframe`, `cpal`, `windows-sys`, `ort`, or `cfg(windows)`.

use std::fmt;

/// Default Allen & Heath dLive MIDI-over-TCP port.
pub const DLIVE_MIDI_TCP_PORT: u16 = 51325;

/// Allen & Heath dLive SysEx manufacturer & product header (`F0 00 00 1A 50 10 01 00`).
pub const DLIVE_SYSEX_HEADER: [u8; 8] = [0xF0, 0x00, 0x00, 0x1A, 0x50, 0x10, 0x01, 0x00];

const NRPN_PARAM_FADER: u8 = 0x17;
const NRPN_PARAM_HPF_ENABLE: u8 = 0x18;
const NRPN_PARAM_HPF_FREQ: u8 = 0x19;
const SYSEX_CMD_FADER: u8 = 0x01;
const SYSEX_CMD_SEND: u8 = 0x0D;

/// Addressable console strip / bus target in a dLive surface.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum DliveTarget {
    /// Input channel `1..=128`.
    Input(u8),
    /// DCA `1..=24`.
    Dca(u8),
    /// Group mix `1..=62`.
    Group(u8),
    /// Aux mix `1..=62`.
    Aux(u8),
    /// Matrix `1..=62`.
    Matrix(u8),
    /// Main mix (`1` = LR, `2` = Mono/C, `3` = LCR).
    Main(u8),
    /// FX Send `1..=16`.
    FxSend(u8),
    /// FX Return `1..=16`.
    FxReturn(u8),
}

impl DliveTarget {
    /// Map this target into `(channel_offset_0_to_4, strip_id_0_to_127)` per dLive MIDI table.
    pub fn to_midi_addr(self) -> Option<(u8, u8)> {
        match self {
            Self::Input(n @ 1..=128) => Some((0, n - 1)),
            Self::Group(n @ 1..=62) => Some((1, n - 1)),
            Self::Aux(n @ 1..=62) => Some((2, n - 1)),
            Self::Matrix(n @ 1..=62) => Some((3, n - 1)),
            Self::Main(n @ 1..=8) => Some((3, 0x40 + (n - 1))),
            Self::FxSend(n @ 1..=16) => Some((4, n - 1)),
            Self::FxReturn(n @ 1..=16) => Some((4, 0x10 + (n - 1))),
            Self::Dca(n @ 1..=24) => Some((4, 0x20 + (n - 1))),
            _ => None,
        }
    }

    /// Resolve a `(channel_offset_0_to_4, strip_id)` back to a `DliveTarget`.
    pub fn from_midi_addr(ch_offset: u8, strip: u8) -> Option<Self> {
        match ch_offset {
            0 if strip < 128 => Some(Self::Input(strip + 1)),
            1 if strip < 62 => Some(Self::Group(strip + 1)),
            2 if strip < 62 => Some(Self::Aux(strip + 1)),
            3 if strip < 62 => Some(Self::Matrix(strip + 1)),
            3 if (0x40..=0x47).contains(&strip) => Some(Self::Main(strip - 0x40 + 1)),
            4 if strip < 16 => Some(Self::FxSend(strip + 1)),
            4 if (0x10..=0x1F).contains(&strip) => Some(Self::FxReturn(strip - 0x10 + 1)),
            4 if (0x20..=0x37).contains(&strip) => Some(Self::Dca(strip - 0x20 + 1)),
            _ => None,
        }
    }

    /// Human-readable console label (`"CH 12"`, `"DCA 3"`, `"Aux 4"`, `"Main LR"`, etc.).
    pub fn label(self) -> String {
        match self {
            Self::Input(n) => format!("CH {n}"),
            Self::Dca(n) => format!("DCA {n}"),
            Self::Group(n) => format!("Group {n}"),
            Self::Aux(n) => format!("Aux {n}"),
            Self::Matrix(n) => format!("Matrix {n}"),
            Self::Main(1) => "Main LR".to_string(),
            Self::Main(2) => "Main C".to_string(),
            Self::Main(n) => format!("Main {n}"),
            Self::FxSend(n) => format!("FX {n}"),
            Self::FxReturn(n) => format!("FX Ret {n}"),
        }
    }
}

impl fmt::Display for DliveTarget {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.label())
    }
}

/// Decoded or outgoing Allen & Heath dLive MIDI-over-TCP message.
#[derive(Debug, Clone, PartialEq)]
pub enum DliveMessage {
    Fader {
        target: DliveTarget,
        level_db: f32,
    },
    Mute {
        target: DliveTarget,
        muted: bool,
    },
    HpfEnable {
        target: DliveTarget,
        enabled: bool,
    },
    HpfFreq {
        target: DliveTarget,
        freq_hz: f32,
    },
    AuxSend {
        source: DliveTarget,
        dest: DliveTarget,
        level_db: f32,
    },
    SceneRecall {
        scene_number: u16,
    },
}

/// Convert a fader level in dB (`-inf`, `-86.0 ..= +10.0`) to 7-bit dLive MIDI value (`0..=127`).
/// `0` represents `-inf`, `98` represents `-4.5 dB`, `107` represents `0.0 dB`, `127` represents `+10.0 dB`.
pub fn fader_db_to_midi7(db: f32) -> u8 {
    if !db.is_finite() || db <= -86.5 {
        return 0;
    }
    if db >= -20.0 {
        (107.0 + db * 2.0).round().clamp(67.0, 127.0) as u8
    } else {
        (67.0 + (db + 20.0)).round().clamp(1.0, 66.0) as u8
    }
}

/// Convert a 7-bit dLive MIDI fader value (`0..=127`) back to dB (`f32::NEG_INFINITY` for `0`).
pub fn midi7_to_fader_db(val: u8) -> f32 {
    let v = val & 0x7F;
    if v == 0 {
        f32::NEG_INFINITY
    } else if v >= 67 {
        (v as f32 - 107.0) * 0.5
    } else {
        -20.0 - (67 - v) as f32
    }
}

/// Convert an HPF cutoff frequency (`20.0 ..= 2000.0` Hz) to 7-bit MIDI (`0..=127`).
pub fn hpf_hz_to_midi7(hz: f32) -> u8 {
    let clamped = hz.clamp(20.0, 2000.0);
    let norm = (clamped / 20.0).log10() / 2.0; // log10(100) = 2.0
    (norm * 127.0).round().clamp(0.0, 127.0) as u8
}

/// Convert 7-bit MIDI (`0..=127`) back to HPF cutoff frequency in Hz (`20.0 ..= 2000.0`).
pub fn midi7_to_hpf_hz(val: u8) -> f32 {
    let norm = (val & 0x7F) as f32 / 127.0;
    20.0 * 100.0f32.powf(norm)
}

fn format_db(db: f32) -> String {
    if !db.is_finite() || db <= -86.5 {
        "-inf dB".to_string()
    } else if db > 0.05 {
        format!("+{db:.1} dB")
    } else if db.abs() < 0.05 {
        "0.0 dB".to_string()
    } else {
        format!("{db:.1} dB")
    }
}

/// Format any TX/RX [`DliveMessage`] into a human-readable console-language event string
/// (e.g. `"CH 12 Fader -> -4.5 dB"`, `"Scene 014 Recalled"`).
pub fn format_console_event(msg: &DliveMessage) -> String {
    match msg {
        DliveMessage::Fader { target, level_db } => {
            format!("{} Fader -> {}", target.label(), format_db(*level_db))
        }
        DliveMessage::Mute { target, muted } => {
            format!(
                "{} Mute -> {}",
                target.label(),
                if *muted { "ON" } else { "OFF" }
            )
        }
        DliveMessage::HpfEnable { target, enabled } => {
            format!(
                "{} HPF -> {}",
                target.label(),
                if *enabled { "ON" } else { "OFF" }
            )
        }
        DliveMessage::HpfFreq { target, freq_hz } => {
            format!("{} HPF -> {:.0} Hz", target.label(), freq_hz)
        }
        DliveMessage::AuxSend {
            source,
            dest,
            level_db,
        } => format!(
            "{} -> {} Send -> {}",
            source.label(),
            dest.label(),
            format_db(*level_db)
        ),
        DliveMessage::SceneRecall { scene_number } => {
            format!("Scene {:03} Recalled", scene_number)
        }
    }
}

/// Encode a [`DliveMessage`] into Allen & Heath dLive MIDI-over-TCP bytes using `base_channel`
/// (`0..=11`, corresponding to MIDI channels `base_channel + 1 ..= base_channel + 5`).
pub fn encode_dlive_message(msg: &DliveMessage, base_channel: u8) -> Result<Vec<u8>, &'static str> {
    let base = if base_channel <= 11 {
        base_channel
    } else {
        return Err("base_channel must be 0..=11 (requires 5 consecutive MIDI channels)");
    };
    let mut out = Vec::with_capacity(16);
    match *msg {
        DliveMessage::Fader { target, level_db } => {
            let (off, strip) = target.to_midi_addr().ok_or("invalid dLive target")?;
            let ch = base + off;
            let val = fader_db_to_midi7(level_db);
            out.extend_from_slice(&[
                0xB0 | ch,
                0x63,
                strip,
                0xB0 | ch,
                0x62,
                NRPN_PARAM_FADER,
                0xB0 | ch,
                0x06,
                val,
            ]);
        }
        DliveMessage::Mute { target, muted } => {
            let (off, strip) = target.to_midi_addr().ok_or("invalid dLive target")?;
            let ch = base + off;
            let vel = if muted { 0x7F } else { 0x3F };
            out.extend_from_slice(&[0x90 | ch, strip, vel]);
        }
        DliveMessage::HpfEnable { target, enabled } => {
            let (off, strip) = target.to_midi_addr().ok_or("invalid dLive target")?;
            let ch = base + off;
            let val = if enabled { 0x7F } else { 0x00 };
            out.extend_from_slice(&[
                0xB0 | ch,
                0x63,
                strip,
                0xB0 | ch,
                0x62,
                NRPN_PARAM_HPF_ENABLE,
                0xB0 | ch,
                0x06,
                val,
            ]);
        }
        DliveMessage::HpfFreq { target, freq_hz } => {
            let (off, strip) = target.to_midi_addr().ok_or("invalid dLive target")?;
            let ch = base + off;
            let val = hpf_hz_to_midi7(freq_hz);
            out.extend_from_slice(&[
                0xB0 | ch,
                0x63,
                strip,
                0xB0 | ch,
                0x62,
                NRPN_PARAM_HPF_FREQ,
                0xB0 | ch,
                0x06,
                val,
            ]);
        }
        DliveMessage::AuxSend {
            source,
            dest,
            level_db,
        } => {
            let (src_off, src_strip) = source.to_midi_addr().ok_or("invalid source target")?;
            let (dst_off, dst_strip) = dest.to_midi_addr().ok_or("invalid dest target")?;
            let val = fader_db_to_midi7(level_db);
            out.extend_from_slice(&DLIVE_SYSEX_HEADER);
            out.extend_from_slice(&[
                base + src_off,
                src_strip,
                SYSEX_CMD_SEND,
                base + dst_off,
                dst_strip,
                val,
                0xF7,
            ]);
        }
        DliveMessage::SceneRecall { scene_number } => {
            if !(1..=500).contains(&scene_number) {
                return Err("dLive scene_number must be 1..=500");
            }
            let zero_based = scene_number - 1;
            let bank = (zero_based / 128) as u8;
            let program = (zero_based % 128) as u8;
            out.extend_from_slice(&[
                0xB0 | base,
                0x00,
                0x00,
                0xB0 | base,
                0x20,
                bank,
                0xC0 | base,
                program,
            ]);
        }
    }
    Ok(out)
}

#[derive(Debug, Clone, Copy, Default)]
struct ChannelMidiState {
    nrpn_msb: Option<u8>,
    nrpn_lsb: Option<u8>,
    bank_lsb: u8,
}

/// Streaming byte-by-byte MIDI-over-TCP parser for Allen & Heath dLive frames.
/// Handles fragmented TCP reads, Running Status, NRPN sequences, Bank+Program Change,
/// Note On Mutes, and dLive SysEx messages.
#[derive(Debug, Clone)]
pub struct DliveMidiParser {
    base_channel: u8,
    channels: [ChannelMidiState; 16],
    running_status: Option<u8>,
    msg_buf: [u8; 2],
    msg_len: u8,
    expected_data: u8,
    in_sysex: bool,
    sysex_buf: Vec<u8>,
}

impl DliveMidiParser {
    pub fn new(base_channel: u8) -> Self {
        Self {
            base_channel: base_channel.min(11),
            channels: [ChannelMidiState::default(); 16],
            running_status: None,
            msg_buf: [0; 2],
            msg_len: 0,
            expected_data: 0,
            in_sysex: false,
            sysex_buf: Vec::with_capacity(32),
        }
    }

    pub fn reset(&mut self) {
        self.channels = [ChannelMidiState::default(); 16];
        self.running_status = None;
        self.msg_len = 0;
        self.expected_data = 0;
        self.in_sysex = false;
        self.sysex_buf.clear();
    }

    /// Feed an arbitrary TCP byte slice and collect all decoded [`DliveMessage`] events.
    pub fn feed(&mut self, bytes: &[u8]) -> Vec<DliveMessage> {
        let mut events = Vec::new();
        for &b in bytes {
            // System Real-Time (0xF8..=0xFF) does not disturb Running Status or SysEx.
            if b >= 0xF8 {
                continue;
            }
            if b == 0xF0 {
                self.in_sysex = true;
                self.sysex_buf.clear();
                self.sysex_buf.push(b);
                self.running_status = None;
                self.msg_len = 0;
                continue;
            }
            if self.in_sysex {
                self.sysex_buf.push(b);
                if b == 0xF7 {
                    self.in_sysex = false;
                    if let Some(ev) = self.decode_sysex() {
                        events.push(ev);
                    }
                    self.sysex_buf.clear();
                } else if (b & 0x80) != 0 {
                    // Interrupted SysEx by another status byte.
                    self.in_sysex = false;
                    self.sysex_buf.clear();
                    self.start_status(b);
                }
                continue;
            }

            if (b & 0x80) != 0 {
                self.start_status(b);
            } else if let Some(status) = self.running_status
                && self.expected_data > 0
            {
                self.msg_buf[self.msg_len as usize] = b;
                self.msg_len += 1;
                if self.msg_len == self.expected_data {
                    let d0 = self.msg_buf[0];
                    let d1 = if self.expected_data > 1 {
                        self.msg_buf[1]
                    } else {
                        0
                    };
                    self.msg_len = 0;
                    if let Some(ev) = self.handle_channel_msg(status, d0, d1) {
                        events.push(ev);
                    }
                }
            }
        }
        events
    }

    fn start_status(&mut self, status: u8) {
        self.msg_len = 0;
        if status < 0xF0 {
            self.running_status = Some(status);
            self.expected_data = match status & 0xF0 {
                0xC0 | 0xD0 => 1,
                _ => 2,
            };
        } else {
            self.running_status = None;
            self.expected_data = match status {
                0xF1 | 0xF3 => 1,
                0xF2 => 2,
                _ => 0,
            };
        }
    }

    fn target_for_ch_strip(&self, midi_ch: u8, strip: u8) -> Option<DliveTarget> {
        let offset = midi_ch.checked_sub(self.base_channel)?;
        DliveTarget::from_midi_addr(offset, strip)
    }

    fn handle_channel_msg(&mut self, status: u8, d0: u8, d1: u8) -> Option<DliveMessage> {
        let kind = status & 0xF0;
        let ch = status & 0x0F;
        match kind {
            // Note On (dLive Mutes). vel == 0 is standard Note Off release and ignored.
            0x90 => {
                if d1 == 0 {
                    return None;
                }
                let target = self.target_for_ch_strip(ch, d0)?;
                Some(DliveMessage::Mute {
                    target,
                    muted: d1 >= 0x40,
                })
            }
            // Control Change (NRPN + Bank Select).
            0xB0 => {
                let st = &mut self.channels[ch as usize];
                match d0 {
                    0x00 => {
                        // Bank Select MSB (dLive scenes use 0..3 via LSB, MSB resets).
                        let _ = d1;
                        None
                    }
                    0x20 => {
                        st.bank_lsb = d1;
                        None
                    }
                    0x63 => {
                        st.nrpn_msb = Some(d1);
                        None
                    }
                    0x62 => {
                        st.nrpn_lsb = Some(d1);
                        None
                    }
                    0x06 => {
                        let (Some(strip), Some(param)) = (st.nrpn_msb, st.nrpn_lsb) else {
                            return None;
                        };
                        let target = self.target_for_ch_strip(ch, strip)?;
                        match param {
                            NRPN_PARAM_FADER => Some(DliveMessage::Fader {
                                target,
                                level_db: midi7_to_fader_db(d1),
                            }),
                            NRPN_PARAM_HPF_ENABLE => Some(DliveMessage::HpfEnable {
                                target,
                                enabled: d1 >= 0x40,
                            }),
                            NRPN_PARAM_HPF_FREQ => Some(DliveMessage::HpfFreq {
                                target,
                                freq_hz: midi7_to_hpf_hz(d1),
                            }),
                            p if (0x20..=0x5D).contains(&p) => Some(DliveMessage::AuxSend {
                                source: target,
                                dest: DliveTarget::Aux(p - 0x20 + 1),
                                level_db: midi7_to_fader_db(d1),
                            }),
                            _ => None,
                        }
                    }
                    _ => None,
                }
            }
            // Program Change (Scene Recall on base_channel).
            0xC0 if ch == self.base_channel => {
                let bank = self.channels[ch as usize].bank_lsb as u16;
                let scene_number = bank * 128 + d0 as u16 + 1;
                if (1..=500).contains(&scene_number) {
                    Some(DliveMessage::SceneRecall { scene_number })
                } else {
                    None
                }
            }
            _ => None,
        }
    }

    fn decode_sysex(&self) -> Option<DliveMessage> {
        let b = &self.sysex_buf;
        if !b.starts_with(&DLIVE_SYSEX_HEADER) || b.last() != Some(&0xF7) {
            return None;
        }
        let body = &b[DLIVE_SYSEX_HEADER.len()..b.len() - 1];
        if body.len() == 4 && body[2] == SYSEX_CMD_FADER {
            let target = self.target_for_ch_strip(body[0], body[1])?;
            return Some(DliveMessage::Fader {
                target,
                level_db: midi7_to_fader_db(body[3]),
            });
        }
        if body.len() == 6 && body[2] == SYSEX_CMD_SEND {
            let source = self.target_for_ch_strip(body[0], body[1])?;
            let dest = self.target_for_ch_strip(body[3], body[4])?;
            return Some(DliveMessage::AuxSend {
                source,
                dest,
                level_db: midi7_to_fader_db(body[5]),
            });
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encode_decode_and_format_all_dlive_message_types() {
        let messages = vec![
            DliveMessage::Fader {
                target: DliveTarget::Input(12),
                level_db: -4.5,
            },
            DliveMessage::Fader {
                target: DliveTarget::Dca(3),
                level_db: 0.0,
            },
            DliveMessage::Fader {
                target: DliveTarget::Main(1),
                level_db: -2.0,
            },
            DliveMessage::Mute {
                target: DliveTarget::Input(12),
                muted: true,
            },
            DliveMessage::Mute {
                target: DliveTarget::Group(2),
                muted: false,
            },
            DliveMessage::HpfEnable {
                target: DliveTarget::Input(5),
                enabled: true,
            },
            DliveMessage::HpfFreq {
                target: DliveTarget::Input(5),
                freq_hz: 100.0,
            },
            DliveMessage::AuxSend {
                source: DliveTarget::Input(12),
                dest: DliveTarget::Aux(4),
                level_db: -6.0,
            },
            DliveMessage::AuxSend {
                source: DliveTarget::Input(8),
                dest: DliveTarget::FxSend(1),
                level_db: -10.0,
            },
            DliveMessage::SceneRecall { scene_number: 14 },
            DliveMessage::SceneRecall { scene_number: 300 },
        ];

        assert_eq!(
            format_console_event(&messages[0]),
            "CH 12 Fader -> -4.5 dB"
        );
        assert_eq!(format_console_event(&messages[9]), "Scene 014 Recalled");

        let mut wire = Vec::new();
        for m in &messages {
            wire.extend_from_slice(&encode_dlive_message(m, 0).unwrap());
        }

        // Feed fragmented TCP slices (5 bytes at a time) to verify streaming parser.
        let mut parser = DliveMidiParser::new(0);
        let mut decoded = Vec::new();
        for chunk in wire.chunks(5) {
            decoded.extend(parser.feed(chunk));
        }

        assert_eq!(decoded.len(), messages.len());
        for (orig, dec) in messages.iter().zip(decoded.iter()) {
            match (orig, dec) {
                (
                    DliveMessage::HpfFreq { target: t1, freq_hz: f1 },
                    DliveMessage::HpfFreq { target: t2, freq_hz: f2 },
                ) => {
                    assert_eq!(t1, t2);
                    assert!((f1 - f2).abs() < 5.0, "expected ~{f1} Hz, got {f2} Hz");
                }
                _ => assert_eq!(orig, dec),
            }
        }
    }

    #[test]
    fn running_status_and_sysex_fader_parse_cleanly() {
        let mut parser = DliveMidiParser::new(2);
        // Running status CC on ch 2 (base+0 = Input): NRPN strip 0, param 0x17, data 107 (0.0 dB).
        let stream = [0xB2, 0x63, 0x00, 0x62, 0x17, 0x06, 107];
        let got = parser.feed(&stream);
        assert_eq!(
            got,
            vec![DliveMessage::Fader {
                target: DliveTarget::Input(1),
                level_db: 0.0,
            }]
        );

        // dLive SysEx Fader on DCA 1 (ch offset 4 -> ch 6, strip 0x20), value 98 (-4.5 dB).
        let mut sysex = DLIVE_SYSEX_HEADER.to_vec();
        sysex.extend_from_slice(&[6, 0x20, SYSEX_CMD_FADER, 98, 0xF7]);
        let got_sysex = parser.feed(&sysex);
        assert_eq!(
            got_sysex,
            vec![DliveMessage::Fader {
                target: DliveTarget::Dca(1),
                level_db: -4.5,
            }]
        );
    }
}
