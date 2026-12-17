//! Cross-platform OS transport bindings for the headless `combine-engine::service` door
//! (`stdio`, local TCP loopback, and file/stream endpoints) plus deterministic offline
//! WAV / FLAC mixdown export from `PerfSessionScript`.
//!
//! Boundary rule: zero `egui` or `eframe`.

use std::fs;
use std::io::{self, BufReader, BufWriter};
use std::net::SocketAddr;
use std::path::Path;

use combine_api::console::Scope;
use combine_api::pipe_door::{DEFAULT_PIPE_NAME, ENV_PIPE_NAME};
use combine_engine::perf_capture::{
    OfflineRenderDriver, OfflineRenderResult, PerfAudioSource, PerfSessionScript,
};
pub use combine_engine::service::{
    DoorTransport, EngineDoorRouter, EngineService, EngineServiceState, LoopbackDoorChannel,
    StreamDoorChannel, TcpDoorServer,
};

/// Resolve the configured local door endpoint name (`COMBINE_PIPE_NAME` or default).
pub fn configured_door_endpoint() -> String {
    std::env::var(ENV_PIPE_NAME)
        .ok()
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| DEFAULT_PIPE_NAME.to_string())
}

/// Serve the headless `EngineService` synchronously over stdin/stdout streams.
pub fn serve_stdio_door(service: &mut EngineService, max_scope: Scope) -> Result<usize, String> {
    let stdin = io::stdin();
    let stdout = io::stdout();
    let reader = BufReader::new(stdin.lock());
    let writer = BufWriter::new(stdout.lock());
    service
        .serve_stream(reader, writer, max_scope)
        .map_err(|e| format!("stdio door error: {e:?}"))
}

/// Start a headless cross-platform TCP JSON-RPC door on `bind_addr` (e.g. `"127.0.0.1:0"`).
pub fn start_tcp_door(
    bind_addr: &str,
    state: EngineServiceState,
    max_scope: Scope,
) -> io::Result<(TcpDoorServer, SocketAddr)> {
    let server = TcpDoorServer::spawn(bind_addr, state, max_scope)?;
    let addr = server.local_addr();
    Ok((server, addr))
}

/// Output format for deterministic offline mixdown rendering.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MixdownFormat {
    WavPcm16,
    WavFloat32,
    Flac16,
}

fn atomic_write_bytes(out_path: &Path, bytes: &[u8]) -> Result<(), String> {
    if let Some(parent) = out_path.parent()
        && !parent.as_os_str().is_empty()
    {
        fs::create_dir_all(parent).map_err(|e| format!("create mixdown dir: {e}"))?;
    }
    let tmp_path = out_path.with_extension(format!("tmp.{}", std::process::id()));
    fs::write(&tmp_path, bytes).map_err(|e| format!("write temp mixdown: {e}"))?;
    if out_path.exists() {
        let _ = fs::remove_file(out_path);
    }
    fs::rename(&tmp_path, out_path).map_err(|e| {
        let _ = fs::remove_file(&tmp_path);
        format!("rename mixdown: {e}")
    })
}

/// Deterministically render a [`PerfSessionScript`] offline and write a WAV (16-bit PCM or 32-bit float)
/// atomically to `out_path`.
pub fn render_perf_session_to_wav(
    script: &PerfSessionScript,
    source: &mut dyn PerfAudioSource,
    total_frames: u64,
    out_path: &Path,
    float32: bool,
) -> Result<OfflineRenderResult, String> {
    let rendered = OfflineRenderDriver::render(script, source, total_frames);
    let wav = if float32 {
        rendered.to_wav_f32(script.sample_rate)
    } else {
        rendered.to_wav_pcm16(script.sample_rate)
    };
    atomic_write_bytes(out_path, &wav)?;
    Ok(rendered)
}

/// Deterministically render a [`PerfSessionScript`] offline and write a 16-bit FLAC file
/// atomically to `out_path`.
#[cfg(any(feature = "flac", feature = "stems"))]
pub fn render_perf_session_to_flac(
    script: &PerfSessionScript,
    source: &mut dyn PerfAudioSource,
    total_frames: u64,
    out_path: &Path,
) -> Result<OfflineRenderResult, String> {
    let rendered = OfflineRenderDriver::render(script, source, total_frames);
    let interleaved = rendered.to_interleaved_stereo();
    let flac = crate::stems_runtime::encode_flac_16bit_stereo(&interleaved, script.sample_rate)?;
    atomic_write_bytes(out_path, &flac)?;
    Ok(rendered)
}

