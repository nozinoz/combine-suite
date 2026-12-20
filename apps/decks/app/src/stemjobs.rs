//! HV-081: the queue of songs waiting for their stems ("Prepare stems"), run on the user
//! interface's thread, one separation at a time in a child process (`--separate`, stems.rs).
//!
//! Reqs' rules (9 Nov 2026):
//! - the child runs at below-normal priority and never asks for the audio threads' priority;
//! - it sits in a job object that ends it with Harvesta, so a crash leaves no 3 GB orphan;
//! - stopping it is polite: `stop` on its input, it finishes the segment and exits by itself
//!   (writing nothing), and only one that does not within `STOP_WAIT` is left to the job object;
//! - no separation while any deck plays: the child is told `play` / `idle` and waits between
//!   segments; except (the user, 15 Nov 2026: "Make stems" during a set did nothing until the
//!   6th or 7th try) a song the user asked for (`Job::now`: Generate Stems, a Stem Deck's song):
//!   it starts at once, ahead of the library's songs, and goes on while decks play, on half the
//!   cores at below-normal priority, as the live stems do;
//! - its start, end and exit code go to the health log, its panics to the crash reports (HV-080).

use std::collections::VecDeque;
use std::io::{BufRead, BufReader, Write};
use std::path::PathBuf;
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{Receiver, channel};
use std::time::{Duration, Instant};

use combine_engine::stems::StemAlgorithm;
use combine_io::photon_ipc::{PhotonInstall, PhotonStreamChunk, PhotonStreamConfig, PhotonStreamSession};
use combine_io::stems_runtime::{
    BackendDetection, BarChunkSchedulerConfig, ChunkJobProgress, RollingLookaheadBarScheduler,
    StemBackendKind,
};

use crate::stems::{Mode, StemsBackend};

/// How long a stopped child gets to exit by itself (at quit, before the job object ends it).
const STOP_WAIT: Duration = Duration::from_secs(3);

/// One song waiting, by its file and the name shown, and whether the user asked for it now
/// (made while decks play) or the library-wide option queued it (made while no deck plays).
#[derive(Clone, Debug, PartialEq)]
pub struct Job {
    pub file: PathBuf,
    pub title: String,
    pub now: bool,
    /// HV-146: part of a list request (a selection, a playlist): it waits while DJ power mode is on, as the
    /// library's songs wait for the decks; a single song or a deck's request does not
    pub list: bool,
}

/// The time left of a job, from how fast it has gone lately (HV-098: the user's main comfort at
/// about 390 s a song, so it must be right): the progress samples of the last 90 s give a rate; a
/// job that has not moved far enough to tell has no estimate yet.
#[derive(Default, Clone, Debug)]
pub struct Eta {
    samples: VecDeque<(f64, f32)>,
}

impl Eta {
    /// Progress `p` (0..1) `t` seconds after the job started. Only changes are kept.
    pub fn push(&mut self, t: f64, p: f32) {
        if self.samples.back().is_some_and(|&(_, q)| q >= p) {
            return;
        }
        self.samples.push_back((t, p));
        while self.samples.front().is_some_and(|&(t0, _)| t - t0 > 90.0) && self.samples.len() > 2 {
            self.samples.pop_front();
        }
    }

    /// Seconds left at progress `p`, None until there are 10 s of movement to go by.
    pub fn secs_left(&self, p: f32) -> Option<f64> {
        let (&(t0, p0), &(t1, p1)) = (self.samples.front()?, self.samples.back()?);
        if t1 - t0 < 10.0 || p1 <= p0 {
            return None;
        }
        let rate = (p1 - p0) as f64 / (t1 - t0);
        Some(((1.0 - p.max(p1)) as f64 / rate).max(0.0))
    }
}

/// What the user interface shows of a separation that runs now.
#[derive(Clone, Debug, PartialEq)]
pub struct RunInfo {
    pub file: PathBuf,
    pub title: String,
    /// 0..1.
    pub progress: f32,
    /// Seconds left, when it can be told (not while paused).
    pub eta_secs: Option<f64>,
    pub paused: bool,
    /// The user asked for it (it goes on while decks play), against library work.
    pub now: bool,
}

/// Where a song's stems stand (HV-098), for the deck and the track list.
#[derive(Clone, Debug, PartialEq)]
pub enum StemStatus {
    /// Nothing is happening and there are no stems.
    None,
    /// The stems are in the store.
    Ready,
    /// Waiting its turn: 1 is next.
    Queued { position: usize },
    /// Being made now: share done (0..1), seconds left when it can be told, paused (a library song
    /// while a deck plays).
    Running { pct: f32, eta_secs: Option<f64>, paused: bool },
}

impl StemStatus {
    /// "preparing stems 42 %, about 3:45 left", "waiting for stems (2nd)", "stems ready"; None when there is nothing to say.
    pub fn words(&self) -> Option<String> {
        match self {
            StemStatus::None => None,
            StemStatus::Ready => Some("stems ready".into()),
            StemStatus::Queued { position } => Some(format!("waiting for stems ({})", ordinal(*position))),
            StemStatus::Running { pct, eta_secs, paused } => {
                let base = format!("preparing stems {:.0} %", pct * 100.0);
                Some(match (paused, eta_secs) {
                    (true, _) => format!("{base}, paused while a deck plays"),
                    (false, Some(s)) => format!("{base}, {}", eta_words(*s)),
                    (false, None) => base,
                })
            }
        }
    }
}

fn ordinal(n: usize) -> String {
    match n {
        1 => "next".into(),
        2 => "2nd".into(),
        3 => "3rd".into(),
        n => format!("{n}th"),
    }
}

/// The words for a time left: "about 4:30 left", "less than a minute left".
pub fn eta_words(secs: f64) -> String {
    if secs < 45.0 {
        "less than a minute left".into()
    } else {
        let s = (secs / 15.0).round() as u64 * 15;
        format!("about {}:{:02} left", s / 60, s % 60)
    }
}

struct Running {
    job: Job,
    child: Child,
    input: ChildStdin,
    lines: Receiver<String>,
    started: Instant,
    progress: f32,
    paused: bool,
    told_play: Option<bool>,
    /// The child was told to pace itself (three or more Stem Decks play with key lock).
    told_slow: bool,
    /// HV-178: what the child was last told about the decks (`deck on` / `deck off`)
    told_deck: Option<String>,
    eta: Eta,
    /// When the processors' clocks were last logged.
    clock_at: Instant,
}

/// The queue and the separation running now.
pub struct StemJobs {
    queue: VecDeque<Job>,
    running: Option<Running>,
    /// Songs whose stems were made since the user interface last asked (`take_done`).
    done: Vec<PathBuf>,
    /// The last failure, for the status line (`take_error`).
    pub last_error: Option<String>,
    /// A library song's separation was stopped to let a song the user asked for go first; it is
    /// queued again, not left out.
    preempted: bool,
    /// Live stems are being made now (the status line says why a song waits).
    wait_live: bool,
    /// HV-084: songs the library-wide option leaves alone this session: a separation that failed,
    /// and songs whose stems the user removed.
    pub skip: std::collections::HashSet<PathBuf>,
    /// HV-084 phase C: stems are made compact (masks; Preferences > Loading).
    pub compact: bool,
    /// HV-173: songs made by the library-wide option (not asked for by the user) are compact too
    /// (Preferences > Analyze); the user's own requests follow `compact`.
    pub library_compact: bool,
    /// HV-222: "Eco stems (fewer threads)": every separation child is told `--eco` (at most 4 threads).
    pub eco: bool,
    /// HV-173: songs whose compact stems are being redone as 16-bit FLAC (waiting or running). They are
    /// library-kind jobs: never `now`, so they wait for every deck and pause while one plays.
    upgrades: std::collections::HashSet<PathBuf>,
    /// Preferred stem separation backend (`Auto | Photon | HtDemucsOnnx`).
    pub backend: StemsBackend,
    /// Preferred stem separation algorithm (`Music4Stems | Music4Ultra | HtDemucs4`).
    pub algorithm: StemAlgorithm,
    /// HV-139 (hold): since when the queue's front waits for the processor to cool, and the user's "Start now" for it.
    hold_since: Option<Instant>,
    hold_override: bool,
    hold_timed_out: bool,
    #[cfg(windows)]
    job_object: Option<JobObject>,
}

