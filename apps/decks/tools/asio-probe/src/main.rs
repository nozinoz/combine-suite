//! asio-probe: can a cpal program open the Xone:DB2's 8 ASIO output channels?
//!
//! Modes:
//!   (default)                  list every cpal host + device (+ configs). `--json <path>` also writes JSON.
//!   --open <channels> <rate>   open an output stream of SILENCE for 3 s, report buffer size + callback timing.
//!   --tone <pair>              quiet (-30 dBFS) 1 kHz tone on one stereo pair for 2 s (pair 0 = ch 1/2).
//!                              THIS PLAYS SOUND. Run it only in person, with the PA muted/down.
//!
//! Options for --open / --tone:
//!   --device <substr>   pick the ASIO device whose name contains <substr> (case-insensitive).
//!                       Default: first ASIO device containing "xone" or "db2".
//!   --buffer <frames>   request a fixed buffer size (default: driver's own setting).

use std::fmt::Write as _;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{
    BufferSize, Data, FromSample, HostId, OutputCallbackInfo, SampleFormat, SizedSample,
    StreamConfig, SupportedBufferSize, SupportedStreamConfig,
};

/// Host used by --open / --tone. ASIO unless overridden with --host (handy for testing on a
/// machine without the ASIO SDK: build with --no-default-features and use --host wasapi).
static HOST_NAME: Mutex<String> = Mutex::new(String::new());

fn host_name() -> String {
    let g = HOST_NAME.lock().unwrap();
    if g.is_empty() {
        "asio".to_string()
    } else {
        g.clone()
    }
}

// ---------------------------------------------------------------- JSON helpers

fn jstr(s: &str) -> String {
    let mut o = String::with_capacity(s.len() + 2);
    o.push('"');
    for c in s.chars() {
        match c {
            '"' => o.push_str("\\\""),
            '\\' => o.push_str("\\\\"),
            '\n' => o.push_str("\\n"),
            '\r' => o.push_str("\\r"),
            '\t' => o.push_str("\\t"),
            c if (c as u32) < 0x20 => {
                let _ = write!(o, "\\u{:04x}", c as u32);
            }
            c => o.push(c),
        }
    }
    o.push('"');
    o
}

fn buf_json(b: &SupportedBufferSize) -> String {
    match b {
        SupportedBufferSize::Range { min, max } => format!("{{\"min\":{min},\"max\":{max}}}"),
        SupportedBufferSize::Unknown => "null".to_string(),
    }
}

fn buf_text(b: &SupportedBufferSize) -> String {
    match b {
        SupportedBufferSize::Range { min, max } => format!("{min}..={max} frames"),
        SupportedBufferSize::Unknown => "unknown".to_string(),
    }
}

fn cfg_json(c: &SupportedStreamConfig) -> String {
    format!(
        "{{\"channels\":{},\"sample_rate\":{},\"sample_format\":{},\"buffer_size\":{}}}",
        c.channels(),
        c.sample_rate(),
        jstr(&c.sample_format().to_string()),
        buf_json(c.buffer_size())
    )
}

fn cfg_text(c: &SupportedStreamConfig) -> String {
    format!(
        "{} ch @ {} Hz, {}, buffer {}",
        c.channels(),
        c.sample_rate(),
        c.sample_format(),
        buf_text(c.buffer_size())
    )
}

/// Collapse "1,2,3,4" into "1-4" style text.
fn ranges(mut v: Vec<u16>) -> String {
    v.sort_unstable();
    v.dedup();
    let mut out = Vec::new();
    let mut i = 0;
    while i < v.len() {
        let mut j = i;
        while j + 1 < v.len() && v[j + 1] == v[j] + 1 {
            j += 1;
        }
        if j == i {
            out.push(format!("{}", v[i]));
        } else {
            out.push(format!("{}-{}", v[i], v[j]));
        }
        i = j + 1;
    }
    out.join(",")
}

// ---------------------------------------------------------------- listing

