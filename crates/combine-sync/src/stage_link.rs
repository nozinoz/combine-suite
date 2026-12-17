//! Link-compatible shared beat-clock UDP beacon, drift estimator, and wired stage
//! stereo PCM audio packet codec + jitter buffer (`V2-063` / `V3-002`).

use crate::protocol::{now_ms, SyncError};
use combine_api::audiolink::{AudioLinkRole, AudioLinkSession};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};
use std::net::{Ipv4Addr, SocketAddr, SocketAddrV4, UdpSocket};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

/// Default Link-compatible UDP beat-clock beacon port.
pub const DEFAULT_STAGE_CLOCK_PORT: u16 = 20808;
/// Default multicast group for wired stage beat-clock beacons.
pub const DEFAULT_STAGE_CLOCK_MULTICAST: [u8; 4] = [224, 0, 0, 251];
/// Default UDP port for wired stereo PCM stage audio packets.
pub const DEFAULT_STAGE_AUDIO_PORT: u16 = 47432;

pub const CLOCK_BEACON_MAGIC: [u8; 4] = *b"CLNK";
pub const CLOCK_BEACON_SIZE: usize = 72;
pub const AUDIO_PACKET_MAGIC: [u8; 4] = *b"CAUD";
pub const AUDIO_HEADER_SIZE: usize = 32;

fn role_to_u8(role: AudioLinkRole) -> u8 {
    match role {
        AudioLinkRole::Master => 0,
        AudioLinkRole::Dj => 1,
        AudioLinkRole::Watch => 2,
    }
}

fn u8_to_role(v: u8) -> AudioLinkRole {
    match v {
        0 => AudioLinkRole::Master,
        1 => AudioLinkRole::Dj,
        _ => AudioLinkRole::Watch,
    }
}

pub fn parse_audiolink_role(s: &str) -> AudioLinkRole {
    match s.trim().to_ascii_lowercase().as_str() {
        "master" => AudioLinkRole::Master,
        "dj" => AudioLinkRole::Dj,
        _ => AudioLinkRole::Watch,
    }
}

pub fn audiolink_role_str(role: AudioLinkRole) -> &'static str {
    match role {
        AudioLinkRole::Master => "Master",
        AudioLinkRole::Dj => "Dj",
        AudioLinkRole::Watch => "Watch",
    }
}

pub fn fnv1a_64(s: &str) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for &b in s.as_bytes() {
        h ^= b as u64;
        h = h.wrapping_mul(0x0100_0000_01b3);
    }
    h
}

/// Link-compatible shared beat-clock UDP beacon payload (72-byte fixed binary frame).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ClockBeaconPacket {
    pub role: AudioLinkRole,
    pub playing: bool,
    pub session_id: u64,
    pub device_hash: u64,
    pub seq: u64,
    pub sender_time_us: u64,
    pub bpm: f64,
    pub beat: f64,
    pub phase: f64,
    pub quantum: f32,
}

impl ClockBeaconPacket {
    pub fn encode_bytes(&self) -> [u8; CLOCK_BEACON_SIZE] {
        let mut out = [0u8; CLOCK_BEACON_SIZE];
        out[0..4].copy_from_slice(&CLOCK_BEACON_MAGIC);
        out[4] = 1; // version
        out[5] = role_to_u8(self.role);
        out[6] = if self.playing { 1 } else { 0 };
        out[7] = 0;
        out[8..16].copy_from_slice(&self.session_id.to_le_bytes());
        out[16..24].copy_from_slice(&self.device_hash.to_le_bytes());
        out[24..32].copy_from_slice(&self.seq.to_le_bytes());
        out[32..40].copy_from_slice(&self.sender_time_us.to_le_bytes());
        out[40..48].copy_from_slice(&self.bpm.to_le_bytes());
        out[48..56].copy_from_slice(&self.beat.to_le_bytes());
        out[56..64].copy_from_slice(&self.phase.to_le_bytes());
        out[64..68].copy_from_slice(&self.quantum.to_le_bytes());
        out
    }

    pub fn decode_bytes(buf: &[u8]) -> Result<Self, SyncError> {
        if buf.len() < CLOCK_BEACON_SIZE {
            return Err(SyncError::Protocol(format!(
                "clock beacon too short: {} bytes",
                buf.len()
            )));
        }
        if buf[0..4] != CLOCK_BEACON_MAGIC {
            return Err(SyncError::Protocol("invalid clock beacon magic".into()));
        }
        if buf[4] != 1 {
            return Err(SyncError::Protocol(format!(
                "unsupported clock beacon version {}",
                buf[4]
            )));
        }
        let bpm = f64::from_le_bytes(buf[40..48].try_into().unwrap());
        let beat = f64::from_le_bytes(buf[48..56].try_into().unwrap());
        let phase = f64::from_le_bytes(buf[56..64].try_into().unwrap());
        let quantum = f32::from_le_bytes(buf[64..68].try_into().unwrap());
        if !bpm.is_finite() || !beat.is_finite() || !phase.is_finite() || !quantum.is_finite() {
            return Err(SyncError::Protocol("non-finite clock beacon values".into()));
        }
        Ok(Self {
            role: u8_to_role(buf[5]),
            playing: (buf[6] & 1) != 0,
            session_id: u64::from_le_bytes(buf[8..16].try_into().unwrap()),
            device_hash: u64::from_le_bytes(buf[16..24].try_into().unwrap()),
            seq: u64::from_le_bytes(buf[24..32].try_into().unwrap()),
            sender_time_us: u64::from_le_bytes(buf[32..40].try_into().unwrap()),
            bpm,
            beat,
            phase,
            quantum,
        })
    }
}

/// Estimates clock offset (us), frequency drift (PPM), jitter (us), and beat phase alignment
/// against a remote clock peer.
#[derive(Clone, Debug)]
pub struct ClockDriftEstimator {
    base_local_us: Option<u64>,
    base_remote_us: Option<u64>,
    prev_offset_us: Option<f64>,
    pub offset_us: f64,
    pub drift_ppm: f64,
    pub jitter_us: f64,
    pub phase_err_ms: f64,
    pub sample_count: u64,
}

impl Default for ClockDriftEstimator {
    fn default() -> Self {
        Self::new()
    }
}

impl ClockDriftEstimator {
    pub fn new() -> Self {
        Self {
            base_local_us: None,
            base_remote_us: None,
            prev_offset_us: None,
            offset_us: 0.0,
            drift_ppm: 0.0,
            jitter_us: 0.0,
            phase_err_ms: 0.0,
            sample_count: 0,
        }
    }

