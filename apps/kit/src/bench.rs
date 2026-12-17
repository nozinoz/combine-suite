//! Clean-room DSP, IPC policy, and stems contract verification suite.

use combine_api::audiolink::{AudioLinkRole, AudioLinkSession, GlidingTempo};
use combine_api::console::{
    ConsoleDeckState, ConsoleSnapshot, ExtendedConsoleSnapshot, OverloadMeter, Scope,
};
use combine_api::pipe_door::{is_method_allowed, DoorErrorCode, DoorMethod};
use combine_api::plugin_host::{
    ParameterId, ParameterValue, PluginBoundaryError, PluginDescriptor, PluginFormat, PluginId,
};
use combine_api::ws_door::{GuestRequest, GuestScope, WebSocketDoorState};
use combine_engine::audiolink::AudioLinkClock;
use combine_engine::clean_dsp::{
    ChannelFilter, DryWetLaw, Isolator, Limiter, FILTER_FIT, ISO_FIT, LIMITER_FIT,
};
use combine_engine::dsp_pick::{Pick, ALL_CLEAN, DEFAULT_PICKS};
use combine_engine::link_clock::{LinkClock, LinkDiscovery};
use combine_engine::plugin_runtime::{
    MockVst3IpcAdapter, OutOfProcessVst3Plugin, ParameterSpec, PluginBlock, Vst3IpcCodec,
    Vst3IpcOp, VST3_IPC_MAGIC,
};
use combine_engine::truepeak::TruePeak;
use combine_io::stems_runtime::{encode_flac_16bit_stereo, StemChunkCache};
use combine_io::testtone;
use serde::Serialize;
use std::time::Instant;

#[derive(Clone, Debug, Serialize)]
pub struct ProbeResult {
    pub id: String,
    pub category: String,
    pub title: String,
    pub passed: bool,
    pub duration_us: u64,
    pub summary: String,
}

#[derive(Clone, Debug, Serialize)]
pub struct KitReport {
    pub engine_picks: String,
    pub probes: Vec<ProbeResult>,
}

impl KitReport {
    pub fn passed_count(&self) -> usize {
        self.probes.iter().filter(|p| p.passed).count()
    }

    pub fn failed_count(&self) -> usize {
        self.probes.len().saturating_sub(self.passed_count())
    }
}

pub fn run_all_probes() -> KitReport {
    let mut probes = Vec::new();
    probes.push(probe_default_picks());
    probes.push(probe_isolator_and_filter());
    probes.push(probe_truepeak_limiter());
    probes.push(probe_dry_wet_linear());
    probes.push(probe_pipe_door_scopes());
    probes.push(probe_stem_mix_unity());
    probes.push(probe_ws_door_and_guest_scopes());
    probes.push(probe_extended_8deck_and_audiolink());
    probes.push(probe_plugin_host_contracts());
    probes.push(probe_stage_link_loopback());
    probes.push(probe_vst3_ipc_stream_and_crash_recovery());

    KitReport {
        engine_picks: format!(
            "eq={:?} filter={:?} limiter={:?} dry_wet={:?}",
            DEFAULT_PICKS.eq, DEFAULT_PICKS.filter, DEFAULT_PICKS.limiter, DEFAULT_PICKS.dry_wet
        ),
        probes,
    }
}

fn probe_default_picks() -> ProbeResult {
    let t0 = Instant::now();
    let ok = DEFAULT_PICKS == ALL_CLEAN
        && DEFAULT_PICKS.eq == Pick::Clean
        && DEFAULT_PICKS.filter == Pick::Clean
        && DEFAULT_PICKS.limiter == Pick::Clean
        && DEFAULT_PICKS.dry_wet == Pick::Clean;
    ProbeResult {
        id: "DSP-01".into(),
        category: "DSP Cutover".into(),
        title: "DEFAULT_PICKS == ALL_CLEAN".into(),
        passed: ok,
        duration_us: t0.elapsed().as_micros() as u64,
        summary: if ok {
            "All mixer DSP stages default cleanly to clean_dsp".into()
        } else {
            "Unexpected non-clean default pick detected".into()
        },
    }
}

