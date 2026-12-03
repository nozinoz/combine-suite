//! loopback-rec: records what the default Windows output device plays (WASAPI loopback) to a
//! 32-bit float WAV, for the HV-168 research windows. It plays nothing, changes no setting and
//! writes only the file it is given.
//!
//! loopback-rec <out.wav> [--secs N] [--stop-file PATH]
//!
//! It stops after N seconds, or when the stop file appears, or on Ctrl+C. On the first audio
//! callback it prints "start_unix_ms=<ms>" (the system clock), so a press log taken with the
//! same clock can be lined up with the recording. It also writes <out.wav>.txt with the rate,
//! the channels and that start time.
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use std::io::Write;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

fn unix_ms() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0)
}

/// A 32-bit float WAV header for `frames` frames.
fn wav_header(rate: u32, ch: u16, frames: u64) -> Vec<u8> {
    let data = frames * ch as u64 * 4;
    let mut h = Vec::with_capacity(44);
    h.extend(b"RIFF");
    h.extend(((36 + data) as u32).to_le_bytes());
    h.extend(b"WAVEfmt ");
    h.extend(16u32.to_le_bytes());
    h.extend(3u16.to_le_bytes()); // IEEE float
    h.extend(ch.to_le_bytes());
    h.extend(rate.to_le_bytes());
    h.extend((rate * ch as u32 * 4).to_le_bytes());
    h.extend((ch * 4).to_le_bytes());
    h.extend(32u16.to_le_bytes());
    h.extend(b"data");
    h.extend((data as u32).to_le_bytes());
    h
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let Some(out) = args.get(1).filter(|a| !a.starts_with("--")).cloned() else {
        eprintln!("usage: loopback-rec <out.wav> [--secs N] [--stop-file PATH]");
        std::process::exit(2);
    };
    let flag = |name: &str| args.iter().position(|a| a == name).and_then(|i| args.get(i + 1)).cloned();
    let secs: Option<f64> = flag("--secs").and_then(|s| s.parse().ok());
    let stop_file = flag("--stop-file");

    let host = cpal::default_host();
    let dev = host.default_output_device().expect("no default output device");
    let cfg = dev.default_output_config().expect("no output config");
    let rate = cfg.sample_rate();
    let ch = cfg.channels();
    let name = dev.description().map(|d| d.to_string()).unwrap_or_else(|_| "?".into());
    eprintln!("recording the output of '{name}' at {rate} Hz, {ch} channels, sample format {:?}", cfg.sample_format());

    let buf: Arc<Mutex<Vec<f32>>> = Arc::new(Mutex::new(Vec::with_capacity(rate as usize * ch as usize * 60)));
    let start = Arc::new(AtomicU64::new(0));
    let (b2, s2) = (buf.clone(), start.clone());
    let err = |e| eprintln!("stream error: {e}");
    let scfg: cpal::StreamConfig = cfg.clone().into();
    // WASAPI: an input stream on an output device records what it plays (loopback)
    let stream = match cfg.sample_format() {
        cpal::SampleFormat::F32 => dev.build_input_stream(
            scfg.clone(),
            move |d: &[f32], _: &cpal::InputCallbackInfo| {
                if s2.load(Ordering::Relaxed) == 0 {
                    s2.store(unix_ms(), Ordering::Relaxed);
                }
                if let Ok(mut b) = b2.lock() {
                    b.extend_from_slice(d);
                }
            },
            err,
            None,
        ),
        cpal::SampleFormat::I16 => dev.build_input_stream(
            scfg.clone(),
            move |d: &[i16], _: &cpal::InputCallbackInfo| {
                if s2.load(Ordering::Relaxed) == 0 {
                    s2.store(unix_ms(), Ordering::Relaxed);
                }
                if let Ok(mut b) = b2.lock() {
                    b.extend(d.iter().map(|v| *v as f32 / 32768.0));
                }
            },
            err,
            None,
        ),
        f => panic!("sample format {f:?} is not handled"),
    }
    .expect("could not open the loopback stream");
    stream.play().expect("could not start the loopback stream");

    let t0 = Instant::now();
    let mut said = false;
    loop {
        std::thread::sleep(Duration::from_millis(50));
        let s = start.load(Ordering::Relaxed);
        if s != 0 && !said {
            println!("start_unix_ms={s}");
            said = true;
        }
        if secs.is_some_and(|n| t0.elapsed().as_secs_f64() >= n) || stop_file.as_ref().is_some_and(|p| std::path::Path::new(p).exists()) {
            break;
        }
    }
    drop(stream);
    let data = buf.lock().map(|b| b.clone()).unwrap_or_default();
    let frames = data.len() as u64 / ch as u64;
    let mut f = std::fs::File::create(&out).expect("could not create the WAV file");
    f.write_all(&wav_header(rate, ch, frames)).unwrap();
    let mut bytes = Vec::with_capacity(data.len() * 4);
    for v in &data {
        bytes.extend(v.to_le_bytes());
    }
    f.write_all(&bytes).unwrap();
    let info = format!("device={name}\nrate={rate}\nchannels={ch}\nframes={frames}\nstart_unix_ms={}\n", start.load(Ordering::Relaxed));
    std::fs::write(format!("{out}.txt"), info).unwrap();
    println!("wrote {out}: {frames} frames ({:.1} s)", frames as f64 / rate as f64);
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_wav_header_is_a_float_wav_of_the_right_size() {
        let h = super::wav_header(48000, 2, 1000);
        assert_eq!(h.len(), 44);
        assert_eq!(&h[0..4], b"RIFF");
        assert_eq!(u32::from_le_bytes([h[4], h[5], h[6], h[7]]), 36 + 8000);
        assert_eq!(u16::from_le_bytes([h[20], h[21]]), 3, "IEEE float");
        assert_eq!(u32::from_le_bytes([h[40], h[41], h[42], h[43]]), 8000);
    }
}