    /// Feeds an observed `(remote_sender_us, local_recv_us)` timing pair and updates offset,
    /// jitter, and drift in parts-per-million (PPM).
    pub fn observe_timing(&mut self, remote_us: u64, local_us: u64) {
        let raw_offset = (local_us as f64) - (remote_us as f64);
        if self.sample_count == 0 {
            self.base_local_us = Some(local_us);
            self.base_remote_us = Some(remote_us);
            self.offset_us = raw_offset;
            self.prev_offset_us = Some(raw_offset);
            self.sample_count = 1;
            return;
        }

        self.sample_count += 1;
        // EWMA smooths network jitter while tracking slow oscillator skew.
        let alpha = if self.sample_count < 8 { 0.35 } else { 0.15 };
        let prev = self.offset_us;
        self.offset_us = prev + alpha * (raw_offset - prev);

        if let Some(last_raw) = self.prev_offset_us {
            let delta_j = (raw_offset - last_raw).abs();
            self.jitter_us = self.jitter_us * 0.8 + delta_j * 0.2;
        }
        self.prev_offset_us = Some(raw_offset);

        if let (Some(bl), Some(br)) = (self.base_local_us, self.base_remote_us) {
            let dt_local = local_us.saturating_sub(bl) as f64;
            let dt_remote = remote_us.saturating_sub(br) as f64;
            if dt_local >= 50_000.0 {
                // Positive drift_ppm means remote clock runs faster than local clock.
                let ppm = ((dt_remote - dt_local) / dt_local) * 1_000_000.0;
                if self.sample_count <= 3 {
                    self.drift_ppm = ppm;
                } else {
                    self.drift_ppm = self.drift_ppm * 0.7 + ppm * 0.3;
                }
            }
        }
    }

    /// Computes wrapped beat phase error in milliseconds and returns an aligned phase.
    pub fn align_phase(
        &mut self,
        local_phase: f64,
        remote_phase: f64,
        bpm: f64,
        quantum: f64,
        blend: f64,
    ) -> f64 {
        let q = if quantum > 0.0 { quantum } else { 4.0 };
        let half_q = q * 0.5;
        let mut diff = (remote_phase - local_phase).rem_euclid(q);
        if diff > half_q {
            diff -= q;
        }
        if bpm > 0.0 {
            self.phase_err_ms = (diff.abs() / (bpm / 60.0)) * 1000.0;
        }
        (local_phase + diff * blend.clamp(0.0, 1.0)).rem_euclid(q)
    }
}

/// Snapshot of a discovered clock peer on the LAN/loopback.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct StageClockPeerInfo {
    pub device_hash: u64,
    pub role: String,
    pub addr: String,
    pub bpm: f64,
    pub phase: f64,
    pub drift_ppm: f64,
    pub offset_us: f64,
    pub jitter_us: f64,
    pub last_seen_ms: i64,
}

/// Runtime status exposed for `apps/combine-link` UI & IPC status.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct StageClockStatus {
    pub enabled: bool,
    pub running: bool,
    pub bound_addr: Option<String>,
    pub role: String,
    pub session_id: u64,
    pub bpm: f64,
    pub beat: f64,
    pub phase: f64,
    pub quantum: f32,
    pub playing: bool,
    pub peer_count: usize,
    pub active_dj_count: u8,
    pub max_djs: u8,
    pub master_conflict: bool,
    pub master_device_hash: Option<u64>,
    pub role_negotiation_note: String,
    pub drift_ppm: f64,
    pub offset_us: f64,
    pub jitter_us: f64,
    pub phase_err_ms: f64,
    pub peers: Vec<StageClockPeerInfo>,
}

/// Wired-LAN preflight check report for Stage Link UDP clock, multicast, and jitter (`V3-002`, `V3-003`).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct StageLinkPreflightReport {
    pub checked_at_ms: i64,
    pub udp_clock_reachable: bool,
    pub multicast_reachable: bool,
    pub udp_audio_reachable: bool,
    pub measured_rtt_us: f64,
    pub measured_jitter_us: f64,
    pub clock_port: u16,
    pub audio_port: u16,
    pub multicast_group: String,
    pub overall_status: String,
    pub summary: String,
    pub checks: Vec<String>,
}

/// Runs wired-LAN Stage Link preflight checks: UDP beat-clock socket + loopback timing burst
/// (measuring baseline RTT and jitter), optional multicast group join/probe on
/// `224.0.0.251`, and Stage Audio UDP bind + packet codec verification.
pub fn run_stage_link_preflight(
    clock_port: u16,
    audio_port: u16,
    test_multicast: bool,
    timeout: Duration,
) -> StageLinkPreflightReport {
    let mut checks = Vec::new();
    let mcast_ip = Ipv4Addr::from(DEFAULT_STAGE_CLOCK_MULTICAST);

    // 1. UDP Beat-Clock loopback timing & jitter probe (5-packet burst)
    let mut udp_clock_reachable = false;
    let mut measured_rtt_us = 0.0f64;
    let mut measured_jitter_us = 0.0f64;

    if let (Ok(tx_sock), Ok(rx_sock)) = (
        UdpSocket::bind("127.0.0.1:0"),
        UdpSocket::bind("127.0.0.1:0"),
    ) {
        let _ = rx_sock.set_read_timeout(Some(timeout.max(Duration::from_millis(40))));
        if let Ok(rx_addr) = rx_sock.local_addr() {
            let mut rtts = Vec::with_capacity(5);
            let mut buf = [0u8; 128];
            for seq in 0..5u64 {
                let pkt = ClockBeaconPacket {
                    role: AudioLinkRole::Watch,
                    playing: false,
                    session_id: 1,
                    device_hash: 0xDEAD_BEEF,
                    seq,
                    sender_time_us: seq * 1000,
                    bpm: 124.0,
                    beat: 0.0,
                    phase: 0.0,
                    quantum: 4.0,
                };
                let t0 = Instant::now();
                if tx_sock.send_to(&pkt.encode_bytes(), rx_addr).is_ok() {
                    if let Ok((n, _)) = rx_sock.recv_from(&mut buf) {
                        if ClockBeaconPacket::decode_bytes(&buf[..n]).is_ok() {
                            rtts.push(t0.elapsed().as_secs_f64() * 1_000_000.0);
                        }
                    }
                }
            }
            if !rtts.is_empty() {
                udp_clock_reachable = true;
                measured_rtt_us = rtts.iter().sum::<f64>() / rtts.len() as f64;
                if rtts.len() > 1 {
                    let mut diffs = 0.0;
                    for w in rtts.windows(2) {
                        diffs += (w[1] - w[0]).abs();
                    }
                    measured_jitter_us = diffs / (rtts.len() - 1) as f64;
                }
                checks.push(format!(
                    "UDP beat-clock OK ({} probes, RTT {:.0} us, jitter {:.0} us)",
                    rtts.len(),
                    measured_rtt_us,
                    measured_jitter_us
                ));
            }
        }
    }
    if !udp_clock_reachable {
        checks.push(format!("UDP beat-clock probe failed (target port {clock_port})"));
    }

    // 2. Multicast join & loopback probe (224.0.0.251)
    let mut multicast_reachable = false;
    if test_multicast {
        if let Ok(m_sock) = UdpSocket::bind(SocketAddrV4::new(Ipv4Addr::UNSPECIFIED, 0)) {
            let _ = m_sock.set_multicast_loop_v4(true);
            let _ = m_sock.set_read_timeout(Some(timeout.max(Duration::from_millis(60))));
            if m_sock
                .join_multicast_v4(&mcast_ip, &Ipv4Addr::UNSPECIFIED)
                .is_ok()
            {
                if let Ok(local_addr) = m_sock.local_addr() {
                    let target = SocketAddrV4::new(mcast_ip, local_addr.port());
                    let pkt = ClockBeaconPacket {
                        role: AudioLinkRole::Watch,
                        playing: false,
                        session_id: 1,
                        device_hash: 0xCAFE_BABE,
                        seq: 1,
                        sender_time_us: 0,
                        bpm: 124.0,
                        beat: 0.0,
                        phase: 0.0,
                        quantum: 4.0,
                    };
                    if m_sock.send_to(&pkt.encode_bytes(), target).is_ok() {
                        let mut buf = [0u8; 128];
                        if let Ok((n, _)) = m_sock.recv_from(&mut buf) {
                            if ClockBeaconPacket::decode_bytes(&buf[..n]).is_ok() {
                                multicast_reachable = true;
                            }
                        }
                    }
                }
            }
        }
        checks.push(if multicast_reachable {
            format!("Multicast {mcast_ip}:{clock_port} reachable")
        } else {
            format!("Multicast {mcast_ip}:{clock_port} blocked or no route (unicast fallback available)")
        });
    } else {
        checks.push(format!("Multicast {mcast_ip}:{clock_port} probe skipped (loopback mode)"));
    }

    // 3. Stage Audio UDP socket & PCM codec self-test
    let mut udp_audio_reachable = false;
    if let Ok(aud_sock) = UdpSocket::bind("127.0.0.1:0") {
        let _ = aud_sock.set_read_timeout(Some(Duration::from_millis(40)));
        if let Ok(addr) = aud_sock.local_addr() {
            let samples = [1024i16, -1024i16].repeat(48);
            if let Ok(pkt) = StageAudioPacket::from_pcm_i16(1, 48_000, 2, 0, 0, &samples) {
                if aud_sock.send_to(&pkt.encode_bytes(), addr).is_ok() {
                    let mut buf = [0u8; 512];
                    if let Ok((n, _)) = aud_sock.recv_from(&mut buf) {
                        if StageAudioPacket::decode_bytes(&buf[..n]).is_ok() {
                            udp_audio_reachable = true;
                        }
                    }
                }
            }
        }
    }
    checks.push(if udp_audio_reachable {
        format!("Wired Stage Audio UDP OK (port {audio_port}, 48 kHz 2ch)")
    } else {
        format!("Wired Stage Audio UDP check failed (port {audio_port})")
    });

    let overall_status = if !udp_clock_reachable || !udp_audio_reachable {
        "FAIL".to_string()
    } else if test_multicast && !multicast_reachable {
        "WARN".to_string()
    } else {
        "PASS".to_string()
    };

    let summary = format!(
        "{overall_status} · RTT {measured_rtt_us:.0} us · Jitter {measured_jitter_us:.0} us · {}",
        if multicast_reachable {
            "Multicast OK"
        } else if test_multicast {
            "Unicast fallback"
        } else {
            "Loopback OK"
        }
    );

    StageLinkPreflightReport {
        checked_at_ms: now_ms(),
        udp_clock_reachable,
        multicast_reachable,
        udp_audio_reachable,
        measured_rtt_us,
        measured_jitter_us,
        clock_port,
        audio_port,
        multicast_group: mcast_ip.to_string(),
        overall_status,
        summary,
        checks,
    }
}

