//! Combine Console — watch-only second-process monitor for Combine Engine (`Scope::Observe`).

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod audio_io;
mod audio_router;
mod broadcast;
mod bus_dsp;
mod console_mix;
mod foh_calibration;
mod foh_io;
mod lan_zone;
mod lighting;
mod perf_capture;
mod pipe_client;
mod plugin_rack;
mod qr_web_stream;
mod secret_store;
mod show_control;
mod show_recorder;
mod telemetry;
mod ui;
mod ui_console_mix;
mod ui_workspaces;
mod wasapi_loopback;

use audio_io::{ConsoleAudioConfig, ConsoleAudioEngine};
use audio_router::{ConsoleMixRouter, LiveVirtualIoCoordinator};
use broadcast::BroadcastWorker;
use combine_engine::dlive_midi::DliveMessage;
use eframe::egui;
use foh_calibration::FohCalibrationEngine;
use foh_io::FohWorker;
use lighting::{derive_show_drive, LightingEngine};
use show_control::{ShowControlEngine, TimecodeToolMode};
use show_recorder::ShowRecorderEngine;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};
use telemetry::{now_epoch_ms, TelemetryStore};
use ui::{ConsoleUiState, WorkspaceTab};

const BUILD_INFO: &str = concat!("app=combine-console version=", env!("CARGO_PKG_VERSION"), " scope=observe+control transport=pipe+file");

struct ShotState {
    path: PathBuf,
    frames: u32,
    requested: bool,
    done: Arc<AtomicBool>,
}

struct ConsoleApp {
    store: TelemetryStore,
    lighting: LightingEngine,
    foh: FohWorker,
    recorder: ShowRecorderEngine,
    show_ctrl: ShowControlEngine,
    broadcast: BroadcastWorker,
    audio: ConsoleAudioEngine,
    calibration: FohCalibrationEngine,
    mix_router: ConsoleMixRouter,
    virtual_io: LiveVirtualIoCoordinator,
    pa_scratch: Vec<[f32; 2]>,
    stream_scratch: Vec<[f32; 2]>,
    mon_l: Vec<f32>,
    mon_r: Vec<f32>,
    ui_state: ConsoleUiState,
    last_poll: Instant,
    shot: Option<ShotState>,
}

impl ConsoleApp {
    fn new(
        ctx: &egui::Context,
        demo: bool,
        shot_path: Option<PathBuf>,
        tab: WorkspaceTab,
    ) -> Self {
        ui::install_theme(ctx);
        let store = TelemetryStore::new(demo);
        let mut lighting = LightingEngine::new();
        let mut recorder = ShowRecorderEngine::default();
        let mut show_ctrl = ShowControlEngine::new();
        let mut audio = ConsoleAudioEngine::new(ConsoleAudioConfig::default());
        let mut calibration = FohCalibrationEngine::new(audio.config.sample_rate as f32);
        let mut ui_state = ConsoleUiState::default();
        ui_state.active_tab = tab;
        let is_screenshot = shot_path.is_some();
        if demo {
            audio.populate_demo_state();
            recorder.populate_demo_state();
            show_ctrl.populate_demo_show();
            calibration.populate_demo_state();
            ui_state.recorder_primary_dir = "ShowArchive/ArenaTour/Takes".to_string();
            ui_state.recorder_secondary_dir = "SHOW_SSD/CombineTakes/Take_004".to_string();
            ui_state.broadcast_vod_dir = "ShowArchive/ArenaTour/VOD".to_string();
            ui_state.broadcast_backup_vod_dir = "SHOW_SSD/VOD_Backup".to_string();
            if let Some(ref snap) = store.snapshot {
                let drive = derive_show_drive(
                    snap,
                    show_ctrl.desired_state_at_playhead().active_scene,
                    Some(show_ctrl.current_timecode()),
                    now_epoch_ms(),
                );
                lighting.process_show_frame(snap, &drive, now_epoch_ms());
            }
        } else if should_scan_hardware_on_startup(demo, is_screenshot) {
            audio.rescan_devices();
            ui_state.mix.rescan_vst3_catalog();
        }
        let broadcast = BroadcastWorker::new(Arc::clone(&recorder.chapters));

        let shot = shot_path.map(|path| ShotState {
            path,
            frames: 0,
            requested: false,
            done: Arc::new(AtomicBool::new(false)),
        });
        let mix_router = ConsoleMixRouter::new(audio.config.sample_rate.max(48_000));
        Self {
            store,
            lighting,
            foh: FohWorker::new(),
            recorder,
            show_ctrl,
            broadcast,
            audio,
            calibration,
            mix_router,
            virtual_io: LiveVirtualIoCoordinator::default(),
            pa_scratch: vec![[0.0, 0.0]; 512],
            stream_scratch: vec![[0.0, 0.0]; 512],
            mon_l: Vec::with_capacity(4096),
            mon_r: Vec::with_capacity(4096),
            ui_state,
            last_poll: Instant::now(),
            shot,
        }
    }

