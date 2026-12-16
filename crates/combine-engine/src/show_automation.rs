//! Deterministic show timeline, automation lanes, cue-list engine, `Conform Console`
//! minimal diff solver, and `Panic` safe-takeover generator.
//!
//! Boundary rule: zero `egui`, `eframe`, `cpal`, `windows-sys`, `ort`, or `cfg(windows)`.

use std::collections::BTreeMap;

use crate::dlive_midi::{DliveMessage, DliveTarget};
use crate::timecode::TimecodeRate;

/// Operating mode for the show automation timeline.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum ShowMode {
    /// Timeline and cue list are unlocked for authoring/editing.
    #[default]
    Edit,
    /// Live performance lock: destructive timeline edits are blocked.
    Show,
}

/// Grid snapping policy for timeline cue and breakpoint authoring.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum SnapMode {
    #[default]
    Off,
    Frame,
    HalfSecond,
    Second,
    Beat {
        /// Tempo in millibeats per minute (e.g. `120_000` = 120.000 BPM).
        bpm_milli: u32,
    },
}

impl SnapMode {
    /// Snap `frame` to the nearest grid point under `rate`.
    pub fn snap_frame(self, frame: u64, rate: TimecodeRate) -> u64 {
        match self {
            Self::Off | Self::Frame => frame,
            Self::HalfSecond => {
                let grid = (rate.nominal_fps() / 2).max(1) as u64;
                ((frame + grid / 2) / grid) * grid
            }
            Self::Second => {
                let grid = rate.nominal_fps().max(1) as u64;
                ((frame + grid / 2) / grid) * grid
            }
            Self::Beat { bpm_milli } => {
                let beat_frames =
                    (rate.exact_fps() * 60_000.0 / (bpm_milli.max(1) as f64)).max(1.0);
                let beat_idx = (frame as f64 / beat_frames).round();
                (beat_idx * beat_frames).round().max(0.0) as u64
            }
        }
    }
}

/// Target console parameter controlled by an [`AutomationLane`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum AutomationTarget {
    Fader(DliveTarget),
    SendLevel {
        source: DliveTarget,
        dest: DliveTarget,
    },
    HpfFreq(DliveTarget),
}

/// Interpolation law between two consecutive automation breakpoints.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum InterpolationCurve {
    #[default]
    Linear,
    Step,
    Smooth,
}

/// Single breakpoint on an [`AutomationLane`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AutomationBreakpoint {
    pub frame: u64,
    pub value: f32,
    pub curve: InterpolationCurve,
}

/// Continuous automation lane with timecode-sorted breakpoints.
#[derive(Debug, Clone, PartialEq)]
pub struct AutomationLane {
    pub id: u32,
    pub name: String,
    pub target: AutomationTarget,
    pub armed: bool,
    pub muted: bool,
    pub breakpoints: Vec<AutomationBreakpoint>,
}

impl AutomationLane {
    pub fn new(id: u32, name: impl Into<String>, target: AutomationTarget) -> Self {
        Self {
            id,
            name: name.into(),
            target,
            armed: true,
            muted: false,
            breakpoints: Vec::new(),
        }
    }

    /// Insert or replace a breakpoint at `bp.frame`, preserving chronological order.
    pub fn upsert_breakpoint(&mut self, bp: AutomationBreakpoint) {
        if let Some(existing) = self.breakpoints.iter_mut().find(|p| p.frame == bp.frame) {
            *existing = bp;
        } else {
            self.breakpoints.push(bp);
            self.breakpoints.sort_by_key(|p| p.frame);
        }
    }

    /// Deterministically evaluate the lane value at `frame`.
    pub fn evaluate_at(&self, frame: u64) -> Option<f32> {
        if self.breakpoints.is_empty() {
            return None;
        }
        if frame <= self.breakpoints[0].frame {
            return Some(self.breakpoints[0].value);
        }
        let last = self.breakpoints[self.breakpoints.len() - 1];
        if frame >= last.frame {
            return Some(last.value);
        }

        let pos = self.breakpoints.partition_point(|p| p.frame <= frame);
        let b0 = self.breakpoints[pos - 1];
        let b1 = self.breakpoints[pos];
        if b1.frame <= b0.frame {
            return Some(b1.value);
        }
        let t = ((frame - b0.frame) as f64 / (b1.frame - b0.frame) as f64) as f32;
        let val = match b0.curve {
            InterpolationCurve::Step => b0.value,
            InterpolationCurve::Linear => b0.value + (b1.value - b0.value) * t,
            InterpolationCurve::Smooth => {
                let s = t * t * (3.0 - 2.0 * t);
                b0.value + (b1.value - b0.value) * s
            }
        };
        Some(val)
    }
}