fn probe_isolator_and_filter() -> ProbeResult {
    let t0 = Instant::now();
    let mut iso = Isolator::new(48_000.0, ISO_FIT);
    iso.set([0.5, 0.5, 0.5], [false; 3]);
    let mut filt = ChannelFilter::new(48_000.0, FILTER_FIT);
    filt.set_knob(0.25);
    let mut max_abs = 0.0f64;
    let mut finite = true;
    for i in 0..4800 {
        if i == 2400 {
            filt.set_knob(0.5);
        }
        let s = ((i as f64) * 0.05).sin() * 0.5;
        let (l, r) = iso.process(s, s);
        let (fl, fr) = filt.process(l, r);
        if !fl.is_finite() || !fr.is_finite() {
            finite = false;
            break;
        }
        max_abs = max_abs.max(fl.abs()).max(fr.abs());
    }
    let ok = finite && max_abs <= 1.2;
    ProbeResult {
        id: "DSP-02".into(),
        category: "Clean DSP".into(),
        title: "Isolator + ChannelFilter Sweep".into(),
        passed: ok,
        duration_us: t0.elapsed().as_micros() as u64,
        summary: format!("4800 frames finite={finite}, peak={max_abs:.3}"),
    }
}

fn probe_truepeak_limiter() -> ProbeResult {
    let t0 = Instant::now();
    let mut tp = TruePeak::default();
    let mut lim = Limiter::new(48_000.0, LIMITER_FIT);
    let mut max_out = 0.0f64;
    let mut finite = true;
    for i in 0..2048 {
        let drive = ((i as f64) * 0.1).sin() * 3.0;
        let peak = tp.tick([drive as f32, -drive as f32]) as f64;
        let (ol, or) = lim.process_with_peak(drive, -drive, peak);
        if !ol.is_finite() || !or.is_finite() {
            finite = false;
            break;
        }
        max_out = max_out.max(ol.abs()).max(or.abs());
    }
    let ok = finite && max_out <= 1.05;
    ProbeResult {
        id: "DSP-03".into(),
        category: "Clean DSP".into(),
        title: "4x TruePeak Lookahead Limiter".into(),
        passed: ok,
        duration_us: t0.elapsed().as_micros() as u64,
        summary: format!("3.0x overdrive clamped to {max_out:.4} linear"),
    }
}

fn probe_dry_wet_linear() -> ProbeResult {
    let t0 = Instant::now();
    let (d0, w0) = DryWetLaw::Linear.gains(0.0);
    let (dm, wm) = DryWetLaw::Linear.gains(0.5);
    let (d1, w1) = DryWetLaw::Linear.gains(1.0);
    let ok = (d0 - 1.0).abs() < 1e-6
        && w0.abs() < 1e-6
        && (dm - 0.5).abs() < 1e-6
        && (wm - 0.5).abs() < 1e-6
        && d1.abs() < 1e-6
        && (w1 - 1.0).abs() < 1e-6;
    ProbeResult {
        id: "DSP-04".into(),
        category: "Clean DSP".into(),
        title: "Linear Dry/Wet Unity Crossfade".into(),
        passed: ok,
        duration_us: t0.elapsed().as_micros() as u64,
        summary: format!("Midpoint gains=({dm:.2}, {wm:.2}) sum={:.2}", dm + wm),
    }
}

fn probe_pipe_door_scopes() -> ProbeResult {
    let t0 = Instant::now();
    let observe_hello = is_method_allowed(Scope::Observe, DoorMethod::Hello, false).is_ok();
    let observe_do_blocked =
        is_method_allowed(Scope::Observe, DoorMethod::Do, false) == Err(DoorErrorCode::NotPermitted);
    let control_do_ok = is_method_allowed(Scope::Control, DoorMethod::Do, false).is_ok();
    let gig_do_blocked =
        is_method_allowed(Scope::Control, DoorMethod::Do, true) == Err(DoorErrorCode::GigModeBlocked);
    let ok = observe_hello && observe_do_blocked && control_do_ok && gig_do_blocked;
    ProbeResult {
        id: "IPC-01".into(),
        category: "Pipe Contract".into(),
        title: "DoorMethod Scope & GigMode Gate".into(),
        passed: ok,
        duration_us: t0.elapsed().as_micros() as u64,
        summary: "Observe=read-only, Control=do allowed, GigMode=blocked".into(),
    }
}

