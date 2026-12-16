//! Multi-console network protocol adapters for FOH automation & show control:
//! - Allen & Heath dLive MIDI-over-TCP (port `51325`)
//! - Behringer X32 / Midas M32 OSC over UDP (port `10023`)
//! - Allen & Heath SQ NRPN / MIDI-over-TCP (port `51325`)
//!
//! Boundary rule: zero `egui`, `eframe`, `cpal`, `windows-sys`, `ort`, or `cfg(windows)`.

use crate::dlive_midi::{
    encode_dlive_message, fader_db_to_midi7, format_console_event, hpf_hz_to_midi7,
    midi7_to_fader_db, midi7_to_hpf_hz, DliveMessage, DliveMidiParser, DliveTarget,
    DLIVE_MIDI_TCP_PORT,
};

pub const X32_OSC_UDP_PORT: u16 = 10023;
pub const SQ_MIDI_TCP_PORT: u16 = 51325;

/// Supported external mixing console control protocols.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum ConsoleProtocol {
    #[default]
    DliveTcpMidi,
    OscX32M32,
    SqMidiTcp,
}

impl ConsoleProtocol {
    pub const ALL: &'static [Self] = &[Self::DliveTcpMidi, Self::OscX32M32, Self::SqMidiTcp];

    pub fn label(self) -> &'static str {
        match self {
            Self::DliveTcpMidi => "Allen & Heath dLive MIDI/TCP",
            Self::OscX32M32 => "Behringer X32 / Midas M32 OSC",
            Self::SqMidiTcp => "Allen & Heath SQ MIDI/TCP",
        }
    }

    pub fn short_label(self) -> &'static str {
        match self {
            Self::DliveTcpMidi => "dLive TCP",
            Self::OscX32M32 => "X32/M32 OSC",
            Self::SqMidiTcp => "A&H SQ",
        }
    }

    pub fn default_port(self) -> u16 {
        match self {
            Self::DliveTcpMidi => DLIVE_MIDI_TCP_PORT,
            Self::OscX32M32 => X32_OSC_UDP_PORT,
            Self::SqMidiTcp => SQ_MIDI_TCP_PORT,
        }
    }

    pub fn is_udp(self) -> bool {
        matches!(self, Self::OscX32M32)
    }
}

/// Encodes a unified console [`DliveMessage`] into raw wire bytes for `protocol`.
pub fn encode_console_packet(
    protocol: ConsoleProtocol,
    msg: &DliveMessage,
    base_channel: u8,
) -> Result<Vec<u8>, String> {
    match protocol {
        ConsoleProtocol::DliveTcpMidi => {
            encode_dlive_message(msg, base_channel).map_err(|e| e.to_string())
        }
        ConsoleProtocol::OscX32M32 => encode_x32_osc(msg),
        ConsoleProtocol::SqMidiTcp => encode_sq_midi(msg, base_channel),
    }
}

/// Decodes raw wire bytes from `protocol` into zero or more unified console events.
pub fn decode_console_packets(
    protocol: ConsoleProtocol,
    bytes: &[u8],
    base_channel: u8,
) -> Vec<DliveMessage> {
    match protocol {
        ConsoleProtocol::DliveTcpMidi => {
            let mut parser = DliveMidiParser::new(base_channel);
            parser.feed(bytes)
        }
        ConsoleProtocol::OscX32M32 => decode_x32_osc(bytes).into_iter().collect(),
        ConsoleProtocol::SqMidiTcp => decode_sq_midi(bytes, base_channel),
    }
}

/// Formats an outgoing or incoming event using the selected console dialect.
pub fn format_protocol_event(protocol: ConsoleProtocol, msg: &DliveMessage) -> String {
    let ev = format_console_event(msg);
    match protocol {
        ConsoleProtocol::DliveTcpMidi => ev,
        ConsoleProtocol::OscX32M32 => format!("[X32 OSC] {ev}"),
        ConsoleProtocol::SqMidiTcp => format!("[SQ MIDI] {ev}"),
    }
}

// -----------------------------------------------------------------------------
// Behringer X32 / Midas M32 OSC 1.0 UDP Codec
// -----------------------------------------------------------------------------