struct RangeRow {
    channels: u16,
    min_rate: u32,
    max_rate: u32,
    format: String,
    buffer: SupportedBufferSize,
}

fn list_all(json_path: Option<&str>) {
    let mut json = String::new();
    json.push_str("{\"hosts\":[");
    let hosts = cpal::available_hosts();
    println!("cpal available hosts: {}", hosts.iter().map(|h| h.name()).collect::<Vec<_>>().join(", "));
    for (hi, hid) in hosts.iter().enumerate() {
        if hi > 0 {
            json.push(',');
        }
        let _ = write!(json, "{{\"host\":{},\"devices\":[", jstr(hid.name()));
        println!("\n=== HOST: {} ===", hid.name());
        let host = match cpal::host_from_id(*hid) {
            Ok(h) => h,
            Err(e) => {
                println!("  (cannot open host: {e})");
                let _ = write!(json, "],\"error\":{}}}", jstr(&e.to_string()));
                continue;
            }
        };
        let devices = match host.devices() {
            Ok(d) => d,
            Err(e) => {
                println!("  (cannot enumerate devices: {e})");
                let _ = write!(json, "],\"error\":{}}}", jstr(&e.to_string()));
                continue;
            }
        };
        let is_asio = hid.name().eq_ignore_ascii_case("asio");
        let mut first = true;
        let mut count = 0;
        for dev in devices {
            count += 1;
            if !first {
                json.push(',');
            }
            first = false;
            let name = dev.description().map(|d| d.name().to_string()).unwrap_or_else(|e| format!("<error: {e}>"));
            let id = dev.id().map(|i| i.to_string()).unwrap_or_default();
            println!("\n  [{count}] {name}   (id: {id})");
            let _ = write!(json, "{{\"name\":{},\"id\":{}", jstr(&name), jstr(&id));

            for (label, is_out) in [("output", true), ("input", false)] {
                let default = if is_out { dev.default_output_config() } else { dev.default_input_config() };
                match &default {
                    Ok(c) => println!("      default {label}: {}", cfg_text(c)),
                    Err(e) => println!("      default {label}: none ({e})"),
                }
                let supported: Result<Vec<_>, _> = if is_out {
                    dev.supported_output_configs().map(|i| i.collect())
                } else {
                    dev.supported_input_configs().map(|i| i.collect())
                };
                let _ = write!(json, ",\"default_{label}\":{}", match &default { Ok(c) => cfg_json(c), Err(e) => format!("{{\"error\":{}}}", jstr(&e.to_string())) });
                match supported {
                    Ok(list) => {
                        let rows: Vec<RangeRow> = list
                            .iter()
                            .map(|c| RangeRow {
                                channels: c.channels(),
                                min_rate: c.min_sample_rate(),
                                max_rate: c.max_sample_rate(),
                                format: c.sample_format().to_string(),
                                buffer: *c.buffer_size(),
                            })
                            .collect();
                        let _ = write!(json, ",\"supported_{label}\":[");
                        for (i, r) in rows.iter().enumerate() {
                            if i > 0 {
                                json.push(',');
                            }
                            let _ = write!(
                                json,
                                "{{\"channels\":{},\"min_sample_rate\":{},\"max_sample_rate\":{},\"sample_format\":{},\"buffer_size\":{}}}",
                                r.channels, r.min_rate, r.max_rate, jstr(&r.format), buf_json(&r.buffer)
                            );
                        }
                        json.push(']');
                        if rows.is_empty() {
                            println!("      supported {label}: (none)");
                        } else if is_asio {
                            // group by (rate range, format, buffer) and merge channel counts
                            let mut groups: Vec<(u32, u32, String, String, Vec<u16>)> = Vec::new();
                            for r in &rows {
                                let b = buf_text(&r.buffer);
                                if let Some(g) = groups.iter_mut().find(|g| g.0 == r.min_rate && g.1 == r.max_rate && g.2 == r.format && g.3 == b) {
                                    g.4.push(r.channels);
                                } else {
                                    groups.push((r.min_rate, r.max_rate, r.format.clone(), b, vec![r.channels]));
                                }
                            }
                            println!("      supported {label} ({} entries):", rows.len());
                            for (lo, hi, f, b, ch) in groups {
                                let rate = if lo == hi { format!("{lo} Hz") } else { format!("{lo}-{hi} Hz") };
                                println!("        {rate:>14}  ch {:<8} {f}  buffer {b}", ranges(ch));
                            }
                        } else {
                            let max_ch = rows.iter().map(|r| r.channels).max().unwrap_or(0);
                            println!("      supported {label}: {} range(s), up to {max_ch} ch (full list in JSON)", rows.len());
                        }
                    }
                    Err(e) => {
                        println!("      supported {label}: none ({e})");
                        let _ = write!(json, ",\"supported_{label}\":{{\"error\":{}}}", jstr(&e.to_string()));
                    }
                }
            }
            json.push('}');
        }
        if count == 0 {
            println!("  (no devices)");
        }
        json.push_str("]}");
    }
    json.push_str("]}\n");
    if let Some(p) = json_path {
        match std::fs::write(p, &json) {
            Ok(()) => println!("\nJSON written to {p}"),
            Err(e) => eprintln!("\nfailed to write JSON to {p}: {e}"),
        }
    }
}