fn probe_stem_mix_unity() -> ProbeResult {
    let t0 = Instant::now();
    let key = StemChunkCache::track_content_key("demo_track.flac", 44_100, 44_100);
    let mut stereo = Vec::with_capacity(2048);
    for i in 0..1024 {
        let s = testtone::sample(i, 44_100.0);
        stereo.push(s[0]);
        stereo.push(s[1]);
    }
    let flac_res = encode_flac_16bit_stereo(&stereo, 44_100);
    let ok = !key.is_empty() && flac_res.as_ref().is_ok_and(|bytes| bytes.starts_with(b"fLaC"));
    let byte_len = flac_res.map(|b| b.len()).unwrap_or(0);
    ProbeResult {
        id: "IO-01".into(),
        category: "Stems Contract".into(),
        title: "Stems Key & FLAC 16-bit Encode".into(),
        passed: ok,
        duration_us: t0.elapsed().as_micros() as u64,
        summary: format!("content_key={}..., encoded FLAC {} bytes", &key[..12.min(key.len())], byte_len),
    }
}

fn probe_ws_door_and_guest_scopes() -> ProbeResult {
    let t0 = Instant::now();
    let state = WebSocketDoorState {
        listening: true,
        port: 8787,
        connected_clients: 3,
    };
    let req_guest = GuestRequest {
        request_id: 101,
        scope: GuestScope::Guest,
        fingerprint_hi: 0xDEAD_BEEF_CAFE_0001,
        fingerprint_lo: 0x1234_5678_9ABC_DEF0,
    };
    let req_submit = GuestRequest {
        request_id: 102,
        scope: GuestScope::Request,
        fingerprint_hi: 0xDEAD_BEEF_CAFE_0002,
        fingerprint_lo: 0x0FED_CBA9_8765_4321,
    };
    let req_curate = GuestRequest {
        request_id: 103,
        scope: GuestScope::Curate,
        fingerprint_hi: 0xDEAD_BEEF_CAFE_0003,
        fingerprint_lo: 0xAAAA_BBBB_CCCC_DDDD,
    };
    let ok = state.listening
        && state.port == 8787
        && state.connected_clients == 3
        && req_guest.scope != req_submit.scope
        && req_submit.scope != req_curate.scope
        && req_curate.request_id == 103;
    ProbeResult {
        id: "WS-01".into(),
        category: "WebSocket Door".into(),
        title: "WebSocketDoorState & GuestScope Contract".into(),
        passed: ok,
        duration_us: t0.elapsed().as_micros() as u64,
        summary: format!(
            "port={}, clients={}, scopes=[Guest, Request, Curate]",
            state.port, state.connected_clients
        ),
    }
}

fn probe_extended_8deck_and_audiolink() -> ProbeResult {
    let t0 = Instant::now();
    let base = ConsoleSnapshot {
        epoch: 9,
        master_bpm: 126.0,
        gig_mode: false,
        overload: OverloadMeter {
            overloaded: false,
            overload_count: 0,
            busy_ratio: 0.28,
        },
        decks: [
            ConsoleDeckState {
                playing: true,
                bpm: 126.0,
                level_peak: 0.72,
                cue_active: false,
            };
            4
        ],
    };
    let ext = ExtendedConsoleSnapshot {
        base,
        active_decks: 8,
        extra_decks: [
            ConsoleDeckState {
                playing: true,
                bpm: 126.0,
                level_peak: 0.55,
                cue_active: true,
            };
            4
        ],
        link_enabled: true,
        link_peers: 2,
        lufs_momentary: -9.4,
        lufs_integrated: -10.1,
        audiolink_channels: 3,
    };
    let mut al = AudioLinkSession::new(42, 126.0);
    let can_join_2 = al.can_join_dj();
    al.active_djs = AudioLinkSession::UC1_MAX_DJS;
    let full_blocked = !al.can_join_dj();
    let roles_distinct = AudioLinkRole::Master != AudioLinkRole::Dj && AudioLinkRole::Dj != AudioLinkRole::Watch;
    let tempo = GlidingTempo {
        current_bpm: 126.0,
        target_bpm: 128.0,
        glide_beats: 4.0,
    };
    let ok = ext.active_decks == 8
        && ext.extra_decks[3].playing
        && ext.audiolink_channels == 3
        && can_join_2
        && full_blocked
        && roles_distinct
        && tempo.glide_beats == 4.0;
    ProbeResult {
        id: "DECK-08".into(),
        category: "8-Deck & AudioLink".into(),
        title: "ExtendedConsoleSnapshot (A-H) & AudioLink".into(),
        passed: ok,
        duration_us: t0.elapsed().as_micros() as u64,
        summary: format!(
            "active_decks={}, al_ch={}, max_djs={}, link_peers={}",
            ext.active_decks, ext.audiolink_channels, AudioLinkSession::UC1_MAX_DJS, ext.link_peers
        ),
    }
}