fn pad_osc_string(buf: &mut Vec<u8>, s: &str) {
    buf.extend_from_slice(s.as_bytes());
    buf.push(0);
    while !buf.len().is_multiple_of(4) {
        buf.push(0);
    }
}

fn read_osc_string(bytes: &[u8], cursor: &mut usize) -> Option<String> {
    let start = *cursor;
    if start >= bytes.len() {
        return None;
    }
    let rel_end = bytes[start..].iter().position(|&b| b == 0)?;
    let s = std::str::from_utf8(&bytes[start..start + rel_end]).ok()?.to_string();
    let padded = (rel_end + 1 + 3) & !3;
    if start + padded > bytes.len() {
        return None;
    }
    *cursor = start + padded;
    Some(s)
}

fn encode_osc_msg_f32(addr: &str, val: f32) -> Vec<u8> {
    let mut out = Vec::with_capacity(addr.len() + 16);
    pad_osc_string(&mut out, addr);
    pad_osc_string(&mut out, ",f");
    out.extend_from_slice(&val.to_be_bytes());
    out
}

fn encode_osc_msg_i32(addr: &str, val: i32) -> Vec<u8> {
    let mut out = Vec::with_capacity(addr.len() + 16);
    pad_osc_string(&mut out, addr);
    pad_osc_string(&mut out, ",i");
    out.extend_from_slice(&val.to_be_bytes());
    out
}

fn x32_db_to_float(db: f32) -> f32 {
    if !db.is_finite() || db <= -89.5 {
        return 0.0;
    }
    // 4-segment X32/M32 piecewise-linear fader curve (-90..+10 dB <-> 0.0..1.0; 0 dB = 0.75)
    if db >= -10.0 {
        (0.75 + db * 0.025).clamp(0.5, 1.0)
    } else if db >= -30.0 {
        (0.25 + (db + 30.0) * 0.0125).clamp(0.25, 0.5)
    } else if db >= -60.0 {
        (0.0625 + (db + 60.0) * (0.1875 / 30.0)).clamp(0.0625, 0.25)
    } else {
        ((db + 90.0) * (0.0625 / 30.0)).clamp(0.0, 0.0625)
    }
}

fn x32_float_to_db(f: f32) -> f32 {
    let x = f.clamp(0.0, 1.0);
    if x <= 0.0001 {
        f32::NEG_INFINITY
    } else if x >= 0.5 {
        (x - 0.75) / 0.025
    } else if x >= 0.25 {
        -30.0 + (x - 0.25) / 0.0125
    } else if x >= 0.0625 {
        -60.0 + (x - 0.0625) / (0.1875 / 30.0)
    } else {
        -90.0 + x / (0.0625 / 30.0)
    }
}

fn x32_hpf_hz_to_float(hz: f32) -> f32 {
    let clamped = hz.clamp(20.0, 400.0);
    ((clamped / 20.0).ln() / (400.0f32 / 20.0).ln()).clamp(0.0, 1.0)
}

fn x32_float_to_hpf_hz(f: f32) -> f32 {
    20.0 * (400.0f32 / 20.0).powf(f.clamp(0.0, 1.0))
}

fn target_osc_prefix(target: DliveTarget) -> Option<String> {
    match target {
        DliveTarget::Input(ch) => Some(format!("/ch/{:02}", ch.clamp(1, 32))),
        DliveTarget::Aux(b) => Some(format!("/bus/{:02}", b.clamp(1, 16))),
        DliveTarget::Dca(d) => Some(format!("/dca/{}", d.clamp(1, 8))),
        DliveTarget::Main(1) => Some("/main/st".to_string()),
        _ => None,
    }
}

fn parse_osc_target(seg1: &str, seg2: &str) -> Option<DliveTarget> {
    match seg1 {
        "ch" => seg2.parse::<u8>().ok().map(DliveTarget::Input),
        "bus" => seg2.parse::<u8>().ok().map(DliveTarget::Aux),
        "dca" => seg2.parse::<u8>().ok().map(DliveTarget::Dca),
        "main" if seg2 == "st" => Some(DliveTarget::Main(1)),
        _ => None,
    }
}