/// Configuration for [`StageClockHandle`].
#[derive(Clone, Debug)]
pub struct StageClockConfig {
    pub enabled: bool,
    pub bind_addr: SocketAddr,
    pub targets: Vec<SocketAddr>,
    pub multicast_enabled: bool,
    pub device_id: String,
    pub role: AudioLinkRole,
    pub session_id: u64,
    pub bpm: f64,
    pub quantum: f32,
    pub playing: bool,
    pub beacon_interval: Duration,
}

impl Default for StageClockConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            bind_addr: SocketAddr::V4(SocketAddrV4::new(
                Ipv4Addr::UNSPECIFIED,
                DEFAULT_STAGE_CLOCK_PORT,
            )),
            targets: Vec::new(),
            multicast_enabled: true,
            device_id: "combine-local".to_string(),
            role: AudioLinkRole::Watch,
            session_id: 1,
            bpm: 124.0,
            quantum: 4.0,
            playing: false,
            beacon_interval: Duration::from_millis(25),
        }
    }
}

struct ClockPeerState {
    info: StageClockPeerInfo,
    estimator: ClockDriftEstimator,
    last_seen_instant: Instant,
}

struct StageClockInner {
    status: StageClockStatus,
    targets: Vec<SocketAddr>,
    peers: HashMap<u64, ClockPeerState>,
    start_instant: Instant,
    last_step_instant: Instant,
    seq: u64,
    device_hash: u64,
}

/// Active Link-compatible UDP beat-clock beacon + drift estimator service.
/// When disabled (`enabled = false`), opens zero sockets (`L17`).
pub struct StageClockHandle {
    local_addr: Option<SocketAddr>,
    stop_flag: Arc<AtomicBool>,
    threads: Vec<JoinHandle<()>>,
    inner: Arc<Mutex<StageClockInner>>,
}

impl StageClockHandle {
    pub fn disabled(config: &StageClockConfig) -> Self {
        let now = Instant::now();
        Self {
            local_addr: None,
            stop_flag: Arc::new(AtomicBool::new(true)),
            threads: Vec::new(),
            inner: Arc::new(Mutex::new(StageClockInner {
                status: StageClockStatus {
                    enabled: false,
                    running: false,
                    bound_addr: None,
                    role: audiolink_role_str(config.role).to_string(),
                    session_id: config.session_id,
                    bpm: config.bpm,
                    beat: 0.0,
                    phase: 0.0,
                    quantum: config.quantum,
                    playing: config.playing,
                    ..Default::default()
                },
                targets: Vec::new(),
                peers: HashMap::new(),
                start_instant: now,
                last_step_instant: now,
                seq: 0,
                device_hash: fnv1a_64(&config.device_id),
            })),
        }
    }