/// The longest a job waits for the processor to cool; then it starts (the child paces itself).
pub const HOLD_MAX: Duration = Duration::from_secs(120);

impl Default for StemJobs {
    fn default() -> Self {
        Self {
            queue: VecDeque::new(),
            running: None,
            done: Vec::new(),
            last_error: None,
            preempted: false,
            wait_live: false,
            skip: std::collections::HashSet::new(),
            compact: false,
            library_compact: false,
            eco: false,
            upgrades: std::collections::HashSet::new(),
            backend: StemsBackend::default(),
            algorithm: StemAlgorithm::Music4Stems,
            hold_since: None,
            hold_override: false,
            hold_timed_out: false,
            #[cfg(windows)]
            job_object: None,
        }
    }
}

impl StemJobs {
    /// Wave 2: build a bar-aligned rolling lookahead scheduler around a deck's track length & BPM.
    pub fn plan_lookahead_for_track(
        sample_rate: u32,
        bpm: f64,
        total_frames: usize,
        max_chunk_frames: usize,
    ) -> RollingLookaheadBarScheduler {
        RollingLookaheadBarScheduler::new(BarChunkSchedulerConfig::new(
            sample_rate,
            bpm,
            total_frames,
            max_chunk_frames,
        ))
    }

    /// Wave 2: run up to `max_chunks` lookahead bar-chunk separations via `PhotonStreamSession::connect_or_loopback`.
    pub fn advance_lookahead_with_photon(
        scheduler: &mut RollingLookaheadBarScheduler,
        algorithm: StemAlgorithm,
        sample_rate: u32,
        track_key: &str,
        interleaved: &[f32],
        playhead_frame: usize,
        max_chunks: usize,
        cancel: &std::sync::atomic::AtomicBool,
        on_progress: impl FnMut(ChunkJobProgress),
    ) -> Result<Vec<PhotonStreamChunk>, String> {
        let install = PhotonInstall::discover();
        let cfg = PhotonStreamConfig::new(algorithm, sample_rate, 2).with_collapse_to_four(true);
        let mut session = PhotonStreamSession::connect_or_loopback(
            install.as_ref(),
            cfg,
            Duration::from_millis(250),
        )?;
        scheduler.advance_lookahead(
            &mut session,
            None,
            track_key,
            interleaved,
            2,
            playhead_frame,
            max_chunks,
            cancel,
            on_progress,
        )
    }

    /// HV-139 (hold): may the front job start now? `held`: the heat guard says wait (and a job is waiting). Logs the start and the end of a wait.
    pub(crate) fn hold_gate(&mut self, held: bool, now: Instant) -> bool {
        if !held {
            if let Some(t) = self.hold_since.take() {
                crate::health::event("heat_hold", &format!("end: cooled down after {:.0} s", now.saturating_duration_since(t).as_secs_f64()));
            }
            self.hold_override = false;
            self.hold_timed_out = false;
            return true;
        }
        let since = *self.hold_since.get_or_insert_with(|| {
            crate::health::event("heat_hold", "start: a separation waits for the processor to cool");
            now
        });
        if self.hold_override {
            return true;
        }
        if now.saturating_duration_since(since) >= HOLD_MAX {
            if !self.hold_timed_out {
                self.hold_timed_out = true;
                crate::health::event("heat_hold", "timeout: waited 120 s, the separation starts anyway");
            }
            return true;
        }
        false
    }

    /// The user's "Start now": the waiting job starts whatever the temperature.
    pub fn override_hold(&mut self) {
        if self.hold_since.is_some() {
            self.hold_override = true;
            crate::health::event("heat_hold", "override: the user started the waiting separation");
        }
    }

    /// Waiting for the processor to cool: the status text (with the click to start now), None when nothing waits.
    pub fn hold_text(&self) -> Option<String> {
        if self.hold_since.is_none() || self.running.is_some() || self.hold_override {
            return None;
        }
        let t = crate::heatguard::hold_temp().map_or(String::new(), |t| format!(" ({t} C)"));
        Some(format!("Waiting for the processor to cool{t} - Start now"))
    }

    /// HV-173: queue songs whose compact stems are to be redone as 16-bit FLAC. Never `now` and never a list
    /// request: an upgrade never runs while a deck plays (the child is told `play` and waits between segments), and
    /// a song the user asks for goes ahead of it. A song already waiting or running is left as it is.
    pub fn enqueue_upgrade(&mut self, jobs: impl IntoIterator<Item = Job>) {
        for mut j in jobs {
            if self.running.as_ref().is_some_and(|r| r.job.file == j.file) || self.queue.iter().any(|q| q.file == j.file) {
                continue;
            }
            j.now = false;
            j.list = false;
            self.upgrades.insert(j.file.clone());
            self.queue.push_back(j);
        }
    }

    /// HV-173: is this song's job an upgrade (waiting or running)?
    pub fn is_upgrade(&self, file: &std::path::Path) -> bool {
        self.upgrades.contains(file)
    }

