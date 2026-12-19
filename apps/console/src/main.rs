//! Combine Console — watch-only second-process monitor for Combine Engine (`Scope::Observe`).

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod audio_io;
mod broadcast;
mod foh_calibration;
mod foh_io;
mod lighting;
mod perf_capture;
mod pipe_client;
mod secret_store;
mod show_control;
mod show_recorder;
mod telemetry;
mod ui;
mod ui_workspaces;

use audio_io::{ConsoleAudioConfig, ConsoleAudioEngine};
use broadcast::{BroadcastOverlayState, BroadcastWorker};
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
        if demo {
            recorder.populate_demo_state();
            show_ctrl.populate_demo_show();
            calibration.populate_demo_state();
            if let Some(ref snap) = store.snapshot {
                let drive = derive_show_drive(
                    snap,
                    show_ctrl.desired_state_at_playhead().active_scene,
                    Some(show_ctrl.current_timecode()),
                    now_epoch_ms(),
                );
                lighting.process_show_frame(snap, &drive, now_epoch_ms());
            }
        } else {
            audio.rescan_devices();
        }
        let broadcast = BroadcastWorker::new(Arc::clone(&recorder.chapters));
        let mut ui_state = ConsoleUiState::default();
        ui_state.active_tab = tab;

        let shot = shot_path.map(|path| ShotState {
            path,
            frames: 0,
            requested: false,
            done: Arc::new(AtomicBool::new(false)),
        });
        Self {
            store,
            lighting,
            foh: FohWorker::new(),
            recorder,
            show_ctrl,
            broadcast,
            audio,
            calibration,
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

        self.show_ctrl.poll_link_companion_actions();
        self.calibration
            .poll_soundcheck_scene_sync(&self.recorder, &self.show_ctrl);
        let audio_st = self.audio.status();
        let audio_running = audio_st.running;
        if audio_running {
            self.calibration.set_sample_rate(audio_st.sample_rate as f32);
            self.audio.sync_from_recorder(&self.recorder);
            let drained = self
                .audio
                .drain_monitor_stereo(&mut self.mon_l, &mut self.mon_r, 4096);
            if drained > 0 {
                self.calibration
                    .process_foh_stereo_block(&mut self.mon_l, &mut self.mon_r);
            }
            let _ = self.show_ctrl.tick_live_ltc_chase(&mut self.audio);
            let pt_active = self.audio.poll_pilot_tone();
            let failover_cmds = self.show_ctrl.evaluate_pilot_tone(pt_active, now_epoch_ms());
            if self.recorder.status().recording {
                for cmd in failover_cmds {
                    if let DliveMessage::SceneRecall { scene_number } = cmd {
                        self.recorder
                            .record_scene_recall(scene_number, &format!("Failover Sc {scene_number:03}"));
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
                if self.recorder.status().recording {
                    if let Some(deck) = snap.decks.iter().find(|d| d.playing && !d.title.trim().is_empty()) {
                        self.recorder.record_deck_track_change(&deck.id, &deck.title);
                    }
                    if let Some(sc) = desired_scene {
                        self.recorder
                            .record_scene_recall(sc, &format!("Show Sc {sc:03}"));
                    }
                }

                // Update live OBS-free Broadcast video compositor overlay from telemetry + calibration.
                let active_deck = snap
                    .decks
                    .iter()
                    .find(|d| d.playing && !d.title.trim().is_empty())
                    .or_else(|| snap.decks.first());
                let any_stems = snap.decks.iter().any(|d| d.playing && d.stems_on);
                let mut spec = [0.08f32; 32];
                for (i, slot) in spec.iter_mut().enumerate() {
                    let db = self.calibration.rta.bands_db[i.min(30)];
                    *slot = ((db + 72.0) / 72.0).clamp(0.03, 1.0);
                }
                let rec_st = self.recorder.status();
                let cal_t = self.calibration.mastering_telemetry;
                self.broadcast.update_overlay(BroadcastOverlayState {
                    session_title: self.broadcast.config.session_title.clone(),
                    now_playing_deck: active_deck.map_or_else(|| "A".to_string(), |d| d.id.clone()),
                    now_playing_title: active_deck
                        .map(|d| d.title.trim())
                        .filter(|t| !t.is_empty())
                        .unwrap_or("Standby")
                        .to_string(),
                    master_bpm: snap.master_bpm,
                    timecode: self.show_ctrl.current_timecode().to_string(),
                    active_stems: [any_stems, any_stems, any_stems, any_stems],
                    meter_l: snap.master_level,
                    meter_r: (snap.master_level * 0.96).clamp(0.0, 1.0),
                    lufs_integrated: if rec_st.recording {
                        rec_st.mastering.lufs_integrated
                    } else {
                        cal_t.lufs_integrated
                    },
                    true_peak_dbtp: if rec_st.recording {
                        rec_st.mastering.true_peak_dbtp
                    } else {
                        cal_t.true_peak_dbtp
                    },
                    spectrum_bands: spec,
                    live_recording: rec_st.recording || snap.recording,
                });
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

#[derive(Debug, PartialEq, Eq)]
struct CliArgs {
    build_info: bool,
    demo: bool,
    screenshot: Option<PathBuf>,
    tab: WorkspaceTab,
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
    let mut it = args.into_iter().skip(1);
    while let Some(arg) = it.next() {
        match arg.as_ref() {
            "--build-info" => build_info = true,
            "--demo" => demo = true,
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
    }
}

fn main() -> eframe::Result<()> {
    let cli = parse_args(std::env::args());
    if cli.build_info {
        use std::io::Write;
        let _ = writeln!(std::io::stdout(), "{BUILD_INFO}");
        return Ok(());
    }

    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Combine : Console")
            .with_inner_size([1440.0, 860.0])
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
            "app=combine-console version=0.5.2 scope=observe+control transport=pipe+file"
        );
    }
}