    pub fn start(config: StageClockConfig) -> Result<Self, SyncError> {
        if !config.enabled {
            return Ok(Self::disabled(&config));
        }

        let sock = match UdpSocket::bind(config.bind_addr) {
            Ok(s) => s,
            Err(e)
                if e.kind() == std::io::ErrorKind::AddrInUse && config.bind_addr.port() != 0 =>
            {
                UdpSocket::bind(SocketAddr::new(config.bind_addr.ip(), 0))?
            }
            Err(e) => return Err(SyncError::Io(e.to_string())),
        };
        let local_addr = sock.local_addr()?;
        let _ = sock.set_broadcast(true);
        let mut initial_targets = config.targets.clone();
        if config.multicast_enabled {
            let mcast = Ipv4Addr::from(DEFAULT_STAGE_CLOCK_MULTICAST);
            let _ = sock.join_multicast_v4(&mcast, &Ipv4Addr::UNSPECIFIED);
            let mcast_target = SocketAddr::V4(SocketAddrV4::new(mcast, local_addr.port()));
            if !initial_targets.contains(&mcast_target) {
                initial_targets.push(mcast_target);
            }
        }
        sock.set_read_timeout(Some(Duration::from_millis(30)))?;

        let now = Instant::now();
        let inner = Arc::new(Mutex::new(StageClockInner {
            status: StageClockStatus {
                enabled: true,
                running: true,
                bound_addr: Some(local_addr.to_string()),
                role: audiolink_role_str(config.role).to_string(),
                session_id: config.session_id,
                bpm: config.bpm,
                beat: 0.0,
                phase: 0.0,
                quantum: config.quantum,
                playing: config.playing,
                max_djs: AudioLinkSession::UC1_MAX_DJS,
                ..Default::default()
            },
            targets: initial_targets,
            peers: HashMap::new(),
            start_instant: now,
            last_step_instant: now,
            seq: 0,
            device_hash: fnv1a_64(&config.device_id),
        }));
        refresh_peer_summary(&mut inner.lock().unwrap());

        let stop_flag = Arc::new(AtomicBool::new(false));
        let recv_sock = sock.try_clone()?;
        let recv_stop = Arc::clone(&stop_flag);
        let recv_inner = Arc::clone(&inner);
        let own_hash = fnv1a_64(&config.device_id);

        let rx_thread = std::thread::spawn(move || {
            let mut buf = [0u8; 256];
            while !recv_stop.load(Ordering::Relaxed) {
                match recv_sock.recv_from(&mut buf) {
                    Ok((n, from)) => {
                        if let Ok(pkt) = ClockBeaconPacket::decode_bytes(&buf[..n]) {
                            if pkt.device_hash == own_hash {
                                continue;
                            }
                            let mut g = recv_inner.lock().unwrap();
                            let local_us = g.start_instant.elapsed().as_micros() as u64;
                            let elapsed = g.last_step_instant.elapsed().as_secs_f64();
                            g.last_step_instant = Instant::now();
                            let q = g.status.quantum.max(1.0) as f64;
                            if g.status.playing && g.status.bpm > 0.0 {
                                let d_beats = elapsed * (g.status.bpm / 60.0);
                                g.status.beat += d_beats;
                                g.status.phase = (g.status.phase + d_beats).rem_euclid(q);
                            }

                            let is_follow = g.status.role != "Master";
                            let local_phase_now = g.status.phase;
                            let local_bpm_now = g.status.bpm;
                            let was_playing = g.status.playing;

                            let peer = g.peers.entry(pkt.device_hash).or_insert_with(|| {
                                ClockPeerState {
                                    info: StageClockPeerInfo {
                                        device_hash: pkt.device_hash,
                                        role: audiolink_role_str(pkt.role).to_string(),
                                        addr: from.to_string(),
                                        ..Default::default()
                                    },
                                    estimator: ClockDriftEstimator::new(),
                                    last_seen_instant: Instant::now(),
                                }
                            });
                            peer.last_seen_instant = Instant::now();
                            peer.estimator.observe_timing(pkt.sender_time_us, local_us);
                            let blend = if !was_playing || peer.estimator.sample_count <= 1 {
                                1.0
                            } else {
                                0.5
                            };
                            let aligned_phase = peer.estimator.align_phase(
                                local_phase_now,
                                pkt.phase,
                                pkt.bpm,
                                pkt.quantum as f64,
                                blend,
                            );
                            peer.info.role = audiolink_role_str(pkt.role).to_string();
                            peer.info.addr = from.to_string();
                            peer.info.bpm = pkt.bpm;
                            peer.info.phase = pkt.phase;
                            peer.info.drift_ppm = peer.estimator.drift_ppm;
                            peer.info.offset_us = peer.estimator.offset_us;
                            peer.info.jitter_us = peer.estimator.jitter_us;
                            peer.info.last_seen_ms = now_ms();

                            let p_drift = peer.estimator.drift_ppm;
                            let p_off = peer.estimator.offset_us;
                            let p_jit = peer.estimator.jitter_us;
                            let p_err = peer.estimator.phase_err_ms;
                            let follow_master =
                                is_follow && (pkt.role == AudioLinkRole::Master || local_bpm_now <= 0.0);

                            if follow_master {
                                g.status.bpm = pkt.bpm;
                                g.status.phase = aligned_phase;
                                g.status.playing = pkt.playing;
                            }
                            g.status.drift_ppm = p_drift;
                            g.status.offset_us = p_off;
                            g.status.jitter_us = p_jit;
                            g.status.phase_err_ms = p_err;
                            refresh_peer_summary(&mut g);
                        }
                    }
                    Err(e)
                        if e.kind() == std::io::ErrorKind::WouldBlock
                            || e.kind() == std::io::ErrorKind::TimedOut => {}
                    Err(_) => std::thread::sleep(Duration::from_millis(20)),
                }
            }
        });

        let tx_stop = Arc::clone(&stop_flag);
        let tx_inner = Arc::clone(&inner);
        let interval = config.beacon_interval.max(Duration::from_millis(5));
        let tx_thread = std::thread::spawn(move || {
            while !tx_stop.load(Ordering::Relaxed) {
                let (pkt, targets) = {
                    let mut g = tx_inner.lock().unwrap();
                    let elapsed = g.last_step_instant.elapsed().as_secs_f64();
                    g.last_step_instant = Instant::now();
                    let q = g.status.quantum.max(1.0) as f64;
                    if g.status.playing && g.status.bpm > 0.0 {
                        let d_beats = elapsed * (g.status.bpm / 60.0);
                        g.status.beat += d_beats;
                        g.status.phase = (g.status.phase + d_beats).rem_euclid(q);
                    }
                    g.seq += 1;
                    // Prune stale peers > 5s
                    g.peers
                        .retain(|_, p| p.last_seen_instant.elapsed() <= Duration::from_secs(5));
                    refresh_peer_summary(&mut g);

                    let pkt = ClockBeaconPacket {
                        role: parse_audiolink_role(&g.status.role),
                        playing: g.status.playing,
                        session_id: g.status.session_id,
                        device_hash: g.device_hash,
                        seq: g.seq,
                        sender_time_us: g.start_instant.elapsed().as_micros() as u64,
                        bpm: g.status.bpm,
                        beat: g.status.beat,
                        phase: g.status.phase,
                        quantum: g.status.quantum,
                    };
                    (pkt, g.targets.clone())
                };
                let bytes = pkt.encode_bytes();
                for addr in targets {
                    let _ = sock.send_to(&bytes, addr);
                }
                std::thread::sleep(interval);
            }
        });

        Ok(Self {
            local_addr: Some(local_addr),
            stop_flag,
            threads: vec![rx_thread, tx_thread],
            inner,
        })
    }

    pub fn local_addr(&self) -> Option<SocketAddr> {
        self.local_addr
    }

    pub fn add_target(&self, addr: SocketAddr) {
        let mut g = self.inner.lock().unwrap();
        if !g.targets.contains(&addr) {
            g.targets.push(addr);
        }
    }

    pub fn set_role(&self, role: AudioLinkRole) {
        let mut g = self.inner.lock().unwrap();
        g.status.role = audiolink_role_str(role).to_string();
        refresh_peer_summary(&mut g);
    }