    fn step_screenshot(&mut self, ctx: &egui::Context) {
        let Some(shot) = self.shot.as_mut() else {
            return;
        };
        ctx.request_repaint();
        shot.frames += 1;
        if shot.frames >= 30 && !shot.requested {
            shot.requested = true;
            let path = shot.path.clone();
            let done = shot.done.clone();
            if let Some(parent) = path.parent() {
                if !parent.as_os_str().is_empty() {
                    let _ = std::fs::create_dir_all(parent);
                }
            }
            ctx.request_screenshot(move |img| {
                let [w, h] = img.size;
                let mut bytes = Vec::with_capacity(w * h * 4);
                for c in &img.pixels {
                    bytes.extend_from_slice(&c.to_srgba_unmultiplied());
                }
                if let Some(im) = image::RgbaImage::from_raw(w as u32, h as u32, bytes) {
                    let _ = im.save(&path);
                }
                done.store(true, Ordering::SeqCst);
            });
        }
        if shot.done.load(Ordering::SeqCst) || shot.frames > 360 {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
    }
}

impl eframe::App for ConsoleApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();

        self.ui_state.mix.plugin_rack.pump_editors();
        self.show_ctrl.poll_link_companion_actions();
        self.calibration
            .poll_soundcheck_scene_sync(&self.recorder, &self.show_ctrl);
        self.audio.poll_stream_health();
        let audio_st = self.audio.status();
        let mut audio_running = audio_st.running;
        if audio_running && !self.audio.is_demo() {
            self.calibration.set_sample_rate(audio_st.sample_rate as f32);
            self.audio.sync_from_recorder(&self.recorder);
            let drained = self
                .audio
                .drain_monitor_stereo(&mut self.mon_l, &mut self.mon_r, 4096);
            if drained > 0 {
                let n = drained.min(self.pa_scratch.len());
                let mut ch0 = Vec::with_capacity(n);
                for i in 0..n {
                    ch0.push([self.mon_l[i], self.mon_r[i]]);
                }
                self.mix_router.process_mix_block(
                    &mut self.ui_state.mix,
                    &[&ch0[..n]],
                    n,
                    &mut self.pa_scratch,
                    &mut self.stream_scratch,
                    None,
                );
                self.calibration
                    .process_foh_stereo_block(&mut self.mon_l, &mut self.mon_r);
            }
            let _ = self.show_ctrl.tick_live_ltc_chase(&mut self.audio);
        }
        if !self.store.demo {
            self.virtual_io.tick_and_mix(
                &mut self.ui_state.mix,
                &self.audio,
                &mut self.mix_router,
                &mut self.pa_scratch,
                &mut self.stream_scratch,
            );
        } else if self.ui_state.mix.qr_server.is_some() {
            // Feed continuous stereo frames when QR web stream is active in demo/standby mode
            let frames = 256usize;
            let mut ch_buf = [[0.0f32; 2]; 256];
            let phase = (now_epoch_ms() % 1000) as f32 * 0.00628;
            for i in 0..frames {
                let s = (phase + i as f32 * 0.03).sin() * 0.12;
                ch_buf[i] = [s, s];
            }
            self.mix_router.process_mix_block(
                &mut self.ui_state.mix,
                &[&ch_buf[..]],
                frames,
                &mut self.pa_scratch,
                &mut self.stream_scratch,
                None,
            );
        }
        if audio_running && !self.audio.is_demo() {
            if !self.audio.poll_stream_health() {
                audio_running = false;
            } else {
                let pt_active = self.audio.poll_pilot_tone();
                let failover_cmds = self.show_ctrl.evaluate_pilot_tone(pt_active, now_epoch_ms());
                if !self.store.demo && self.recorder.status().recording {
                    for cmd in failover_cmds {
                        if let DliveMessage::SceneRecall { scene_number } = cmd {
                            self.recorder.record_scene_recall(
                                scene_number,
                                &format!("Failover Sc {scene_number:03}"),
                            );
                        }
                    }
                }
                if self.show_ctrl.tc_mode == TimecodeToolMode::Generate
                    && self.audio.ltc_output_channel().is_some()
                {
                    let mut ltc_buf = [0.0f32; 1024];
                    self.show_ctrl.ltc_encoder.encode_samples(&mut ltc_buf);
                    self.audio.push_ltc_output_samples(&ltc_buf);
                }
                if !self.audio.poll_stream_health() {
                    audio_running = false;
                }
            }
        }

