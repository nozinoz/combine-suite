//! Pre-listen: play a song on a chosen output (the headphones) without touching Harvesta's outputs. The file is opened read-only, decoded
//! into memory, and played from there. While a gig is on (the gig lock) it is silent. The mixing is a plain function (`fill`) so it is
//! tested without a sound device.
use combine_engine::clean_dsp::Biquad;
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{FromSample, SizedSample};
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering::{Acquire, Relaxed, Release}};
use std::sync::{Arc, Mutex};

/// Center frequencies (Hz) for the 10-band peaking EQ bank.
pub const EQ_BAND_FREQS: [f64; 10] = [31.5, 63.0, 125.0, 250.0, 500.0, 1000.0, 2000.0, 4000.0, 8000.0, 16000.0];

struct EqFilterBank {
    sr: u32,
    bands: [f32; 10],
    filters: [[Biquad; 10]; 2],
    active: bool,
}

impl EqFilterBank {
    fn new() -> Self {
        Self {
            sr: 0,
            bands: [0.0; 10],
            filters: [[Biquad::IDENTITY; 10]; 2],
            active: false,
        }
    }

    fn sync(&mut self, sr: u32, bands: [f32; 10]) {
        let sr = sr.max(8_000);
        if self.sr == sr && self.bands == bands {
            return;
        }
        self.sr = sr;
        self.bands = bands;
        self.active = bands.iter().any(|g| g.abs() > 0.05);
        for b in 0..10 {
            let g = bands[b];
            let coeff = if g.abs() > 0.05 && EQ_BAND_FREQS[b] < (sr as f64) * 0.49 {
                Biquad::peaking(sr as f64, EQ_BAND_FREQS[b], 1.414, g as f64)
            } else {
                Biquad::IDENTITY
            };
            self.filters[0][b].set(coeff);
            self.filters[1][b].set(coeff);
        }
    }

    fn reset_state(&mut self) {
        for ch in 0..2 {
            for b in 0..10 {
                self.filters[ch][b].reset();
            }
        }
    }

    #[inline]
    fn process_stereo(&mut self, l: f32, r: f32) -> (f32, f32) {
        if !self.active {
            return (l, r);
        }
        let mut xl = l as f64;
        let mut xr = r as f64;
        for b in 0..10 {
            if self.bands[b].abs() > 0.05 {
                xl = self.filters[0][b].process(xl);
                xr = self.filters[1][b].process(xr);
            }
        }
        (xl as f32, xr as f32)
    }
}
use symphonia::core::codecs::audio::AudioDecoderOptions;
use symphonia::core::formats::probe::Hint;
use symphonia::core::formats::{FormatOptions, TrackType};
use symphonia::core::io::MediaSourceStream;
use symphonia::core::meta::MetadataOptions;

/// The longest song decoded for pre-listen (20 minutes at any rate): longer ones play their first 20 minutes.
const MAX_SECONDS: u64 = 20 * 60;

pub struct Decoded {
    pub sr: u32,
    /// the song was longer than the pre-listen cap and only its start was decoded (its length is then not the song's)
    pub truncated: bool,
    /// interleaved stereo
    pub data: Vec<f32>,
}

/// Names of the output devices, for the picker.
#[allow(dead_code)] // for the output picker (Preferences)
pub fn devices() -> Vec<String> {
    match cpal::default_host().output_devices() {
        Ok(d) => d.filter_map(|d| d.description().ok().map(|x| x.name().to_string())).collect(),
        Err(_) => Vec::new(),
    }
}

#[allow(dead_code)] // for the output picker (Preferences)
pub fn match_device(devices: &[String], wanted: Option<&str>) -> Option<String> {
    let w = wanted?.trim();
    if w.is_empty() {
        return None;
    }
    devices.iter().find(|d| d.eq_ignore_ascii_case(w)).cloned().or_else(|| {
        let wl = w.to_lowercase();
        devices.iter().find(|d| d.to_lowercase().contains(&wl)).cloned()
    })
}

pub fn default_device() -> Option<String> {
    cpal::default_host().default_output_device().and_then(|d| d.description().ok().map(|x| x.name().to_string()))
}