    /// HV-173 / HV-171 (F): the flags the child gets for a job, as ARGUMENTS (the environment is never used): half the
    /// cores for a song the user asked for; compact for the user's requests by the global choice, for the library's songs
    /// by the library choice; an upgrade always makes 16-bit FLAC and says so.
    pub fn child_flags(&self, job: &Job) -> Vec<&'static str> {
        let up = self.upgrades.contains(&job.file);
        let compact = if up { false } else if job.now { self.compact } else { self.library_compact };
        let mut v = Vec::new();
        if job.now {
            v.push(crate::stems::ARG_SHARE_HALF);
        }
        if compact {
            v.push(crate::stems::ARG_COMPACT);
        }
        if up {
            v.push(crate::stems::ARG_UPGRADE);
        }
        if self.eco {
            v.push(crate::stems::ARG_ECO);
        }
        v
    }

    /// The command that starts the ONNX child for `job` (not yet spawned): its arguments carry everything it needs.
    fn command(&self, exe: PathBuf, job: &Job, mode: Mode, models: PathBuf, store: PathBuf) -> Command {
        let mut cmd = Command::new(exe);
        cmd.arg("--separate").arg(&job.file).arg(mode.name()).arg(models).arg(store).args(self.child_flags(job)).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null());
        cmd
    }

    /// The command that starts the Photon child (`--separate-photon`) for `job`.
    fn photon_command(&self, exe: PathBuf, job: &Job, mode: Mode, algorithm: StemAlgorithm, store: PathBuf) -> Command {
        let mut cmd = Command::new(exe);
        cmd.arg("--separate-photon")
            .arg(&job.file)
            .arg(mode.name())
            .arg(crate::stems::algorithm_key(algorithm))
            .arg(store)
            .args(self.child_flags(job))
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        cmd
    }

    /// Queue songs; one already waiting or running is not queued again. A song the user asked for
    /// (`now`) goes ahead of the library's songs (and a library song waiting is made a `now` one).
    pub fn enqueue(&mut self, jobs: impl IntoIterator<Item = Job>) {
        for j in jobs {
            if let Some(r) = self.running.as_mut().filter(|r| r.job.file == j.file) {
                r.job.now |= j.now;
                continue;
            }
            if let Some(i) = self.queue.iter().position(|q| q.file == j.file) {
                if j.now && !self.queue[i].now {
                    self.queue.remove(i);
                } else {
                    continue;
                }
            }
            if j.now {
                // HV-173: a song the user asks for is made as asked (the compact stems it has are good as they are)
                self.upgrades.remove(&j.file);
                // after the other songs the user asked for, before the library's
                let at = self.queue.iter().position(|q| !q.now).unwrap_or(self.queue.len());
                self.skip.remove(&j.file);
                self.queue.insert(at, j);
            } else {
                self.queue.push_back(j);
            }
        }
    }

    /// HV-146: while DJ power mode is on the songs of a list request wait; a single song or a deck's request
    /// (also `now`) goes ahead of them.
    fn dj_reorder(&mut self, dj_on: bool) {
        if dj_on && self.queue.front().is_some_and(|j| j.now && j.list) {
            if let Some(i) = self.queue.iter().position(|j| j.now && !j.list) {
                if let Some(j) = self.queue.remove(i) {
                    self.queue.push_front(j);
                }
            }
        }
    }

    /// HV-146: a list request's song does not start at all while DJ power mode is on.
    fn front_may_start_in_dj(&self, dj_on: bool) -> bool {
        !(dj_on && self.queue.front().is_some_and(|j| j.list))
    }

    /// Discover available stem backends (`Photon`, `DecksCli`, `OpenVinoOrt`) in priority order.
    pub fn detect_stem_backends() -> BackendDetection {
        let exe = std::env::current_exe().ok();
        let models = crate::stems::models_dir();
        combine_io::stems_runtime::detect_backends(exe.as_deref(), Some(&models))
    }

    /// Preferred stem runtime backend installed on this machine, if any.
    pub fn preferred_stem_backend() -> Option<StemBackendKind> {
        Self::detect_stem_backends().preferred_backend()
    }

    /// Map a DECKS separation `Mode` to the corresponding shared `StemAlgorithm`.
    pub fn algorithm_for_mode(mode: Mode) -> StemAlgorithm {
        match mode {
            Mode::Standard => StemAlgorithm::Music4Stems,
            Mode::VocalModel => StemAlgorithm::Music4Ultra,
        }
    }

    /// Resolved worker dispatch target for the configured backend preference, algorithm, and
    /// detected runtimes (falling back cleanly to ONNX `--separate` when Photon is absent or
    /// disabled).
    pub fn resolve_dispatch(&self, detected: &BackendDetection) -> DispatchTarget {
        resolve_dispatch(self.backend, self.algorithm, detected)
    }

    /// The last failure, once (the user interface shows it).
    pub fn take_error(&mut self) -> Option<String> {
        self.last_error.take()
    }

    /// The song being made now, if any.
    pub fn running_file(&self) -> Option<&PathBuf> {
        self.running.as_ref().map(|r| &r.job.file)
    }

    /// Every song waiting for stems, in order: the one running now first, then the queue.
    pub fn files(&self) -> Vec<PathBuf> {
        self.running.iter().map(|r| r.job.file.clone()).chain(self.queue.iter().map(|q| q.file.clone())).collect()
    }

    /// The separation running now: its progress and time left.
    pub fn running_info(&self) -> Option<RunInfo> {
        let r = self.running.as_ref()?;
        Some(RunInfo { file: r.job.file.clone(), title: r.job.title.clone(), progress: r.progress, eta_secs: if r.paused { None } else { r.eta.secs_left(r.progress) }, paused: r.paused, now: r.job.now })
    }

    /// Where a song waits: 1 for the next one to start (the one running now is not counted).
    pub fn position(&self, file: &std::path::Path) -> Option<usize> {
        self.queue.iter().position(|q| q.file == file).map(|i| i + 1)
    }

    /// A pass made elsewhere (a live pass that went on in the background) finished its stems.
    pub fn mark_done(&mut self, file: PathBuf) {
        self.done.push(file);
    }

    pub fn queued(&self) -> usize {
        self.queue.len()
    }

    pub fn busy(&self) -> bool {
        self.running.is_some() || !self.queue.is_empty()
    }

    /// A song the user asked for is being made or waits: the library's backlog does not count.
    pub fn user_busy(&self) -> bool {
        self.running.as_ref().is_some_and(|r| r.job.now) || self.queue.iter().any(|q| q.now)
    }

    /// A library song being made gives way (a deck's live stems start): it stops politely and is
    /// queued again.
    pub fn preempt_library(&mut self) {
        if self.preempted {
            return;
        }
        if let Some(r) = self.running.as_mut().filter(|r| !r.job.now) {
            let _ = writeln!(r.input, "stop");
            let _ = r.input.flush();
            self.preempted = true;
        }
    }

    /// Songs whose stems are ready since the last call.
    pub fn take_done(&mut self) -> Vec<PathBuf> {
        std::mem::take(&mut self.done)
    }

    /// The status line's words, None when nothing is queued or running.
    pub fn status(&self) -> Option<String> {
        let r = self.running.as_ref()?;
        let more = if self.queue.is_empty() { String::new() } else { format!(", {} more waiting", self.queue.len()) };
        Some(if r.paused {
            format!("Stems: {} paused while a deck plays ({:.0} %){more}", r.job.title, r.progress * 100.0)
        } else if self.wait_live {
            format!("Stems: {} waits for a deck's stems to finish ({:.0} %){more}", r.job.title, r.progress * 100.0)
        } else {
            // HV-098: with the time left once it can be told
            match r.eta.secs_left(r.progress) {
                Some(s) => format!("Stems: preparing {} ({:.0} %, {}){more}", r.job.title, r.progress * 100.0, eta_words(s)),
                None => format!("Stems: preparing {} ({:.0} %){more}", r.job.title, r.progress * 100.0),
            }
        })
    }

    /// Once per user interface frame: start the next separation when none runs, tell the child
    /// whether a deck plays, and take in what it says. `live_busy`: a deck's live stems are being
    /// made (one separation at a time: nothing starts, a library song waits).
    /// `heavy`: three or more Stem Decks play with key lock; a song the user asked for is then made on
    /// one thread (the child paces itself), and the library's songs wait for the decks as before.
    pub fn step(&mut self, mode: Mode, any_playing: bool, live_busy: bool, heavy: bool, dj_on: bool) {
        self.wait_live = live_busy;
        self.dj_reorder(dj_on);
        // a song the user asked for waits for no library song paused by the decks: that one stops
        // (politely) and is queued again
        let front_now = self.queue.front().is_some_and(|j| j.now && !(j.list && dj_on));
        if front_now && !self.preempted {
            if let Some(r) = self.running.as_mut().filter(|r| !r.job.now && (any_playing || live_busy)) {
                let _ = writeln!(r.input, "stop");
                let _ = r.input.flush();
                self.preempted = true;
            }
        }
        // the pause rule: no library song starts while a deck plays (a child would read the song
        // and load a model before its first pause); one already running waits between segments.
        // A song the user asked for starts at once, unless live stems are being made
        // heat guard level 4: the background queue starts nothing (a song the user asked for is theirs to decide; a deck's own live separation is not here at all)
        let waiting = !self.queue.is_empty() && self.running.is_none();
        let held = waiting && crate::heatguard::hold_heavy();
        let hold_ok = self.hold_gate(held, Instant::now());
        let heat_ok = if held { hold_ok } else { heat_allows(front_now) };
        let may_start = may_start(front_now, any_playing, live_busy, heat_ok) && self.front_may_start_in_dj(dj_on) && heat_ok;
        if self.running.is_none() && may_start {
            if let Some(job) = self.queue.pop_front() {
                match self.start(&job, mode) {
                    Ok(r) => self.running = Some(r),
                    Err(e) => {
                        crate::health::event("stems_job", &format!("{}: could not start the separation: {e}", job.title));
                        self.last_error = Some(format!("{}: {e}", job.title));
                    }
                }
            }
        }
        let Some(r) = self.running.as_mut() else { return };
        // a song the user asked for goes on while decks play; a library one waits for them (and for
        // live stems being made)
        let hold = child_hold(r.job.list, r.job.now, dj_on, any_playing, live_busy, crate::heatguard::slope_pause());
        if r.told_play != Some(hold) {
            let _ = writeln!(r.input, "{}", if hold { "play" } else { "idle" });
            let _ = r.input.flush();
            r.told_play = Some(hold);
        }
        // the processors' clocks every 30 s of a separation (HV-084 bench: is it held back by heat or a
        // power limit?), where Windows gives them without a driver
        if r.clock_at.elapsed() >= Duration::from_secs(30) {
            r.clock_at = Instant::now();
            if let Some((cur, lim, max)) = crate::sys::cpu_clocks_mhz() {
                crate::health::event("stems_clock", &format!("{}: {:.2} GHz now on average, {:.2} GHz allowed, {:.2} GHz at most; {:.0} % done", r.job.title, cur as f64 / 1000.0, lim as f64 / 1000.0, max as f64 / 1000.0, r.progress * 100.0));
            }
        }
        // HV-178: the child learns whether a deck plays (a job the user asked for goes on while decks play, and is told
        // `idle` for that; this is the other fact), so its store step can keep off the audio processors
        let mask = if any_playing { crate::sys::non_audio_cpus_now() } else { None };
        if let Some(msg) = deck_message(any_playing, mask, r.told_deck.as_deref()) {
            let _ = writeln!(r.input, "{msg}");
            let _ = r.input.flush();
            r.told_deck = Some(msg);
        }
        // a song the user asked for is made at half duty from its first segment while any deck plays (it heats the processor), and at once
        // when three Stem Decks play with key lock
        if let Some(line) = slow_line(r.job.now, heavy, any_playing, r.told_slow) {
            let _ = writeln!(r.input, "{line}");
            let _ = r.input.flush();
            r.told_slow = line == "slow";
            crate::health::event("stems_job", &format!("{}: the separation is told {line} ({})", r.job.title, if heavy { "three Stem Decks play" } else if any_playing { "a deck plays" } else { "no deck plays" }));
        }
        let mut finished = None;
        while let Ok(line) = r.lines.try_recv() {
            if let Some(p) = line.strip_prefix("progress ") {
                r.progress = p.trim().parse().unwrap_or(r.progress);
                r.eta.push(r.started.elapsed().as_secs_f64(), r.progress);
            } else if let Some(rt) = line.strip_prefix("runtime ") {
                crate::health::event("stems_runtime", &format!("{}: {rt}", r.job.title));
            } else if let Some(s) = line.strip_prefix("settings ") {
                crate::health::event("stems_settings", &format!("{}: {s}", r.job.title));
            } else if line == "paused" {
                r.paused = true;
            } else if line == "resumed" {
                r.paused = false;
            } else if let Some(dir) = line.strip_prefix("done ") {
                finished = Some(Ok(dir.to_string()));
            } else if let Some(e) = line.strip_prefix("error ") {
                finished = Some(Err(e.to_string()));
            } else if line == "cancelled" {
                finished = Some(Err("cancelled".into()));
            }
        }
        let exited = matches!(r.child.try_wait(), Ok(Some(_)));
        if finished.is_none() && !exited {
            return;
        }
        let Some(mut r) = self.running.take() else { return };
        let code = r.child.wait().ok().and_then(|s| s.code());
        let took = r.started.elapsed().as_secs_f64();
        // HV-173: an upgrade stopped for a deck's live stems is queued again below and stays an upgrade
        if !(matches!(&finished, Some(Err(e)) if e == "cancelled") && self.preempted) {
            self.upgrades.remove(&r.job.file);
        }
        let how = match &finished {
            Some(Ok(dir)) => {
                self.done.push(r.job.file.clone());
                format!("done in {took:.0} s ({dir})")
            }
            Some(Err(e)) if e == "cancelled" && std::mem::take(&mut self.preempted) => {
                // stopped for a song the user asked for: made later, not left out
                let mut job = r.job.clone();
                job.now = false;
                self.queue.push_back(job);
                format!("stopped after {took:.0} s for a song asked for now; queued again")
            }
            Some(Err(e)) => {
                self.skip.insert(r.job.file.clone());
                if e != "cancelled" {
                    self.last_error = Some(format!("{}: {e}", r.job.title));
                }
                format!("ended after {took:.0} s: {e}")
            }
            None => {
                self.skip.insert(r.job.file.clone());
                self.last_error = Some(format!("{}: the separation ended without a word", r.job.title));
                format!("ended after {took:.0} s without a word (a crash? see the crash reports)")
            }
        };
        crate::health::event("stems_job", &format!("{}: {how}; exit code {}", r.job.title, code.map_or("none".into(), |c| c.to_string())));
    }

    /// Stop the running separation and empty the queue (the child writes nothing and exits).
    pub fn cancel_all(&mut self) {
        self.queue.clear();
        let running = self.running.as_ref().map(|r| r.job.file.clone());
        self.upgrades.retain(|f| running.as_ref() == Some(f));
        if let Some(r) = self.running.as_mut() {
            let _ = writeln!(r.input, "stop");
            let _ = r.input.flush();
        }
    }

    /// The app is closing: stop the child politely and give it `STOP_WAIT` to go; one that
    /// does not is ended with the job object when the app's handle to it closes.
    pub fn shutdown(&mut self) {
        self.cancel_all();
        if let Some(mut r) = self.running.take() {
            let t0 = Instant::now();
            while t0.elapsed() < STOP_WAIT {
                if matches!(r.child.try_wait(), Ok(Some(_))) {
                    break;
                }
                std::thread::sleep(Duration::from_millis(50));
            }
            let code = r.child.try_wait().ok().flatten().and_then(|s| s.code());
            crate::health::event("stems_job", &format!("{}: stopped as the app closes; exit code {}", r.job.title, code.map_or("none yet (the job object ends it)".into(), |c| c.to_string())));
        }
    }

    fn start(&mut self, job: &Job, mode: Mode) -> Result<Running, String> {
        let exe = std::env::current_exe().map_err(|e| e.to_string())?;
        // the tests run in a test binary: HARVESTA_STEMS_EXE names the app to start instead
        #[cfg(test)]
        let exe = std::env::var_os("HARVESTA_STEMS_EXE").map(PathBuf::from).unwrap_or(exe);
        let store = crate::stems::cache_dir();
        let _ = std::fs::create_dir_all(&store);
        let detected = Self::detect_stem_backends();
        let target = self.resolve_dispatch(&detected);
        // a song the user asked for runs while decks play: half the cores, as the live stems (the flags are arguments)
        let (mut cmd, backend_tag) = match target {
            DispatchTarget::Photon(algo) => (
                self.photon_command(exe, job, mode, algo, store.clone()),
                format!("photon/{}", crate::stems::algorithm_key(algo)),
            ),
            DispatchTarget::Onnx => (
                self.command(exe, job, mode, crate::stems::models_dir(), store.clone()),
                format!("onnx/{}", mode.name()),
            ),
        };
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            const BELOW_NORMAL_PRIORITY_CLASS: u32 = 0x0000_4000;
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            cmd.creation_flags(BELOW_NORMAL_PRIORITY_CLASS | CREATE_NO_WINDOW);
        }
        let mut child = cmd.spawn().map_err(|e| e.to_string())?;
        #[cfg(windows)]
        {
            if self.job_object.is_none() {
                self.job_object = JobObject::new();
            }
            match &self.job_object {
                Some(j) if j.assign(&child) => {}
                _ => {
                    // not in a job object, it could outlive a crash of the app: not started
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err("the separation could not be tied to DECKS (job object)".into());
                }
            }
        }
        let input = child.stdin.take().ok_or("no input to the child")?;
        let out = child.stdout.take().ok_or("no output from the child")?;
        let (tx, lines) = channel();
        std::thread::Builder::new()
            .name("stems child".into())
            .spawn(move || {
                for l in BufReader::new(out).lines() {
                    let Ok(l) = l else { break };
                    if tx.send(l).is_err() {
                        break;
                    }
                }
            })
            .map_err(|e| e.to_string())?;
        crate::health::event("stems_job", &format!("{}: separation started ({backend_tag}, pid {})", job.title, child.id()));
        Ok(Running { job: job.clone(), child, input, lines, started: Instant::now(), progress: 0.0, paused: false, told_play: None, told_slow: false, told_deck: None, eta: Eta::default(), clock_at: Instant::now() })
    }
}