// ---------------------------------------------------------------- device selection

fn pick_asio_device(substr: Option<&str>) -> Result<cpal::Device, String> {
    let want = host_name();
    let hid: HostId = cpal::available_hosts()
        .into_iter()
        .find(|h| h.name().eq_ignore_ascii_case(&want))
        .ok_or_else(|| {
            format!(
                "host '{want}' not available in this build. Available: [{}]. (Built without the `asio` feature?)",
                cpal::available_hosts().iter().map(|h| h.name()).collect::<Vec<_>>().join(", ")
            )
        })?;
    let host = cpal::host_from_id(hid).map_err(|e| format!("{want} host unavailable: {e}"))?;
    let devices = host.devices().map_err(|e| format!("cannot enumerate {want} devices: {e}"))?;
    let is_asio = want.eq_ignore_ascii_case("asio");
    let mut names = Vec::new();
    let mut chosen = None;
    for d in devices {
        let name = d.description().map(|x| x.name().to_string()).unwrap_or_default();
        let lower = name.to_lowercase();
        let hit = match substr {
            Some(s) => lower.contains(&s.to_lowercase()),
            None if is_asio => lower.contains("xone") || lower.contains("db2"),
            None => true,
        };
        names.push(name);
        if hit && chosen.is_none() {
            chosen = Some(d);
        }
    }
    chosen.ok_or_else(|| {
        format!(
            "no matching ASIO device (filter: {}). ASIO devices seen: [{}]. Is the DB2 plugged in and powered?",
            substr.unwrap_or("xone|db2"),
            names.join(", ")
        )
    })
}

// ---------------------------------------------------------------- open (silence)

#[derive(Default)]
struct Timing {
    /// (time since play(), frames in this callback)
    calls: Vec<(Duration, usize)>,
}