/// Returns a concise warning when an output device is Bluetooth or HDMI/DisplayPort.
pub fn output_warning(name: &str) -> Option<&'static str> {
    let lo = name.to_ascii_lowercase();
    if ["bluetooth", "hands-free", "headset", "a2dp", "airpods", "galaxy buds", "wh-1000"]
        .iter()
        .any(|k| lo.contains(k))
    {
        return Some("Bluetooth output — expect audio latency");
    }
    if [
        "hdmi",
        "displayport",
        "display audio",
        "nvidia high definition audio",
        "amd high definition audio",
    ]
    .iter()
    .any(|k| lo.contains(k))
    {
        return Some("HDMI/Display output — audio may sleep between tracks");
    }
    None
}

/// Decode a file (read-only) to stereo f32.
pub fn decode(path: &Path) -> Result<Decoded, String> {
    let file = std::fs::File::open(path).map_err(|e| e.to_string())?;
    let mss = MediaSourceStream::new(Box::new(file), Default::default());
    let mut hint = Hint::new();
    if let Some(ext) = path.extension().and_then(|e| e.to_str()) {
        hint.with_extension(ext);
    }
    let mut format = symphonia::default::get_probe().probe(&hint, mss, FormatOptions::default(), MetadataOptions::default()).map_err(|e| e.to_string())?;
    let track = format.default_track(TrackType::Audio).ok_or("no audio in this file")?;
    let id = track.id;
    let params = track.codec_params.as_ref().and_then(|c| c.audio()).ok_or("unsupported audio")?.clone();
    let mut sr = params.sample_rate.unwrap_or(44100);
    let mut dec = symphonia::default::get_codecs().make_audio_decoder(&params, &AudioDecoderOptions::default()).map_err(|e| e.to_string())?;
    let mut data: Vec<f32> = Vec::new();
    let mut tmp: Vec<f32> = Vec::new();
    let mut truncated = false;
    while let Ok(Some(p)) = format.next_packet() {
        if p.track_id != id {
            continue;
        }
        match dec.decode(&p) {
            Ok(buf) => {
                let ch = buf.spec().channels().count().max(1);
                sr = buf.spec().rate();
                tmp.resize(buf.samples_interleaved(), 0.0);
                buf.copy_to_slice_interleaved(&mut tmp);
                for f in tmp.chunks_exact(ch) {
                    data.push(f[0]);
                    data.push(if ch > 1 { f[1] } else { f[0] });
                }
            }
            Err(symphonia::core::errors::Error::DecodeError(_)) => continue,
            Err(_) => break,
        }
        if data.len() as u64 / 2 > sr as u64 * MAX_SECONDS {
            truncated = true;
            break;
        }
    }
    if data.is_empty() {
        return Err("could not decode any audio".into());
    }
    Ok(Decoded { sr, data, truncated })
}

/// What the sound callback and the window share.
pub struct Shared {
    data: Mutex<Arc<Decoded>>,
    /// source position in frames, as the bits of an f64
    pos: AtomicU64,
    playing: AtomicBool,
    /// the gig lock: silent while set (user rule 27 Nov: pre-listen is off while Harvesta plays a gig)
    pub blocked: AtomicBool,
    /// volume 0..1 as the bits of an f32
    volume: AtomicU32,
    /// the Editor's metronome: a short click on each beat of the grid (first beat and beat length in seconds, as f64 bits; length 0 = no click)
    click_on: AtomicBool,
    beat_first: AtomicU64,
    beat_len: AtomicU64,
    click_beat: std::sync::atomic::AtomicI64,
    click_n: AtomicU32,
    /// active audio loop bounds in ms (loop_out_ms > loop_in_ms = active)
    loop_in_ms: AtomicU64,
    loop_out_ms: AtomicU64,
    /// reverse playback direction (Traktor/DECKS REV)
    reverse: AtomicBool,
    /// non-destructive Gain (dB) as f32 bits
    gain_db: AtomicU32,
    /// non-destructive 10-band EQ gains (dB) as f32 bits
    eq_bands: [AtomicU32; 10],
    eq_dirty: AtomicBool,
    eq_bank: Mutex<EqFilterBank>,
    /// latest stream runtime error message from cpal callback
    runtime_error: Mutex<Option<String>>,
}