/// Resolved worker dispatch target for a separation job.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum DispatchTarget {
    Photon(StemAlgorithm),
    Onnx,
}

/// Resolve whether a separation job dispatches to Photon (`--separate-photon`) or ONNX (`--separate`),
/// falling back cleanly to ONNX when Photon is absent/disabled or an ONNX-only algorithm is requested under Auto.
pub fn resolve_dispatch(
    pref_backend: StemsBackend,
    pref_algorithm: StemAlgorithm,
    detected: &BackendDetection,
) -> DispatchTarget {
    match pref_backend {
        StemsBackend::HtDemucsOnnx => DispatchTarget::Onnx,
        StemsBackend::Photon => {
            if detected.has_photon() {
                let algo = if pref_algorithm.photon_id().is_some() {
                    pref_algorithm
                } else {
                    StemAlgorithm::Music4Stems
                };
                DispatchTarget::Photon(algo)
            } else {
                DispatchTarget::Onnx
            }
        }
        StemsBackend::Auto => {
            if detected.has_photon() && pref_algorithm.photon_id().is_some() {
                DispatchTarget::Photon(pref_algorithm)
            } else {
                DispatchTarget::Onnx
            }
        }
    }
}

/// HV-178: the line to tell the child about the decks, when it was last told something else (or nothing):
/// `deck on <hex mask>` (a deck plays; the processors the audio does not use), `deck on` (no mask known) or `deck off`.
pub fn deck_message(any_playing: bool, mask: Option<usize>, told: Option<&str>) -> Option<String> {
    let msg = match (any_playing, mask) {
        (false, _) => "deck off".to_string(),
        (true, Some(m)) => format!("deck on 0x{m:x}"),
        (true, None) => "deck on".to_string(),
    };
    (told != Some(msg.as_str())).then_some(msg)
}