/// Discrete cue payload executed at a fixed timecode frame.
#[derive(Debug, Clone, PartialEq)]
pub enum CueKind {
    Scene {
        scene_number: u16,
    },
    Mute {
        target: DliveTarget,
        muted: bool,
    },
    HpfEnable {
        target: DliveTarget,
        enabled: bool,
    },
    Action {
        label: String,
        message: Option<DliveMessage>,
    },
}

/// Discrete cue event on the show timeline.
#[derive(Debug, Clone, PartialEq)]
pub struct CueEvent {
    pub id: u32,
    pub frame: u64,
    pub name: String,
    pub kind: CueKind,
    pub enabled: bool,
}

/// Named song / act marker chapter on the timeline.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CueChapter {
    pub id: u32,
    pub name: String,
    pub start_frame: u64,
    pub color_rgb: [u8; 3],
}

/// Complete deterministic console parameter state at a specific timeline position.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ConsoleState {
    pub active_scene: Option<u16>,
    pub active_chapter: Option<u32>,
    pub faders: BTreeMap<DliveTarget, f32>,
    pub mutes: BTreeMap<DliveTarget, bool>,
    pub hpf_enabled: BTreeMap<DliveTarget, bool>,
    pub hpf_freqs: BTreeMap<DliveTarget, f32>,
    pub sends: BTreeMap<(DliveTarget, DliveTarget), f32>,
    pub applied_actions: Vec<u32>,
}

impl ConsoleState {
    /// Apply a [`DliveMessage`] into this snapshot.
    pub fn apply_message(&mut self, msg: &DliveMessage) {
        match *msg {
            DliveMessage::Fader { target, level_db } => {
                self.faders.insert(target, level_db);
            }
            DliveMessage::Mute { target, muted } => {
                self.mutes.insert(target, muted);
            }
            DliveMessage::HpfEnable { target, enabled } => {
                self.hpf_enabled.insert(target, enabled);
            }
            DliveMessage::HpfFreq { target, freq_hz } => {
                self.hpf_freqs.insert(target, freq_hz);
            }
            DliveMessage::AuxSend {
                source,
                dest,
                level_db,
            } => {
                self.sends.insert((source, dest), level_db);
            }
            DliveMessage::SceneRecall { scene_number } => {
                self.active_scene = Some(scene_number);
            }
        }
    }
}

/// Compute the minimal ordered sequence of [`DliveMessage`] commands required to conform
/// `current` console state to `desired` console state.
pub fn diff_console_state(desired: &ConsoleState, current: &ConsoleState) -> Vec<DliveMessage> {
    let mut out = Vec::new();

    if let Some(scene) = desired.active_scene
        && current.active_scene != Some(scene)
    {
        out.push(DliveMessage::SceneRecall {
            scene_number: scene,
        });
    }

    for (&target, &enabled) in &desired.hpf_enabled {
        if current.hpf_enabled.get(&target) != Some(&enabled) {
            out.push(DliveMessage::HpfEnable { target, enabled });
        }
    }

    for (&target, &freq_hz) in &desired.hpf_freqs {
        let changed = current
            .hpf_freqs
            .get(&target)
            .is_none_or(|&cur| (cur - freq_hz).abs() > 0.5);
        if changed {
            out.push(DliveMessage::HpfFreq { target, freq_hz });
        }
    }

    for (&target, &level_db) in &desired.faders {
        let changed = current
            .faders
            .get(&target)
            .is_none_or(|&cur| db_differs(cur, level_db));
        if changed {
            out.push(DliveMessage::Fader { target, level_db });
        }
    }

    for (&(source, dest), &level_db) in &desired.sends {
        let changed = current
            .sends
            .get(&(source, dest))
            .is_none_or(|&cur| db_differs(cur, level_db));
        if changed {
            out.push(DliveMessage::AuxSend {
                source,
                dest,
                level_db,
            });
        }
    }

    for (&target, &muted) in &desired.mutes {
        if current.mutes.get(&target) != Some(&muted) {
            out.push(DliveMessage::Mute { target, muted });
        }
    }

    out
}