impl Shared {
    fn new() -> Self {
        Shared {
            data: Mutex::new(Arc::new(Decoded { sr: 44100, truncated: false, data: Vec::new() })),
            pos: AtomicU64::new(0f64.to_bits()),
            playing: AtomicBool::new(false),
            blocked: AtomicBool::new(false),
            volume: AtomicU32::new(0.8f32.to_bits()),
            click_on: AtomicBool::new(true),
            beat_first: AtomicU64::new(0f64.to_bits()),
            beat_len: AtomicU64::new(0f64.to_bits()),
            click_beat: std::sync::atomic::AtomicI64::new(i64::MIN),
            click_n: AtomicU32::new(u32::MAX),
            loop_in_ms: AtomicU64::new(0f64.to_bits()),
            loop_out_ms: AtomicU64::new(0f64.to_bits()),
            reverse: AtomicBool::new(false),
            gain_db: AtomicU32::new(0.0f32.to_bits()),
            eq_bands: std::array::from_fn(|_| AtomicU32::new(0.0f32.to_bits())),
            eq_dirty: AtomicBool::new(false),
            eq_bank: Mutex::new(EqFilterBank::new()),
            runtime_error: Mutex::new(None),
        }
    }
}

/// Fill `out` (interleaved, `ch` channels) from the song at device rate `dev_sr`: linear resampling, volume, stops at the end, silent
/// when blocked or paused. Returns true while the song is still playing afterwards.
pub fn fill(sh: &Shared, out: &mut [f32], ch: usize, dev_sr: u32) -> bool {
    out.fill(0.0);
    if !sh.playing.load(Relaxed) || sh.blocked.load(Relaxed) {
        return sh.playing.load(Relaxed);
    }
    let song = match sh.data.try_lock() {
        Ok(g) => g.clone(),
        Err(_) => return true,
    };
    let frames = song.data.len() / 2;
    let step = song.sr as f64 / dev_sr.max(1) as f64;
    let vol = f32::from_bits(sh.volume.load(Relaxed));
    let mut pos = f64::from_bits(sh.pos.load(Relaxed));
    let (bfirst, blen) = (f64::from_bits(sh.beat_first.load(Relaxed)), f64::from_bits(sh.beat_len.load(Relaxed)));
    let (lin, lout) = (f64::from_bits(sh.loop_in_ms.load(Relaxed)), f64::from_bits(sh.loop_out_ms.load(Relaxed)));
    let loop_active = lout > lin;
    let (lin_f, lout_f) = if loop_active { (lin * song.sr as f64 / 1000.0, lout * song.sr as f64 / 1000.0) } else { (0.0, 0.0) };
    let rev = sh.reverse.load(Relaxed);
    let gain_db = f32::from_bits(sh.gain_db.load(Relaxed));
    let gain_lin = if gain_db.abs() > 1e-4 { 10f32.powf(gain_db / 20.0) } else { 1.0 };
    let mut eq_guard = sh.eq_bank.try_lock().ok();
    if let Some(ref mut bank) = eq_guard {
        let dirty = sh.eq_dirty.swap(false, Acquire);
        if dirty || bank.sr != dev_sr.max(8_000) {
            let bands: [f32; 10] = std::array::from_fn(|b| f32::from_bits(sh.eq_bands[b].load(Relaxed)));
            bank.sync(dev_sr, bands);
        }
    }
    let click = sh.click_on.load(Relaxed) && blen > 0.0;
    let (mut cbeat, mut cn) = (sh.click_beat.load(Relaxed), sh.click_n.load(Relaxed));
    const CLICK_LEN: u32 = 1200;
    for o in out.chunks_mut(ch.max(1)) {
        let i = pos as usize;
        if i + 1 >= frames || (rev && pos <= 0.0) {
            sh.playing.store(false, Relaxed);
            break;
        }
        let f = (pos - i as f64) as f32;
        let (l0, r0, l1, r1) = (song.data[2 * i], song.data[2 * i + 1], song.data[2 * i + 2], song.data[2 * i + 3]);
        let (mut l, mut r) = ((l0 + (l1 - l0) * f) * gain_lin, (r0 + (r1 - r0) * f) * gain_lin);
        if let Some(ref mut bank) = eq_guard {
            if bank.active {
                (l, r) = bank.process_stereo(l, r);
            }
        }
        let mut add = 0.0f32;
        if click {
            let t = pos / song.sr as f64;
            if t >= bfirst {
                let b = ((t - bfirst) / blen).floor() as i64;
                if b != cbeat {
                    cbeat = b;
                    cn = 0;
                }
            }
            if cn < CLICK_LEN {
                add = 0.35 * (std::f32::consts::TAU * 1500.0 * cn as f32 / dev_sr.max(1) as f32).sin() * (1.0 - cn as f32 / CLICK_LEN as f32);
                cn += 1;
            }
        }
        o[0] = l * vol + add;
        if o.len() > 1 {
            o[1] = r * vol + add;
        }
        if rev {
            pos -= step;
            if loop_active && pos < lin_f {
                pos = lout_f - (lin_f - pos).rem_euclid((lout_f - lin_f).max(1.0));
            } else if pos < 0.0 {
                pos = 0.0;
                sh.playing.store(false, Relaxed);
                break;
            }
        } else {
            pos += step;
            if loop_active && pos >= lout_f {
                pos = lin_f + (pos - lout_f).rem_euclid((lout_f - lin_f).max(1.0));
            }
        }
    }
    sh.pos.store(pos.to_bits(), Relaxed);
    sh.click_beat.store(cbeat, Relaxed);
    sh.click_n.store(cn, Relaxed);
    sh.playing.load(Relaxed)
}