fn run_open(channels: u16, rate: u32, device: Option<&str>, buffer: Option<u32>) -> bool {
    let dev = match pick_asio_device(device) {
        Ok(d) => d,
        Err(e) => {
            println!("OPEN FAILED: {e}");
            return false;
        }
    };
    let name = dev.description().map(|d| d.name().to_string()).unwrap_or_default();
    let def = match dev.default_output_config() {
        Ok(c) => c,
        Err(e) => {
            println!("OPEN FAILED: {name}: no default output config: {e}");
            return false;
        }
    };
    println!("device: {name}");
    println!("driver default output: {}", cfg_text(&def));
    let fmt = def.sample_format();
    let cfg = StreamConfig {
        channels,
        sample_rate: rate,
        buffer_size: buffer.map(BufferSize::Fixed).unwrap_or(BufferSize::Default),
    };
    println!("requesting: {channels} ch @ {rate} Hz, format {fmt}, buffer {:?}  (SILENCE)", cfg.buffer_size);

    let timing = Arc::new(Mutex::new(Timing::default()));
    let start: Arc<Mutex<Option<Instant>>> = Arc::new(Mutex::new(None));
    let errors = Arc::new(Mutex::new(Vec::<String>::new()));
    let (t2, s2, e2) = (timing.clone(), start.clone(), errors.clone());
    let ch = channels as usize;

    let t_build = Instant::now();
    let stream = dev.build_output_stream_raw(
        cfg,
        fmt,
        move |data: &mut Data, _: &OutputCallbackInfo| {
            // Silence: zero bytes are zero in every signed int / float format.
            data.bytes_mut().fill(0);
            let now = Instant::now();
            if let Ok(g) = s2.try_lock() {
                if let Some(st) = *g {
                    if let Ok(mut t) = t2.try_lock() {
                        t.calls.push((now.duration_since(st), data.len() / ch.max(1)));
                    }
                }
            }
        },
        move |err| {
            if let Ok(mut v) = e2.lock() {
                v.push(err.to_string());
            }
        },
        None,
    );
    let build_ms = t_build.elapsed().as_secs_f64() * 1000.0;
    let stream = match stream {
        Ok(s) => s,
        Err(e) => {
            println!("OPEN FAILED (build_output_stream): {e}   [{:?}]", e.kind());
            return false;
        }
    };
    println!("stream built in {build_ms:.1} ms");
    match stream.buffer_size() {
        Ok(b) => println!("stream buffer size: {b} frames ({:.2} ms at {rate} Hz)", b as f64 * 1000.0 / rate as f64),
        Err(e) => println!("stream buffer size: unavailable ({e})"),
    }
    *start.lock().unwrap() = Some(Instant::now());
    if let Err(e) = stream.play() {
        println!("OPEN FAILED (play): {e}");
        return false;
    }
    println!("playing silence for 3 s ...");
    std::thread::sleep(Duration::from_secs(3));
    let _ = stream.pause();
    drop(stream);

    let t = timing.lock().unwrap();
    let n = t.calls.len();
    println!("callbacks: {n}");
    if n >= 2 {
        let first = t.calls[0].0;
        // Median frames-per-callback (the first call can be a larger pre-fill on some hosts).
        let frames = {
            let mut f: Vec<usize> = t.calls.iter().map(|c| c.1).collect();
            f.sort_unstable();
            f[f.len() / 2]
        };
        let mut ivs: Vec<f64> = t.calls.windows(2).map(|w| (w[1].0 - w[0].0).as_secs_f64() * 1000.0).collect();
        let sum: f64 = ivs.iter().sum();
        let avg = sum / ivs.len() as f64;
        ivs.sort_by(|a, b| a.partial_cmp(b).unwrap());
        let min = ivs[0];
        let max = *ivs.last().unwrap();
        let p99 = ivs[((ivs.len() as f64) * 0.99) as usize % ivs.len()];
        let expected = frames as f64 * 1000.0 / rate as f64;
        println!("frames per callback: {frames}  (expected interval {expected:.3} ms)");
        println!("first callback after play(): {:.1} ms", first.as_secs_f64() * 1000.0);
        println!("callback interval ms: min {min:.3}  avg {avg:.3}  p99 {p99:.3}  max {max:.3}");
        let total_frames: usize = t.calls.iter().map(|c| c.1).sum();
        println!("total frames delivered: {total_frames} (~{:.2} s of audio)", total_frames as f64 / rate as f64);
    }
    if n < 2 {
        println!("WARNING: fewer than 2 callbacks in 3 s - the device did not clock the stream.");
    } else if rate > 0 && (n as f64) < 3.0 * rate as f64 / (t.calls.iter().map(|c| c.1).max().unwrap_or(1) as f64) * 0.9 {
        println!("WARNING: fewer callbacks than expected for 3 s - possible stalls/underruns.");
    }
    let errs = errors.lock().unwrap();
    if errs.is_empty() {
        println!("stream errors: none");
    } else {
        println!("stream errors ({}):", errs.len());
        for e in errs.iter().take(10) {
            println!("  - {e}");
        }
    }
    let ok = n > 0 && errs.is_empty();
    println!("{}", if ok { "OPEN OK" } else { "OPEN: stream built but no clean callbacks" });
    ok
}