fn encode_x32_osc(msg: &DliveMessage) -> Result<Vec<u8>, String> {
    match *msg {
        DliveMessage::Fader { target, level_db } => {
            let prefix = target_osc_prefix(target)
                .ok_or_else(|| format!("Target {target:?} is not mapped for X32 OSC"))?;
            let addr = match target {
                DliveTarget::Dca(_) => format!("{prefix}/fader"),
                _ => format!("{prefix}/mix/fader"),
            };
            Ok(encode_osc_msg_f32(&addr, x32_db_to_float(level_db)))
        }
        DliveMessage::Mute { target, muted } => {
            let prefix = target_osc_prefix(target)
                .ok_or_else(|| format!("Target {target:?} is not mapped for X32 OSC"))?;
            let addr = match target {
                DliveTarget::Dca(_) => format!("{prefix}/on"),
                _ => format!("{prefix}/mix/on"),
            };
            Ok(encode_osc_msg_i32(&addr, i32::from(!muted)))
        }
        DliveMessage::HpfEnable { target, enabled } => {
            let DliveTarget::Input(ch) = target else {
                return Err("X32 HPF only applies to input channels".to_string());
            };
            Ok(encode_osc_msg_i32(
                &format!("/ch/{:02}/preamp/hpon", ch.clamp(1, 32)),
                i32::from(enabled),
            ))
        }
        DliveMessage::HpfFreq { target, freq_hz } => {
            let DliveTarget::Input(ch) = target else {
                return Err("X32 HPF freq only applies to input channels".to_string());
            };
            Ok(encode_osc_msg_f32(
                &format!("/ch/{:02}/preamp/hpf", ch.clamp(1, 32)),
                x32_hpf_hz_to_float(freq_hz),
            ))
        }
        DliveMessage::AuxSend {
            source,
            dest,
            level_db,
        } => {
            let DliveTarget::Input(ch) = source else {
                return Err("X32 AuxSend requires Input source".to_string());
            };
            let DliveTarget::Aux(bus) = dest else {
                return Err("X32 AuxSend requires Aux dest".to_string());
            };
            let addr = format!("/ch/{:02}/mix/{:02}/level", ch.clamp(1, 32), bus.clamp(1, 16));
            Ok(encode_osc_msg_f32(&addr, x32_db_to_float(level_db)))
        }
        DliveMessage::SceneRecall { scene_number } => {
            Ok(encode_osc_msg_i32("/-snap/index", i32::from(scene_number)))
        }
    }
}

pub fn decode_x32_osc(bytes: &[u8]) -> Option<DliveMessage> {
    let mut cur = 0usize;
    let addr = read_osc_string(bytes, &mut cur)?;
    let tags = read_osc_string(bytes, &mut cur)?;
    if bytes.len() < cur + 4 {
        return None;
    }
    let val_bytes: [u8; 4] = bytes[cur..cur + 4].try_into().ok()?;
    let float_val = if tags.starts_with(",f") {
        Some(f32::from_be_bytes(val_bytes))
    } else if tags.starts_with(",i") {
        Some(i32::from_be_bytes(val_bytes) as f32)
    } else {
        None
    };
    let int_val = if tags.starts_with(",i") {
        Some(i32::from_be_bytes(val_bytes))
    } else if tags.starts_with(",f") {
        Some(f32::from_be_bytes(val_bytes).round() as i32)
    } else {
        None
    };

    if addr == "/-snap/index" {
        let sn = int_val?.clamp(0, u16::MAX as i32) as u16;
        return Some(DliveMessage::SceneRecall { scene_number: sn });
    }

    let parts: Vec<&str> = addr.split('/').filter(|s| !s.is_empty()).collect();
    match parts.as_slice() {
        [seg1, seg2, "mix", "fader"] => {
            let target = parse_osc_target(seg1, seg2)?;
            Some(DliveMessage::Fader {
                target,
                level_db: x32_float_to_db(float_val?),
            })
        }
        ["dca", seg2, "fader"] => {
            let target = parse_osc_target("dca", seg2)?;
            Some(DliveMessage::Fader {
                target,
                level_db: x32_float_to_db(float_val?),
            })
        }
        [seg1, seg2, "mix", "on"] => {
            let target = parse_osc_target(seg1, seg2)?;
            Some(DliveMessage::Mute {
                target,
                muted: int_val? == 0,
            })
        }
        ["dca", seg2, "on"] => {
            let target = parse_osc_target("dca", seg2)?;
            Some(DliveMessage::Mute {
                target,
                muted: int_val? == 0,
            })
        }
        ["ch", seg2, "preamp", "hpon"] => {
            let target = parse_osc_target("ch", seg2)?;
            Some(DliveMessage::HpfEnable {
                target,
                enabled: int_val? != 0,
            })
        }
        ["ch", seg2, "preamp", "hpf"] => {
            let target = parse_osc_target("ch", seg2)?;
            Some(DliveMessage::HpfFreq {
                target,
                freq_hz: x32_float_to_hpf_hz(float_val?),
            })
        }
        ["ch", ch_s, "mix", bus_s, "level"] => {
            let ch = ch_s.parse::<u8>().ok()?;
            let bus = bus_s.parse::<u8>().ok()?;
            Some(DliveMessage::AuxSend {
                source: DliveTarget::Input(ch),
                dest: DliveTarget::Aux(bus),
                level_db: x32_float_to_db(float_val?),
            })
        }
        _ => None,
    }
}