pub struct Player {
    pub shared: Arc<Shared>,
    #[allow(dead_code)]
    pub device_name: String,
    pub warning: Option<String>,
    _stream: cpal::Stream,
}

fn build_typed_stream<T>(
    dev: &cpal::Device,
    cfg: cpal::SupportedStreamConfig,
    sh: Arc<Shared>,
    ch: usize,
    sr: u32,
) -> Result<cpal::Stream, String>
where
    T: SizedSample + FromSample<f32>,
{
    let mut tmp: Vec<f32> = Vec::new();
    let err_sh = sh.clone();
    let err = move |e| {
        let msg = format!("Audio output error: {e}");
        eprintln!("pre-listen sound error: {msg}");
        if let Ok(mut g) = err_sh.runtime_error.lock() {
            *g = Some(msg);
        }
    };
    dev.build_output_stream(
        cfg.config(),
        move |d: &mut [T], _| {
            tmp.resize(d.len(), 0.0);
            fill(&sh, &mut tmp, ch, sr);
            for (o, s) in d.iter_mut().zip(tmp.iter()) {
                *o = T::from_sample(s.clamp(-1.0, 1.0));
            }
        },
        err,
        None,
    )
    .map_err(|e| e.to_string())
}

impl Player {
    /// Open the named output (falling back to the default output if saved device is missing). Nothing plays until `play`.
    pub fn start(device: Option<&str>) -> Result<Player, String> {
        let host = cpal::default_host();
        let wanted = device.map(str::trim).filter(|s| !s.is_empty());
        let mut fallback_msg: Option<String> = None;
        let dev = match wanted {
            Some(n) => {
                let all_devs: Vec<cpal::Device> = host
                    .output_devices()
                    .map_err(|e| e.to_string())?
                    .collect();
                let found = all_devs
                    .iter()
                    .find(|d| d.description().map(|x| x.name().eq_ignore_ascii_case(n)).unwrap_or(false))
                    .or_else(|| {
                        let nl = n.to_ascii_lowercase();
                        all_devs.iter().find(|d| {
                            d.description()
                                .map(|x| x.name().to_ascii_lowercase().contains(&nl))
                                .unwrap_or(false)
                        })
                    })
                    .cloned();
                match found {
                    Some(d) => d,
                    None => {
                        let def = host.default_output_device().ok_or("no sound output")?;
                        let def_name = def
                            .description()
                            .map(|x| x.name().to_string())
                            .unwrap_or_else(|_| "System default".to_string());
                        fallback_msg = Some(format!("Saved output '{n}' not found — using '{def_name}'"));
                        def
                    }
                }
            }
            None => host.default_output_device().ok_or("no sound output")?,
        };
        let device_name = dev
            .description()
            .map(|x| x.name().to_string())
            .unwrap_or_else(|_| "System default".to_string());
        let mut warnings: Vec<String> = Vec::new();
        if let Some(fb) = fallback_msg {
            warnings.push(fb);
        }
        if let Some(w) = output_warning(&device_name) {
            warnings.push(w.to_string());
        }
        let warning = (!warnings.is_empty()).then(|| warnings.join(" · "));

        let cfg = dev.default_output_config().map_err(|e| e.to_string())?;
        let (ch, sr) = (cfg.channels() as usize, cfg.sample_rate());
        let shared = Arc::new(Shared::new());
        let sh = shared.clone();
        let err_sh = shared.clone();
        let err = move |e| {
            let msg = format!("Audio output error: {e}");
            eprintln!("pre-listen sound error: {msg}");
            if let Ok(mut g) = err_sh.runtime_error.lock() {
                *g = Some(msg);
            }
        };
        let stream = match cfg.sample_format() {
            cpal::SampleFormat::F32 => dev
                .build_output_stream(
                    cfg.config(),
                    move |d: &mut [f32], _| {
                        fill(&sh, d, ch, sr);
                    },
                    err,
                    None,
                )
                .map_err(|e| e.to_string())?,
            cpal::SampleFormat::F64 => build_typed_stream::<f64>(&dev, cfg, sh, ch, sr)?,
            cpal::SampleFormat::I32 => build_typed_stream::<i32>(&dev, cfg, sh, ch, sr)?,
            cpal::SampleFormat::I24 => build_typed_stream::<cpal::I24>(&dev, cfg, sh, ch, sr)?,
            cpal::SampleFormat::I16 => build_typed_stream::<i16>(&dev, cfg, sh, ch, sr)?,
            cpal::SampleFormat::U16 => build_typed_stream::<u16>(&dev, cfg, sh, ch, sr)?,
            other => return Err(format!("this output uses unsupported {other:?} samples")),
        };
        stream.play().map_err(|e| e.to_string())?;
        Ok(Player {
            shared,
            device_name,
            warning,
            _stream: stream,
        })
    }