        if self.last_poll.elapsed() >= Duration::from_millis(200) {
            let now_ms = now_epoch_ms();
            self.store.poll();
            if let Some(ref snap) = self.store.snapshot {
                let desired_scene = self.show_ctrl.desired_state_at_playhead().active_scene;
                let drive = derive_show_drive(
                    snap,
                    desired_scene,
                    Some(self.show_ctrl.current_timecode()),
                    now_ms,
                );
                self.lighting.process_show_frame(snap, &drive, now_ms);
                self.show_ctrl.stage_link.poll(snap);

                if self.foh.status().recording {
                    if let Some(deck) = snap.decks.iter().find(|d| d.playing && !d.title.trim().is_empty()) {
                        self.foh.record_cue_marker(&format!("Deck {}", deck.id), &deck.title);
                    }
                }
                if !self.store.demo && self.recorder.status().recording {
                    if let Some(deck) = snap.decks.iter().find(|d| d.playing && !d.title.trim().is_empty()) {
                        self.recorder.record_deck_track_change(&deck.id, &deck.title);
                    }
                    if let Some(sc) = desired_scene {
                        self.recorder
                            .record_scene_recall(sc, &format!("Show Sc {sc:03}"));
                    }
                }

                // Update live OBS-free Broadcast video compositor overlay from telemetry + calibration.
                let rec_st = self.recorder.status();
                let cal_t = self.calibration.mastering_telemetry;
                let lufs = if rec_st.recording {
                    rec_st.mastering.lufs_integrated
                } else {
                    cal_t.lufs_integrated
                };
                let tp_dbtp = if rec_st.recording {
                    rec_st.mastering.true_peak_dbtp
                } else {
                    cal_t.true_peak_dbtp
                };
                self.broadcast.update_from_telemetry(
                    snap,
                    &self.show_ctrl.current_timecode().to_string(),
                    Some(&self.calibration.rta.bands_db),
                    lufs,
                    tp_dbtp,
                    rec_st.recording,
                );
            }
            self.last_poll = Instant::now();
        }
        if self.shot.is_none() {
            let interval_ms = if audio_running { 40 } else { 200 };
            ctx.request_repaint_after(Duration::from_millis(interval_ms));
        }

        egui::CentralPanel::default()
            .frame(egui::Frame::NONE)
            .show(ui, |ui| {
                ui::render(
                    ui,
                    &mut self.store,
                    &mut self.lighting,
                    &mut self.foh,
                    &mut self.recorder,
                    &mut self.show_ctrl,
                    &mut self.broadcast,
                    &mut self.audio,
                    &mut self.calibration,
                    &mut self.ui_state,
                );
            });

        self.step_screenshot(&ctx);
    }
}

fn should_scan_hardware_on_startup(demo: bool, is_screenshot: bool) -> bool {
    !demo && !is_screenshot
}

#[derive(Debug, PartialEq, Eq)]
struct CliArgs {
    build_info: bool,
    demo: bool,
    screenshot: Option<PathBuf>,
    tab: WorkspaceTab,
    zone_receiver: bool,
    zone_bind: String,
    zone_id: Option<u8>,
}

fn parse_tab_arg(s: &str) -> WorkspaceTab {
    match s.to_ascii_lowercase().as_str() {
        "control" | "show-control" => WorkspaceTab::ShowControl,
        "recorder" | "show-recorder" => WorkspaceTab::ShowRecorder,
        "bridges" | "timecode" | "timecode-bridges" => WorkspaceTab::TimecodeAndBridges,
        "calibration" | "foh-cal" | "cal" => WorkspaceTab::FohCalibration,
        _ => WorkspaceTab::FohMonitor,
    }
}

fn parse_args<I, S>(args: I) -> CliArgs
where
    I: IntoIterator<Item = S>,
    S: AsRef<str>,
{
    let mut build_info = false;
    let mut demo = false;
    let mut screenshot = None;
    let mut tab = WorkspaceTab::FohMonitor;
    let mut zone_receiver = false;
    let mut zone_bind = format!("0.0.0.0:{}", lan_zone::LAN_ZONE_DEFAULT_PORT);
    let mut zone_id = None;
    let mut it = args.into_iter().skip(1);
    while let Some(arg) = it.next() {
        match arg.as_ref() {
            "--build-info" => build_info = true,
            "--demo" => demo = true,
            "--zone-receiver" => zone_receiver = true,
            "--zone-bind" => {
                if let Some(b) = it.next() {
                    zone_bind = b.as_ref().to_string();
                }
            }
            "--zone-id" => {
                if let Some(z) = it.next() {
                    zone_id = z.as_ref().parse::<u8>().ok();
                }
            }
            "--screenshot" => {
                if let Some(p) = it.next() {
                    screenshot = Some(PathBuf::from(p.as_ref()));
                }
            }
            "--tab" => {
                if let Some(t) = it.next() {
                    tab = parse_tab_arg(t.as_ref());
                }
            }
            _ => {}
        }
    }
    CliArgs {
        build_info,
        demo,
        screenshot,
        tab,
        zone_receiver,
        zone_bind,
        zone_id,
    }
}