#[inline]
fn db_differs(a: f32, b: f32) -> bool {
    match (a.is_finite(), b.is_finite()) {
        (false, false) => false,
        (true, true) => (a - b).abs() > 0.05,
        _ => true,
    }
}

/// Deterministic show project holding chapters, discrete cues, and continuous automation lanes.
#[derive(Debug, Clone, PartialEq)]
pub struct ShowProject {
    pub name: String,
    pub rate: TimecodeRate,
    pub mode: ShowMode,
    pub snap: SnapMode,
    pub chapters: Vec<CueChapter>,
    pub cues: Vec<CueEvent>,
    pub lanes: Vec<AutomationLane>,
    pub panic_state: Option<ConsoleState>,
}

impl ShowProject {
    pub fn new(name: impl Into<String>, rate: TimecodeRate) -> Self {
        Self {
            name: name.into(),
            rate,
            mode: ShowMode::Edit,
            snap: SnapMode::Off,
            chapters: Vec::new(),
            cues: Vec::new(),
            lanes: Vec::new(),
            panic_state: None,
        }
    }

    pub const fn can_edit(&self) -> bool {
        matches!(self.mode, ShowMode::Edit)
    }

    pub fn set_mode(&mut self, mode: ShowMode) {
        self.mode = mode;
    }