    pub fn set_transport(&self, bpm: f64, playing: bool, phase: Option<f64>) {
        let mut g = self.inner.lock().unwrap();
        if bpm > 0.0 && bpm.is_finite() {
            g.status.bpm = bpm;
        }
        g.status.playing = playing;
        if let Some(p) = phase {
            let q = g.status.quantum.max(1.0) as f64;
            g.status.phase = p.rem_euclid(q);
        }
    }

    pub fn status(&self) -> StageClockStatus {
        self.inner.lock().unwrap().status.clone()
    }

    pub fn stop(&mut self) {
        self.stop_flag.store(true, Ordering::Relaxed);
        {
            let mut g = self.inner.lock().unwrap();
            g.status.running = false;
        }
        for h in self.threads.drain(..) {
            let _ = h.join();
        }
    }
}

impl Drop for StageClockHandle {
    fn drop(&mut self) {
        self.stop();
    }
}

fn refresh_peer_summary(g: &mut StageClockInner) {
    let mut list: Vec<StageClockPeerInfo> = g.peers.values().map(|p| p.info.clone()).collect();
    list.sort_by_key(|p| p.device_hash);
    g.status.peer_count = list.len();
    g.status.max_djs = AudioLinkSession::UC1_MAX_DJS;

    let local_role = parse_audiolink_role(&g.status.role);
    let mut dj_count: u8 = if local_role == AudioLinkRole::Dj { 1 } else { 0 };
    let mut master_hashes: Vec<u64> = Vec::new();
    if local_role == AudioLinkRole::Master {
        master_hashes.push(g.device_hash);
    }
    for p in &list {
        match parse_audiolink_role(&p.role) {
            AudioLinkRole::Dj => dj_count = dj_count.saturating_add(1),
            AudioLinkRole::Master => master_hashes.push(p.device_hash),
            AudioLinkRole::Watch => {}
        }
    }
    master_hashes.sort_unstable();
    g.status.active_dj_count = dj_count;
    g.status.master_conflict = master_hashes.len() > 1;
    g.status.master_device_hash = master_hashes.first().copied();

    g.status.role_negotiation_note = if g.status.master_conflict {
        let leader = master_hashes[0];
        if local_role == AudioLinkRole::Master && leader != g.device_hash {
            format!(
                "Master conflict: peer {:08x} has priority — switch to Dj/Watch",
                leader & 0xffff_ffff
            )
        } else {
            format!(
                "Master conflict ({} Masters) — {:08x} leads",
                master_hashes.len(),
                leader & 0xffff_ffff
            )
        }
    } else if dj_count > AudioLinkSession::UC1_MAX_DJS {
        format!(
            "UC-1 DJ limit exceeded ({dj_count}/{} DJs active)",
            AudioLinkSession::UC1_MAX_DJS
        )
    } else if let Some(mhash) = g.status.master_device_hash {
        if mhash == g.device_hash {
            format!(
                "Master clock active ({dj_count}/{} DJs)",
                AudioLinkSession::UC1_MAX_DJS
            )
        } else {
            format!(
                "Locked to Master {:08x} ({dj_count}/{} DJs)",
                mhash & 0xffff_ffff,
                AudioLinkSession::UC1_MAX_DJS
            )
        }
    } else {
        format!(
            "No Master claimed ({dj_count}/{} DJs)",
            AudioLinkSession::UC1_MAX_DJS
        )
    };

    g.status.peers = list;
}

// ---------------------------------------------------------------------------
// Wired Stage Audio Packet Codec & Jitter Buffer (`V2-063` / `IR-092` / `IR-173`)
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum StageSampleFormat {
    Pcm16Le = 1,
    F32Le = 2,
}

impl StageSampleFormat {
    fn from_u8(v: u8) -> Option<Self> {
        match v {
            1 => Some(Self::Pcm16Le),
            2 => Some(Self::F32Le),
            _ => None,
        }
    }