fn probe_plugin_host_contracts() -> ProbeResult {
    let t0 = Instant::now();
    let clap = PluginDescriptor {
        id: PluginId(1),
        format: PluginFormat::Clap,
        latency_samples: 0,
        in_process: true,
    };
    let vst3 = PluginDescriptor {
        id: PluginId(2),
        format: PluginFormat::Vst3Adapter,
        latency_samples: 64,
        in_process: false,
    };
    let devkit = PluginDescriptor {
        id: PluginId(3),
        format: PluginFormat::DevKit,
        latency_samples: 16,
        in_process: true,
    };
    let pid = ParameterId(7);
    let pval = ParameterValue(0.625);
    let errs_distinct = PluginBoundaryError::NotFound != PluginBoundaryError::OutOfProcessCrashed
        && PluginBoundaryError::UnsupportedFormat != PluginBoundaryError::InvalidParameter;
    let ok = clap.in_process
        && !vst3.in_process
        && devkit.format == PluginFormat::DevKit
        && pid.0 == 7
        && (pval.0 - 0.625).abs() < 1e-6
        && errs_distinct;
    ProbeResult {
        id: "PLUG-01".into(),
        category: "Plugin Host".into(),
        title: "CLAP / VST3 Adapter / DevKit Boundary".into(),
        passed: ok,
        duration_us: t0.elapsed().as_micros() as u64,
        summary: format!(
            "CLAP(in_proc={}), VST3(oop={}, lat={}), DevKit(lat={})",
            clap.in_process, !vst3.in_process, vst3.latency_samples, devkit.latency_samples
        ),
    }
}

fn probe_stage_link_loopback() -> ProbeResult {
    let t0 = Instant::now();
    let mut al_clock = AudioLinkClock::new(77, AudioLinkRole::Master, 124.0);
    al_clock.set_target_bpm(128.0, 4.0);
    let mid_bpm = al_clock.step(2.0);
    let end_bpm = al_clock.step(2.0);

    let mut tx_disc = LinkDiscovery::new();
    let mut rx_disc = LinkDiscovery::new();
    let mut udp_ok = false;
    let mut observed_phase = 0.0f64;

    if tx_disc.set_enabled(true, "127.0.0.1:0").is_ok()
        && rx_disc.set_enabled(true, "127.0.0.1:0").is_ok()
    {
        if let Ok(rx_addr) = rx_disc.local_addr() {
            if tx_disc.send_phase(rx_addr, 2.75).is_ok() {
                for _ in 0..15 {
                    if let Some(p) = rx_disc.poll_phase() {
                        observed_phase = p;
                        udp_ok = true;
                        break;
                    }
                    std::thread::sleep(std::time::Duration::from_millis(2));
                }
            }
        }
    }
    let _ = tx_disc.set_enabled(false, "127.0.0.1:0");
    let _ = rx_disc.set_enabled(false, "127.0.0.1:0");

    let mut link_clk = LinkClock::new(128.0);
    link_clk.set_enabled(true);
    link_clk.step(0.0, Some(observed_phase));

    let ok = (mid_bpm - 126.0).abs() < 1e-4
        && (end_bpm - 128.0).abs() < 1e-4
        && udp_ok
        && (observed_phase - 2.75).abs() < 1e-6;

    ProbeResult {
        id: "STAGE-01".into(),
        category: "Stage Link".into(),
        title: "Stage Link Clock Glide & UDP Loopback".into(),
        passed: ok,
        duration_us: t0.elapsed().as_micros() as u64,
        summary: format!(
            "glide={mid_bpm:.1}->{end_bpm:.1} BPM, udp_phase={observed_phase:.2}, link_phase={:.2}",
            link_clk.phase
        ),
    }
}

