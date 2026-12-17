//! Clean-room DSP, IPC policy, and stems contract verification suite.

use combine_api::console::Scope;
use combine_api::pipe_door::{is_method_allowed, DoorErrorCode, DoorMethod};
use combine_engine::clean_dsp::{
    ChannelFilter, DryWetLaw, Isolator, Limiter, FILTER_FIT, ISO_FIT, LIMITER_FIT,
};
use combine_engine::dsp_pick::{Pick, ALL_CLEAN, DEFAULT_PICKS};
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_clean_room_kit_probes_pass() {
        let report = run_all_probes();
        assert_eq!(report.failed_count(), 0, "{:?}", report.probes);
        assert_eq!(report.passed_count(), 6);
    }
}