/// HV-139 (slope): is the child to wait between segments (`play`) rather than run (`idle`)? The old rule, or a fast temperature rise (any job; a
/// deck's own live separation is another process and never asks).
pub fn child_hold(list: bool, now: bool, dj_on: bool, any_playing: bool, live_busy: bool, slope_pause: bool) -> bool {
    if slope_pause {
        return true;
    }
    if list && dj_on { true } else if now { false } else { any_playing || live_busy }
}

/// HV-139 (slope2): the line to tell the child ("slow" or "full") when the mode changes, None when it is told already.
pub fn slow_line(now: bool, heavy: bool, any_playing: bool, told_slow: bool) -> Option<&'static str> {
    let want = want_slow(now, heavy, any_playing);
    (now && told_slow != want).then_some(if want { "slow" } else { "full" })
}

/// HV-139 (slope): the user's song runs at half duty while a deck plays, or when the decks are heavy.
pub fn want_slow(now: bool, heavy: bool, any_playing: bool) -> bool {
    now && (heavy || any_playing)
}

/// Heat guard level 4: the background queue starts nothing; a song the user asked for is not background.
pub fn heat_allows(front_now: bool) -> bool {
    front_now || !crate::heatguard::is_shed(crate::heatguard::Shed::StemSeparation)
}

/// May the next separation start: never while a deck's live stems are being made (one at a
/// time); a song the user asked for at once; a library song only while no deck plays.
pub fn may_start(front_now: bool, any_playing: bool, live_busy: bool, heat_ok: bool) -> bool {
    heat_ok && !live_busy && (front_now || !any_playing)
}

/// A Windows job object that ends its processes when Harvesta's handle to it closes (the app
/// quits or crashes).
#[cfg(windows)]
pub(crate) struct JobObject(windows_sys::Win32::Foundation::HANDLE);

#[cfg(windows)]
impl JobObject {
    pub(crate) fn new() -> Option<JobObject> {
        use windows_sys::Win32::System::JobObjects::{CreateJobObjectW, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE, JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JobObjectExtendedLimitInformation, SetInformationJobObject};
        // SAFETY: plain Win32 calls on a job object made here; the struct is zeroed and only its
        // limit flags are set, then passed with its size
        unsafe {
            let h = CreateJobObjectW(std::ptr::null(), std::ptr::null());
            if h.is_null() {
                return None;
            }
            let mut info: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = std::mem::zeroed();
            info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
            let ok = SetInformationJobObject(h, JobObjectExtendedLimitInformation, &info as *const _ as *const _, std::mem::size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32);
            if ok == 0 {
                windows_sys::Win32::Foundation::CloseHandle(h);
                return None;
            }
            Some(JobObject(h))
        }
    }

    pub(crate) fn assign(&self, child: &Child) -> bool {
        use std::os::windows::io::AsRawHandle;
        // SAFETY: the child's process handle is valid while `child` lives
        unsafe { windows_sys::Win32::System::JobObjects::AssignProcessToJobObject(self.0, child.as_raw_handle() as _) != 0 }
    }
}

#[cfg(windows)]
impl Drop for JobObject {
    fn drop(&mut self) {
        // SAFETY: the handle was made by CreateJobObjectW and is closed once
        unsafe {
            windows_sys::Win32::Foundation::CloseHandle(self.0);
        }
    }
}

// SAFETY: the handle is only used from the user interface's thread, where StemJobs lives
#[cfg(windows)]
unsafe impl Send for JobObject {}

#[cfg(test)]
mod tests {
    use super::*;

    /// HV-146 / HV-112: the songs of a list request show in the Preparation list (it is fed from `files()`), the
    /// one running first, then the queue in order.
    #[test]
    fn the_songs_of_a_list_request_are_listed_for_the_preparation_list() {
        let job = |f: &str| Job { file: PathBuf::from(f), title: f.into(), now: true, list: true };
        let mut jobs = StemJobs::default();
        jobs.enqueue([job("a.mp3"), job("b.mp3"), job("c.mp3")]);
        let files: Vec<String> = jobs.files().iter().map(|p| p.to_str().unwrap().to_string()).collect();
        assert_eq!(files, ["a.mp3", "b.mp3", "c.mp3"]);
        assert_eq!(jobs.position(std::path::Path::new("b.mp3")), Some(2));
    }

    #[test]
    fn a_list_request_waits_for_dj_power_mode_but_a_single_song_goes_ahead_of_it() {
        let job = |f: &str, now: bool, list: bool| Job { file: PathBuf::from(f), title: f.into(), now, list };
        let mut jobs = StemJobs::default();
        jobs.enqueue([job("list1.mp3", true, true), job("list2.mp3", true, true)]);
        jobs.enqueue([job("single.mp3", true, false)]);
        // DJ power mode off: the order is the order of asking (the user's songs first, then the library's)
        jobs.dj_reorder(false);
        assert_eq!(jobs.queue.front().map(|j| j.file.to_str().unwrap()), Some("list1.mp3"));
        assert!(jobs.front_may_start_in_dj(false));
        // DJ power mode on: the single song moves to the front and may start; the list waits behind it
        jobs.dj_reorder(true);
        assert_eq!(jobs.queue.front().map(|j| j.file.to_str().unwrap()), Some("single.mp3"));
        assert!(jobs.front_may_start_in_dj(true));
        jobs.queue.pop_front();
        // only list songs left: nothing starts while DJ power mode is on, and it goes on when it is off
        assert!(!jobs.front_may_start_in_dj(true));
        assert!(jobs.front_may_start_in_dj(false));
        // a library song (not a list) is not held by DJ power mode itself (it waits for the decks, as before)
        let mut lib = StemJobs::default();
        lib.enqueue([job("lib.mp3", false, false)]);
        assert!(lib.front_may_start_in_dj(true));
    }