// -----------------------------------------------------------------------------
// Allen & Heath SQ NRPN / Program Change MIDI-over-TCP Codec
// -----------------------------------------------------------------------------

fn encode_sq_nrpn(ch: u8, param_msb: u8, param_lsb: u8, val_msb: u8, val_lsb: u8) -> Vec<u8> {
    let status = 0xB0 | (ch & 0x0F);
    vec![
        status,
        99,
        param_msb & 0x7F,
        status,
        98,
        param_lsb & 0x7F,
        status,
        6,
        val_msb & 0x7F,
        status,
        38,
        val_lsb & 0x7F,
    ]
}

fn sq_target_param_index(target: DliveTarget) -> Option<u8> {
    match target {
        DliveTarget::Input(ch) => Some(ch.saturating_sub(1).min(47)),
        DliveTarget::Aux(b) => Some(48 + b.saturating_sub(1).min(11)),
        DliveTarget::Dca(d) => Some(64 + d.saturating_sub(1).min(7)),
        DliveTarget::Main(1) => Some(60),
        _ => None,
    }
}

fn sq_param_index_to_target(idx: u8) -> Option<DliveTarget> {
    if idx < 48 {
        Some(DliveTarget::Input(idx + 1))
    } else if (48..60).contains(&idx) {
        Some(DliveTarget::Aux(idx - 47))
    } else if idx == 60 {
        Some(DliveTarget::Main(1))
    } else if (64..72).contains(&idx) {
        Some(DliveTarget::Dca(idx - 63))
    } else {
        None
    }
}