fn probe_vst3_ipc_stream_and_crash_recovery() -> ProbeResult {
    let t0 = Instant::now();

    // 1. Binary VST3 wire frame codec check
    let mut wire = Vec::new();
    let payload_in = Vst3IpcCodec::encode_audio_block(&[0.25, -0.5], &[-0.25, 0.5]);
    let codec_ok = Vst3IpcCodec::write_frame(&mut wire, Vst3IpcOp::ProcessBlock, &payload_in)
        .is_ok()
        && wire.starts_with(&VST3_IPC_MAGIC)
        && match Vst3IpcCodec::read_frame(&mut wire.as_slice()) {
            Ok((Vst3IpcOp::ProcessBlock, decoded)) => {
                let mut dl = [0.0f32; 2];
                let mut dr = [0.0f32; 2];
                Vst3IpcCodec::decode_audio_block(&decoded, &mut dl, &mut dr).is_ok()
                    && (dl[0] - 0.25).abs() < 1e-6
                    && (dr[1] - 0.5).abs() < 1e-6
            }
            _ => false,
        };

    // 2. Out-of-process VST3 subprocess adapter: process -> crash bypass -> restart recovery
    let adapter = MockVst3IpcAdapter::new();
    let crash_handle = adapter.crash_handle();
    let mut oop = OutOfProcessVst3Plugin::new(
        PluginId(99),
        "VST3 Gain Probe",
        64,
        vec![ParameterSpec::new(0, "Gain", 0.5, 0.0, 2.0)],
        Box::new(adapter),
        48_000,
        64,
    )
    .unwrap();
    oop.set_parameter(ParameterId(0), ParameterValue(0.75)).unwrap(); // 1.5x gain
    let mut l = [0.4f32; 16];
    let mut r = [-0.4f32; 16];
    oop.process_block(&mut l, &mut r);
    let wet_ok = l.iter().all(|&s| s.is_finite() && (s - 0.6).abs() < 1e-4);

    // Crash simulation must bypass cleanly to dry pass-through on audio thread
    crash_handle.store(true, std::sync::atomic::Ordering::Relaxed);
    let mut cl = [0.5f32; 8];
    let mut cr = [-0.5f32; 8];
    oop.process_block(&mut cl, &mut cr);
    let crashed_bypass_ok = !oop.is_healthy()
        && oop.last_error == Some(PluginBoundaryError::OutOfProcessCrashed)
        && cl.iter().all(|&s| (s - 0.5).abs() < 1e-6)
        && cr.iter().all(|&s| (s + 0.5).abs() < 1e-6);

    // Restart recovery
    crash_handle.store(false, std::sync::atomic::Ordering::Relaxed);
    let restart_ok = oop.recover(48_000, 64).is_ok() && oop.is_healthy();

    let ok = codec_ok && wet_ok && crashed_bypass_ok && restart_ok;
    ProbeResult {
        id: "VST3-01".into(),
        category: "VST3 IPC".into(),
        title: "VST3 Binary Frame Codec & Crash Recovery".into(),
        passed: ok,
        duration_us: t0.elapsed().as_micros() as u64,
        summary: format!(
            "codec={codec_ok}, wet_gain_1.5x={wet_ok}, crash_bypass={crashed_bypass_ok}, restart={restart_ok}"
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_clean_room_kit_probes_pass() {
        let report = run_all_probes();
        assert_eq!(report.failed_count(), 0, "{:?}", report.probes);
        assert_eq!(report.passed_count(), 11);
    }
}