// ---------------------------------------------------------------- tone (PLAYS SOUND)

fn build_tone<T>(dev: &cpal::Device, cfg: StreamConfig, pair: u16, rate: u32, done: Arc<AtomicBool>) -> Result<cpal::Stream, cpal::Error>
where
    T: SizedSample + FromSample<f32> + Send + 'static,
{
    let channels = cfg.channels as usize;
    let l = pair as usize * 2;
    let r = l + 1;
    // -30 dBFS peak = 10^(-30/20)
    let amp = 10f32.powf(-30.0 / 20.0);
    let step = 2.0 * std::f32::consts::PI * 1000.0 / rate as f32;
    let phase = AtomicU64::new(0);
    // 10 ms linear fade in/out to avoid clicks
    let fade = (rate as f32 * 0.010) as u64;
    let total = rate as u64 * 2;
    dev.build_output_stream::<T, _, _>(
        cfg,
        move |data: &mut [T], _| {
            let mut n = phase.load(Ordering::Relaxed);
            for frame in data.chunks_mut(channels) {
                let env = if n >= total {
                    0.0
                } else if n < fade {
                    n as f32 / fade as f32
                } else if total - n < fade {
                    (total - n) as f32 / fade as f32
                } else {
                    1.0
                };
                let s = (n as f32 * step).sin() * amp * env;
                for (c, out) in frame.iter_mut().enumerate() {
                    *out = if c == l || c == r { T::from_sample(s) } else { T::from_sample(0.0f32) };
                }
                n += 1;
            }
            if n >= total {
                done.store(true, Ordering::Relaxed);
            }
            phase.store(n, Ordering::Relaxed);
        },
        |e| eprintln!("stream error: {e}"),
        None,
    )
}

fn run_tone(pair: u16, device: Option<&str>, buffer: Option<u32>) -> bool {
    let dev = match pick_asio_device(device) {
        Ok(d) => d,
        Err(e) => {
            println!("TONE FAILED: {e}");
            return false;
        }
    };
    let name = dev.description().map(|d| d.name().to_string()).unwrap_or_default();
    let def = match dev.default_output_config() {
        Ok(c) => c,
        Err(e) => {
            println!("TONE FAILED: {name}: {e}");
            return false;
        }
    };
    let channels = def.channels();
    let rate = def.sample_rate();
    if (pair as u32 * 2 + 1) >= channels as u32 {
        println!("TONE FAILED: pair {pair} (ch {}/{}) is outside the device's {channels} output channels (pairs 0..{})", pair * 2 + 1, pair * 2 + 2, channels / 2 - 1);
        return false;
    }
    let cfg = StreamConfig {
        channels,
        sample_rate: rate,
        buffer_size: buffer.map(BufferSize::Fixed).unwrap_or(BufferSize::Default),
    };
    println!("device: {name}");
    println!("opening {channels} ch @ {rate} Hz, {}; tone -30 dBFS 1 kHz on outputs {}/{} (pair {pair}) for 2 s", def.sample_format(), pair * 2 + 1, pair * 2 + 2);
    let done = Arc::new(AtomicBool::new(false));
    let stream = match def.sample_format() {
        SampleFormat::F32 => build_tone::<f32>(&dev, cfg, pair, rate, done.clone()),
        SampleFormat::I16 => build_tone::<i16>(&dev, cfg, pair, rate, done.clone()),
        SampleFormat::I32 => build_tone::<i32>(&dev, cfg, pair, rate, done.clone()),
        SampleFormat::I24 => build_tone::<cpal::I24>(&dev, cfg, pair, rate, done.clone()),
        other => {
            println!("TONE FAILED: unsupported device sample format {other}");
            return false;
        }
    };
    let stream = match stream {
        Ok(s) => s,
        Err(e) => {
            println!("TONE FAILED (build): {e}");
            return false;
        }
    };
    if let Err(e) = stream.play() {
        println!("TONE FAILED (play): {e}");
        return false;
    }
    let t0 = Instant::now();
    while !done.load(Ordering::Relaxed) && t0.elapsed() < Duration::from_secs(5) {
        std::thread::sleep(Duration::from_millis(20));
    }
    std::thread::sleep(Duration::from_millis(100));
    let _ = stream.pause();
    println!("TONE DONE");
    true
}