    /// HV-173: an upgrade is a library-kind job: it never starts while a deck plays, always makes 16-bit FLAC
    /// (whatever the compact choices), a song the user asks for goes ahead of it and cancels its upgrade, and the
    /// library's songs follow the library's compact choice.
    #[test]
    fn an_upgrade_waits_for_the_decks_makes_flac_and_gives_way_to_the_user() {
        let job = |f: &str, now: bool| Job { file: PathBuf::from(f), title: f.into(), now, list: false };
        let mut jobs = StemJobs { compact: true, library_compact: true, ..Default::default() };
        // even when asked for as `now` or a list, an upgrade is made a plain library job
        jobs.enqueue_upgrade([Job { file: PathBuf::from("up.mp3"), title: "up".into(), now: true, list: true }]);
        assert!(!jobs.queue[0].now && !jobs.queue[0].list);
        assert!(jobs.is_upgrade(std::path::Path::new("up.mp3")));
        // not twice
        jobs.enqueue_upgrade([job("up.mp3", false)]);
        assert_eq!(jobs.queued(), 1);
        // a deck plays: nothing starts
        for _ in 0..3 {
            jobs.step(Mode::Standard, true, false, false, false);
        }
        assert!(jobs.running.is_none() && jobs.queued() == 1, "no upgrade starts while a deck plays");
        // its child makes FLAC and is told it is an upgrade, though both compact choices are on (as arguments)
        let flags = jobs.child_flags(&jobs.queue[0].clone());
        assert!(!flags.contains(&crate::stems::ARG_COMPACT) && flags.contains(&crate::stems::ARG_UPGRADE) && !flags.contains(&crate::stems::ARG_SHARE_HALF), "{flags:?}");
        // the library's own songs follow the library choice; the user's requests the global one
        let (lib, asked) = (job("lib.mp3", false), job("asked.mp3", true));
        assert!(jobs.child_flags(&lib).contains(&crate::stems::ARG_COMPACT));
        jobs.library_compact = false;
        assert!(!jobs.child_flags(&lib).contains(&crate::stems::ARG_COMPACT));
        assert!(jobs.child_flags(&asked).contains(&crate::stems::ARG_COMPACT) && jobs.child_flags(&asked).contains(&crate::stems::ARG_SHARE_HALF), "the user's request follows the global format and takes half the cores");
        assert!(!jobs.child_flags(&lib).contains(&crate::stems::ARG_UPGRADE));
        // HV-222: Eco stems tells every child `--eco`; off (the default) it does not
        assert!(!jobs.child_flags(&asked).contains(&crate::stems::ARG_ECO) && !jobs.child_flags(&lib).contains(&crate::stems::ARG_ECO));
        jobs.eco = true;
        assert!(jobs.child_flags(&asked).contains(&crate::stems::ARG_ECO) && jobs.child_flags(&lib).contains(&crate::stems::ARG_ECO));
        jobs.eco = false;
        // the user asks for the same song: it goes ahead as an ordinary job, no longer an upgrade
        jobs.enqueue([job("up.mp3", true)]);
        assert!(!jobs.is_upgrade(std::path::Path::new("up.mp3")));
        assert!(jobs.queue[0].now);
        // cancelling everything forgets the waiting upgrades
        jobs.enqueue_upgrade([job("u2.mp3", false), job("u3.mp3", false)]);
        jobs.cancel_all();
        assert!(!jobs.is_upgrade(std::path::Path::new("u2.mp3")) && jobs.queued() == 0);
    }

    /// HV-171 (F): the flags reach the child as ARGUMENTS and no HARVESTA_ variable is set for it, so a release build
    /// (which ignores such variables) passes them all the same.
    #[test]
    fn the_command_carries_the_flags_as_arguments_and_sets_no_environment() {
        let job = |f: &str, now: bool| Job { file: PathBuf::from(f), title: f.into(), now, list: false };
        let mut jobs = StemJobs { compact: true, library_compact: false, ..Default::default() };
        jobs.enqueue_upgrade([job("up.mp3", false)]);
        let args = |c: &Command| c.get_args().map(|a| a.to_string_lossy().to_string()).collect::<Vec<_>>();
        let up = jobs.command(PathBuf::from("harvesta.exe"), &job("up.mp3", false), Mode::Standard, PathBuf::from("models"), PathBuf::from("store"));
        assert_eq!(args(&up), ["--separate", "up.mp3", "standard", "models", "store", "--upgrade"]);
        let asked = jobs.command(PathBuf::from("harvesta.exe"), &job("a.mp3", true), Mode::Standard, PathBuf::from("models"), PathBuf::from("store"));
        assert_eq!(args(&asked), ["--separate", "a.mp3", "standard", "models", "store", "--share-half", "--compact"]);
        let lib = jobs.command(PathBuf::from("harvesta.exe"), &job("l.mp3", false), Mode::Standard, PathBuf::from("models"), PathBuf::from("store"));
        assert_eq!(args(&lib), ["--separate", "l.mp3", "standard", "models", "store"], "the library's songs are FLAC when the library choice is off");
        for c in [&up, &asked, &lib] {
            assert!(c.get_envs().all(|(k, _)| !k.to_string_lossy().starts_with("HARVESTA_")), "no HARVESTA_ variable is set for the child");
        }
    }

    /// HV-178: the child is told when a deck starts and stops playing, and the mask when it changes, once each time.
    #[test]
    fn the_child_is_told_once_whenever_the_decks_or_the_mask_change() {
        assert_eq!(deck_message(true, Some(3), None).as_deref(), Some("deck on 0x3"));
        assert_eq!(deck_message(true, None, None).as_deref(), Some("deck on"));
        assert_eq!(deck_message(false, None, None).as_deref(), Some("deck off"));
        assert_eq!(deck_message(true, Some(3), Some("deck on 0x3")), None, "not told twice");
        assert_eq!(deck_message(false, None, Some("deck on 0x3")).as_deref(), Some("deck off"), "the decks stopped: unpin");
        assert_eq!(deck_message(true, Some(0xfc), Some("deck on 0x3")).as_deref(), Some("deck on 0xfc"), "the audio processors changed");
        assert_eq!(deck_message(false, None, Some("deck off")), None);
        // no environment setting is involved: the product path reads none
        assert!(!include_str!("stemjobs.rs").contains(concat!("STORE", "_MASK_ENV")));
    }

    #[test]
    fn no_separation_starts_while_a_deck_plays() {
        let mut jobs = StemJobs::default();
        jobs.enqueue([Job { file: PathBuf::from("song.mp3"), title: "t".into(), now: false, list: false }]);
        for _ in 0..3 {
            jobs.step(Mode::Standard, true, false, false, false);
        }
        assert!(jobs.running.is_none());
        assert_eq!(jobs.queue.len(), 1);
    }