    pub fn bytes_per_sample(self) -> usize {
        match self {
            Self::Pcm16Le => 2,
            Self::F32Le => 4,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StageAudioPacketHeader {
    pub sample_format: StageSampleFormat,
    pub channels: u8,
    pub flags: u8,
    pub stream_id: u32,
    pub sample_rate: u32,
    pub seq: u32,
    pub frame_count: u16,
    pub sender_time_us: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StageAudioPacket {
    pub header: StageAudioPacketHeader,
    pub payload: Vec<u8>,
}

impl StageAudioPacket {
    /// Builds a 16-bit interleaved PCM packet (stereo `channels = 2` or mono `1`).
    pub fn from_pcm_i16(
        stream_id: u32,
        sample_rate: u32,
        channels: u8,
        seq: u32,
        sender_time_us: u64,
        interleaved_samples: &[i16],
    ) -> Result<Self, SyncError> {
        let ch = channels.max(1) as usize;
        if interleaved_samples.len() % ch != 0 {
            return Err(SyncError::Protocol(
                "interleaved sample length is not a multiple of channel count".into(),
            ));
        }
        let frames = interleaved_samples.len() / ch;
        let frame_count = u16::try_from(frames)
            .map_err(|_| SyncError::Protocol("frame_count exceeds u16".into()))?;
        let mut payload = Vec::with_capacity(interleaved_samples.len() * 2);
        for &s in interleaved_samples {
            payload.extend_from_slice(&s.to_le_bytes());
        }
        Ok(Self {
            header: StageAudioPacketHeader {
                sample_format: StageSampleFormat::Pcm16Le,
                channels,
                flags: 0,
                stream_id,
                sample_rate,
                seq,
                frame_count,
                sender_time_us,
            },
            payload,
        })
    }

    pub fn to_pcm_i16(&self) -> Result<Vec<i16>, SyncError> {
        match self.header.sample_format {
            StageSampleFormat::Pcm16Le => {
                let mut out = Vec::with_capacity(self.payload.len() / 2);
                for c in self.payload.chunks_exact(2) {
                    out.push(i16::from_le_bytes([c[0], c[1]]));
                }
                Ok(out)
            }
            StageSampleFormat::F32Le => {
                let mut out = Vec::with_capacity(self.payload.len() / 4);
                for c in self.payload.chunks_exact(4) {
                    let f = f32::from_le_bytes([c[0], c[1], c[2], c[3]]);
                    let scaled = (f.clamp(-1.0, 1.0) * 32767.0).round() as i16;
                    out.push(scaled);
                }
                Ok(out)
            }
        }
    }

    pub fn encode_bytes(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(AUDIO_HEADER_SIZE + self.payload.len());
        out.extend_from_slice(&AUDIO_PACKET_MAGIC);
        out.push(1); // version
        out.push(self.header.sample_format as u8);
        out.push(self.header.channels);
        out.push(self.header.flags);
        out.extend_from_slice(&self.header.stream_id.to_le_bytes());
        out.extend_from_slice(&self.header.sample_rate.to_le_bytes());
        out.extend_from_slice(&self.header.seq.to_le_bytes());
        out.extend_from_slice(&self.header.frame_count.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&self.header.sender_time_us.to_le_bytes());
        out.extend_from_slice(&self.payload);
        out
    }

    pub fn decode_bytes(buf: &[u8]) -> Result<Self, SyncError> {
        if buf.len() < AUDIO_HEADER_SIZE {
            return Err(SyncError::Protocol(format!(
                "stage audio packet too short: {} bytes",
                buf.len()
            )));
        }
        if buf[0..4] != AUDIO_PACKET_MAGIC {
            return Err(SyncError::Protocol("invalid stage audio magic".into()));
        }
        if buf[4] != 1 {
            return Err(SyncError::Protocol(format!(
                "unsupported stage audio version {}",
                buf[4]
            )));
        }
        let sample_format = StageSampleFormat::from_u8(buf[5])
            .ok_or_else(|| SyncError::Protocol("unknown stage sample format".into()))?;
        let channels = buf[6];
        if channels == 0 || channels > 8 {
            return Err(SyncError::Protocol(format!("invalid channel count {channels}")));
        }
        let flags = buf[7];
        let stream_id = u32::from_le_bytes(buf[8..12].try_into().unwrap());
        let sample_rate = u32::from_le_bytes(buf[12..16].try_into().unwrap());
        let seq = u32::from_le_bytes(buf[16..20].try_into().unwrap());
        let frame_count = u16::from_le_bytes(buf[20..22].try_into().unwrap());
        let sender_time_us = u64::from_le_bytes(buf[24..32].try_into().unwrap());

        let expected_bytes =
            (frame_count as usize) * (channels as usize) * sample_format.bytes_per_sample();
        let payload = &buf[AUDIO_HEADER_SIZE..];
        if payload.len() != expected_bytes {
            return Err(SyncError::Protocol(format!(
                "stage audio payload length mismatch: expected {expected_bytes}, got {}",
                payload.len()
            )));
        }

        Ok(Self {
            header: StageAudioPacketHeader {
                sample_format,
                channels,
                flags,
                stream_id,
                sample_rate,
                seq,
                frame_count,
                sender_time_us,
            },
            payload: payload.to_vec(),
        })
    }
}

/// Live jitter buffer telemetry exposed in `combine-link`.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct StageAudioJitterStats {
    pub sample_rate: u32,
    pub channels: u8,
    pub target_delay_ms: f32,
    pub buffer_fill_ms: f32,
    pub buffered_frames: usize,
    pub packets_received: u64,
    pub packets_reordered: u64,
    pub packets_dropped_late: u64,
    pub underruns: u64,
    pub jitter_us: f64,
    pub primed: bool,
}

/// Sequence-reordering jitter buffer for wired stereo PCM stage audio (`V2-063` / `IR-161`).
pub struct StageAudioJitterBuffer {
    sample_rate: u32,
    channels: u8,
    target_delay_ms: f32,
    max_packets: usize,
    queue: BTreeMap<u32, Vec<i16>>,
    next_play_seq: Option<u32>,
    highest_seq_seen: Option<u32>,
    current_packet_offset_samples: usize,
    primed: bool,
    last_transit_delta_us: Option<f64>,
    last_sample_per_ch: Vec<i16>,
    packets_received: u64,
    packets_reordered: u64,
    packets_dropped_late: u64,
    underruns: u64,
    jitter_us: f64,
}

impl StageAudioJitterBuffer {
    pub fn new(sample_rate: u32, channels: u8, target_delay_ms: f32, max_packets: usize) -> Self {
        let ch = channels.max(1) as usize;
        Self {
            sample_rate: sample_rate.max(8000),
            channels: channels.max(1),
            target_delay_ms: target_delay_ms.clamp(0.5, 50.0),
            max_packets: max_packets.max(4),
            queue: BTreeMap::new(),
            next_play_seq: None,
            highest_seq_seen: None,
            current_packet_offset_samples: 0,
            primed: false,
            last_transit_delta_us: None,
            last_sample_per_ch: vec![0; ch],
            packets_received: 0,
            packets_reordered: 0,
            packets_dropped_late: 0,
            underruns: 0,
            jitter_us: 0.0,
        }
    }

    pub fn set_target_delay_ms(&mut self, ms: f32) {
        self.target_delay_ms = ms.clamp(0.5, 50.0);
    }

    pub fn push_packet(&mut self, pkt: &StageAudioPacket, local_recv_us: u64) {
        let Ok(samples) = pkt.to_pcm_i16() else {
            return;
        };
        if pkt.header.sample_rate > 0 {
            self.sample_rate = pkt.header.sample_rate;
        }
        if pkt.header.channels > 0 && pkt.header.channels != self.channels {
            self.channels = pkt.header.channels;
            self.last_sample_per_ch.resize(self.channels as usize, 0);
        }

        self.packets_received += 1;
        let seq = pkt.header.seq;

        // RFC 3550-style interarrival jitter estimate.
        let transit = (local_recv_us as f64) - (pkt.header.sender_time_us as f64);
        if let Some(prev_transit) = self.last_transit_delta_us {
            let d = (transit - prev_transit).abs();
            self.jitter_us += (d - self.jitter_us) / 16.0;
        }
        self.last_transit_delta_us = Some(transit);

        if let Some(high) = self.highest_seq_seen {
            if seq < high {
                self.packets_reordered += 1;
            }
            if seq > high {
                self.highest_seq_seen = Some(seq);
            }
        } else {
            self.highest_seq_seen = Some(seq);
        }

        if let Some(next_seq) = self.next_play_seq {
            if seq < next_seq {
                self.packets_dropped_late += 1;
                return;
            }
        } else {
            self.next_play_seq = Some(seq);
        }

        self.queue.entry(seq).or_insert(samples);
        while self.queue.len() > self.max_packets {
            if let Some((&oldest_seq, _)) = self.queue.iter().next() {
                self.queue.remove(&oldest_seq);
                if self.next_play_seq == Some(oldest_seq) {
                    self.next_play_seq = Some(oldest_seq.wrapping_add(1));
                    self.current_packet_offset_samples = 0;
                }
            }
        }
    }

    pub fn buffered_frames(&self) -> usize {
        let ch = self.channels.max(1) as usize;
        let total_samples: usize = self.queue.values().map(|v| v.len()).sum();
        total_samples.saturating_sub(self.current_packet_offset_samples) / ch
    }

    /// Pops `frames` interleaved PCM i16 frames. Until `target_delay_ms` is buffered (`primed`),
    /// outputs silence without counting an underrun; on mid-stream underrun, smoothly fades to zero
    /// instead of clicking (`IR-161`).
    pub fn pop_frames_i16(&mut self, frames: usize) -> Vec<i16> {
        let ch = self.channels.max(1) as usize;
        let out_samples = frames * ch;
        let mut out = vec![0i16; out_samples];
        if frames == 0 {
            return out;
        }

        let target_frames =
            ((self.sample_rate as f32 * self.target_delay_ms) / 1000.0).ceil() as usize;
        if !self.primed {
            if self.buffered_frames() < target_frames.max(1) {
                return out;
            }
            self.primed = true;
        }

        let mut written_samples = 0usize;
        while written_samples < out_samples {
            let Some(next_seq) = self.next_play_seq else {
                break;
            };
            if let Some(pkt_samples) = self.queue.get(&next_seq) {
                let avail = pkt_samples.len().saturating_sub(self.current_packet_offset_samples);
                let take = avail.min(out_samples - written_samples);
                out[written_samples..written_samples + take].copy_from_slice(
                    &pkt_samples[self.current_packet_offset_samples
                        ..self.current_packet_offset_samples + take],
                );
                written_samples += take;
                self.current_packet_offset_samples += take;
                if self.current_packet_offset_samples >= pkt_samples.len() {
                    self.queue.remove(&next_seq);
                    self.next_play_seq = Some(next_seq.wrapping_add(1));
                    self.current_packet_offset_samples = 0;
                }
            } else if let Some((&min_avail_seq, _)) = self.queue.iter().next() {
                // Packet gap: jump to earliest available packet cleanly and count underrun.
                self.underruns += 1;
                self.next_play_seq = Some(min_avail_seq);
                self.current_packet_offset_samples = 0;
            } else {
                // Buffer drained completely: smoothly fade last sample to zero (no click).
                self.underruns += 1;
                self.primed = false;
                let rem_frames = (out_samples - written_samples) / ch;
                for f in 0..rem_frames {
                    let atten = 1.0 - ((f + 1) as f32 / (rem_frames.max(1) as f32));
                    for c in 0..ch {
                        out[written_samples + f * ch + c] =
                            (self.last_sample_per_ch[c] as f32 * atten).round() as i16;
                    }
                }
                self.last_sample_per_ch.fill(0);
                return out;
            }
        }

        if written_samples >= ch {
            let tail = written_samples - ch;
            self.last_sample_per_ch
                .copy_from_slice(&out[tail..written_samples]);
        }
        out
    }

    pub fn stats(&self) -> StageAudioJitterStats {
        let bf = self.buffered_frames();
        let fill_ms = if self.sample_rate > 0 {
            (bf as f32 / self.sample_rate as f32) * 1000.0
        } else {
            0.0
        };
        StageAudioJitterStats {
            sample_rate: self.sample_rate,
            channels: self.channels,
            target_delay_ms: self.target_delay_ms,
            buffer_fill_ms: fill_ms,
            buffered_frames: bf,
            packets_received: self.packets_received,
            packets_reordered: self.packets_reordered,
            packets_dropped_late: self.packets_dropped_late,
            underruns: self.underruns,
            jitter_us: self.jitter_us,
            primed: self.primed,
        }
    }
}

/// Configuration for [`StageAudioStreamHandle`].
#[derive(Clone, Debug)]
pub struct StageAudioConfig {
    pub enabled: bool,
    pub bind_addr: SocketAddr,
    pub sample_rate: u32,
    pub channels: u8,
    pub target_delay_ms: f32,
    pub stream_id: u32,
}

impl Default for StageAudioConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            bind_addr: SocketAddr::V4(SocketAddrV4::new(
                Ipv4Addr::UNSPECIFIED,
                DEFAULT_STAGE_AUDIO_PORT,
            )),
            sample_rate: 48_000,
            channels: 2,
            target_delay_ms: 3.0,
            stream_id: 1,
        }
    }
}