    pub fn try_add_chapter(&mut self, mut chapter: CueChapter) -> Result<(), &'static str> {
        if !self.can_edit() {
            return Err("cannot edit chapters while ShowMode::Show is active");
        }
        chapter.start_frame = self.snap.snap_frame(chapter.start_frame, self.rate);
        self.chapters.push(chapter);
        self.chapters.sort_by_key(|c| (c.start_frame, c.id));
        Ok(())
    }

    pub fn try_add_cue(&mut self, mut cue: CueEvent) -> Result<(), &'static str> {
        if !self.can_edit() {
            return Err("cannot edit cues while ShowMode::Show is active");
        }
        cue.frame = self.snap.snap_frame(cue.frame, self.rate);
        self.cues.push(cue);
        self.cues.sort_by_key(|c| (c.frame, c.id));
        Ok(())
    }

    pub fn try_add_lane(&mut self, lane: AutomationLane) -> Result<(), &'static str> {
        if !self.can_edit() {
            return Err("cannot edit lanes while ShowMode::Show is active");
        }
        self.lanes.push(lane);
        Ok(())
    }

    pub fn try_upsert_breakpoint(
        &mut self,
        lane_id: u32,
        mut bp: AutomationBreakpoint,
    ) -> Result<(), &'static str> {
        if !self.can_edit() {
            return Err("cannot edit automation while ShowMode::Show is active");
        }
        bp.frame = self.snap.snap_frame(bp.frame, self.rate);
        let lane = self
            .lanes
            .iter_mut()
            .find(|l| l.id == lane_id)
            .ok_or("automation lane not found")?;
        lane.upsert_breakpoint(bp);
        Ok(())
    }

    /// Deterministically compute the exact [`ConsoleState`] at `timecode_frames`.
    pub fn chase_state_at(&self, timecode_frames: u64) -> ConsoleState {
        let mut state = ConsoleState::default();

        // Active chapter is the latest chapter whose start_frame <= timecode_frames.
        state.active_chapter = self
            .chapters
            .iter()
            .filter(|c| c.start_frame <= timecode_frames)
            .max_by_key(|c| (c.start_frame, c.id))
            .map(|c| c.id);

        // Apply enabled discrete cues up to `timecode_frames` in chronological order.
        let mut sorted_cues: Vec<&CueEvent> = self
            .cues
            .iter()
            .filter(|c| c.enabled && c.frame <= timecode_frames)
            .collect();
        sorted_cues.sort_by_key(|c| (c.frame, c.id));

        for cue in sorted_cues {
            match &cue.kind {
                CueKind::Scene { scene_number } => {
                    state.active_scene = Some(*scene_number);
                }
                CueKind::Mute { target, muted } => {
                    state.mutes.insert(*target, *muted);
                }
                CueKind::HpfEnable { target, enabled } => {
                    state.hpf_enabled.insert(*target, *enabled);
                }
                CueKind::Action { message, .. } => {
                    state.applied_actions.push(cue.id);
                    if let Some(msg) = message {
                        state.apply_message(msg);
                    }
                }
            }
        }

        // Apply active continuous automation lanes at `timecode_frames`.
        for lane in &self.lanes {
            if lane.muted {
                continue;
            }
            if let Some(val) = lane.evaluate_at(timecode_frames) {
                match lane.target {
                    AutomationTarget::Fader(target) => {
                        state.faders.insert(target, val);
                    }
                    AutomationTarget::SendLevel { source, dest } => {
                        state.sends.insert((source, dest), val);
                    }
                    AutomationTarget::HpfFreq(target) => {
                        state.hpf_freqs.insert(target, val);
                    }
                }
            }
        }

        state
    }

    /// Compute minimal diff MIDI events needed for `Conform Console` at `timecode_frames`.
    pub fn conform_console(
        &self,
        timecode_frames: u64,
        current: &ConsoleState,
    ) -> Vec<DliveMessage> {
        let desired = self.chase_state_at(timecode_frames);
        diff_console_state(&desired, current)
    }

    /// Step playback across `(prev_frame, curr_frame]` and emit minimal console updates
    /// (including discrete `Action` payloads fired inside the step window).
    pub fn step_playback(
        &self,
        prev_frame: u64,
        curr_frame: u64,
        current: &ConsoleState,
    ) -> Vec<DliveMessage> {
        let mut cmds = self.conform_console(curr_frame, current);
        if curr_frame > prev_frame {
            for cue in &self.cues {
                if cue.enabled
                    && cue.frame > prev_frame
                    && cue.frame <= curr_frame
                    && let CueKind::Action {
                        message: Some(msg), ..
                    } = &cue.kind
                    && !cmds.contains(msg)
                {
                    cmds.push(msg.clone());
                }
            }
        }
        cmds
    }

    /// Trigger FOH `Panic`: exits `ShowMode::Show`, disarms all lanes for immediate manual
    /// takeover, and emits minimal safe recovery messages (using `panic_state` if configured,
    /// or unmuting any currently muted targets).
    pub fn panic(&mut self, current: &ConsoleState) -> Vec<DliveMessage> {
        self.mode = ShowMode::Edit;
        for lane in &mut self.lanes {
            lane.armed = false;
        }
        if let Some(safe) = &self.panic_state {
            return diff_console_state(safe, current);
        }
        let mut recovery = Vec::new();
        for (&target, &muted) in &current.mutes {
            if muted {
                recovery.push(DliveMessage::Mute {
                    target,
                    muted: false,
                });
            }
        }
        recovery
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn show_mode_guards_edits_and_snap_mode_aligns_frames() {
        let mut proj = ShowProject::new("Arena Tour", TimecodeRate::Fps30);
        proj.snap = SnapMode::Second;

        proj.try_add_cue(CueEvent {
            id: 1,
            frame: 44, // snaps to 30
            name: "Intro".into(),
            kind: CueKind::Scene { scene_number: 1 },
            enabled: true,
        })
        .unwrap();
        assert_eq!(proj.cues[0].frame, 30);

        proj.set_mode(ShowMode::Show);
        assert!(
            proj.try_add_cue(CueEvent {
                id: 2,
                frame: 60,
                name: "Blocked".into(),
                kind: CueKind::Scene { scene_number: 2 },
                enabled: true,
            })
            .is_err()
        );
    }

    #[test]
    fn chase_interpolates_lanes_and_conform_emits_minimal_diff() {
        let mut proj = ShowProject::new("Festival", TimecodeRate::Fps30);

        proj.try_add_chapter(CueChapter {
            id: 1,
            name: "Act 1".into(),
            start_frame: 0,
            color_rgb: [255, 128, 0],
        })
        .unwrap();
        proj.try_add_chapter(CueChapter {
            id: 2,
            name: "Encore".into(),
            start_frame: 300,
            color_rgb: [0, 200, 255],
        })
        .unwrap();

        proj.try_add_cue(CueEvent {
            id: 10,
            frame: 0,
            name: "Scene 14".into(),
            kind: CueKind::Scene { scene_number: 14 },
            enabled: true,
        })
        .unwrap();
        proj.try_add_cue(CueEvent {
            id: 11,
            frame: 100,
            name: "Mute Vox".into(),
            kind: CueKind::Mute {
                target: DliveTarget::Input(12),
                muted: true,
            },
            enabled: true,
        })
        .unwrap();
        proj.try_add_cue(CueEvent {
            id: 12,
            frame: 200,
            name: "Unmute Vox".into(),
            kind: CueKind::Mute {
                target: DliveTarget::Input(12),
                muted: false,
            },
            enabled: true,
        })
        .unwrap();

        let mut fader_lane =
            AutomationLane::new(1, "CH 12 Fader", AutomationTarget::Fader(DliveTarget::Input(12)));
        fader_lane.upsert_breakpoint(AutomationBreakpoint {
            frame: 0,
            value: -10.0,
            curve: InterpolationCurve::Linear,
        });
        fader_lane.upsert_breakpoint(AutomationBreakpoint {
            frame: 100,
            value: 0.0,
            curve: InterpolationCurve::Step,
        });
        fader_lane.upsert_breakpoint(AutomationBreakpoint {
            frame: 200,
            value: -4.5,
            curve: InterpolationCurve::Linear,
        });
        proj.try_add_lane(fader_lane).unwrap();

        // Chase at frame 50 -> linear midpoint -5.0 dB, Scene 14, Chapter 1.
        let s50 = proj.chase_state_at(50);
        assert_eq!(s50.active_scene, Some(14));
        assert_eq!(s50.active_chapter, Some(1));
        assert!((s50.faders[&DliveTarget::Input(12)] - (-5.0)).abs() < 1e-5);

        // Chase at frame 150 -> Step curve holds 0.0 dB until frame 200, Mute is true.
        let s150 = proj.chase_state_at(150);
        assert!((s150.faders[&DliveTarget::Input(12)] - 0.0).abs() < 1e-5);
        assert_eq!(s150.mutes[&DliveTarget::Input(12)], true);

        // Chase at frame 300 -> Chapter 2, fader -4.5 dB, Mute false.
        let s300 = proj.chase_state_at(300);
        assert_eq!(s300.active_chapter, Some(2));
        assert!((s300.faders[&DliveTarget::Input(12)] - (-4.5)).abs() < 1e-5);
        assert_eq!(s300.mutes[&DliveTarget::Input(12)], false);

        // Conform Console when Scene 14 & Mute=false already match -> ONLY Fader diff emitted!
        let mut current = ConsoleState::default();
        current.active_scene = Some(14);
        current.mutes.insert(DliveTarget::Input(12), false);
        current.faders.insert(DliveTarget::Input(12), -10.0);

        let diff = proj.conform_console(300, &current);
        assert_eq!(
            diff,
            vec![DliveMessage::Fader {
                target: DliveTarget::Input(12),
                level_db: -4.5,
            }]
        );

        // Conforming again after applying diff produces empty minimal diff.
        for msg in &diff {
            current.apply_message(msg);
        }
        assert!(proj.conform_console(300, &current).is_empty());
    }

    #[test]
    fn panic_exits_show_mode_disarms_lanes_and_unmutes_stuck_channels() {
        let mut proj = ShowProject::new("Show", TimecodeRate::Fps25);
        proj.try_add_lane(AutomationLane::new(
            1,
            "CH 1",
            AutomationTarget::Fader(DliveTarget::Input(1)),
        ))
        .unwrap();
        proj.set_mode(ShowMode::Show);

        let mut live = ConsoleState::default();
        live.mutes.insert(DliveTarget::Input(1), true);
        live.mutes.insert(DliveTarget::Input(2), false);
        live.mutes.insert(DliveTarget::Dca(1), true);

        let msgs = proj.panic(&live);
        assert_eq!(proj.mode, ShowMode::Edit);
        assert!(!proj.lanes[0].armed);
        assert_eq!(
            msgs,
            vec![
                DliveMessage::Mute {
                    target: DliveTarget::Input(1),
                    muted: false,
                },
                DliveMessage::Mute {
                    target: DliveTarget::Dca(1),
                    muted: false,
                },
            ]
        );
    }
}