// ---------------------------------------------------------------- main

fn usage() {
    println!(
        "asio-probe\n\
         \n\
         USAGE:\n\
         \x20 asio-probe [--json <path>]            list all cpal hosts/devices (ASIO configs in detail)\n\
         \x20 asio-probe --open <channels> <rate>   silent output stream for 3 s; prints buffer size + callback timing\n\
         \x20 asio-probe --tone <pair>              -30 dBFS 1 kHz for 2 s on stereo pair N (0 = ch1/2). PLAYS SOUND.\n\
         \n\
         OPTIONS (open/tone):\n\
         \x20 --device <substr>   ASIO device name filter (default: xone|db2)\n\
         \x20 --buffer <frames>   fixed buffer size request\n\
         \x20 --host <name>       host for open/tone (default asio; e.g. wasapi to test without ASIO)"
    );
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut json: Option<String> = None;
    let mut device: Option<String> = None;
    let mut buffer: Option<u32> = None;
    let mut open: Option<(u16, u32)> = None;
    let mut tone: Option<u16> = None;
    let mut i = 0;
    let bad = |m: &str| -> ! {
        eprintln!("error: {m}\n");
        usage();
        std::process::exit(2);
    };
    while i < args.len() {
        match args[i].as_str() {
            "-h" | "--help" => {
                usage();
                return;
            }
            "--json" => {
                i += 1;
                json = Some(args.get(i).cloned().unwrap_or_else(|| bad("--json needs a path")));
            }
            "--host" => {
                i += 1;
                let h = args.get(i).cloned().unwrap_or_else(|| bad("--host needs a name"));
                *HOST_NAME.lock().unwrap() = h;
            }
            "--device" => {
                i += 1;
                device = Some(args.get(i).cloned().unwrap_or_else(|| bad("--device needs a value")));
            }
            "--buffer" => {
                i += 1;
                buffer = Some(args.get(i).and_then(|s| s.parse().ok()).unwrap_or_else(|| bad("--buffer needs a number")));
            }
            "--open" => {
                let ch = args.get(i + 1).and_then(|s| s.parse().ok()).unwrap_or_else(|| bad("--open <channels> <rate>"));
                let rate = args.get(i + 2).and_then(|s| s.parse().ok()).unwrap_or_else(|| bad("--open <channels> <rate>"));
                open = Some((ch, rate));
                i += 2;
            }
            "--tone" => {
                i += 1;
                tone = Some(args.get(i).and_then(|s| s.parse().ok()).unwrap_or_else(|| bad("--tone <pair>")));
            }
            other => bad(&format!("unknown argument {other}")),
        }
        i += 1;
    }

    if let Some(pair) = tone {
        std::process::exit(if run_tone(pair, device.as_deref(), buffer) { 0 } else { 1 });
    }
    if let Some((ch, rate)) = open {
        std::process::exit(if run_open(ch, rate, device.as_deref(), buffer) { 0 } else { 1 });
    }
    list_all(json.as_deref());
}