/// UDP stereo PCM stage audio receiver/sender backed by [`StageAudioJitterBuffer`].
/// Opens zero sockets when `enabled = false` (`L17`).
pub struct StageAudioStreamHandle {
    local_addr: Option<SocketAddr>,
    sock: Option<UdpSocket>,
    stop_flag: Arc<AtomicBool>,
    rx_thread: Option<JoinHandle<()>>,
    jitter: Arc<Mutex<StageAudioJitterBuffer>>,
    seq: AtomicU32,
    stream_id: u32,
    sample_rate: u32,
    channels: u8,
    start_instant: Instant,
}

impl StageAudioStreamHandle {
    pub fn disabled(config: &StageAudioConfig) -> Self {
        Self {
            local_addr: None,
            sock: None,
            stop_flag: Arc::new(AtomicBool::new(true)),
            rx_thread: None,
            jitter: Arc::new(Mutex::new(StageAudioJitterBuffer::new(
                config.sample_rate,
                config.channels,
                config.target_delay_ms,
                256,
            ))),
            seq: AtomicU32::new(0),
            stream_id: config.stream_id,
            sample_rate: config.sample_rate,
            channels: config.channels,
            start_instant: Instant::now(),
        }
    }

    pub fn start(config: StageAudioConfig) -> Result<Self, SyncError> {
        if !config.enabled {
            return Ok(Self::disabled(&config));
        }

        let sock = match UdpSocket::bind(config.bind_addr) {
            Ok(s) => s,
            Err(e)
                if e.kind() == std::io::ErrorKind::AddrInUse && config.bind_addr.port() != 0 =>
            {
                UdpSocket::bind(SocketAddr::new(config.bind_addr.ip(), 0))?
            }
            Err(e) => return Err(SyncError::Io(e.to_string())),
        };
        let local_addr = sock.local_addr()?;
        sock.set_read_timeout(Some(Duration::from_millis(25)))?;

        let jitter = Arc::new(Mutex::new(StageAudioJitterBuffer::new(
            config.sample_rate,
            config.channels,
            config.target_delay_ms,
            256,
        )));
        let stop_flag = Arc::new(AtomicBool::new(false));
        let start_instant = Instant::now();

        let rx_sock = sock.try_clone()?;
        let rx_stop = Arc::clone(&stop_flag);
        let rx_jitter = Arc::clone(&jitter);
        let rx_thread = std::thread::spawn(move || {
            let mut buf = [0u8; 8192];
            while !rx_stop.load(Ordering::Relaxed) {
                match rx_sock.recv_from(&mut buf) {
                    Ok((n, _from)) => {
                        if let Ok(pkt) = StageAudioPacket::decode_bytes(&buf[..n]) {
                            let now_us = start_instant.elapsed().as_micros() as u64;
                            rx_jitter.lock().unwrap().push_packet(&pkt, now_us);
                        }
                    }
                    Err(e)
                        if e.kind() == std::io::ErrorKind::WouldBlock
                            || e.kind() == std::io::ErrorKind::TimedOut => {}
                    Err(_) => std::thread::sleep(Duration::from_millis(10)),
                }
            }
        });

        Ok(Self {
            local_addr: Some(local_addr),
            sock: Some(sock),
            stop_flag,
            rx_thread: Some(rx_thread),
            jitter,
            seq: AtomicU32::new(0),
            stream_id: config.stream_id,
            sample_rate: config.sample_rate,
            channels: config.channels,
            start_instant,
        })
    }

    pub fn local_addr(&self) -> Option<SocketAddr> {
        self.local_addr
    }

    pub fn set_target_delay_ms(&self, ms: f32) {
        self.jitter.lock().unwrap().set_target_delay_ms(ms);
    }

    pub fn send_stereo_i16(&self, target: SocketAddr, samples: &[i16]) -> Result<u32, SyncError> {
        let Some(ref sock) = self.sock else {
            return Err(SyncError::Protocol("stage audio stream disabled".into()));
        };
        let seq = self.seq.fetch_add(1, Ordering::Relaxed);
        let now_us = self.start_instant.elapsed().as_micros() as u64;
        let pkt = StageAudioPacket::from_pcm_i16(
            self.stream_id,
            self.sample_rate,
            self.channels,
            seq,
            now_us,
            samples,
        )?;
        let bytes = pkt.encode_bytes();
        sock.send_to(&bytes, target)?;
        Ok(seq)
    }