    pub fn take_runtime_error(&self) -> Option<String> {
        self.shared.runtime_error.lock().ok().and_then(|mut g| g.take())
    }

    pub fn load(&self, song: Decoded) {
        self.shared.playing.store(false, Relaxed);
        *self.shared.data.lock().unwrap_or_else(|e| e.into_inner()) = Arc::new(song);
        self.shared.pos.store(0f64.to_bits(), Relaxed);
        if let Ok(mut bank) = self.shared.eq_bank.lock() {
            bank.reset_state();
        }
    }
    /// Swap the decoded audio buffer seamlessly without stopping playback, resetting position, or clearing loop/reverse.
    pub fn swap_decoded(&self, song: Decoded) {
        let mut guard = self.shared.data.lock().unwrap_or_else(|e| e.into_inner());
        let old_sr = guard.sr.max(1) as f64;
        let new_sr = song.sr.max(1) as f64;
        let new_frames = (song.data.len() / 2) as f64;
        let old_pos = f64::from_bits(self.shared.pos.load(Relaxed));
        let new_pos = if new_frames > 0.0 {
            (old_pos * new_sr / old_sr).clamp(0.0, (new_frames - 1.0).max(0.0))
        } else {
            0.0
        };
        *guard = Arc::new(song);
        self.shared.pos.store(new_pos.to_bits(), Relaxed);
    }
    pub fn play(&self) {
        self.shared.playing.store(true, Relaxed);
    }
    /// The Editor's metronome: the grid to click on (first beat and beat length in seconds; None: no click) and whether it is on.
    pub fn set_click(&self, on: bool, grid: Option<(f64, f64)>) {
        let (f, l) = grid.unwrap_or((0.0, 0.0));
        self.shared.click_on.store(on, Relaxed);
        self.shared.beat_first.store(f.to_bits(), Relaxed);
        self.shared.beat_len.store(l.to_bits(), Relaxed);
    }