    #[test]
    fn a_song_the_user_asks_for_starts_while_decks_play_and_goes_ahead_of_the_library() {
        // the user, 15 Nov 2026: "Make stems" during a set did nothing until the 6th or 7th try
        assert!(may_start(true, true, false, true), "asked for: starts while decks play");
        assert!(!may_start(false, true, false, true), "a library song waits for the decks");
        assert!(may_start(false, false, false, true));
        assert!(!may_start(true, false, true, true), "one separation at a time: a deck's live stems first");
        let job = |f: &str, now: bool| Job { file: PathBuf::from(f), title: f.into(), now, list: false };
        let mut jobs = StemJobs::default();
        jobs.enqueue([job("lib1", false), job("lib2", false)]);
        jobs.enqueue([job("asked", true)]);
        jobs.enqueue([job("asked2", true)]);
        // a library song asked for again is made a `now` one and moves up
        jobs.enqueue([job("lib2", true)]);
        let order: Vec<(String, bool)> = jobs.queue.iter().map(|j| (j.title.clone(), j.now)).collect();
        assert_eq!(order, vec![("asked".into(), true), ("asked2".into(), true), ("lib2".into(), true), ("lib1".into(), false)]);
        // asked for again while queued: not twice
        jobs.enqueue([job("asked", true)]);
        assert_eq!(jobs.queued(), 4);
        // a song the library had left out (it failed) is tried again when the user asks
        jobs.skip.insert(PathBuf::from("failed"));
        jobs.enqueue([job("failed", true)]);
        assert!(!jobs.skip.contains(&PathBuf::from("failed")));
        // a failure is said once
        jobs.last_error = Some("x: the models did not load".into());
        assert_eq!(jobs.take_error().as_deref(), Some("x: the models did not load"));
        assert!(jobs.take_error().is_none());
    }

    /// HV-098: the time left comes from the rate of the last 90 s, not from the whole run, so a pause
    /// or a slow patch does not spoil it; nothing is said until there are 10 s of movement.
    #[test]
    fn the_time_left_follows_the_recent_rate() {
        let mut e = Eta::default();
        assert_eq!(e.secs_left(0.0), None);
        e.push(0.0, 0.0);
        e.push(5.0, 0.01);
        assert_eq!(e.secs_left(0.01), None, "under 10 s of movement");
        // a steady 1 % a second: 60 s done at 60 %, 40 s left
        for t in 1..=60 {
            e.push(t as f64, t as f32 / 100.0);
        }
        let left = e.secs_left(0.60).unwrap();
        assert!((left - 40.0).abs() < 1.0, "{left}");
        // then twice as slow for 90 s: the estimate follows the new rate (0.5 % a second)
        for k in 1..=90 {
            e.push(60.0 + k as f64, 0.60 + k as f32 * 0.002);
        }
        let p = 0.60 + 90.0 * 0.002;
        let left = e.secs_left(p).unwrap();
        assert!((left - (1.0 - p as f64) / 0.002).abs() < 3.0, "{left}");
        // words
        assert_eq!(eta_words(20.0), "less than a minute left");
        assert_eq!(eta_words(272.0), "about 4:30 left");
        assert_eq!(eta_words(600.0), "about 10:00 left");
    }

    /// HV-098: where a queued song waits, and a user's song goes ahead of the library's backlog.
    #[test]
    fn a_users_song_is_first_in_the_queue_and_the_position_is_told() {
        let job = |f: &str, now: bool| Job { file: PathBuf::from(f), title: f.into(), now, list: false };
        let mut jobs = StemJobs::default();
        jobs.enqueue([job("lib1", false), job("lib2", false), job("lib3", false)]);
        assert_eq!(jobs.position(std::path::Path::new("lib2")), Some(2));
        jobs.enqueue([job("asked", true)]);
        assert_eq!(jobs.position(std::path::Path::new("asked")), Some(1), "ahead of the whole backlog");
        assert_eq!(jobs.position(std::path::Path::new("lib2")), Some(3));
        assert_eq!(jobs.position(std::path::Path::new("nothing")), None);
        assert!(jobs.running_info().is_none());
    }