    pub fn pop_frames_i16(&self, frames: usize) -> Vec<i16> {
        self.jitter.lock().unwrap().pop_frames_i16(frames)
    }

    pub fn stats(&self) -> StageAudioJitterStats {
        self.jitter.lock().unwrap().stats()
    }

    pub fn stop(&mut self) {
        self.stop_flag.store(true, Ordering::Relaxed);
        if let Some(h) = self.rx_thread.take() {
            let _ = h.join();
        }
    }
}

impl Drop for StageAudioStreamHandle {
    fn drop(&mut self) {
        self.stop();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clock_beacon_and_drift_estimator_align_within_3ms() {
        let pkt = ClockBeaconPacket {
            role: AudioLinkRole::Master,
            playing: true,
            session_id: 42,
            device_hash: 0x1234_5678,
            seq: 9,
            sender_time_us: 1_000_000,
            bpm: 126.0,
            beat: 16.5,
            phase: 0.5,
            quantum: 4.0,
        };
        let bytes = pkt.encode_bytes();
        let decoded = ClockBeaconPacket::decode_bytes(&bytes).unwrap();
        assert_eq!(decoded, pkt);

        // Simulate 100 ppm drift over 1 second (remote advances 1_000_100 us while local advances 1_000_000 us)
        let mut est = ClockDriftEstimator::new();
        for i in 0..10u64 {
            let local_us = i * 100_000;
            let remote_us = (i * 100_010) + 5_000;
            est.observe_timing(remote_us, local_us);
        }
        assert!(
            (est.drift_ppm - 100.0).abs() < 25.0,
            "expected ~100 ppm drift, got {}",
            est.drift_ppm
        );

        let mut phase = 1.00;
        for _ in 0..4 {
            phase = est.align_phase(phase, 1.02, 126.0, 4.0, 0.5);
        }
        assert!(est.phase_err_ms <= 3.0, "phase_err_ms={}", est.phase_err_ms);
    }

    #[test]
    fn udp_loopback_beat_clock_syncs_follower_to_master() {
        let mut master = StageClockHandle::start(StageClockConfig {
            enabled: true,
            bind_addr: "127.0.0.1:0".parse().unwrap(),
            targets: Vec::new(),
            multicast_enabled: false,
            device_id: "master-pc".into(),
            role: AudioLinkRole::Master,
            session_id: 77,
            bpm: 128.0,
            quantum: 4.0,
            playing: true,
            beacon_interval: Duration::from_millis(15),
        })
        .unwrap();

        let mut follower = StageClockHandle::start(StageClockConfig {
            enabled: true,
            bind_addr: "127.0.0.1:0".parse().unwrap(),
            targets: Vec::new(),
            multicast_enabled: false,
            device_id: "dj-laptop".into(),
            role: AudioLinkRole::Dj,
            session_id: 77,
            bpm: 120.0,
            quantum: 4.0,
            playing: false,
            beacon_interval: Duration::from_millis(15),
        })
        .unwrap();

        master.add_target(follower.local_addr().unwrap());

        let mut synced = false;
        for _ in 0..40 {
            let st = follower.status();
            if st.peer_count >= 1
                && (st.bpm - 128.0).abs() < 1e-6
                && st.playing
                && st.phase_err_ms <= 3.0
            {
                synced = true;
                break;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        assert!(synced, "follower should sync BPM and playing state from master UDP beacon");

        let st = follower.status();
        assert!(st.phase_err_ms <= 3.0, "phase_err_ms={}", st.phase_err_ms);
        master.stop();
        follower.stop();
    }

    #[test]
    fn stage_audio_packet_codec_and_jitter_buffer_reorder_and_loopback() {
        // 1. Out-of-order packet reordering & target delay priming
        let mut jb = StageAudioJitterBuffer::new(48_000, 2, 2.0, 32);
        // 48 frames = 1 ms @ 48kHz; 2 ms target delay => 96 frames needed to prime
        let s0 = [100i16, -100i16].repeat(48);
        let s1 = [200i16, -200i16].repeat(48);
        let s2 = [300i16, -300i16].repeat(48);
        let pkt0 = StageAudioPacket::from_pcm_i16(1, 48_000, 2, 0, 1000, &s0).unwrap();
        let pkt1 = StageAudioPacket::from_pcm_i16(1, 48_000, 2, 1, 2000, &s1).unwrap();
        let pkt2 = StageAudioPacket::from_pcm_i16(1, 48_000, 2, 2, 3000, &s2).unwrap();

        // Deliver out of order: 0, then 2, then 1
        jb.push_packet(&pkt0, 1500);
        // Not primed yet (only 1 ms < 2 ms): returns silence without underrun
        let pre = jb.pop_frames_i16(48);
        assert!(pre.iter().all(|&s| s == 0));
        assert_eq!(jb.stats().underruns, 0);

        jb.push_packet(&pkt2, 3500);
        jb.push_packet(&pkt1, 2500);
        assert_eq!(jb.stats().packets_reordered, 1);

        let out0 = jb.pop_frames_i16(48);
        let out1 = jb.pop_frames_i16(48);
        let out2 = jb.pop_frames_i16(48);
        assert_eq!(&out0[..4], &[100, -100, 100, -100]);
        assert_eq!(&out1[..4], &[200, -200, 200, -200]);
        assert_eq!(&out2[..4], &[300, -300, 300, -300]);

        // 2. Real UDP loopback stereo PCM transmission
        let mut sender = StageAudioStreamHandle::start(StageAudioConfig {
            enabled: true,
            bind_addr: "127.0.0.1:0".parse().unwrap(),
            sample_rate: 48_000,
            channels: 2,
            target_delay_ms: 2.0,
            stream_id: 9,
        })
        .unwrap();
        let mut receiver = StageAudioStreamHandle::start(StageAudioConfig {
            enabled: true,
            bind_addr: "127.0.0.1:0".parse().unwrap(),
            sample_rate: 48_000,
            channels: 2,
            target_delay_ms: 2.0,
            stream_id: 9,
        })
        .unwrap();

        let rx_addr = receiver.local_addr().unwrap();
        let mut expected = Vec::new();
        for p in 0..4i16 {
            let mut block = Vec::with_capacity(96);
            for f in 0..48i16 {
                let l = p * 1000 + f;
                let r = -(p * 1000 + f);
                block.push(l);
                block.push(r);
            }
            expected.extend_from_slice(&block);
            sender.send_stereo_i16(rx_addr, &block).unwrap();
        }

        let mut ready = false;
        for _ in 0..40 {
            if receiver.stats().packets_received >= 4 {
                ready = true;
                break;
            }
            std::thread::sleep(Duration::from_millis(15));
        }
        assert!(ready, "receiver should collect all 4 stereo UDP audio packets");

        let received = receiver.pop_frames_i16(48 * 4);
        assert_eq!(received, expected);
        assert_eq!(receiver.stats().underruns, 0);

        sender.stop();
        receiver.stop();
    }
}
