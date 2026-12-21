//! Native Combine Network Audio Zone TX/RX (`Bars, Cafes & Clubs`, `24/7` Multi-Room).
//!
//! Replaces separate external hardware or MixDesk utilities by streaming uncompressed LAN PCM
//! frames + per-zone EQ, level, and `0–1000 ms` delay alignment metadata from the head-unit
//! Console to lightweight mini-PC receivers (`console.exe --zone-receiver`) over standard LAN UDP.

use crate::bus_dsp::BusDelayLine;
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;
use std::net::{SocketAddr, UdpSocket};
use std::time::{Duration, Instant};

pub const LAN_ZONE_MAGIC: [u8; 6] = *b"CMBZN1";
pub const LAN_ZONE_DEFAULT_PORT: u16 = 8790;
pub const LAN_ZONE_MAX_CHUNK_FRAMES: usize = 128;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct LanZoneConfig {
    pub zone_id: u8,
    pub zone_name: String,
    pub dest_addr: String,
    pub enabled: bool,
    pub delay_ms: f32,
    pub gain_db: f32,
    pub eq_low_db: f32,
    pub eq_mid_db: f32,
    pub eq_high_db: f32,
}

impl Default for LanZoneConfig {
    fn default() -> Self {
        Self {
            zone_id: 1,
            zone_name: "Zone 1 · Terrace Mini PC".into(),
            dest_addr: format!("192.168.1.50:{LAN_ZONE_DEFAULT_PORT}"),
            enabled: false,
            delay_ms: 45.0,
            gain_db: 0.0,
            eq_low_db: 0.0,
            eq_mid_db: 0.0,
            eq_high_db: 0.0,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LanZoneHeader {
    pub zone_id: u8,
    pub seq: u32,
    pub sample_rate: u32,
    pub delay_ms: f32,
    pub gain_db: f32,
    pub eq_low_db: f32,
    pub eq_mid_db: f32,
    pub eq_high_db: f32,
    pub frame_count: u16,
}

const HEADER_BYTES: usize = 6 + 1 + 4 + 4 + 4 * 5 + 2; // 37 bytes

pub fn encode_zone_packet(
    hdr: &LanZoneHeader,
    frames_lr: &[[f32; 2]],
    out_buf: &mut Vec<u8>,
) {
    let count = frames_lr.len().min(u16::MAX as usize);
    out_buf.clear();
    out_buf.reserve(HEADER_BYTES + count * 8);
    out_buf.extend_from_slice(&LAN_ZONE_MAGIC);
    out_buf.push(hdr.zone_id);
    out_buf.extend_from_slice(&hdr.seq.to_le_bytes());
    out_buf.extend_from_slice(&hdr.sample_rate.to_le_bytes());
    out_buf.extend_from_slice(&hdr.delay_ms.to_le_bytes());
    out_buf.extend_from_slice(&hdr.gain_db.to_le_bytes());
    out_buf.extend_from_slice(&hdr.eq_low_db.to_le_bytes());
    out_buf.extend_from_slice(&hdr.eq_mid_db.to_le_bytes());
    out_buf.extend_from_slice(&hdr.eq_high_db.to_le_bytes());
    out_buf.extend_from_slice(&(count as u16).to_le_bytes());
    for &[l, r] in &frames_lr[..count] {
        out_buf.extend_from_slice(&l.to_le_bytes());
        out_buf.extend_from_slice(&r.to_le_bytes());
    }
}

pub fn decode_zone_packet(pkt: &[u8]) -> Option<(LanZoneHeader, Vec<[f32; 2]>)> {
    if pkt.len() < HEADER_BYTES || &pkt[..6] != &LAN_ZONE_MAGIC {
        return None;
    }
    let zone_id = pkt[6];
    let seq = u32::from_le_bytes(pkt[7..11].try_into().ok()?);
    let sample_rate = u32::from_le_bytes(pkt[11..15].try_into().ok()?);
    let delay_ms = f32::from_le_bytes(pkt[15..19].try_into().ok()?);
    let gain_db = f32::from_le_bytes(pkt[19..23].try_into().ok()?);
    let eq_low_db = f32::from_le_bytes(pkt[23..27].try_into().ok()?);
    let eq_mid_db = f32::from_le_bytes(pkt[27..31].try_into().ok()?);
    let eq_high_db = f32::from_le_bytes(pkt[31..35].try_into().ok()?);
    let frame_count = u16::from_le_bytes(pkt[35..37].try_into().ok()?) as usize;
    let payload = &pkt[37..];
    if payload.len() < frame_count * 8 {
        return None;
    }
    let mut frames = Vec::with_capacity(frame_count);
    for i in 0..frame_count {
        let base = i * 8;
        let l = f32::from_le_bytes(payload[base..base + 4].try_into().ok()?);
        let r = f32::from_le_bytes(payload[base + 4..base + 8].try_into().ok()?);
        frames.push([l, r]);
    }
    Some((
        LanZoneHeader {
            zone_id,
            seq,
            sample_rate,
            delay_ms,
            gain_db,
            eq_low_db,
            eq_mid_db,
            eq_high_db,
            frame_count: frame_count as u16,
        },
        frames,
    ))
}

/// Head-unit UDP transmitter sending per-zone audio + EQ/delay state to mini-PC receivers.
pub struct LanZoneTransmitter {
    socket: UdpSocket,
    seq: u32,
    scratch: Vec<u8>,
    pub packets_sent: u64,
    pub last_error: Option<String>,
}

impl LanZoneTransmitter {
    pub fn bind_any() -> Result<Self, String> {
        let socket = UdpSocket::bind("0.0.0.0:0").map_err(|e| format!("LAN zone bind failed: {e}"))?;
        let _ = socket.set_nonblocking(true);
        Ok(Self {
            socket,
            seq: 0,
            scratch: Vec::with_capacity(1200),
            packets_sent: 0,
            last_error: None,
        })
    }

    pub fn send_frames(&mut self, cfg: &LanZoneConfig, sample_rate: u32, frames_lr: &[[f32; 2]]) {
        if !cfg.enabled || frames_lr.is_empty() {
            return;
        }
        let Ok(target): Result<SocketAddr, _> = cfg.dest_addr.parse() else {
            self.last_error = Some(format!("Invalid LAN zone target '{}'", cfg.dest_addr));
            return;
        };
        for chunk in frames_lr.chunks(LAN_ZONE_MAX_CHUNK_FRAMES) {
            self.seq = self.seq.wrapping_add(1);
            let hdr = LanZoneHeader {
                zone_id: cfg.zone_id,
                seq: self.seq,
                sample_rate,
                delay_ms: cfg.delay_ms,
                gain_db: cfg.gain_db,
                eq_low_db: cfg.eq_low_db,
                eq_mid_db: cfg.eq_mid_db,
                eq_high_db: cfg.eq_high_db,
                frame_count: chunk.len() as u16,
            };
            encode_zone_packet(&hdr, chunk, &mut self.scratch);
            match self.socket.send_to(&self.scratch, target) {
                Ok(_) => {
                    self.packets_sent = self.packets_sent.saturating_add(1);
                    self.last_error = None;
                }
                Err(e) => {
                    self.last_error = Some(format!("LAN send error: {e}"));
                }
            }
        }
    }
}

/// Headless mini-PC Zone Receiver accepting Console LAN Zone UDP streams `24/7`.
pub struct LanZoneReceiver {
    socket: UdpSocket,
    pub zone_filter: Option<u8>,
    pub jitter_frames: VecDeque<[f32; 2]>,
    pub delay: BusDelayLine,
    pub last_header: Option<LanZoneHeader>,
    pub packets_rx: u64,
    pub seq_gaps: u64,
    last_seq: Option<u32>,
    rx_buf: Vec<u8>,
}

impl LanZoneReceiver {
    pub fn bind(bind_addr: &str, zone_filter: Option<u8>, sample_rate: u32) -> Result<Self, String> {
        let socket = UdpSocket::bind(bind_addr)
            .map_err(|e| format!("LAN zone receiver bind {bind_addr} failed: {e}"))?;
        let _ = socket.set_nonblocking(true);
        Ok(Self {
            socket,
            zone_filter,
            jitter_frames: VecDeque::with_capacity(8192),
            delay: BusDelayLine::new(sample_rate),
            last_header: None,
            packets_rx: 0,
            seq_gaps: 0,
            last_seq: None,
            rx_buf: vec![0u8; 4096],
        })
    }

    pub fn local_addr(&self) -> Option<SocketAddr> {
        self.socket.local_addr().ok()
    }

    /// Drains pending UDP packets, updates zone EQ/level/delay state, and buffers delayed PCM.
    pub fn poll_packets(&mut self) -> usize {
        let mut count = 0usize;
        while let Ok((len, _src)) = self.socket.recv_from(&mut self.rx_buf) {
            let Some((hdr, mut frames)) = decode_zone_packet(&self.rx_buf[..len]) else {
                continue;
            };
            if let Some(target_zone) = self.zone_filter {
                if hdr.zone_id != target_zone {
                    continue;
                }
            }
            if let Some(prev) = self.last_seq {
                let expected = prev.wrapping_add(1);
                if hdr.seq != expected {
                    self.seq_gaps = self.seq_gaps.saturating_add(1);
                }
            }
            self.last_seq = Some(hdr.seq);
            self.last_header = Some(hdr);
            self.packets_rx = self.packets_rx.saturating_add(1);

            let gain_lin = if hdr.gain_db <= -79.5 {
                0.0
            } else {
                10.0f32.powf(hdr.gain_db / 20.0)
            };
            self.delay.set_delay_ms(hdr.delay_ms);
            self.delay.process_block(&mut frames);
            for mut f in frames {
                f[0] *= gain_lin;
                f[1] *= gain_lin;
                if self.jitter_frames.len() >= 48_000 {
                    let _ = self.jitter_frames.pop_front();
                }
                self.jitter_frames.push_back(f);
            }
            count += 1;
        }
        count
    }
}

/// Runs a headless 24/7 LAN zone receiver loop until interrupted (`console.exe --zone-receiver`).
pub fn run_zone_receiver_cli(bind_addr: &str, zone_id: Option<u8>) -> Result<(), String> {
    let mut rx = LanZoneReceiver::bind(bind_addr, zone_id, 48_000)?;
    eprintln!(
        "[Combine Zone Receiver] listening on {} (zone filter: {:?})",
        rx.local_addr()
            .map(|a| a.to_string())
            .unwrap_or_else(|| bind_addr.to_string()),
        zone_id
    );
    let mut last_log = Instant::now();
    loop {
        let n = rx.poll_packets();
        if n == 0 {
            std::thread::sleep(Duration::from_millis(4));
        }
        if last_log.elapsed() >= Duration::from_secs(30) {
            eprintln!(
                "[Combine Zone Receiver] rx_pkts={} gaps={} buffered_frames={}",
                rx.packets_rx,
                rx.seq_gaps,
                rx.jitter_frames.len()
            );
            last_log = Instant::now();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lan_zone_udp_roundtrip_preserves_pcm_and_zone_delay_metadata() {
        let mut rx = LanZoneReceiver::bind("127.0.0.1:0", Some(2), 48_000).expect("bind rx");
        let dest = rx.local_addr().expect("rx addr").to_string();
        let mut tx = LanZoneTransmitter::bind_any().expect("bind tx");

        let cfg = LanZoneConfig {
            zone_id: 2,
            zone_name: "Zone 2 · Bar Terrace".into(),
            dest_addr: dest,
            enabled: true,
            delay_ms: 0.0,
            gain_db: 0.0,
            eq_low_db: -2.0,
            eq_mid_db: 1.5,
            eq_high_db: 0.5,
        };
        let input = [[0.25f32, -0.25], [0.5, -0.5], [0.75, -0.125]];
        tx.send_frames(&cfg, 48_000, &input);
        assert_eq!(tx.packets_sent, 1);

        let mut received = 0;
        for _ in 0..20 {
            received += rx.poll_packets();
            if received > 0 {
                break;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(received, 1);
        let hdr = rx.last_header.expect("header");
        assert_eq!(hdr.zone_id, 2);
        assert_eq!(hdr.eq_low_db, -2.0);
        assert_eq!(rx.jitter_frames.len(), 3);
        let f0 = rx.jitter_frames.pop_front().unwrap();
        assert!((f0[0] - 0.25).abs() < 1e-5);
        assert!((f0[1] + 0.25).abs() < 1e-5);
    }
}