/// Render a [`PerfSessionScript`] to WAV or FLAC according to [`MixdownFormat`].
pub fn render_perf_session_mixdown(
    script: &PerfSessionScript,
    source: &mut dyn PerfAudioSource,
    total_frames: u64,
    out_path: &Path,
    format: MixdownFormat,
) -> Result<OfflineRenderResult, String> {
    match format {
        MixdownFormat::WavPcm16 => {
            render_perf_session_to_wav(script, source, total_frames, out_path, false)
        }
        MixdownFormat::WavFloat32 => {
            render_perf_session_to_wav(script, source, total_frames, out_path, true)
        }
        MixdownFormat::Flac16 => {
            #[cfg(any(feature = "flac", feature = "stems"))]
            {
                render_perf_session_to_flac(script, source, total_frames, out_path)
            }
            #[cfg(not(any(feature = "flac", feature = "stems")))]
            {
                let _ = (script, source, total_frames, out_path);
                Err("FLAC mixdown requires combine-io `flac` or `stems` feature".to_string())
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use combine_api::trellis::BeatTick;
    use combine_engine::deck_dsp::{DeckKind, SynthWaveform};
    use combine_engine::perf_capture::{MemoryTrackSource, PerfEvent, PerfEventKind};
    use std::io::{BufRead, Cursor, Write};
    use std::net::TcpStream;

    #[test]
    fn combine_io_tcp_door_wrapper_serves_json_rpc() {
        let (server, addr) =
            start_tcp_door("127.0.0.1:0", EngineServiceState::new(122.0), Scope::Control)
                .expect("start tcp door");
        let stream = TcpStream::connect(addr).expect("connect");
        let mut writer = stream.try_clone().unwrap();
        let mut reader = BufReader::new(stream);
        writer
            .write_all(b"{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"Hello\",\"params\":{\"scope\":\"observe\"}}\n{\"jsonrpc\":\"2.0\",\"id\":2,\"method\":\"Manifest\"}\n")
            .unwrap();
        writer.flush().unwrap();

        let mut line1 = String::new();
        let mut line2 = String::new();
        reader.read_line(&mut line1).unwrap();
        reader.read_line(&mut line2).unwrap();
        assert!(line1.contains("\"scope\":\"observe\""));
        assert!(line2.contains("\"max_decks\":8"));
        assert!(!configured_door_endpoint().is_empty());
        server.shutdown();
    }

    #[test]
    fn stream_door_channel_and_repeatable_offline_wav_mixdown() {
        let mut svc = EngineService::new(126.0);
        let input = b"{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"Hello\",\"params\":{\"scope\":\"control\"}}\n\
            {\"jsonrpc\":\"2.0\",\"id\":2,\"method\":\"Do\",\"params\":{\"target\":\"active_decks\",\"count\":8}}\n\
            {\"jsonrpc\":\"2.0\",\"id\":3,\"method\":\"Do\",\"params\":{\"target\":\"perf_capture\",\"action\":\"start\",\"session_id\":\"mixdown-test\"}}\n\
            {\"jsonrpc\":\"2.0\",\"id\":4,\"method\":\"Do\",\"params\":{\"target\":\"deck_kind\",\"deck\":6,\"kind\":\"Synth\"}}\n\
            {\"jsonrpc\":\"2.0\",\"id\":5,\"method\":\"Do\",\"params\":{\"target\":\"synth_patch\",\"deck\":6,\"waveform\":\"saw\",\"cutoff\":0.85,\"fm_amount\":0.2}}\n\
            {\"jsonrpc\":\"2.0\",\"id\":6,\"method\":\"Do\",\"params\":{\"target\":\"synth_note\",\"deck\":6,\"note\":60,\"velocity\":0.9,\"on\":true}}\n";
        let mut output = Vec::new();
        let handled = svc
            .serve_stream(Cursor::new(&input[..]), &mut output, Scope::Control)
            .unwrap();
        assert_eq!(handled, 6);

        let dir = std::env::temp_dir().join(format!("combine_mixdown_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let wav_a = dir.join("mix_a.wav");
        let wav_b = dir.join("mix_b.wav");

        let mut src = MemoryTrackSource::default();
        src.insert_deck(0, vec![0.25f32; 2048], vec![0.25f32; 2048]);
        let mut script = svc.state.perf_capture.script.clone();
        script.record_event(PerfEvent::new(
            99,
            0,
            BeatTick(0),
            0,
            PerfEventKind::PlayState { playing: true },
        ));

        let r1 = render_perf_session_mixdown(
            &script,
            &mut src,
            1024,
            &wav_a,
            MixdownFormat::WavPcm16,
        )
        .unwrap();
        let r2 = render_perf_session_mixdown(
            &script,
            &mut src,
            1024,
            &wav_b,
            MixdownFormat::WavPcm16,
        )
        .unwrap();

        assert!(r1.peak > 0.05);
        assert_eq!(r1.left.len(), r2.left.len());
        let bytes_a = fs::read(&wav_a).unwrap();
        let bytes_b = fs::read(&wav_b).unwrap();
        assert_eq!(bytes_a, bytes_b, "offline WAV mixdown must be byte-identical");
        assert!(bytes_a.starts_with(b"RIFF"));

        let _ = DeckKind::Synth;
        let _ = SynthWaveform::Saw;
        let _ = fs::remove_dir_all(&dir);
    }

    #[cfg(any(feature = "flac", feature = "stems"))]
    #[test]
    fn repeatable_offline_flac_mixdown_renders_valid_flac() {
        let mut script = PerfSessionScript::new("flac-mix", "v2", 48_000, 256);
        script.active_decks = 8;
        script.record_event(PerfEvent::new(
            1,
            0,
            BeatTick(0),
            6,
            PerfEventKind::SynthNote {
                note: 64,
                velocity: 0.9,
                on: true,
            },
        ));
        let mut src = MemoryTrackSource::default();
        let dir = std::env::temp_dir().join(format!("combine_flac_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let flac_a = dir.join("mix_a.flac");
        let flac_b = dir.join("mix_b.flac");

        render_perf_session_mixdown(&script, &mut src, 2048, &flac_a, MixdownFormat::Flac16)
            .unwrap();
        render_perf_session_mixdown(&script, &mut src, 2048, &flac_b, MixdownFormat::Flac16)
            .unwrap();
        let ba = fs::read(&flac_a).unwrap();
        let bb = fs::read(&flac_b).unwrap();
        assert!(ba.starts_with(b"fLaC"));
        assert_eq!(ba, bb, "offline FLAC mixdown must be byte-identical");
        let _ = fs::remove_dir_all(&dir);
    }
}