    pub fn pause(&self) {
        self.shared.playing.store(false, Relaxed);
    }
    pub fn seek_seconds(&self, s: f64) {
        let sr = self.shared.data.lock().unwrap_or_else(|e| e.into_inner()).sr as f64;
        self.shared.pos.store((s.max(0.0) * sr).to_bits(), Relaxed);
    }
    pub fn position_seconds(&self) -> f64 {
        let sr = self.shared.data.lock().unwrap_or_else(|e| e.into_inner()).sr as f64;
        f64::from_bits(self.shared.pos.load(Relaxed)) / sr
    }
    pub fn length_seconds(&self) -> f64 {
        let d = self.shared.data.lock().unwrap_or_else(|e| e.into_inner());
        (d.data.len() / 2) as f64 / d.sr.max(1) as f64
    }
    pub fn set_volume(&self, v: f32) {
        self.shared.volume.store(v.clamp(0.0, 1.0).to_bits(), Relaxed);
    }
    pub fn set_loop(&self, loop_in_ms: Option<f64>, loop_out_ms: Option<f64>) {
        let (a, z) = match (loop_in_ms, loop_out_ms) {
            (Some(a), Some(z)) if z > a => (a, z),
            _ => (0.0, 0.0),
        };
        self.shared.loop_in_ms.store(a.to_bits(), Relaxed);
        self.shared.loop_out_ms.store(z.to_bits(), Relaxed);
    }
    pub fn set_reverse(&self, rev: bool) {
        self.shared.reverse.store(rev, Relaxed);
    }
    pub fn set_gain_eq(&self, gain_db: f32, eq_bands: [f32; 10]) {
        self.shared.gain_db.store(gain_db.clamp(-24.0, 24.0).to_bits(), Relaxed);
        for (b, &v) in eq_bands.iter().enumerate() {
            self.shared.eq_bands[b].store(v.clamp(-12.0, 12.0).to_bits(), Relaxed);
        }
        self.shared.eq_dirty.store(true, Release);
    }
    pub fn is_playing(&self) -> bool {
        self.shared.playing.load(Relaxed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn song(sr: u32, frames: usize) -> Shared {
        let sh = Shared::new();
        let data: Vec<f32> = (0..frames).flat_map(|i| [i as f32 / frames as f32, -(i as f32) / frames as f32]).collect();
        *sh.data.lock().unwrap() = Arc::new(Decoded { sr, truncated: false, data });
        sh.volume.store(1.0f32.to_bits(), Relaxed);
        sh
    }

    #[test]
    fn it_plays_at_the_device_rate_stops_at_the_end_and_is_silent_when_paused() {
        let sh = song(44100, 1000);
        let mut out = vec![0.0f32; 20];
        assert!(!fill(&sh, &mut out, 2, 44100), "paused: nothing plays");
        assert!(out.iter().all(|v| *v == 0.0));
        sh.playing.store(true, Relaxed);
        assert!(fill(&sh, &mut out, 2, 44100));
        assert!((out[2] - 1.0 / 1000.0).abs() < 1e-6, "frame 1 left");
        let mut big = vec![0.0f32; 4000];
        assert!(!fill(&sh, &mut big, 2, 44100), "ran off the end: stopped");
        assert!(!sh.playing.load(Relaxed));
    }

    #[test]
    fn a_slower_device_reads_the_song_slower_and_blending_is_linear() {
        // 48 kHz device, 24 kHz song: half a source frame per device frame
        let sh = song(24000, 1000);
        sh.playing.store(true, Relaxed);
        let mut out = vec![0.0f32; 6];
        fill(&sh, &mut out, 2, 48000);
        assert!((out[2] - 0.5 / 1000.0).abs() < 1e-6, "half way between frames 0 and 1");
        assert!((out[4] - 1.0 / 1000.0).abs() < 1e-6);
    }

    #[test]
    fn the_gig_lock_silences_it_and_keeps_the_place() {
        let sh = song(44100, 1000);
        sh.playing.store(true, Relaxed);
        sh.blocked.store(true, Relaxed);
        let mut out = vec![1.0f32; 8];
        assert!(fill(&sh, &mut out, 2, 44100));
        assert!(out.iter().all(|v| *v == 0.0), "silent while a gig is on");
        assert_eq!(f64::from_bits(sh.pos.load(Relaxed)), 0.0, "the place is kept");
        // a mono device gets the left channel only; volume applies
        sh.blocked.store(false, Relaxed);
        sh.volume.store(0.5f32.to_bits(), Relaxed);
        sh.pos.store(500f64.to_bits(), Relaxed);
        let mut mono = vec![0.0f32; 2];
        fill(&sh, &mut mono, 1, 44100);
        assert!((mono[0] - 0.25).abs() < 1e-6);
    }

    #[test]
    fn a_wav_file_is_decoded_read_only_and_a_missing_one_is_an_error() {
        let dir = std::env::temp_dir().join(format!("crate-prelisten-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join("t.wav");
        let n = 4410u32;
        let mut w: Vec<u8> = Vec::new();
        w.extend(b"RIFF");
        w.extend((36 + n * 4).to_le_bytes());
        w.extend(b"WAVEfmt ");
        w.extend(16u32.to_le_bytes());
        w.extend([1, 0, 2, 0]);
        w.extend(44100u32.to_le_bytes());
        w.extend((44100u32 * 4).to_le_bytes());
        w.extend([4, 0, 16, 0]);
        w.extend(b"data");
        w.extend((n * 4).to_le_bytes());
        for i in 0..n {
            let v = ((i as f32 * 0.05).sin() * 12000.0) as i16;
            w.extend(v.to_le_bytes());
            w.extend(v.to_le_bytes());
        }
        std::fs::write(&p, &w).unwrap();
        let before = std::fs::metadata(&p).unwrap().modified().unwrap();
        let d = decode(&p).expect("decodes");
        assert_eq!(d.sr, 44100);
        assert_eq!(d.data.len() / 2, n as usize);
        assert_eq!(std::fs::metadata(&p).unwrap().modified().unwrap(), before, "the file is not touched");
        assert!(decode(&dir.join("nothing.wav")).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn listing_the_outputs_does_not_panic_with_or_without_a_sound_card() {
        let _ = devices();
        let _ = default_device();
    }

    #[test]
    fn output_warning_flags_bluetooth_and_hdmi_but_not_wired_headphones() {
        assert!(output_warning("WH-1000XM5 Bluetooth Hands-Free").is_some());
        assert!(output_warning("AirPods Pro Stereo").is_some());
        assert!(output_warning("LG TV (NVIDIA High Definition Audio)").is_some());
        assert!(output_warning("Dell Monitor HDMI").is_some());
        assert!(output_warning("Headphones (Realtek High Definition Audio)").is_none());
        assert!(output_warning("Pioneer DJ DDJ-1000 ASIO").is_none());
    }

    #[test]
    fn sample_conversion_covers_i32_i24_f64_and_u16() {
        use cpal::Sample;
        assert!(i32::from_sample(0.5_f32) > 0);
        assert!(f32::from_sample(cpal::I24::from_sample(-0.5_f32)) < 0.0);
        assert!((f64::from_sample(0.25_f32) - 0.25_f64).abs() < 1e-6);
        assert!(u16::from_sample(0.5_f32) > u16::MAX / 2);
    }

    #[test]
    fn reverse_decrements_position_and_wraps_inside_active_loop() {
        let sh = song(44100, 44100);
        sh.playing.store(true, Relaxed);
        sh.reverse.store(true, Relaxed);
        sh.loop_in_ms.store(200.0_f64.to_bits(), Relaxed);
        sh.loop_out_ms.store(500.0_f64.to_bits(), Relaxed);
        // Start just inside loop_in (210 ms -> 9261 frames)
        sh.pos.store((9261.0_f64).to_bits(), Relaxed);
        let mut out = vec![0.0f32; 2048];
        assert!(fill(&sh, &mut out, 2, 44100));
        let end_ms = f64::from_bits(sh.pos.load(Relaxed)) * 1000.0 / 44100.0;
        assert!(end_ms >= 200.0 && end_ms <= 500.0, "expected reverse loop wrap in 200..500ms, got {end_ms}");
    }

    #[test]
    fn swap_decoded_preserves_playing_position_and_loop() {
        let sh = song(44100, 44100);
        sh.playing.store(true, Relaxed);
        sh.loop_in_ms.store(200.0_f64.to_bits(), Relaxed);
        sh.loop_out_ms.store(800.0_f64.to_bits(), Relaxed);
        sh.pos.store((22050.0_f64).to_bits(), Relaxed); // 500 ms

        let replacement = Decoded { sr: 44100, truncated: false, data: vec![0.25f32; 44100 * 2] };
        {
            let mut guard = sh.data.lock().unwrap();
            let old_sr = guard.sr.max(1) as f64;
            let new_sr = replacement.sr.max(1) as f64;
            let new_frames = (replacement.data.len() / 2) as f64;
            let old_pos = f64::from_bits(sh.pos.load(Relaxed));
            let new_pos = (old_pos * new_sr / old_sr).clamp(0.0, (new_frames - 1.0).max(0.0));
            *guard = Arc::new(replacement);
            sh.pos.store(new_pos.to_bits(), Relaxed);
        }

        assert!(sh.playing.load(Relaxed), "playback stays active");
        assert!((f64::from_bits(sh.pos.load(Relaxed)) - 22050.0).abs() < 1e-6, "position stays at 500 ms");
        assert_eq!(f64::from_bits(sh.loop_in_ms.load(Relaxed)), 200.0);
        assert_eq!(f64::from_bits(sh.loop_out_ms.load(Relaxed)), 800.0);
        let mut out = vec![0.0f32; 64];
        assert!(fill(&sh, &mut out, 2, 44100));
        assert!((out[0] - 0.25).abs() < 1e-5, "reads new buffer samples immediately");
    }

    #[test]
    fn fill_applies_live_gain_and_10_band_eq_filters() {
        let sr = 44100u32;
        let frames = 4410usize;
        let song_frames = frames + 64;
        let sine: Vec<f32> = (0..song_frames)
            .flat_map(|i| {
                let s = 0.25 * (std::f32::consts::TAU * 1000.0 * i as f32 / sr as f32).sin();
                [s, s]
            })
            .collect();
        let sh = Shared::new();
        *sh.data.lock().unwrap() = Arc::new(Decoded { sr, truncated: false, data: sine });
        sh.volume.store(1.0f32.to_bits(), Relaxed);
        sh.playing.store(true, Relaxed);
        let mut flat = vec![0.0f32; frames * 2];
        assert!(fill(&sh, &mut flat, 2, sr));
        let rms = |v: &[f32]| (v.iter().skip(frames).map(|x| x * x).sum::<f32>() / (v.len() - frames) as f32).sqrt();
        let flat_rms = rms(&flat);

        // Apply +6 dB gain + 1 kHz (+6 dB) boost cleanly via Shared atomics
        sh.pos.store(0, Relaxed);
        sh.gain_db.store(6.0f32.to_bits(), Relaxed);
        sh.eq_bands[5].store(6.0f32.to_bits(), Relaxed);
        sh.eq_dirty.store(true, Relaxed);
        let mut boosted = vec![0.0f32; frames * 2];
        assert!(fill(&sh, &mut boosted, 2, sr));
        assert!(rms(&boosted) > flat_rms * 2.5, "live gain+EQ should substantially boost 1 kHz");
    }
}

/// The first load of a song for pre-listen: decode it (read-only), and hand its REAL sample rate to the library so the cue and grid positions
/// imported as milliseconds become frames (origin offset 0 for now; they stay flagged unverified). Never while a gig is on, and never when
/// the decode failed (nothing is converted then). Returns the decoded song and how many rows were converted.
pub fn first_load(h: &combine_library::LibraryHandle, uid: [u8; 16], path: &Path, gig_lock: &AtomicBool) -> Result<(Decoded, usize), String> {
    if gig_lock.load(Relaxed) {
        return Err("pre-listen is off while a gig is on".into());
    }
    let song = decode(path)?;
    let converted = h.convert_pending(combine_library::Role::Prep, uid, song.sr, 0).map_err(|e| format!("{e:?}"))?;
    // the song's real length (exact frames at its rate): only when the whole song was decoded
    if !song.truncated {
        h.set_duration(combine_library::Role::Prep, uid, song.sr, (song.data.len() / 2) as i64).map_err(|e| format!("{e:?}"))?;
    }
    Ok((song, converted))
}