fn encode_sq_midi(msg: &DliveMessage, base_channel: u8) -> Result<Vec<u8>, String> {
    let ch = base_channel & 0x0F;
    match *msg {
        // SQ NRPN Fader Level: MSB = 0x4F, LSB = channel param index
        DliveMessage::Fader { target, level_db } => {
            let idx = sq_target_param_index(target)
                .ok_or_else(|| format!("Target {target:?} not supported on SQ"))?;
            Ok(encode_sq_nrpn(ch, 0x4F, idx, fader_db_to_midi7(level_db), 0x00))
        }
        // SQ NRPN Mute: MSB = 0x00, LSB = channel param index
        DliveMessage::Mute { target, muted } => {
            let idx = sq_target_param_index(target)
                .ok_or_else(|| format!("Target {target:?} not supported on SQ"))?;
            Ok(encode_sq_nrpn(ch, 0x00, idx, 0x00, u8::from(muted)))
        }
        // SQ NRPN HPF Enable: MSB = 0x41
        DliveMessage::HpfEnable { target, enabled } => {
            let idx = sq_target_param_index(target)
                .ok_or_else(|| format!("Target {target:?} not supported on SQ"))?;
            Ok(encode_sq_nrpn(ch, 0x41, idx, 0x00, u8::from(enabled)))
        }
        // SQ NRPN HPF Freq: MSB = 0x42
        DliveMessage::HpfFreq { target, freq_hz } => {
            let idx = sq_target_param_index(target)
                .ok_or_else(|| format!("Target {target:?} not supported on SQ"))?;
            Ok(encode_sq_nrpn(ch, 0x42, idx, hpf_hz_to_midi7(freq_hz), 0x00))
        }
        // SQ Aux Send Level: MSB = 0x50 + bus(0..11), LSB = input index
        DliveMessage::AuxSend {
            source,
            dest,
            level_db,
        } => {
            let DliveTarget::Input(src_ch) = source else {
                return Err("SQ AuxSend requires Input source".to_string());
            };
            let DliveTarget::Aux(bus) = dest else {
                return Err("SQ AuxSend requires Aux dest".to_string());
            };
            let msb = 0x50 + bus.saturating_sub(1).min(11);
            let lsb = src_ch.saturating_sub(1).min(47);
            Ok(encode_sq_nrpn(ch, msb, lsb, fader_db_to_midi7(level_db), 0x00))
        }
        // SQ Scene Recall: Bank Select (CC 0 = bank, CC 32 = 0) + Program Change
        DliveMessage::SceneRecall { scene_number } => {
            let zero_idx = scene_number.saturating_sub(1).min(299);
            let bank = (zero_idx / 128) as u8;
            let pc = (zero_idx % 128) as u8;
            let status_cc = 0xB0 | ch;
            let status_pc = 0xC0 | ch;
            Ok(vec![status_cc, 0, bank, status_cc, 32, 0, status_pc, pc])
        }
    }
}