    /// HV-081 end to end: HARVESTA_FILE through the real app (HARVESTA_STEMS_EXE, built with
    /// the stems feature): queued, paused while "a deck plays", then done, with its start, end
    /// and exit code logged. HARVESTA_STOP=1 stops it instead and checks nothing is left.
    #[test]
    #[ignore = "env: requires HARVESTA_FILE + ORT model"]
    fn a_separation_child_runs_pauses_and_finishes() {
        let file = PathBuf::from(std::env::var("HARVESTA_FILE").expect("HARVESTA_FILE"));
        assert!(std::env::var_os("HARVESTA_STEMS_EXE").is_some(), "HARVESTA_STEMS_EXE");
        let stop = std::env::var("HARVESTA_STOP").is_ok_and(|v| v == "1");
        let mut jobs = StemJobs::default();
        jobs.enqueue([Job { file: file.clone(), title: "test".into(), now: false, list: false }]);
        jobs.enqueue([Job { file: file.clone(), title: "test".into(), now: false, list: false }]);
        assert_eq!(jobs.queued(), 1, "queued once");
        let t0 = Instant::now();
        let mut saw_pause = false;
        let mut saw_progress = false;
        while jobs.busy() && t0.elapsed() < Duration::from_secs(600) {
            let secs = t0.elapsed().as_secs_f64();
            // a deck "plays" from 8 s to 14 s
            let playing = (8.0..14.0).contains(&secs);
            jobs.step(Mode::Standard, playing, false, false, false);
            let st = jobs.status().unwrap_or_default();
            saw_pause |= st.contains("paused");
            saw_progress |= st.contains('%') && !st.contains("(0 %)");
            if stop && secs > 5.0 {
                jobs.cancel_all();
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        let ev = crate::health::take_events();
        for (k, d) in ev.iter().filter(|(k, _)| k == "stems_job") {
            eprintln!("{k}: {d}");
        }
        if stop {
            assert!(jobs.take_done().is_empty());
            assert!(ev.iter().any(|(_, d)| d.contains("cancelled") && d.contains("exit code 2")), "{ev:?}");
            let left = std::fs::read_dir(crate::stems::cache_dir()).map(|r| r.flatten().filter(|e| e.file_name().to_string_lossy().contains(".part-")).count()).unwrap_or(0);
            assert_eq!(left, 0, "no half-written entry");
        } else {
            assert!(saw_progress, "progress was reported");
            assert!(saw_pause, "it paused while a deck played");
            assert_eq!(jobs.take_done(), vec![file.clone()], "{:?}", jobs.last_error);
            assert!(ev.iter().any(|(_, d)| d.contains("done in") && d.contains("exit code 0")), "{ev:?}");
        }
    }

    /// HV-098 / HV-094: the words the deck and the track list show, and the user's-song-first rules.
    #[test]
    fn the_status_words_say_what_is_happening() {
        assert_eq!(StemStatus::None.words(), None);
        assert_eq!(StemStatus::Ready.words().as_deref(), Some("stems ready"));
        assert_eq!(StemStatus::Queued { position: 1 }.words().as_deref(), Some("waiting for stems (next)"));
        assert_eq!(StemStatus::Queued { position: 3 }.words().as_deref(), Some("waiting for stems (3rd)"));
        assert_eq!(StemStatus::Running { pct: 0.42, eta_secs: Some(225.0), paused: false }.words().as_deref(), Some("preparing stems 42 %, about 3:45 left"));
        assert_eq!(StemStatus::Running { pct: 0.05, eta_secs: None, paused: false }.words().as_deref(), Some("preparing stems 5 %"));
        assert_eq!(StemStatus::Running { pct: 0.5, eta_secs: Some(10.0), paused: true }.words().as_deref(), Some("preparing stems 50 %, paused while a deck plays"));
        // a library song waits for the decks; a user's song does not
        assert!(!may_start(false, true, false, true));
        assert!(may_start(true, true, false, true));
        assert!(!may_start(true, true, true, true), "one separation at a time");
        let job = |f: &str, now: bool| Job { file: PathBuf::from(f), title: f.into(), now, list: false };
        let mut jobs = StemJobs::default();
        assert!(!jobs.user_busy());
        jobs.enqueue([job("lib", false)]);
        assert!(!jobs.user_busy(), "library work is not a user's request");
        jobs.enqueue([job("asked", true)]);
        assert!(jobs.user_busy());
    }

    #[test]
    fn a_hot_machine_holds_the_start_until_it_cools_the_user_overrides_or_two_minutes_pass() {
        assert!(!may_start(true, false, false, false), "the heat holds even a song asked for");
        let t0 = Instant::now();
        let mut j = StemJobs::default();
        assert!(!j.hold_gate(true, t0), "hot: waits");
        assert!(!j.hold_gate(true, t0 + Duration::from_secs(119)));
        assert!(j.hold_gate(true, t0 + Duration::from_secs(120)), "the longest wait is two minutes, then it starts");
        assert!(j.hold_gate(false, t0 + Duration::from_secs(130)) && j.hold_since.is_none(), "it cools: the wait ends");
        assert!(!j.hold_gate(true, t0 + Duration::from_secs(200)), "a new wait counts from its own start");
        j.override_hold();
        assert!(j.hold_gate(true, t0 + Duration::from_secs(201)), "Start now starts at once");
        assert!(j.hold_gate(false, t0 + Duration::from_secs(202)) && !j.hold_override, "the override belongs to that one job");
        j.override_hold();
        assert!(!j.hold_override, "nothing waits: nothing to override");
    }

    #[test]
    fn the_waiting_text_names_the_temperature_and_the_click() {
        crate::heatguard::publish_hold(true, Some(88.0));
        let mut j = StemJobs::default();
        assert_eq!(j.hold_text(), None, "no job waits");
        j.hold_gate(true, Instant::now());
        assert_eq!(j.hold_text().as_deref(), Some("Waiting for the processor to cool (88 C) - Start now"));
        crate::heatguard::publish_hold(false, None);
    }

    #[test]
    fn the_child_pauses_on_a_fast_rise_and_the_user_song_starts_slow_while_a_deck_plays() {
        // the old rule is unchanged without a rise
        assert!(!child_hold(false, true, false, true, false, false), "a song asked for runs while decks play");
        assert!(child_hold(false, false, false, true, false, false), "a library song waits for the decks");
        // a fast rise pauses every job: asked for, library, and with no deck playing
        assert!(child_hold(false, true, false, true, false, true) && child_hold(false, true, false, false, false, true) && child_hold(false, false, false, false, false, true));
        // slow from the first segment while a deck plays, full again when none plays, always slow when heavy
        assert!(want_slow(true, false, true) && !want_slow(true, false, false) && want_slow(true, true, false));
        assert!(!want_slow(false, true, true), "the library's songs are never started while decks play: nothing to slow");
    }

    #[test]
    fn a_decks_own_live_separation_is_never_asked_by_the_slope_pause() {
        // the live separation runs in the live child (stems.rs live_child_entry), never through this queue: this module is the only reader of the pause
        let src = include_str!("livestems.rs");
        assert!(!src.contains("slope_pause"), "livestems.rs never reads the slope pause");
        assert!(!include_str!("stemdeck.rs").contains("slope_pause"));
        // HV-240: the heat brake slows the live pass (half pace, from app.rs) and never pauses it: no pause line is ever written to the live child
        assert!(!src.contains("\"idle\""), "the live child is never told idle");
    }

    #[test]
    fn the_mode_line_is_slow_while_a_deck_plays_logged_once_and_full_when_it_stops() {
        assert_eq!(slow_line(true, false, true, false), Some("slow"), "a song asked for, a deck plays, not told yet");
        assert_eq!(slow_line(true, false, true, true), None, "told already: nothing to say twice");
        assert_eq!(slow_line(true, false, false, true), Some("full"), "the decks stopped");
        assert_eq!(slow_line(true, true, false, false), Some("slow"), "three Stem Decks");
        assert_eq!(slow_line(false, false, true, false), None, "a library song is never told: it waits for the decks");
    }

    #[test]
    fn shared_stem_backend_detection_and_mode_mapping_work() {
        let detected = StemJobs::detect_stem_backends();
        let summary = detected.summary();
        assert!(!summary.is_empty());
        assert_eq!(
            StemJobs::algorithm_for_mode(Mode::Standard),
            combine_engine::stems::StemAlgorithm::Music4Stems
        );
        assert_eq!(
            StemJobs::algorithm_for_mode(Mode::VocalModel),
            combine_engine::stems::StemAlgorithm::Music4Ultra
        );
    }

    #[test]
    fn backend_dispatch_resolves_photon_and_falls_back_to_onnx_cleanly() {
        use combine_io::photon_ipc::PhotonInstall;

        let no_photon = BackendDetection {
            photon: None,
            decks_cli: Some(PathBuf::from("decks.exe")),
            ort_models_dir: PathBuf::from("models"),
            has_ort_dll: true,
            has_htdemucs_onnx: true,
        };
        assert_eq!(resolve_dispatch(StemsBackend::Auto, StemAlgorithm::Music4Stems, &no_photon), DispatchTarget::Onnx);
        assert_eq!(resolve_dispatch(StemsBackend::Photon, StemAlgorithm::Music4Ultra, &no_photon), DispatchTarget::Onnx);
        assert_eq!(resolve_dispatch(StemsBackend::HtDemucsOnnx, StemAlgorithm::Music4Stems, &no_photon), DispatchTarget::Onnx);

        let with_photon = BackendDetection {
            photon: Some(PhotonInstall {
                inference_exe: PathBuf::from("photon_inference.exe"),
                models_dir: PathBuf::from("photon_models"),
                database_path: PathBuf::from("photon.db"),
                catalog_json: None,
                model_file_count: 4,
                available_backends: vec!["Vulkan".into()],
            }),
            decks_cli: Some(PathBuf::from("decks.exe")),
            ort_models_dir: PathBuf::from("models"),
            has_ort_dll: true,
            has_htdemucs_onnx: true,
        };
        assert_eq!(
            resolve_dispatch(StemsBackend::Auto, StemAlgorithm::Music4Stems, &with_photon),
            DispatchTarget::Photon(StemAlgorithm::Music4Stems)
        );
        assert_eq!(
            resolve_dispatch(StemsBackend::Auto, StemAlgorithm::Music4Ultra, &with_photon),
            DispatchTarget::Photon(StemAlgorithm::Music4Ultra)
        );
        assert_eq!(
            resolve_dispatch(StemsBackend::Auto, StemAlgorithm::HtDemucs4, &with_photon),
            DispatchTarget::Onnx
        );
        assert_eq!(
            resolve_dispatch(StemsBackend::Photon, StemAlgorithm::HtDemucs4, &with_photon),
            DispatchTarget::Photon(StemAlgorithm::Music4Stems)
        );
        assert_eq!(
            resolve_dispatch(StemsBackend::HtDemucsOnnx, StemAlgorithm::Music4Ultra, &with_photon),
            DispatchTarget::Onnx
        );

        let jobs = StemJobs { compact: true, eco: true, ..Default::default() };
        let cmd = jobs.photon_command(
            PathBuf::from("decks.exe"),
            &Job { file: PathBuf::from("track.flac"), title: "track".into(), now: true, list: false },
            Mode::VocalModel,
            StemAlgorithm::Music4Ultra,
            PathBuf::from("store"),
        );
        let args: Vec<String> = cmd.get_args().map(|a| a.to_string_lossy().to_string()).collect();
        assert_eq!(
            args,
            ["--separate-photon", "track.flac", "vocal-model", "music4ultra", "store", "--share-half", "--compact", "--eco"]
        );
    }
}