fn main() -> eframe::Result<()> {
    if std::env::args().any(|a| a == "--plugin-worker") {
        if let Err(e) = combine_io::plugin_host::run_plugin_worker_stdio() {
            eprintln!("[combine-console] plugin worker failed: {e}");
        }
        return Ok(());
    }
    let cli = parse_args(std::env::args());
    if cli.build_info {
        use std::io::Write;
        let _ = writeln!(std::io::stdout(), "{BUILD_INFO}");
        return Ok(());
    }
    if cli.zone_receiver {
        if let Err(e) = lan_zone::run_zone_receiver_cli(&cli.zone_bind, cli.zone_id) {
            eprintln!("{e}");
        }
        return Ok(());
    }

    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Combine : Console")
            .with_inner_size([1440.0, 960.0])
            .with_min_inner_size([1280.0, 800.0]),
        ..Default::default()
    };

    let demo = cli.demo;
    let shot_path = cli.screenshot;
    let tab = cli.tab;
    eframe::run_native(
        "Combine : Console",
        options,
        Box::new(move |cc| Ok(Box::new(ConsoleApp::new(&cc.egui_ctx, demo, shot_path, tab)))),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cli_parses_build_info_demo_and_screenshot() {
        let a = parse_args(["console.exe", "--build-info"]);
        assert!(a.build_info);
        assert!(!a.demo);
        assert!(a.screenshot.is_none());

        let b = parse_args(["console.exe", "--screenshot", "out.png", "--demo"]);
        assert!(!b.build_info);
        assert!(b.demo);
        assert_eq!(b.screenshot, Some(PathBuf::from("out.png")));
        assert_eq!(b.tab, WorkspaceTab::FohMonitor);

        let c = parse_args(["console.exe", "--demo", "--tab", "recorder"]);
        assert_eq!(c.tab, WorkspaceTab::ShowRecorder);
        assert_eq!(
            parse_args(["console.exe", "--tab", "control"]).tab,
            WorkspaceTab::ShowControl
        );
        assert_eq!(
            parse_args(["console.exe", "--tab", "bridges"]).tab,
            WorkspaceTab::TimecodeAndBridges
        );
        assert_eq!(
            parse_args(["console.exe", "--tab", "calibration"]).tab,
            WorkspaceTab::FohCalibration
        );
    }

    #[test]
    fn build_info_reports_observe_scope_and_version() {
        assert_eq!(
            BUILD_INFO,
            concat!("app=combine-console version=", env!("CARGO_PKG_VERSION"), " scope=observe+control transport=pipe+file")
        );
    }

    #[test]
    fn live_telemetry_screenshot_skips_hardware_probe_and_loads_snapshot() {
        let cli = parse_args(["console.exe", "--screenshot", "console-live.png"]);
        assert!(!cli.demo);
        assert_eq!(cli.screenshot, Some(PathBuf::from("console-live.png")));
        assert!(!should_scan_hardware_on_startup(cli.demo, cli.screenshot.is_some()));
        assert!(!should_scan_hardware_on_startup(true, false));
        assert!(should_scan_hardware_on_startup(false, false));

        let temp_dir = std::env::temp_dir().join(format!(
            "combine-console-live-shot-test-{}",
            std::process::id()
        ));
        let _ = std::fs::create_dir_all(&temp_dir);
        let tel_path = temp_dir.join("console-telemetry.json");
        let now_ms = now_epoch_ms();
        let payload = serde_json::json!({
            "api_version": combine_api::API_VERSION,
            "timestamp_ms": now_ms,
            "epoch": 1,
            "master_bpm": 126.0,
            "clock_source": "Master",
            "audio_device": "No device",
            "sample_rate": 48000,
            "buffer_frames": 512,
            "overload": {
                "overloaded": false,
                "overload_count": 0,
                "busy_ratio": 0.05
            },
            "decks": [
                { "id": "A", "title": "Live Test Track", "playing": true, "bpm": 126.0 }
            ]
        });
        std::fs::write(&tel_path, payload.to_string()).expect("write live telemetry fixture");

        let store = TelemetryStore::with_paths(tel_path.clone(), temp_dir.clone(), cli.demo);
        assert!(!store.demo);
        assert!(store.parse_warning.is_none());
        assert_eq!(store.status, telemetry::HealthStatus::Live);
        let snap = store.snapshot.as_ref().expect("live snapshot loaded");
        assert_eq!(snap.master_bpm, 126.0);
        assert_eq!(snap.decks.len(), 1);
        assert_eq!(snap.decks[0].title, "Live Test Track");

        let _ = std::fs::remove_dir_all(&temp_dir);
    }
}