fn decode_sq_midi(bytes: &[u8], base_channel: u8) -> Vec<DliveMessage> {
    let ch = base_channel & 0x0F;
    let status_cc = 0xB0 | ch;
    let status_pc = 0xC0 | ch;
    let mut out = Vec::new();
    let mut nrpn_msb = None;
    let mut nrpn_lsb = None;
    let mut data_msb = None;
    let mut bank = 0u16;
    let mut i = 0usize;

    while i < bytes.len() {
        let b = bytes[i];
        if b == status_cc && i + 2 < bytes.len() {
            let cc = bytes[i + 1] & 0x7F;
            let val = bytes[i + 2] & 0x7F;
            match cc {
                0 => bank = u16::from(val),
                99 => nrpn_msb = Some(val),
                98 => nrpn_lsb = Some(val),
                6 => data_msb = Some(val),
                38 => {
                    if let (Some(msb), Some(lsb)) = (nrpn_msb, nrpn_lsb) {
                        let d_msb = data_msb.unwrap_or(0);
                        match msb {
                            0x00 => {
                                if let Some(target) = sq_param_index_to_target(lsb) {
                                    out.push(DliveMessage::Mute {
                                        target,
                                        muted: val != 0,
                                    });
                                }
                            }
                            0x41 => {
                                if let Some(target) = sq_param_index_to_target(lsb) {
                                    out.push(DliveMessage::HpfEnable {
                                        target,
                                        enabled: val != 0,
                                    });
                                }
                            }
                            0x42 => {
                                if let Some(target) = sq_param_index_to_target(lsb) {
                                    out.push(DliveMessage::HpfFreq {
                                        target,
                                        freq_hz: midi7_to_hpf_hz(d_msb),
                                    });
                                }
                            }
                            0x4F => {
                                if let Some(target) = sq_param_index_to_target(lsb) {
                                    out.push(DliveMessage::Fader {
                                        target,
                                        level_db: midi7_to_fader_db(d_msb),
                                    });
                                }
                            }
                            0x50..=0x5B => {
                                let bus = (msb - 0x50) + 1;
                                out.push(DliveMessage::AuxSend {
                                    source: DliveTarget::Input(lsb + 1),
                                    dest: DliveTarget::Aux(bus),
                                    level_db: midi7_to_fader_db(d_msb),
                                });
                            }
                            _ => {}
                        }
                    }
                }
                _ => {}
            }
            i += 3;
        } else if b == status_pc && i + 1 < bytes.len() {
            let pc = u16::from(bytes[i + 1] & 0x7F);
            out.push(DliveMessage::SceneRecall {
                scene_number: bank * 128 + pc + 1,
            });
            i += 2;
        } else {
            i += 1;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn x32_osc_packet_roundtrips_all_core_message_kinds() {
        let cases = vec![
            DliveMessage::Fader {
                target: DliveTarget::Input(12),
                level_db: -4.5,
            },
            DliveMessage::Mute {
                target: DliveTarget::Aux(3),
                muted: true,
            },
            DliveMessage::HpfEnable {
                target: DliveTarget::Input(1),
                enabled: true,
            },
            DliveMessage::HpfFreq {
                target: DliveTarget::Input(1),
                freq_hz: 110.0,
            },
            DliveMessage::AuxSend {
                source: DliveTarget::Input(5),
                dest: DliveTarget::Aux(2),
                level_db: 0.0,
            },
            DliveMessage::SceneRecall { scene_number: 14 },
        ];

        for msg in cases {
            let pkt = encode_console_packet(ConsoleProtocol::OscX32M32, &msg, 0).unwrap();
            assert_eq!(pkt.len() % 4, 0, "OSC packet must stay 4-byte aligned");
            let decoded = decode_console_packets(ConsoleProtocol::OscX32M32, &pkt, 0);
            assert_eq!(decoded.len(), 1);
            match (&msg, &decoded[0]) {
                (
                    DliveMessage::Fader {
                        target: t1,
                        level_db: d1,
                    },
                    DliveMessage::Fader {
                        target: t2,
                        level_db: d2,
                    },
                ) => {
                    assert_eq!(t1, t2);
                    assert!((d1 - d2).abs() < 0.05);
                }
                (
                    DliveMessage::HpfFreq {
                        target: t1,
                        freq_hz: f1,
                    },
                    DliveMessage::HpfFreq {
                        target: t2,
                        freq_hz: f2,
                    },
                ) => {
                    assert_eq!(t1, t2);
                    assert!((f1 - f2).abs() < 0.5);
                }
                (
                    DliveMessage::AuxSend {
                        source: s1,
                        dest: d1,
                        level_db: l1,
                    },
                    DliveMessage::AuxSend {
                        source: s2,
                        dest: d2,
                        level_db: l2,
                    },
                ) => {
                    assert_eq!(s1, s2);
                    assert_eq!(d1, d2);
                    assert!((l1 - l2).abs() < 0.05);
                }
                _ => assert_eq!(msg, decoded[0]),
            }
        }
    }

    #[test]
    fn sq_midi_tcp_nrpn_and_scene_roundtrip() {
        let msgs = vec![
            DliveMessage::Fader {
                target: DliveTarget::Input(8),
                level_db: -4.5,
            },
            DliveMessage::Mute {
                target: DliveTarget::Dca(2),
                muted: true,
            },
            DliveMessage::AuxSend {
                source: DliveTarget::Input(3),
                dest: DliveTarget::Aux(4),
                level_db: 0.0,
            },
            DliveMessage::SceneRecall { scene_number: 142 },
        ];

        for msg in msgs {
            let bytes = encode_console_packet(ConsoleProtocol::SqMidiTcp, &msg, 2).unwrap();
            let decoded = decode_console_packets(ConsoleProtocol::SqMidiTcp, &bytes, 2);
            assert_eq!(decoded, vec![msg]);
        }
    }

    #[test]
    fn dlive_protocol_delegates_cleanly() {
        let msg = DliveMessage::SceneRecall { scene_number: 14 };
        let bytes = encode_console_packet(ConsoleProtocol::DliveTcpMidi, &msg, 0).unwrap();
        let decoded = decode_console_packets(ConsoleProtocol::DliveTcpMidi, &bytes, 0);
        assert_eq!(decoded, vec![msg]);
        assert_eq!(ConsoleProtocol::OscX32M32.default_port(), 10023);
        assert!(ConsoleProtocol::OscX32M32.is_udp());
        assert!(!ConsoleProtocol::SqMidiTcp.is_udp());
    }
}
