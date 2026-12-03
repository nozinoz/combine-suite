//! Test-only commands (rc.40, the user's "Yes, build them"): they put chosen files on chosen
//! decks, set FX units to the Pattern Player and run a timed script, so Harvesta-test can check
//! sync, the Master Clock, stems and the Pattern Player hands-free. They only work with
//! `--soak <minutes>` or `--screenshot <file>`, the two test runs, which never save anything
//! (settings, collection, play counts, History).
//!
//! - `--load A=<file>[,B=<file>...]`: the files onto those decks (they join the run's collection
//!   in memory only). A comma in a file name is fine when what follows is not `<deck>=`; a file
//!   name in double quotes (A="C:\x, y.mp3") may hold anything but a quote. `--stem` loads them as stems, `--track` as tracks (else Preferences >
//!   Loading decides, as for any load).
//! - `--stemdeck A=<file>`: deck A becomes a Stem Deck and gets the file, loaded as stems.
//! - `--fx <unit>=pattern[:<sample>,<pattern>]`: FX unit 1-4 to the Pattern Player, with that
//!   sound (1-8 or its name, e.g. kick) and pattern (1-8), and Play: it plays from the start
//!   of the run, before any script line (`pp stop` / `pp play` in the script stop and restart it). A unit no deck is assigned to
//!   is assigned to deck A (the Pattern Player sounds on its first assigned channel).
//! - `--script <file>`: one timed action a line, `t=<seconds> <action>`, `#` starts a comment:
//!   `play A`, `stop A`, `sync A` (presses SYNC), `sync A on|off`, `master A`, `master clock`
//!   (the Master Clock's MASTER), `clock <bpm>`, `pp play <unit>`, `pp stop <unit>`,
//!   `playkey A` (PLAY pressed like the keyboard presses it), `keylock A on|off`, `tempo A <percent>` (the deck's range becomes 100 %), `fx <unit> on|off
//!   <deck>` (the unit's current effect), `stem A <1-4> <volume 0-1>`, `load A <file>`, `log` (one
//!   state line now), `log every
//!   <seconds>` (0: only after actions; 1 s by default), `end` (the run ends).
//!   HV-020 and the user's check sheet (14 Nov): `flavor A track|remix|stem|live`; Remix Deck
//!   `remix A cell <slot> <cell> <file>`, `remix A trigger <slot> <cell>`, `remix A stop <slot>`,
//!   `remix A mute <slot> on|off`, `remix A filter <slot> <0-1>`, `remix A volume <slot> <0-1>`,
//!   `remix A quant on|off|<0-6>` (1/4 beat to 4 bars), `remix A capture <slot> <cell> <deck>`,
//!   `remix A capture <slot> <cell> looprec`; `preview <file>`, `preview stop`; `rec start|stop`
//!   (the Mix Recorder, into a temporary folder, never Music); `looprec record|play|delete`,
//!   `looprec source main|cue|ext|aux`; HV-156 Loop Deck: `lane <deck> <1-4> record|play|undo|delete`, `lane <deck> <1-4> mute on|off`, `lane <deck> <1-4> size 4|8|16|32`,
//!   `lane <deck> <1-4> src main|A-D`, `lane <deck> <1-4> level <0-1>` (the same as the layer view's buttons); `stemslib on|off` (Make stems for the whole library, for
//!   this run only); `genstems <file>` or `genstems A` (what the browser's right-click "Generate
//!   Stems" does on that song, or the song on deck A: the request, the job and its log lines are
//!   the real ones); `volume A <0-1>` (the channel fader). Slots and cells count from 1.
//!   HV-099 (cues and loops on the grid): `cue A` (CUE pressed and released), `hotcue A <1-8>`
//!   (pressed and released: sets an empty one, jumps to a set one), `hotcue A <1-8> clear`,
//!   `loop A auto [<size index 0-12>]`, `loop A in`, `loop A out`, `loop A off`, `beatjump A
//!   <beats>` (negative: back), `snap on|off`, `quant on|off`. Each logs a `grid` line: where the
//!   point landed (frame and beat) and how many samples it is off the nearest grid beat; a QUANT
//!   jump logs the frame it waits for and its target.
//!   The script's clock starts when the files of --load and --stemdeck are on their decks.
//!   While the script runs, `script_state` lines go to the health log: the clock's BPM and beat,
//!   the tempo master, each loaded deck's BPM, beat phase, SYNC, output level (RMS since the
//!   last line and peak, dBFS: the deck's output pair in External mode, the channel before its
//!   fader in Internal), each stem's volume, gain and level, and the Pattern
//!   Players' hits with the clock beat of the last one and how far it was off its 16th.
//!
//! With these commands a soak leaves the decks to them: it no longer loads, swaps, syncs or
//! switches effects by itself (it still logs every minute and ends on time).

use std::path::PathBuf;

use crate::app::{deck_name, App};
use crate::engine::{Engine, NDECKS};
use crate::fx::{FxMode, NUNITS};

#[derive(Clone, Debug, PartialEq)]
pub enum Action {
    Play(usize, bool),
    /// PLAY pressed the way the keyboard presses it (`Deck::toggle_play`, the press path), so what a press does, such as the end-of-track
    /// notice, can be seen in a run; `play` sets the flag directly.
    PlayKey(usize),
    /// SYNC pressed (None) or set on/off.
    Sync(usize, Option<bool>),
    Master(Option<usize>),
    Clock(f64),
    Pp(usize, bool),
    /// rc.42: key lock on or off.
    Keylock(usize, bool),
    /// HV-230 stage 2: a Loop Deck's key lock switch, set by hand (on: every loop keeps its pitch, no automatic switch takes it away; off: the
    /// loops follow the tempo by plain speed change), and the count limit of loops that keep their pitch (0 to 16).
    LoopKeylock(usize, bool),
    LoopLimit(u8),
    /// rc.42: tempo offset in percent (the deck's tempo range is set to 100 % for the run).
    Tempo(usize, f32),
    /// rc.42: FX unit (0-based) on or off for a deck, with the unit's current effect.
    Fx(usize, usize, bool),
    Stem(usize, usize, f32),
    Load(usize, PathBuf),
    /// HV-020: a deck's flavour.
    Flavor(usize, crate::ui_remix::Flavor),
    /// HV-216 (test mode only: the script parser is the only way in): a Loop Deck's size, as the header buttons choose it.
    LoopSize(usize, crate::loopdeck::LoopSize),
    /// HV-020: a Remix Deck operation.
    Remix(usize, RemixOp),
    /// The preview player: a file, or stop.
    Preview(Option<PathBuf>),
    /// The Mix Recorder on or off.
    Rec(bool),
    LoopRec(LoopOp),
    /// HV-156: one loop (1-4, as 0-3) of a Loop Deck: the same buttons and settings as its layer view.
    Lane(usize, usize, LaneAct),
    /// Preferences > Loading > Make stems for the whole library, for this run.
    StemsLibrary(bool),
    /// The browser's right-click "Generate Stems" on a file, or on the song on a deck.
    GenStems(GenTarget),
    /// The Preparation list's "Prepare" on the whole collection (track::start_prepare_waves): logs its
    /// start, and its end with the count and the seconds.
    PrepareWaves,
    /// Re-analyse one file (saved with the current version, no other track touched); logs the result.
    Analyse(PathBuf),
    /// HV-121: the Preferences "Download the stem model" button, then waits for done or failed (logged).
    ModelDl,
    /// HV-119: Preferences > Updates "Go back to ..." (false) or "Go to ..." (true: forward again); the app restarts.
    Rollback(bool),
    /// HV-149: the setup guide, a step at a time, with a screenshot of each.
    Guide(GuideOp),
    /// A deck's channel fader, 0-1.
    Volume(usize, f32),
    /// HV-144(b): the playhead jumps to this many seconds into the song (a hotcue or a click on the waveform).
    Jump(usize, f64),
    /// HV-144(b): the playhead scratches back and forth (2 Hz, half a second either way) round where it is, for this many seconds.
    Scratch(usize, f64),
    /// HV-099: a transport press on a deck.
    Transport(usize, TransportOp),
    /// HV-099: SNAP and QUANT (Master panel).
    Snap(bool),
    Quant(bool),
    Log,
    LogEvery(f64),
    End,
}

/// HV-149: what `guide` does: open at a step (1-12 or its name), Next, Skip (this step), Finish.
#[derive(Clone, Debug, PartialEq)]
pub enum GuideOp {
    Step(usize),
    Next,
    Skip,
    Finish,
}

/// "guide <step|next|skip|finish>": a step is its number (1-12) or its name on the strip (Welcome, Music, Files, ...).
pub fn parse_guide(arg: &str) -> Result<GuideOp, String> {
    let a = arg.trim().to_ascii_lowercase();
    Ok(match a.as_str() {
        "next" => GuideOp::Next,
        "skip" => GuideOp::Skip,
        "finish" => GuideOp::Finish,
        _ => {
            let n = a.parse::<usize>().ok().filter(|n| (1..=crate::ui_rig::STEPS.len()).contains(n)).map(|n| n - 1);
            let by_name = crate::ui_rig::STEPS.iter().position(|s| s.to_ascii_lowercase() == a);
            GuideOp::Step(n.or(by_name).ok_or_else(|| format!("guide takes next, skip, finish, a step 1-{} or its name, not \"{arg}\"", crate::ui_rig::STEPS.len()))?)
        }
    })
}

/// A Remix Deck operation (slots and cells 0-based here, 1-based in the script).
#[derive(Clone, Debug, PartialEq)]
pub enum RemixOp {
    Cell(usize, usize, PathBuf),
    Trigger(usize, usize),
    Stop(usize),
    Mute(usize, bool),
    Filter(usize, f32),
    Volume(usize, f32),
    /// Quantise on or off, or a size (QUANT_BEATS index).
    Quant(Option<bool>, Option<u8>),
    /// Capture into (slot, cell) from a deck, or from the Loop Recorder (None).
    Capture(usize, usize, Option<usize>),
}

/// HV-099: a transport press (hotcue slots 0-based here, 1-based in the script).
#[derive(Clone, Debug, PartialEq)]
pub enum TransportOp {
    Cue,
    Hotcue(usize),
    HotcueClear(usize),
    LoopAuto(Option<usize>),
    LoopIn,
    LoopOut,
    LoopOff,
    BeatJump(f64),
}

#[derive(Clone, Debug, PartialEq)]
pub enum LoopOp {
    Record,
    Play,
    Delete,
    Source(crate::looprec::Source),
}

/// What a script line does to one loop of a Loop Deck (`lane A 1 record`).
#[derive(Clone, Debug, PartialEq)]
pub enum LaneAct {
    Record,
    Play,
    Undo,
    Delete,
    /// HV-156: start or stop on the next beat (false) or at once (true).
    Trigger(bool),
    /// HV-156: a made-up loop (a quiet 440 Hz tone, `size` beats long at the Master Clock's tempo) loaded into the loop: into a playing loop it
    /// waits for the next bar.
    Swap,
    Mute(bool),
    Size(u32),
    /// What the loop records: a deck's own sound (Some), or the main mix (None).
    Src(Option<usize>),
    /// What the loop records: the External Input pair (External mixing).
    SrcExt,
    Level(f32),
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct FxSpec {
    pub unit: usize,
    pub sample: Option<u8>,
    pub pattern: Option<u8>,
}

#[derive(Clone, Debug, Default)]
pub struct TestCmds {
    pub loads: Vec<(usize, PathBuf)>,
    /// `--stem` (true) / `--track` (false).
    pub as_stem: Option<bool>,
    pub stemdecks: Vec<(usize, PathBuf)>,
    pub fx: Vec<FxSpec>,
    pub script: Vec<(f64, Action)>,
    pub script_file: Option<PathBuf>,
}

fn deck_of(s: &str) -> Result<usize, String> {
    match s.trim().to_ascii_uppercase().as_str() {
        "A" => Ok(0),
        "B" => Ok(1),
        "C" => Ok(2),
        "D" => Ok(3),
        _ => Err(format!("\"{s}\" is not a deck (A, B, C or D)")),
    }
}

/// What `genstems` is for.
#[derive(Clone, Debug, PartialEq)]
pub enum GenTarget {
    File(PathBuf),
    Deck(usize),
}

/// The items of a `--load` / `--stemdeck` value: separated by commas, except a comma inside double
/// quotes, or one not followed by `<deck letter>=` (a comma in a file name).
fn split_items(v: &str) -> Vec<String> {
    let chars: Vec<char> = v.chars().collect();
    let (mut items, mut cur, mut quoted) = (Vec::new(), String::new(), false);
    for (i, &c) in chars.iter().enumerate() {
        match c {
            '"' => quoted = !quoted,
            ',' if !quoted && chars.get(i + 2) == Some(&'=') && chars.get(i + 1).is_some_and(|d| matches!(d.to_ascii_uppercase(), 'A'..='D')) => {
                items.push(std::mem::take(&mut cur));
            }
            // a comma that is not a separator, or a comma at the very end of the value
            ',' if !quoted && i + 1 == chars.len() => items.push(std::mem::take(&mut cur)),
            _ => cur.push(c),
        }
    }
    items.push(cur);
    items
}

fn deck_files(v: &str) -> Result<Vec<(usize, PathBuf)>, String> {
    split_items(v)
        .into_iter()
        .filter(|x| !x.trim().is_empty())
        .map(|x| {
            let (d, f) = x.split_once('=').ok_or_else(|| format!("\"{x}\": write <deck>=<file>, e.g. A=C:\\music\\song.mp3"))?;
            Ok((deck_of(d)?, PathBuf::from(f.trim().trim_matches('"'))))
        })
        .collect()
}

fn unit_of(s: &str) -> Result<usize, String> {
    match s.trim().parse::<usize>() {
        Ok(u) if (1..=NUNITS).contains(&u) => Ok(u - 1),
        _ => Err(format!("\"{s}\" is not an FX unit (1-{NUNITS})")),
    }
}

fn fx_spec(v: &str) -> Result<FxSpec, String> {
    let (u, rest) = v.split_once('=').ok_or_else(|| format!("--fx \"{v}\": write <unit>=pattern[:<sample>,<pattern>]"))?;
    let unit = unit_of(u)?;
    let (mode, args) = match rest.split_once(':') {
        Some((m, a)) => (m, Some(a)),
        None => (rest, None),
    };
    if !mode.trim().eq_ignore_ascii_case("pattern") {
        return Err(format!("--fx \"{v}\": only the Pattern Player (\"pattern\") can be set"));
    }
    let mut spec = FxSpec { unit, ..Default::default() };
    if let Some(a) = args {
        let (s, p) = a.split_once(',').map(|(s, p)| (s, Some(p))).unwrap_or((a, None));
        let names = crate::pattern::SAMPLE_NAMES;
        let s = s.trim();
        spec.sample = Some(match s.parse::<usize>() {
            Ok(n) if (1..=names.len()).contains(&n) => (n - 1) as u8,
            _ => names.iter().position(|x| x.replace(' ', "").eq_ignore_ascii_case(&s.replace([' ', '_', '-'], ""))).ok_or_else(|| format!("--fx: \"{s}\" is not a sound (1-8 or {})", names.join(", ")))? as u8,
        });
        if let Some(p) = p {
            spec.pattern = Some(match p.trim().parse::<usize>() {
                Ok(n) if (1..=crate::pattern::NPATTERNS).contains(&n) => (n - 1) as u8,
                _ => return Err(format!("--fx: \"{p}\" is not a pattern (1-{})", crate::pattern::NPATTERNS)),
            });
        }
    }
    Ok(spec)
}

/// HV-099: how many samples a track position lies off the nearest beat of the deck's grid.
pub fn grid_off_samples(d: &crate::engine::Deck, p: f64) -> f64 {
    p - d.grid.pos_of_beat(d.grid.beats(p).round())
}

fn at_text(d: &crate::engine::Deck, p: f64) -> String {
    format!("frame {p:.3}, beat {:.4}, {:+.3} samples off the grid", d.grid.beats(p), grid_off_samples(d, p))
}

/// HV-099: make a transport press and say where it landed against the grid.
pub fn transport_press(d: &mut crate::engine::Deck, op: &TransportOp) -> String {
    if d.track.is_none() {
        return format!("{op:?}: no track");
    }
    let jumped = |d: &crate::engine::Deck, what: &str| match d.qjump {
        Some(q) => format!("{what}: QUANT jump waits for {} (phase {:.4}), target {}", at_text(d, q.fire), d.grid.phase(q.fire), at_text(d, q.target)),
        None => format!("{what}: playhead at {}", at_text(d, d.pos)),
    };
    match op {
        TransportOp::Cue => {
            d.cue_down();
            d.cue_up();
            format!("cue: Cue Point at {}", at_text(d, d.cue))
        }
        TransportOp::Hotcue(n) => {
            let set = d.hotcue_index(*n).is_some();
            d.hotcue_down(*n);
            d.hotcue_up(*n);
            let c = d.hotcue_index(*n).map(|i| d.cues[i].clone());
            match (set, c) {
                (false, Some(c)) if c.kind == crate::grid::CueType::Loop => format!("hotcue {} set: loop from {} to {}", n + 1, at_text(d, c.pos), at_text(d, c.pos + c.len)),
                (false, Some(c)) => format!("hotcue {} set at {}", n + 1, at_text(d, c.pos)),
                _ => jumped(d, &format!("hotcue {} jump", n + 1)),
            }
        }
        TransportOp::HotcueClear(n) => match d.hotcue_index(*n) {
            Some(i) => {
                d.delete_cue(i);
                format!("hotcue {} cleared", n + 1)
            }
            None => format!("hotcue {} was empty", n + 1),
        },
        TransportOp::LoopAuto(k) => {
            if let Some(i) = k {
                d.loop_idx = *i;
            }
            if d.loop_on {
                d.loop_off();
            }
            d.start_auto_loop();
            format!("auto loop {} beats: in at {}, out at {}", crate::engine::LOOP_SIZES[d.loop_idx], at_text(d, d.loop_in), at_text(d, d.loop_out))
        }
        TransportOp::LoopIn => {
            d.loop_in_press();
            format!("loop in at {}", at_text(d, d.loop_in))
        }
        TransportOp::LoopOut => {
            d.loop_out_press();
            if d.loop_on { format!("loop out: in at {}, out at {}", at_text(d, d.loop_in), at_text(d, d.loop_out)) } else { "loop out: no loop (too short)".into() }
        }
        TransportOp::LoopOff => {
            d.loop_off();
            "loop off".into()
        }
        TransportOp::BeatJump(b) => {
            d.beat_jump(*b);
            jumped(d, &format!("beat jump {b:+}"))
        }
    }
}

/// The Remix Deck's name for a quantise in beats ("1 Bar"), or the beats themselves.
pub fn quant_name(q: f64) -> String {
    match crate::remix::QUANT_BEATS.iter().position(|b| (b - q).abs() < 1e-9) {
        Some(k) => crate::remix::QUANT_NAMES[k].to_string(),
        None => format!("{q} beat"),
    }
}

/// How far a clock beat lies from the nearest multiple of `q` beats, in ms at `bpm`.
pub fn boundary_off_ms(beat: f64, q: f64, bpm: f64) -> f64 {
    let off = beat - (beat / q).round() * q;
    off * 60_000.0 / bpm.max(1.0)
}

/// One script line (without its comment), or None for an empty one.
fn script_line(line: &str) -> Result<Option<(f64, Action)>, String> {
    let line = line.split('#').next().unwrap_or("").trim();
    if line.is_empty() {
        return Ok(None);
    }
    let (t, rest) = line.split_once(char::is_whitespace).ok_or_else(|| format!("\"{line}\": write t=<seconds> <action>"))?;
    let t: f64 = t.strip_prefix("t=").and_then(|x| x.parse().ok()).filter(|x: &f64| x.is_finite() && *x >= 0.0).ok_or_else(|| format!("\"{line}\": the line starts with t=<seconds>"))?;
    let w: Vec<&str> = rest.split_whitespace().collect();
    let arg = |i: usize| w.get(i).copied().ok_or_else(|| format!("\"{line}\": something is missing"));
    let a = match w.first().map(|x| x.to_ascii_lowercase()).as_deref() {
        Some("play") => Action::Play(deck_of(arg(1)?)?, true),
        Some("playkey") => Action::PlayKey(deck_of(arg(1)?)?),
        Some("stop") => Action::Play(deck_of(arg(1)?)?, false),
        Some("sync") => Action::Sync(
            deck_of(arg(1)?)?,
            match w.get(2).map(|x| x.to_ascii_lowercase()).as_deref() {
                None => None,
                Some("on") => Some(true),
                Some("off") => Some(false),
                Some(x) => return Err(format!("\"{line}\": sync takes on or off, not \"{x}\"")),
            },
        ),
        Some("master") => match arg(1)?.to_ascii_lowercase().as_str() {
            "clock" => Action::Master(None),
            d => Action::Master(Some(deck_of(d)?)),
        },
        Some("clock") => Action::Clock(arg(1)?.parse().ok().filter(|b: &f64| (20.0..=999.0).contains(b)).ok_or_else(|| format!("\"{line}\": clock takes a tempo in BPM"))?),
        Some("pp") => {
            let on = match arg(1)?.to_ascii_lowercase().as_str() {
                "play" => true,
                "stop" => false,
                x => return Err(format!("\"{line}\": pp takes play or stop, not \"{x}\"")),
            };
            Action::Pp(unit_of(arg(2)?)?, on)
        }
        Some("keylock") => {
            let on = match arg(2)?.to_ascii_lowercase().as_str() {
                "on" => true,
                "off" => false,
                x => return Err(format!("\"{line}\": keylock takes on or off, not \"{x}\"")),
            };
            Action::Keylock(deck_of(arg(1)?)?, on)
        }
        Some("loopkeylock") | Some("loopkey") => {
            let on = match arg(2)?.to_ascii_lowercase().as_str() {
                "on" => true,
                "off" => false,
                x => return Err(format!("\"{line}\": loopkeylock takes on or off, not \"{x}\"")),
            };
            Action::LoopKeylock(deck_of(arg(1)?)?, on)
        }
        Some("looplimit") => Action::LoopLimit(arg(1)?.parse().ok().filter(|n: &u8| *n <= 16).ok_or_else(|| format!("\"{line}\": looplimit takes 0 to 16"))?),
        Some("tempo") => {
            let p: f32 = arg(2)?.trim_start_matches('+').parse().ok().filter(|p: &f32| (-99.0..=100.0).contains(p)).ok_or_else(|| format!("\"{line}\": tempo takes a percent, -99 to 100"))?;
            Action::Tempo(deck_of(arg(1)?)?, p)
        }
        Some("fx") => {
            let on = match arg(2)?.to_ascii_lowercase().as_str() {
                "on" => true,
                "off" => false,
                x => return Err(format!("\"{line}\": fx takes on or off, not \"{x}\"")),
            };
            Action::Fx(unit_of(arg(1)?)?, deck_of(arg(3)?)?, on)
        }
        Some("stem") => {
            let k: usize = arg(2)?.parse().ok().filter(|k| (1..=4).contains(k)).ok_or_else(|| format!("\"{line}\": stems are 1-4"))?;
            let v: f32 = arg(3)?.parse().ok().filter(|v: &f32| (0.0..=1.0).contains(v)).ok_or_else(|| format!("\"{line}\": a stem volume is 0-1"))?;
            Action::Stem(deck_of(arg(1)?)?, k - 1, v)
        }
        Some("load") => {
            let d = deck_of(arg(1)?)?;
            let file = rest.split_whitespace().skip(2).collect::<Vec<_>>().join(" ");
            if file.is_empty() {
                return Err(format!("\"{line}\": load takes a deck and a file"));
            }
            Action::Load(d, PathBuf::from(file))
        }
        Some("flavor") => {
            use crate::ui_remix::Flavor;
            let f = match arg(2)?.to_ascii_lowercase().as_str() {
                "track" => Flavor::Track,
                "remix" => Flavor::Remix,
                "stem" => Flavor::Stem,
                "live" => Flavor::Live,
                "loop" => Flavor::Loop,
                x => return Err(format!("\"{line}\": flavor takes track, remix, stem or live, not \"{x}\"")),
            };
            Action::Flavor(deck_of(arg(1)?)?, f)
        }
        Some("loopsize") => {
            use crate::loopdeck::LoopSize;
            let sz = match arg(2)?.to_ascii_lowercase().as_str() {
                "mini" => LoopSize::Mini,
                "small" => LoopSize::Small,
                "large" => LoopSize::Large,
                x => return Err(format!("\"{line}\": loopsize takes mini, small or large, not \"{x}\"")),
            };
            Action::LoopSize(deck_of(arg(1)?)?, sz)
        }
        Some("remix") => {
            let d = deck_of(arg(1)?)?;
            let n = |i: usize, max: usize, what: &str| -> Result<usize, String> {
                arg(i)?.parse::<usize>().ok().filter(|k| (1..=max).contains(k)).map(|k| k - 1).ok_or_else(|| format!("\"{line}\": {what} are 1-{max}"))
            };
            let onoff = |i: usize| -> Result<bool, String> {
                match arg(i)?.to_ascii_lowercase().as_str() {
                    "on" => Ok(true),
                    "off" => Ok(false),
                    x => Err(format!("\"{line}\": on or off, not \"{x}\"")),
                }
            };
            let unit = |i: usize| -> Result<f32, String> { arg(i)?.parse::<f32>().ok().filter(|v| (0.0..=1.0).contains(v)).ok_or_else(|| format!("\"{line}\": a value 0-1")) };
            use crate::remix::{NCELLS, NSLOTS};
            let op = match arg(2)?.to_ascii_lowercase().as_str() {
                "cell" => {
                    let file = rest.split_whitespace().skip(5).collect::<Vec<_>>().join(" ");
                    if file.is_empty() {
                        return Err(format!("\"{line}\": remix <deck> cell <slot> <cell> <file>"));
                    }
                    RemixOp::Cell(n(3, NSLOTS, "slots")?, n(4, NCELLS, "cells")?, PathBuf::from(file))
                }
                "trigger" => RemixOp::Trigger(n(3, NSLOTS, "slots")?, n(4, NCELLS, "cells")?),
                "stop" => RemixOp::Stop(n(3, NSLOTS, "slots")?),
                "mute" => RemixOp::Mute(n(3, NSLOTS, "slots")?, onoff(4)?),
                "filter" => RemixOp::Filter(n(3, NSLOTS, "slots")?, unit(4)?),
                "volume" => RemixOp::Volume(n(3, NSLOTS, "slots")?, unit(4)?),
                "quant" => match arg(3)?.to_ascii_lowercase().as_str() {
                    "on" => RemixOp::Quant(Some(true), None),
                    "off" => RemixOp::Quant(Some(false), None),
                    x => RemixOp::Quant(None, Some(x.parse::<u8>().ok().filter(|i| (*i as usize) < crate::remix::QUANT_BEATS.len()).ok_or_else(|| format!("\"{line}\": quant takes on, off or 0-6"))?)),
                },
                "capture" => {
                    let src = arg(5)?;
                    let from = if src.eq_ignore_ascii_case("looprec") { None } else { Some(deck_of(src)?) };
                    RemixOp::Capture(n(3, NSLOTS, "slots")?, n(4, NCELLS, "cells")?, from)
                }
                x => return Err(format!("\"{line}\": unknown remix operation \"{x}\"")),
            };
            Action::Remix(d, op)
        }
        Some("preview") => {
            let file = rest.split_whitespace().skip(1).collect::<Vec<_>>().join(" ");
            match file.to_ascii_lowercase().as_str() {
                "" => return Err(format!("\"{line}\": preview takes a file or stop")),
                "stop" => Action::Preview(None),
                _ => Action::Preview(Some(PathBuf::from(file))),
            }
        }
        Some("rec") => match arg(1)?.to_ascii_lowercase().as_str() {
            "start" => Action::Rec(true),
            "stop" => Action::Rec(false),
            x => return Err(format!("\"{line}\": rec takes start or stop, not \"{x}\"")),
        },
        Some("looprec") => Action::LoopRec(match arg(1)?.to_ascii_lowercase().as_str() {
            "record" => LoopOp::Record,
            "play" => LoopOp::Play,
            "delete" => LoopOp::Delete,
            "source" => LoopOp::Source(match arg(2)?.to_ascii_lowercase().as_str() {
                "main" => crate::looprec::Source::Main,
                "cue" => crate::looprec::Source::Cue,
                "ext" => crate::looprec::Source::Ext,
                "aux" => crate::looprec::Source::Aux,
                x => return Err(format!("\"{line}\": looprec source is main, cue, ext or aux, not \"{x}\"")),
            }),
            x => return Err(format!("\"{line}\": looprec takes record, play, delete or source, not \"{x}\"")),
        }),
        Some("lane") => {
            let d = deck_of(arg(1)?)?;
            let k = arg(2)?.parse::<usize>().ok().filter(|n| (1..=crate::loopdeck::LANES).contains(n)).ok_or_else(|| format!("\"{line}\": lane takes a loop number 1-8"))? - 1;
            let act = match arg(3)?.to_ascii_lowercase().as_str() {
                "record" => LaneAct::Record,
                "play" => LaneAct::Play,
                "undo" => LaneAct::Undo,
                "delete" => LaneAct::Delete,
                "trigger" => LaneAct::Trigger(false),
                "triggernow" => LaneAct::Trigger(true),
                "swap" => LaneAct::Swap,
                "mute" => LaneAct::Mute(match arg(4)?.to_ascii_lowercase().as_str() {
                    "on" => true,
                    "off" => false,
                    x => return Err(format!("\"{line}\": lane mute takes on or off, not \"{x}\"")),
                }),
                "size" => LaneAct::Size(arg(4)?.parse::<u32>().ok().filter(|n| crate::looprec::SIZES.contains(n)).ok_or_else(|| format!("\"{line}\": lane size is 4, 8, 16 or 32 beats"))?),
                "src" => match arg(4)?.to_ascii_lowercase().as_str() {
                    "main" => LaneAct::Src(None),
                    "ext" => LaneAct::SrcExt,
                    x => LaneAct::Src(Some(deck_of(x)?)),
                },
                "level" => LaneAct::Level(arg(4)?.parse::<f32>().ok().filter(|v| (0.0..=1.0).contains(v)).ok_or_else(|| format!("\"{line}\": lane level is 0 to 1"))?),
                x => return Err(format!("\"{line}\": lane takes record, play, trigger, triggernow, swap, undo, delete, mute, size, src or level, not \"{x}\"")),
            };
            Action::Lane(d, k, act)
        }
        Some("jump") => Action::Jump(deck_of(arg(1)?)?, arg(2)?.parse().ok().filter(|v: &f64| v.is_finite() && *v >= 0.0).ok_or_else(|| format!("\"{line}\": jump takes seconds into the song"))?),
        Some("scratch") => Action::Scratch(deck_of(arg(1)?)?, arg(2)?.parse().ok().filter(|v: &f64| v.is_finite() && *v > 0.0).ok_or_else(|| format!("\"{line}\": scratch takes seconds"))?),
        Some("volume") => Action::Volume(deck_of(arg(1)?)?, arg(2)?.parse().ok().filter(|v: &f32| (0.0..=1.0).contains(v)).ok_or_else(|| format!("\"{line}\": a fader is 0-1"))?),
        Some("genstems") => {
            let rest_of = rest.split_whitespace().skip(1).collect::<Vec<_>>().join(" ");
            if rest_of.is_empty() {
                return Err(format!("\"{line}\": genstems takes a file or a deck (A-D)"));
            }
            match deck_of(&rest_of) {
                Ok(d) => Action::GenStems(GenTarget::Deck(d)),
                Err(_) => Action::GenStems(GenTarget::File(PathBuf::from(rest_of.trim_matches('"')))),
            }
        }
        Some("preparewaves") => Action::PrepareWaves,
        Some("modeldl") => Action::ModelDl,
        Some("rollback") => Action::Rollback(false),
        Some("rollforward") => Action::Rollback(true),
        Some("guide") => {
            let rest_of = rest.split_whitespace().skip(1).collect::<Vec<_>>().join(" ");
            Action::Guide(parse_guide(&rest_of).map_err(|e| format!("\"{line}\": {e}"))?)
        }
        Some("analyse") => {
            let f = rest.split_whitespace().skip(1).collect::<Vec<_>>().join(" ");
            if f.is_empty() {
                return Err(format!("\"{line}\": analyse takes a file"));
            }
            Action::Analyse(PathBuf::from(f.trim_matches('"')))
        }
        Some("stemslib") => Action::StemsLibrary(match arg(1)?.to_ascii_lowercase().as_str() {
            "on" => true,
            "off" => false,
            x => return Err(format!("\"{line}\": stemslib takes on or off, not \"{x}\"")),
        }),
        Some("log") => match w.get(1).map(|x| x.to_ascii_lowercase()).as_deref() {
            None => Action::Log,
            Some("every") => Action::LogEvery(arg(2)?.parse().ok().filter(|s: &f64| *s >= 0.0).ok_or_else(|| format!("\"{line}\": log every <seconds>"))?),
            Some(x) => return Err(format!("\"{line}\": log takes nothing or every <seconds>, not \"{x}\"")),
        },
        Some("end") => Action::End,
        Some(x @ ("snap" | "quant")) => {
            let on = match arg(1)?.to_ascii_lowercase().as_str() {
                "on" => true,
                "off" => false,
                y => return Err(format!("\"{line}\": {x} takes on or off, not \"{y}\"")),
            };
            if x == "snap" { Action::Snap(on) } else { Action::Quant(on) }
        }
        Some("cue") => Action::Transport(deck_of(arg(1)?)?, TransportOp::Cue),
        Some("hotcue") => {
            let n: usize = arg(2)?.parse().ok().filter(|n| (1..=crate::engine::HOTCUES).contains(n)).ok_or_else(|| format!("\"{line}\": a hotcue is 1-{}", crate::engine::HOTCUES))?;
            let op = match w.get(3).map(|x| x.to_ascii_lowercase()).as_deref() {
                None => TransportOp::Hotcue(n - 1),
                Some("clear") => TransportOp::HotcueClear(n - 1),
                Some(x) => return Err(format!("\"{line}\": hotcue <n> takes nothing or clear, not \"{x}\"")),
            };
            Action::Transport(deck_of(arg(1)?)?, op)
        }
        Some("loop") => {
            let op = match arg(2)?.to_ascii_lowercase().as_str() {
                "auto" => TransportOp::LoopAuto(match w.get(3) {
                    None => None,
                    Some(v) => Some(v.parse().ok().filter(|i| *i < crate::engine::LOOP_SIZES.len()).ok_or_else(|| format!("\"{line}\": a loop size index is 0-{}", crate::engine::LOOP_SIZES.len() - 1))?),
                }),
                "in" => TransportOp::LoopIn,
                "out" => TransportOp::LoopOut,
                "off" => TransportOp::LoopOff,
                x => return Err(format!("\"{line}\": loop takes auto, in, out or off, not \"{x}\"")),
            };
            Action::Transport(deck_of(arg(1)?)?, op)
        }
        Some("beatjump") => Action::Transport(
            deck_of(arg(1)?)?,
            TransportOp::BeatJump(arg(2)?.trim_start_matches('+').parse().ok().filter(|b: &f64| b.is_finite() && b.abs() <= 256.0).ok_or_else(|| format!("\"{line}\": beatjump takes beats, -256 to 256"))?),
        ),
        _ => return Err(format!("\"{line}\": unknown action")),
    };
    Ok(Some((t, a)))
}

pub fn parse_script(text: &str) -> Result<Vec<(f64, Action)>, String> {
    let mut v = Vec::new();
    for (n, l) in text.lines().enumerate() {
        if let Some(x) = script_line(l).map_err(|e| format!("script line {}: {e}", n + 1))? {
            v.push(x);
        }
    }
    // in time order; lines at the same time keep their order
    v.sort_by(|a, b| a.0.total_cmp(&b.0));
    Ok(v)
}

impl TestCmds {
    /// The test commands among the program's arguments; None when there are none.
    pub fn parse(args: &[String]) -> Result<Option<TestCmds>, String> {
        let mut c = TestCmds::default();
        let mut any = false;
        let mut i = 1;
        while i < args.len() {
            let next = |i: usize| args.get(i + 1).cloned().ok_or_else(|| format!("{} needs a value", args[i]));
            match args[i].as_str() {
                "--load" => {
                    c.loads.extend(deck_files(&next(i)?)?);
                    i += 1;
                }
                "--stemdeck" => {
                    c.stemdecks.extend(deck_files(&next(i)?)?);
                    i += 1;
                }
                "--fx" => {
                    c.fx.push(fx_spec(&next(i)?)?);
                    i += 1;
                }
                "--script" => {
                    let f = PathBuf::from(next(i)?);
                    let text = std::fs::read_to_string(&f).map_err(|e| format!("--script {}: {e}", f.display()))?;
                    c.script = parse_script(&text)?;
                    c.script_file = Some(f);
                    i += 1;
                }
                "--stem" => c.as_stem = Some(true),
                "--track" => c.as_stem = Some(false),
                _ => {
                    i += 1;
                    continue;
                }
            }
            any = true;
            i += 1;
        }
        Ok(any.then_some(c))
    }

    /// What the run was asked to do, for the health log.
    pub fn describe(&self) -> String {
        let mut p = Vec::new();
        for (d, f) in &self.loads {
            p.push(format!("load {}={}", deck_name(*d), f.display()));
        }
        if let Some(s) = self.as_stem {
            p.push(if s { "as stems".into() } else { "as tracks".into() });
        }
        for (d, f) in &self.stemdecks {
            p.push(format!("stem deck {}={}", deck_name(*d), f.display()));
        }
        for f in &self.fx {
            p.push(format!("FX unit {} Pattern Player", f.unit + 1));
        }
        if let Some(f) = &self.script_file {
            p.push(format!("script {} ({} actions)", f.display(), self.script.len()));
        }
        p.join(", ")
    }
}

/// The running state of the test commands.
pub struct TestRun {
    cmds: TestCmds,
    t: f64,
    started: bool,
    next_action: usize,
    log_every: f64,
    next_log: f64,
    /// Loads asked for and not yet on their deck: (deck, entry, as stems).
    waiting: Vec<(usize, usize, Option<bool>)>,
    pp_seen: [u32; NUNITS],
    /// rc.41: the levels at the last state line (the RMS is over the time since).
    lv_seen: [(crate::engine::Level, [crate::engine::Level; 4]); NDECKS],
    /// HV-156: the hand-overs of each Loop Deck's loops already reported.
    ho_seen: [[u32; crate::loopdeck::LANES]; NDECKS],
    pub ended: bool,
    /// The script's clock runs (the first loads are in); seconds waited for them.
    clock_on: bool,
    wait: f64,
    /// HV-144(b): a scripted scratch: (deck, ends at run time, centre frame), and the next stream log time.
    scratch: Option<(usize, f64, f64)>,
    next_stream_log: f64,
}

impl TestRun {
    pub fn new(cmds: TestCmds) -> TestRun {
        TestRun { cmds, t: 0.0, started: false, next_action: 0, log_every: 1.0, next_log: 0.0, waiting: Vec::new(), pp_seen: [0; NUNITS], lv_seen: Default::default(), ho_seen: Default::default(), ended: false, clock_on: false, wait: 0.0, scratch: None, next_stream_log: 0.0 }
    }

    /// The loads it asked for are on their decks (a screenshot waits for them).
    pub fn settled(&self) -> bool {
        self.started && self.waiting.is_empty()
    }

    /// The script has run its last action.
    fn script_done(&self) -> bool {
        self.next_action >= self.cmds.script.len()
    }
}

impl App {
    /// `--script` "analyse <path>": what a finished re-analysis found goes into the song's collection entry
    /// (the same as the Preparation list's re-analysis: `apply_reanalysis`), and the collection is saved at
    /// once (a script run never autosaves it), so the next load, and the next run, use the new values.
    pub(crate) fn poll_script_analyse(&mut self) {
        let mut got = Vec::new();
        self.lib.reanalyse.script.retain(|rx| match rx.try_recv() {
            Ok(x) => {
                got.push(x);
                false
            }
            Err(std::sync::mpsc::TryRecvError::Empty) => true,
            Err(_) => false,
        });
        for (path, det, sr) in got {
            let Some(i) = self.index_of_ref(&path.to_string_lossy()) else { continue };
            let before = (self.entries[i].bpm, self.entries[i].bpm_locked);
            crate::browser_logic::apply_reanalysis(&mut self.entries[i], &det, Some(sr));
            self.lib.needs.touch(&self.entries, i);
            self.mark_dirty();
            let saved = self.shot_path.is_none() && crate::collection::save_collection(&self.entries, &self.lib.tree).is_ok();
            crate::health::event("test_run", &format!("analyse: {}: collection entry {} (bpm {:?} -> {:?}{}), collection {}", path.display(), if before.1 { "kept by its BPM Lock" } else { "updated" }, before.0, self.entries[i].bpm, if before.1 { ", key only" } else { "" }, if saved { "saved" } else { "not saved" }));
        }
    }

    /// A file onto deck `d` through the normal load (the entry joins the collection in memory
    /// only: test runs never save it).
    fn test_load(&mut self, run: &mut TestRun, d: usize, file: &std::path::Path, as_stem: Option<bool>) {
        if !file.exists() {
            crate::health::event("test_run", &format!("deck {}: {} is not there", deck_name(d), file.display()));
            return;
        }
        let idx = self.add_file_entry(file);
        if let Some(s) = as_stem {
            // the Load as Stem rule: the alternative gesture loads the other way round
            self.load_alt = s == self.prefs.stem_on_alt;
        }
        self.start_load(d, idx, false, true);
        run.waiting.push((d, idx, as_stem));
    }

    /// One frame of the test commands (after `poll`, so finished loads are on their decks).
    pub fn testrun_step(&mut self, ctx: &eframe::egui::Context, eng: &mut Engine, dt: f64) {
        let Some(mut run) = self.test.take() else { return };
        if !run.ended {
            self.testrun_frame(&mut run, ctx, eng, dt);
        }
        self.test = Some(run);
    }

    fn testrun_frame(&mut self, run: &mut TestRun, ctx: &eframe::egui::Context, eng: &mut Engine, dt: f64) {
        self.poll_script_analyse();
        self.guide_shot_tick(ctx);
        if !run.started {
            run.started = true;
            crate::health::event("test_run", &format!("start: {}", run.cmds.describe()));
            for (d, f) in run.cmds.stemdecks.clone() {
                self.set_flavor(d, true, eng);
                self.test_load(run, d, &f, Some(true));
            }
            let as_stem = run.cmds.as_stem;
            for (d, f) in run.cmds.loads.clone() {
                self.test_load(run, d, &f, as_stem);
            }
            for f in run.cmds.fx.clone() {
                self.test_pattern(eng, &f);
            }
        }
        // the script's clock starts once the loads asked for at the start are on their decks
        // (at most 30 s), so "t=1 play A" plays the file it loaded
        if !run.clock_on {
            run.wait += dt;
            if run.waiting.is_empty() || run.wait >= 30.0 {
                run.clock_on = true;
                crate::health::event("test_run", &format!("script clock starts after {:.1} s of loading", run.wait));
            }
        } else {
            run.t += dt;
        }
        // finished loads
        let loading = &self.loading;
        let mut done = Vec::new();
        run.waiting.retain(|&(d, idx, s)| {
            if loading[d].is_some() {
                return true;
            }
            done.push((d, idx, s));
            false
        });
        for (d, idx, s) in done {
            let deck = &eng.decks[d];
            let ok = deck.lib_idx == Some(idx) && deck.track.is_some();
            let how = match s {
                Some(true) => " as stems",
                Some(false) => " as a track",
                None => "",
            };
            let name = self.entries.get(idx).map(|e| e.title.clone()).unwrap_or_default();
            crate::health::event("test_run", &format!("deck {}: {name}{how}: {}", deck_name(d), if ok { "loaded" } else { "did not load" }));
        }
        if !run.clock_on {
            return;
        }
        // HV-144(b): a scripted scratch moves the playhead; streamed songs' reader counts are logged every 10 s
        if let Some((d, until, centre)) = run.scratch {
            if run.t >= until {
                run.scratch = None;
            } else if let Some(t) = &eng.decks[d].track {
                let sr = t.sr as f64;
                eng.decks[d].pos = (centre + 0.5 * sr * (std::f64::consts::TAU * 2.0 * run.t).sin()).max(0.0);
            }
        }
        if run.t >= run.next_stream_log {
            run.next_stream_log = run.t + 10.0;
            for (i, dk) in eng.decks.iter().enumerate() {
                if let Some(sb) = dk.track.as_ref().and_then(|t| t.stream.as_ref()) {
                    crate::health::event("stream", &format!("deck {}: {} underruns, {} MB resident (peak {} MB)", deck_name(i), sb.underruns(), sb.resident_bytes() >> 20, sb.peak_resident_bytes() >> 20));
                }
            }
        }
        // the script
        let mut acted = false;
        while let Some((at, a)) = run.cmds.script.get(run.next_action).cloned() {
            if at > run.t {
                break;
            }
            run.next_action += 1;
            acted = true;
            self.test_action(run, ctx, eng, &a, at);
            if run.ended {
                return;
            }
        }
        if run.cmds.script.is_empty() {
            return;
        }
        let logging = !run.script_done() || run.t < run.cmds.script.last().map(|x| x.0).unwrap_or(0.0) + 5.0;
        if acted || (logging && run.log_every > 0.0 && run.t >= run.next_log) {
            if run.log_every > 0.0 {
                run.next_log = run.t + run.log_every;
            }
            let line = self.test_state(run, eng);
            crate::health::event("script_state", &line);
            // the peaks start again for the next line
            eng.level_epoch = eng.level_epoch.wrapping_add(1);
        }
    }

    fn test_pattern(&mut self, eng: &mut Engine, f: &FxSpec) {
        let u = f.unit;
        if u >= eng.fx.count() {
            crate::health::event("test_run", &format!("FX unit {} is not there (Preferences > Effects: {} units)", u + 1, eng.fx.count()));
            return;
        }
        eng.fx.set_mode(u, FxMode::PatternPlayer);
        let p = &mut eng.fx.units[u].pp;
        if let Some(s) = f.sample {
            p.sample = s;
        }
        if let Some(n) = f.pattern {
            p.pattern = n;
        }
        if !(0..NDECKS).any(|d| eng.decks[d].fx[u]) {
            eng.decks[0].fx[u] = true;
            crate::health::event("test_run", &format!("FX unit {} assigned to deck A (no deck had it)", u + 1));
        }
        if !eng.fx.units[u].pp.playing {
            let beat = eng.fx_clock;
            eng.fx.pp_play(u, beat);
        }
    }

    fn test_action(&mut self, run: &mut TestRun, ctx: &eframe::egui::Context, eng: &mut Engine, a: &Action, at: f64) {
        crate::health::event("script", &format!("t={at:.2} (at {:.2} s) {a:?}", run.t));
        match a {
            Action::PlayKey(d) => {
                // the same call as the keyboard's PLAY; the end-of-track notice is made by the frame's end_notice_step
                eng.decks[*d].toggle_play();
            }
            Action::Play(d, on) => {
                if *on && eng.decks[*d].covered {
                    eng.decks[*d].start_refused = true; // HV-156: a covered deck cannot start
                } else {
                    eng.decks[*d].playing = *on;
                }
            }
            Action::Sync(d, set) => {
                let deck = &mut eng.decks[*d];
                deck.sync = set.unwrap_or(!deck.sync);
                if deck.sync {
                    eng.sync_deck(*d, true);
                }
            }
            Action::Master(Some(d)) => eng.set_master_deck(*d),
            Action::Master(None) => eng.clock_as_master(),
            Action::Clock(b) => eng.clock_bpm = *b,
            Action::Pp(u, on) => {
                if *u < eng.fx.count() && eng.fx.units[*u].pp.playing != *on {
                    let beat = eng.fx_clock;
                    eng.fx.pp_play(*u, beat);
                }
            }
            Action::Keylock(d, on) => {
                if eng.decks[*d].keylock != *on {
                    eng.decks[*d].toggle_keylock();
                }
            }
            Action::LoopKeylock(d, on) => {
                eng.decks[*d].loop_keylock = *on;
                eng.decks[*d].loop_keylock_hand = *on;
            }
            Action::LoopLimit(n) => eng.loop_kl_limit = *n,
            Action::Tempo(d, pct) => {
                eng.decks[*d].range = 100.0;
                eng.decks[*d].tempo = pct / 100.0;
            }
            Action::Fx(u, d, on) => eng.decks[*d].fx[*u] = *on,
            Action::Stem(d, k, v) => eng.decks[*d].stem[*k].volume = *v,
            Action::Load(d, f) => {
                let s = run.cmds.as_stem;
                self.test_load(run, *d, f, s);
            }
            Action::Flavor(d, f) => self.set_deck_flavor(*d, *f, eng),
            Action::LoopSize(d, sz) => {
                // the same rules as the header buttons: only a Loop Deck has a size; Large needs the deck below stopped and, where no deck sits below, the 4-deck layout
                if !eng.decks[*d].loopdeck {
                    crate::health::event("script", &format!("loopsize: deck {} is not a Loop Deck", crate::app::deck_name(*d)));
                } else if *sz == crate::loopdeck::LoopSize::Large && crate::loopdeck::xl_partner(*d).is_none_or(|p| eng.decks[p].playing) {
                    crate::health::event("script", &format!("loopsize: Large is not possible on deck {} now", crate::app::deck_name(*d)));
                } else {
                    if *sz == crate::loopdeck::LoopSize::Large {
                        self.ensure_layout_for_large();
                    }
                    self.mx.lview[*d].size = *sz;
                }
            }
            Action::Remix(d, op) => {
                let d = *d;
                match op {
                    RemixOp::Cell(s, c, f) => {
                        if f.exists() {
                            self.remix_load_file(d, *s, *c, f.clone());
                        } else {
                            crate::health::event("test_run", &format!("remix {}: {} is not there", deck_name(d), f.display()));
                        }
                    }
                    RemixOp::Trigger(s, c) => {
                        eng.decks[d].remix_trigger(*s, *c);
                    }
                    RemixOp::Stop(s) => eng.decks[d].rmx.stop(*s),
                    RemixOp::Mute(s, on) => eng.decks[d].rmx.slot[*s].mute = *on,
                    RemixOp::Filter(s, v) => {
                        let sl = &mut eng.decks[d].rmx.slot[*s];
                        sl.filter_on = true;
                        sl.filter = *v;
                    }
                    RemixOp::Volume(s, v) => eng.decks[d].rmx.slot[*s].volume = *v,
                    RemixOp::Quant(on, idx) => {
                        if let Some(on) = on {
                            eng.decks[d].rmx.quant = *on;
                        }
                        if let Some(i) = idx {
                            eng.decks[d].rmx.quant_idx = *i;
                        }
                    }
                    RemixOp::Capture(s, c, Some(src)) => self.remix_capture(d, *s, *c, *src, eng),
                    RemixOp::Capture(s, c, None) => self.remix_capture_looprec(d, *s, *c, eng),
                }
            }
            Action::Preview(Some(f)) => {
                if f.exists() {
                    let idx = self.add_file_entry(f);
                    self.start_preview(idx, true, eng);
                } else {
                    crate::health::event("test_run", &format!("preview: {} is not there", f.display()));
                }
            }
            Action::Preview(None) => eng.preview_playing = false,
            Action::Rec(on) => {
                if *on != self.recording.is_some() {
                    if *on {
                        // a test run never records into the user's folders
                        let dir = std::env::temp_dir().join("harvesta-testrun-rec");
                        let _ = std::fs::create_dir_all(&dir);
                        self.prefs.rec_dir = Some(dir);
                    }
                    self.toggle_recording(eng);
                }
            }
            Action::LoopRec(op) => {
                use crate::rt::{Cmd, LrOp};
                match op {
                    LoopOp::Record => {
                        let (bpm, sr) = (eng.master_bpm(), eng.out_sr);
                        self.link.send(Cmd::LoopOp(LrOp::Record { bpm, sr }));
                    }
                    LoopOp::Play => self.link.send(Cmd::LoopOp(LrOp::Play)),
                    LoopOp::Delete => self.link.send(Cmd::LoopOp(LrOp::Delete)),
                    LoopOp::Source(s) => eng.looprec.source = *s,
                }
            }
            Action::Lane(d, k, act) => {
                use crate::rt::LaneOp;
                let (bpm, sr) = (eng.master_bpm(), eng.out_sr);
                match eng.loopdecks[*d].as_mut() {
                    None => crate::health::event("test_run", &format!("lane: deck {} is not a Loop Deck", deck_name(*d))),
                    Some(ld) => {
                        let lane = &mut ld.lanes[*k];
                        let size = lane.rec.size;
                        let mut ops: Vec<(LaneOp, u32)> = Vec::new();
                        match act {
                            LaneAct::Record => ops.push((LaneOp::Record { bpm, sr }, size)),
                            LaneAct::Play => ops.push((LaneOp::Play, size)),
                            LaneAct::Undo => ops.push((LaneOp::UndoRedo, size)),
                            LaneAct::Delete => ops.push((LaneOp::Delete, size)),
                            LaneAct::Trigger(instant) => ops.push((LaneOp::Trigger { instant: *instant }, size)),
                            LaneAct::Swap => {
                                let frames = (size as f64 * 60.0 / bpm.max(30.0) * sr as f64) as usize;
                                let tone: Vec<[f32; 2]> = (0..frames).map(|n| { let v = 0.1 * (n as f32 * 440.0 * std::f32::consts::TAU / sr).sin(); [v, v] }).collect();
                                let cap = lane.rec.capacity();
                                self.link.load_lane(*d, *k, tone, size as f64, cap);
                            }
                            LaneAct::Mute(m) => {
                                lane.mute = *m;
                                ops.push((LaneOp::Mute(*m), 0));
                            }
                            LaneAct::Size(n) => {
                                lane.rec.size = *n;
                                ops.push((LaneOp::Size(*n), *n));
                            }
                            LaneAct::Src(s) => {
                                lane.src_deck = *s;
                                ops.push((LaneOp::SrcDeck(*s), 0));
                                if s.is_none() {
                                    lane.rec.source = crate::looprec::Source::Main;
                                    ops.push((LaneOp::Source(crate::looprec::Source::Main), 0));
                                }
                            }
                            LaneAct::SrcExt => {
                                lane.src_deck = None;
                                lane.rec.source = crate::looprec::Source::Ext;
                                ops.push((LaneOp::SrcDeck(None), 0));
                                ops.push((LaneOp::Source(crate::looprec::Source::Ext), 0));
                            }
                            LaneAct::Level(v) => {
                                lane.level = *v;
                                ops.push((LaneOp::Level(*v), 0));
                            }
                        }
                        for (op, n) in ops {
                            self.link.lane_op(*d, *k, op, n);
                        }
                    }
                }
            }
            Action::StemsLibrary(on) => self.prefs.stems_library = *on,
            Action::PrepareWaves => {
                use std::sync::atomic::Ordering::Relaxed;
                let paths: Vec<PathBuf> = self.entries.iter().filter_map(|e| e.path.clone()).collect();
                let p = std::sync::Arc::new(crate::track::ReanalyseProgress::default());
                crate::track::start_prepare_waves(paths, p.clone());
                crate::health::event("test_run", &format!("preparewaves: start, {} waveforms to make", p.total.load(Relaxed)));
                std::thread::spawn(move || {
                    let t0 = std::time::Instant::now();
                    let mut next = 30.0;
                    while p.running.load(Relaxed) {
                        std::thread::sleep(std::time::Duration::from_millis(500));
                        if t0.elapsed().as_secs_f64() >= next {
                            next += 30.0;
                            crate::health::event("test_run", &format!("preparewaves: {} of {} after {:.0} s", p.done.load(Relaxed), p.total.load(Relaxed), t0.elapsed().as_secs_f64()));
                        }
                    }
                    crate::health::event("test_run", &format!("preparewaves: end, {} of {} done in {:.1} s", p.done.load(Relaxed), p.total.load(Relaxed), t0.elapsed().as_secs_f64()));
                });
            }
            Action::ModelDl => {
                // what the Preferences button does (the one shared downloader), then the end is logged
                let dl = crate::model_dl::global();
                dl.download();
                crate::health::event("test_run", &format!("modeldl: start ({})", dl.state().text()));
                std::thread::spawn(move || {
                    let t0 = std::time::Instant::now();
                    let mut next = 30.0;
                    loop {
                        std::thread::sleep(std::time::Duration::from_millis(500));
                        match dl.state() {
                            crate::model_dl::ModelState::UpToDate => {
                                crate::health::event("test_run", &format!("modeldl: done in {:.1} s ({})", t0.elapsed().as_secs_f64(), dl.state().text()));
                                break;
                            }
                            crate::model_dl::ModelState::Failed(e) => {
                                crate::health::event("test_run", &format!("modeldl: failed after {:.1} s: {e}", t0.elapsed().as_secs_f64()));
                                break;
                            }
                            s => {
                                if t0.elapsed().as_secs_f64() >= next {
                                    next += 30.0;
                                    crate::health::event("test_run", &format!("modeldl: {}", s.text()));
                                }
                            }
                        }
                        if t0.elapsed().as_secs() > 3 * 3600 {
                            crate::health::event("test_run", "modeldl: gave up after 3 hours");
                            break;
                        }
                    }
                });
            }
            Action::Rollback(forward) => {
                // the Updates row's own words say which way the kept version lies
                let row = crate::rollback::row();
                let name = if *forward { "rollforward" } else { "rollback" };
                match row {
                    Some(w) if w.starts_with("Go back") != *forward => {
                        crate::health::event("test_run", &format!("{name}: \"{w}\", going"));
                        if let Some(ask) = crate::rollback::go_back_ask() {
                            crate::health::event("test_run", &format!("{name}: the click would ask first: {ask}"));
                        }
                        self.go_back_version(ctx);
                        crate::health::event("test_run", &format!("{name}: {}", self.message));
                    }
                    Some(w) => crate::health::event("test_run", &format!("{name}: refused, the row says \"{w}\"")),
                    None => crate::health::event("test_run", &format!("{name}: nothing is kept to go to")),
                }
            }
            Action::Guide(op) => self.guide_script(op, ctx),
            Action::Analyse(f) => {
                // the song's collection entry (made when the file is not in it yet) takes the result when
                // it comes, as the right-click Analyze does: BPM, grid and key, a BPM Lock keeping its own
                self.add_file_entry(f);
                let f = f.clone();
                let (tx, rx) = std::sync::mpsc::channel();
                self.lib.reanalyse.script.push(rx);
                std::thread::spawn(move || {
                    let t0 = std::time::Instant::now();
                    match crate::track::reanalyse_file(&f) {
                        Some((d, sr)) => {
                            crate::health::event("test_run", &format!("analyse: {}: {:.2} bpm, key {:?}, {sr} Hz, saved as version {} in {:.1} s", f.display(), d.bpm, d.key, crate::track::CURRENT_ANALYSIS_VERSION, t0.elapsed().as_secs_f64()));
                            let _ = tx.send((f, d, sr));
                        }
                        None => crate::health::event("test_run", &format!("analyse: {} is not there or cannot be read", f.display())),
                    }
                });
            }
            Action::GenStems(t) => {
                // what the right-click "Generate Stems" does on a browser song
                let idx = match t {
                    GenTarget::Deck(d) => eng.decks[*d].lib_idx,
                    GenTarget::File(f) if f.exists() => Some(self.add_file_entry(f)),
                    GenTarget::File(f) => {
                        crate::health::event("test_run", &format!("genstems: {} is not there", f.display()));
                        None
                    }
                };
                match idx {
                    Some(i) => self.prepare_stems(&[i]),
                    None => crate::health::event("test_run", "genstems: no song to make stems for"),
                }
            }
            Action::Volume(d, v) => eng.decks[*d].volume = *v,
            Action::Jump(d, secs) => {
                let dk = &mut eng.decks[*d];
                if let Some(t) = &dk.track {
                    dk.pos = (secs * t.sr as f64).min(t.frames as f64 - 1.0);
                    crate::health::event("test_run", &format!("deck {}: jump to {secs:.1} s", deck_name(*d)));
                }
            }
            Action::Scratch(d, secs) => {
                run.scratch = Some((*d, run.t + secs, eng.decks[*d].pos));
                crate::health::event("test_run", &format!("deck {}: scratch for {secs:.0} s", deck_name(*d)));
            }
            Action::Snap(on) => {
                eng.snap = *on;
                eng.push_switches();
            }
            Action::Quant(on) => {
                eng.quant = *on;
                eng.push_switches();
            }
            Action::Transport(d, op) => {
                let line = transport_press(&mut eng.decks[*d], op);
                crate::health::event("grid", &format!("t={:.2} deck {} {line}", run.t, deck_name(*d)));
            }
            Action::Log => {}
            Action::LogEvery(s) => {
                run.log_every = *s;
                run.next_log = run.t + *s;
            }
            Action::End => {
                run.ended = true;
                crate::health::event("test_run", &format!("end: the script's end at {:.1} s", run.t));
                crate::app::note_close("the test script's end");
                ctx.send_viewport_cmd(eframe::egui::ViewportCommand::Close);
            }
        }
    }

    /// The `script_state` line: clock, master, decks, stems, Pattern Players.
    fn test_state(&self, run: &mut TestRun, eng: &Engine) -> String {
        let master = eng.master_deck.map(deck_name).unwrap_or("clock");
        let levels = self.link.levels();
        let mut s = format!("t={:.2} clock {:.3} BPM beat {:.3}, master {master}", run.t, eng.clock_bpm, eng.fx_clock);
        if eng.master_deck.is_some() || !eng.auto_master {
            s.push_str(if eng.auto_master { " (AUTO)" } else { "" });
        }
        for d in 0..NDECKS {
            let deck = &eng.decks[d];
            if !deck.sounds() {
                continue;
            }
            let bpm = deck.bpm().unwrap_or(0.0);
            s.push_str(&format!(" | {}: {bpm:.3} BPM phase {:.3}{}{}", deck_name(d), deck.phase(), if deck.playing { " playing" } else { " stopped" }, if deck.sync { " SYNC" } else { "" }));
            // rc.41: the deck's output level since the last line (RMS) and its peak
            let (lv, seen) = (levels[d], run.lv_seen[d]);
            let db = |x: Option<f32>| x.map(|v| format!("{v:.1}")).unwrap_or_else(|| "-".into());
            let (rms, pk) = lv.0.since(&seen.0);
            s.push_str(&format!(" out rms {} peak {:.1} dBFS", db(rms), pk));
            if deck.stems.is_some() && !deck.stems_off {
                // each stem's volume knob, the gain it makes (the knob squared), and its level
                let vol: Vec<String> = deck.stem.iter().map(|k| if k.mute { "mute".into() } else { format!("{:.2}", k.volume) }).collect();
                let gain: Vec<String> = deck.stem.iter().map(|k| format!("{:.2}", k.gain())).collect();
                let st: Vec<String> = (0..4)
                    .map(|k| {
                        let (r, p) = lv.1[k].since(&seen.1[k]);
                        format!("{}/{:.1}", db(r), p)
                    })
                    .collect();
                s.push_str(&format!(" stems vol {} gain {} rms/peak dBFS {}", vol.join(","), gain.join(","), st.join(" ")));
            }
        }
        // HV-156: each Loop Deck's loops: playing or not, what they record, what they follow, and the hand-overs so far
        for d in 0..NDECKS {
            let Some(ld) = eng.loopdecks[d].as_ref().filter(|_| eng.decks[d].loopdeck) else { continue };
            let lanes: Vec<String> = ld
                .lanes
                .iter()
                .enumerate()
                .map(|(k, l)| {
                    use crate::looprec::State;
                    let st = match (l.rec.state, l.rec.playing, l.rec.overdub) {
                        (State::Empty, _, _) => "empty",
                        (State::Armed, _, _) => "armed",
                        (State::Recording, _, _) => "recording",
                        (State::Ready, _, true) => "overdub",
                        (State::Ready, true, false) => "playing",
                        (State::Ready, false, false) => "stopped",
                    };
                    let ext_lane = l.src_deck.is_none() && l.rec.source == crate::looprec::Source::Ext;
                    let src = match l.src_deck {
                        Some(o) => deck_name(o).to_string(),
                        None if ext_lane => "the External Input".to_string(),
                        None => "main".to_string(),
                    };
                    // an Ext loop: the loudest sample of the input it was given over about the last 5 s (SILENT: no signal arrived)
                    let peak = if ext_lane {
                        if l.ctx.in_peak > 1e-5 { format!(", input peak {:.1} dBFS", 20.0 * l.ctx.in_peak.log10()) } else { ", input SILENT".to_string() }
                    } else {
                        String::new()
                    };
                    let follows = if l.rec.lock_deck >= 0 { format!("locked to {}", deck_name(l.rec.lock_deck as usize)) } else if l.rec.lock_lost { "handed over to the Master Clock".into() } else { "on the Master Clock".into() };
                    format!("{}: {st}{} src {src}{peak}, {follows}, progress {:.2}, hand-overs {} (last: tempo change at most {:.1} %/s, beat jump {:.3})", k + 1, if l.mute { " MUTED" } else { "" }, l.rec.progress(), l.ctx.ho_count, l.ctx.ho_rate, l.ctx.ho_jump)
                })
                .collect();
            s.push_str(&format!(" | LOOPS {}: {}", deck_name(d), lanes.join("; ")));
            for (k, l) in ld.lanes.iter().enumerate() {
                if l.ctx.ho_count > run.ho_seen[d][k] {
                    run.ho_seen[d][k] = l.ctx.ho_count;
                    crate::health::event("lane_handover", &format!("t={:.2} loop {} of deck {}: hand-over {} to the Master Clock started (its source deck stopped, ejected or loaded another track): the tempo ramps at the HV-185 rate (the cap is {:.0} %/s); the largest tempo change between blocks and the largest beat jump of the hand-over are in the LOOPS part of the next script_state lines", run.t, k + 1, deck_name(d), l.ctx.ho_count, crate::engine::GLIDE_MAX / crate::engine::PHASE_LOCK_SECS * 100.0));
                }
            }
        }
        // HV-020: Remix Deck slots and Live Input decks
        for d in 0..NDECKS {
            let deck = &eng.decks[d];
            if deck.rmx.on {
                let slots: Vec<String> = (0..crate::remix::NSLOTS)
                    .map(|k| {
                        let (st, c) = (deck.rmx_st[k], deck.rmx.slot[k]);
                        // where the cell started against its quantise boundary, in ms at the
                        // master tempo (the check sheet's "starts on the boundary")
                        let play = if st.playing >= 0 {
                            // the quantise the cell waited for (it may have been changed since)
                            let q = st.start_quant;
                            let off = if q > 0.0 { format!(", {:+.3} ms off its {} boundary", boundary_off_ms(st.start_beat, q, eng.master_bpm()), quant_name(q)) } else { ", started with quantise off".into() };
                            format!("cell {} from beat {:.4}{off}", st.playing + 1, st.start_beat)
                        } else {
                            "-".into()
                        };
                        let wait = match st.pending {
                            -1 => String::new(),
                            -2 => " (stop waiting)".into(),
                            p => format!(" (cell {} waiting)", p + 1),
                        };
                        format!("{}: {play}{wait} vol {:.2}{}{}", k + 1, c.volume, if c.mute { " MUTE" } else { "" }, if c.filter_on && (c.filter - 0.5).abs() > 0.01 { format!(" filter {:.2}", c.filter) } else { String::new() })
                    })
                    .collect();
                let cells = deck.remix.as_ref().map(|s| s.cells.iter().flatten().filter(|c| c.is_some()).count()).unwrap_or(0);
                s.push_str(&format!(" | {} remix: {cells} cells, quant {} {}, slots {}", deck_name(d), if deck.rmx.quant { "on" } else { "off" }, crate::remix::QUANT_NAMES[(deck.rmx.quant_idx as usize).min(6)], slots.join("; ")));
            }
            if deck.live {
                s.push_str(&format!(" | {} live input", deck_name(d)));
            }
        }
        // the check sheet's routing checks: preview, main mix, recorder, Loop Recorder, aux, stems
        s.push_str(&format!(" | main meter {:.3}/{:.3}", eng.master_meter[0], eng.master_meter[1]));
        if eng.preview.is_some() {
            s.push_str(&format!(" | preview {} at {:.1}", if eng.preview_playing { "playing" } else { "stopped" }, eng.preview_pos));
        }
        if self.recording.is_some() {
            let p = self.recording_path().map(|p| p.display().to_string()).unwrap_or_default();
            // Source External writes the input pair, not the engine's record bus: the meter shown is
            // the input's peak (after the recorder's GAIN), as the Audio Recorder panel draws it
            if self.rec_capture.is_some() {
                let m = crate::recorder::capture_peak() * crate::engine::rec_ext_gain(eng.rec_gain);
                s.push_str(&format!(" | rec {:.1} s, input meter {:.3} ({:.1} dBFS), {p}", self.rec_seconds(eng), m, 20.0 * m.max(1e-5).log10()));
            } else {
                s.push_str(&format!(" | rec {:.1} s, meter {:.3}/{:.3}, {p}", self.rec_seconds(eng), eng.rec_meter[0], eng.rec_meter[1]));
            }
        }
        let lr = &eng.looprec;
        if lr.state != crate::looprec::State::Empty {
            s.push_str(&format!(" | looprec {:?} {} frames {} beats source {}{}", lr.state, lr.len, lr.size, lr.source.name(), if lr.playing { " playing" } else { "" }));
        }
        if eng.aux_meter > 0.0 {
            s.push_str(&format!(" | aux meter {:.3}", eng.aux_meter));
        }
        if let Some(st) = self.stem_jobs.status() {
            s.push_str(&format!(" | {st}"));
        }
        let hits = self.link.pp_hits();
        for u in 0..eng.fx.count().min(NUNITS) {
            if eng.fx.units[u].mode != FxMode::PatternPlayer {
                continue;
            }
            let (n, beat) = hits[u];
            let new = n.wrapping_sub(run.pp_seen[u]);
            run.pp_seen[u] = n;
            s.push_str(&format!(" | pp{}: {}{} hits, {new} new", u + 1, if eng.fx.units[u].pp.playing { "playing, " } else { "stopped, " }, n));
            if n > 0 {
                // how far the last hit was from its 16th, in ms at the clock's tempo
                let q = beat * 4.0;
                let off_ms = (q - q.round()) / 4.0 * 60_000.0 / eng.clock_bpm.max(1.0);
                s.push_str(&format!(", last on clock beat {beat:.3} ({off_ms:+.2} ms off its 16th)"));
            }
        }
        run.lv_seen = levels;
        s
    }
}

#[cfg(test)]
mod tests {
    /// `playkey A` is its own action (the press path), `play A` still sets the flag directly.
    #[test]
    fn playkey_presses_play_the_way_the_keyboard_does_and_play_does_not() {
        let acts = parse_script("t=1 playkey B
t=2 play B
").unwrap();
        assert!(matches!(acts[0].1, Action::PlayKey(1)));
        assert!(matches!(acts[1].1, Action::Play(1, true)));
        // the press at the end of a track that stops there raises the notice flag (the frame then says it); the flag-setting play does not
        let mut e = crate::engine::Engine::new(44100.0);
        let frames = 44100 * 10;
        e.decks[0].load(std::sync::Arc::new(crate::track::Track {
            title: "t".into(), artist: String::new(), sr: 44100, data: vec![0.1; frames * 2], frames, bpm: 120.0, grid_offset: 0.0, auto_bpm: 120.0, auto_grid: 0.0,
            stream: None, wave: vec![[0.0; 6]; frames / crate::track::WAVE_HOP + 1], key: None,
        }), Some(0));
        e.decks[0].stop_at_end = true;
        e.decks[0].pos = frames as f64 - 1.0;
        e.decks[0].playing = true; // what Action::Play does
        e.decks[0].playing = false;
        assert!(!e.decks[0].end_refused, "the direct flag never raised the notice");
        e.decks[0].toggle_play(); // what Action::PlayKey does
        assert!(e.decks[0].end_refused, "the press path says the press was ignored");
    }

    use super::*;

    #[test]
    fn the_check_sheet_actions_parse() {
        use crate::ui_remix::Flavor;
        let s = parse_script(
            "t=0 flavor C remix\nt=0.5 remix C cell 1 2 C:\\x\\a loop.wav\nt=1 remix C trigger 1 2\nt=2 remix C mute 1 on\nt=2 remix C filter 2 0.3\nt=2 remix C volume 3 0.5\nt=3 remix C quant 4\nt=3 remix C quant off\nt=4 remix C capture 2 1 A\nt=4 remix C capture 2 2 looprec\nt=5 remix C stop 1\nt=6 flavor D live\nt=7 preview C:\\x\\b.mp3\nt=8 preview stop\nt=9 rec start\nt=10 rec stop\nt=11 looprec source ext\nt=11 looprec record\nt=12 looprec play\nt=13 stemslib on\nt=14 volume D 0\n",
        )
        .unwrap();
        assert_eq!(s[0].1, Action::Flavor(2, Flavor::Remix));
        assert_eq!(s[1].1, Action::Remix(2, RemixOp::Cell(0, 1, PathBuf::from(r"C:\x\a loop.wav"))));
        assert_eq!(s[2].1, Action::Remix(2, RemixOp::Trigger(0, 1)));
        assert_eq!(s[6].1, Action::Remix(2, RemixOp::Quant(None, Some(4))));
        assert_eq!(s[7].1, Action::Remix(2, RemixOp::Quant(Some(false), None)));
        assert_eq!(s[8].1, Action::Remix(2, RemixOp::Capture(1, 0, Some(0))));
        assert_eq!(s[9].1, Action::Remix(2, RemixOp::Capture(1, 1, None)));
        assert_eq!(s[11].1, Action::Flavor(3, Flavor::Live));
        assert_eq!(s[12].1, Action::Preview(Some(PathBuf::from(r"C:\x\b.mp3"))));
        assert_eq!(s[13].1, Action::Preview(None));
        assert_eq!((s[14].1.clone(), s[15].1.clone()), (Action::Rec(true), Action::Rec(false)));
        assert_eq!(s[16].1, Action::LoopRec(LoopOp::Source(crate::looprec::Source::Ext)));
        assert_eq!(s[19].1, Action::StemsLibrary(true));
        // genstems: a file (spaces, quotes) or a deck
        let g = parse_script("t=1 genstems C:\\m\\a song, live.mp3\nt=2 genstems \"C:\\m\\q.mp3\"\nt=3 genstems b\n").unwrap();
        assert_eq!(g[0].1, Action::GenStems(GenTarget::File(PathBuf::from("C:\\m\\a song, live.mp3"))));
        assert_eq!(g[1].1, Action::GenStems(GenTarget::File(PathBuf::from("C:\\m\\q.mp3"))));
        assert_eq!(g[2].1, Action::GenStems(GenTarget::Deck(1)));
        assert!(parse_script("t=1 genstems\n").is_err());
        let a = parse_script("t=1 preparewaves\nt=2 analyse \"C:\\m\\a, b.mp3\"\n").unwrap();
        assert_eq!(a[0].1, Action::PrepareWaves);
        assert_eq!(a[1].1, Action::Analyse(PathBuf::from("C:\\m\\a, b.mp3")));
        assert!(parse_script("t=1 analyse\n").is_err());
        // HV-121 / HV-119 / HV-149 actions
        let n = parse_script("t=1 modeldl\nt=2 rollback\nt=3 rollforward\nt=4 guide 3\nt=5 guide Mixer\nt=6 guide next\nt=7 guide SKIP\nt=8 guide finish\n").unwrap();
        assert_eq!(n[0].1, Action::ModelDl);
        assert_eq!(n[1].1, Action::Rollback(false));
        assert_eq!(n[2].1, Action::Rollback(true));
        assert_eq!(n[3].1, Action::Guide(GuideOp::Step(2)));
        assert_eq!(n[4].1, Action::Guide(GuideOp::Step(6)));
        assert_eq!((&n[5].1, &n[6].1, &n[7].1), (&Action::Guide(GuideOp::Next), &Action::Guide(GuideOp::Skip), &Action::Guide(GuideOp::Finish)));
        assert_eq!(parse_script("t=0 guide other dj software\n").unwrap()[0].1, Action::Guide(GuideOp::Step(3)));
        for bad in ["t=1 guide", "t=1 guide 0", "t=1 guide 13", "t=1 guide sideways"] {
            assert!(parse_script(bad).is_err(), "{bad}");
        }
        assert_eq!(s[20].1, Action::Volume(3, 0.0));
        for bad in ["t=0 remix C trigger 5 1", "t=0 remix C trigger 1 17", "t=0 flavor C disco", "t=0 remix C quant 9", "t=0 remix C filter 1 2", "t=0 looprec source moon", "t=0 rec maybe"] {
            assert!(parse_script(bad).is_err(), "{bad}");
        }
    }

    /// "analyse <path>" reaches the collection entry: after it the entry (what a deck load uses) has the
    /// analyser's BPM; a song with a BPM Lock keeps its BPM.
    #[test]
    fn analyse_puts_the_result_into_the_collection_entry() {
        let _g = crate::visual_tests::render_lock().lock().unwrap_or_else(|e| e.into_inner());
        crate::app::HEADLESS.store(true, std::sync::atomic::Ordering::SeqCst);
        let ctx = eframe::egui::Context::default();
        let cc = eframe::CreationContext::_new_kittest(ctx.clone());
        let mut app = crate::app::App::new(&cc, Some(PathBuf::from("headless.png")), false);
        let engine = app.engine.clone();
        let mut run = TestRun::new(TestCmds::default());
        let mut e = engine.lock().unwrap();
        let d = std::env::temp_dir().join(format!("hv-analyse-entry-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let (a, b) = (d.join("a.wav"), d.join("b.wav"));
        crate::track::write_test_wav(&a, 8, 220.0);
        crate::track::write_test_wav(&b, 8, 330.0);
        let (ia, ib) = (app.add_file_entry(&a), app.add_file_entry(&b));
        app.entries[ia].bpm = Some(168.0245);
        app.entries[ib].bpm = Some(150.0);
        app.entries[ib].bpm_locked = true;
        app.test_action(&mut run, &ctx, &mut e, &Action::Analyse(a.clone()), 0.0);
        app.test_action(&mut run, &ctx, &mut e, &Action::Analyse(b.clone()), 0.0);
        let t0 = std::time::Instant::now();
        while !app.lib.reanalyse.script.is_empty() && t0.elapsed().as_secs() < 60 {
            std::thread::sleep(std::time::Duration::from_millis(50));
            app.poll_script_analyse();
        }
        assert!(app.lib.reanalyse.script.is_empty());
        let found = app.entries[ia].bpm.unwrap();
        assert!((found - 168.0245).abs() > 1.0 && (60.0..=200.0).contains(&found), "the entry has the analyser's BPM, not the old one: {found}");
        assert!(app.entries[ia].grid_secs.is_some() && app.entries[ia].analyzed);
        assert_eq!(app.entries[ib].bpm, Some(150.0), "a BPM Lock keeps its BPM");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn the_play_script_step_on_a_covered_deck_reads_stopped_in_the_script_state_sample() {
        // HV-156: the `play C` step wrote the screen's copy of the flag; the script_state line read it back as "playing" for one sample
        use crate::ui_remix::Flavor;
        let _g = crate::visual_tests::render_lock().lock().unwrap_or_else(|e| e.into_inner());
        crate::app::HEADLESS.store(true, std::sync::atomic::Ordering::SeqCst);
        let ctx = eframe::egui::Context::default();
        let cc = eframe::CreationContext::_new_kittest(ctx.clone());
        let mut app = crate::app::App::new(&cc, Some(PathBuf::from("headless.png")), false);
        let engine = app.engine.clone();
        let mut run = TestRun::new(TestCmds::default());
        let mut e = engine.lock().unwrap();
        app.test_action(&mut run, &ctx, &mut e, &Action::Flavor(2, Flavor::Remix), 0.0);
        e.decks[2].covered = true;
        app.test_action(&mut run, &ctx, &mut e, &Action::Play(2, true), 0.0);
        let line = app.test_state(&mut run, &e);
        assert!(line.contains(" C: ") && !line.contains("playing"), "deck C reads stopped at once: {line}");
        assert!(!e.decks[2].playing && e.decks[2].start_refused);
    }

    #[test]
    fn a_remix_trigger_on_a_covered_deck_starts_nothing() {
        // HV-156: the sample trigger also starts the deck: not when a Large Loop Deck covers it
        use crate::ui_remix::Flavor;
        let _g = crate::visual_tests::render_lock().lock().unwrap_or_else(|e| e.into_inner());
        crate::app::HEADLESS.store(true, std::sync::atomic::Ordering::SeqCst);
        let ctx = eframe::egui::Context::default();
        let cc = eframe::CreationContext::_new_kittest(ctx.clone());
        let mut app = crate::app::App::new(&cc, Some(PathBuf::from("headless.png")), false);
        let engine = app.engine.clone();
        let mut run = TestRun::new(TestCmds::default());
        let mut e = engine.lock().unwrap();
        app.test_action(&mut run, &ctx, &mut e, &Action::Flavor(2, Flavor::Remix), 0.0);
        e.decks[2].covered = true;
        let seq = e.decks[2].rmx.slot[0].seq;
        app.test_action(&mut run, &ctx, &mut e, &Action::Remix(2, RemixOp::Trigger(0, 0)), 0.0);
        assert!(!e.decks[2].playing && e.decks[2].rmx.slot[0].seq == seq && e.decks[2].start_refused, "nothing triggered, not playing");
        e.decks[2].covered = false;
        app.test_action(&mut run, &ctx, &mut e, &Action::Remix(2, RemixOp::Trigger(0, 0)), 0.0);
        assert!(e.decks[2].playing && e.decks[2].rmx.slot[0].seq == seq + 1, "uncovered it triggers and starts as before");
    }

    #[test]
    fn the_loopsize_verb_sets_a_loop_decks_size_and_only_in_a_script() {
        // HV-216: test mode only: the verb exists in the script parser and nowhere else
        use crate::loopdeck::LoopSize;
        use crate::ui_remix::Flavor;
        let s = parse_script("t=1 flavor A loop
t=2 loopsize A large
t=3 loopsize A mini
t=4 loopsize A small").unwrap();
        assert_eq!(s[1].1, Action::LoopSize(0, LoopSize::Large));
        assert!(parse_script("t=1 loopsize A huge").is_err() && parse_script("t=1 loopsize A").is_err());
        let _g = crate::visual_tests::render_lock().lock().unwrap_or_else(|e| e.into_inner());
        crate::app::HEADLESS.store(true, std::sync::atomic::Ordering::SeqCst);
        let ctx = eframe::egui::Context::default();
        let cc = eframe::CreationContext::_new_kittest(ctx.clone());
        let mut app = crate::app::App::new(&cc, Some(PathBuf::from("headless.png")), false);
        let engine = app.engine.clone();
        let mut run = TestRun::new(TestCmds::default());
        let mut e = engine.lock().unwrap();
        app.test_action(&mut run, &ctx, &mut e, &Action::LoopSize(0, LoopSize::Mini), 0.0);
        assert_ne!(app.mx.lview[0].size, LoopSize::Mini, "not a Loop Deck yet: nothing changes");
        app.test_action(&mut run, &ctx, &mut e, &Action::Flavor(0, Flavor::Loop), 0.0);
        for sz in [LoopSize::Mini, LoopSize::Small] {
            app.test_action(&mut run, &ctx, &mut e, &Action::LoopSize(0, sz), 0.0);
            assert_eq!(app.mx.lview[0].size, sz);
        }
        app.test_action(&mut run, &ctx, &mut e, &Action::LoopSize(0, LoopSize::Large), 0.0);
        assert_eq!(app.mx.lview[0].size, LoopSize::Large);
        assert_eq!(app.shown_decks(), 4, "Large put the screen in the 4-deck layout");
    }

    #[test]
    fn the_remix_and_live_actions_act_on_a_real_app() {
        use crate::ui_remix::Flavor;
        let _g = crate::visual_tests::render_lock().lock().unwrap_or_else(|e| e.into_inner());
        crate::app::HEADLESS.store(true, std::sync::atomic::Ordering::SeqCst);
        let ctx = eframe::egui::Context::default();
        let cc = eframe::CreationContext::_new_kittest(ctx.clone());
        let mut app = crate::app::App::new(&cc, Some(PathBuf::from("headless.png")), false);
        let engine = app.engine.clone();
        let mut run = TestRun::new(TestCmds::default());
        let mut e = engine.lock().unwrap();
        app.test_action(&mut run, &ctx, &mut e, &Action::Flavor(2, Flavor::Remix), 0.0);
        assert!(app.prefs.remix_flavor[2] && e.decks[2].rmx.on, "deck C is a Remix Deck");
        // a cell with a sample, then a trigger
        let set = crate::remix::RemixSet::from_cells("t".into(), vec![crate::remix::Cell::new("x".into(), None, 44100.0, vec![0.1; 2 * 44100], Some(120.0))]);
        e.decks[2].remix = Some(std::sync::Arc::new(set));
        let seq = e.decks[2].rmx.slot[0].seq;
        app.test_action(&mut run, &ctx, &mut e, &Action::Remix(2, RemixOp::Trigger(0, 0)), 0.0);
        assert_eq!((e.decks[2].rmx.slot[0].want, e.decks[2].rmx.slot[0].seq, e.decks[2].playing), (0, seq + 1, true));
        app.test_action(&mut run, &ctx, &mut e, &Action::Remix(2, RemixOp::Mute(0, true)), 0.0);
        app.test_action(&mut run, &ctx, &mut e, &Action::Remix(2, RemixOp::Quant(None, Some(4))), 0.0);
        assert!(e.decks[2].rmx.slot[0].mute && e.decks[2].rmx.quant_idx == 4);
        // the state line names the Remix Deck's slots, and a sounding cell's offset from its boundary
        let line = app.test_state(&mut run, &e);
        assert!(line.contains("C remix: 1 cells, quant on 1 Bar"), "{line}");
        e.decks[2].rmx_st[0] = crate::remix::SlotState { playing: 0, pending: -1, progress: 0.1, start_beat: 16.0, start_quant: 4.0 };
        let line = app.test_state(&mut run, &e);
        assert!(line.contains("cell 1 from beat 16.0000, +0.000 ms off its 1 Bar boundary"), "{line}");
        // Harvesta-test's case: a cell started on beat 7 with quantise 1 beat, quantise since set
        // to 1 Bar: measured against the 1 beat it waited for, not against today's 1 Bar
        e.decks[2].rmx_st[0] = crate::remix::SlotState { playing: 0, pending: -1, progress: 0.1, start_beat: 7.0, start_quant: 1.0 };
        let line = app.test_state(&mut run, &e);
        assert!(line.contains("cell 1 from beat 7.0000, +0.000 ms off its 1 boundary") && line.contains("quant on 1 Bar"), "{line}");
        e.decks[2].rmx_st[0] = crate::remix::SlotState { playing: 0, pending: -1, progress: 0.1, start_beat: 7.3, start_quant: 0.0 };
        assert!(app.test_state(&mut run, &e).contains("cell 1 from beat 7.3000, started with quantise off"));
        assert_eq!((quant_name(4.0), quant_name(0.25), quant_name(3.0)), ("1 Bar".to_string(), "1/4".to_string(), "3 beat".to_string()));
        assert!((boundary_off_ms(16.02, 4.0, 120.0) - 10.0).abs() < 1e-9 && (boundary_off_ms(15.99, 1.0, 120.0) + 5.0).abs() < 1e-9);
        app.test_action(&mut run, &ctx, &mut e, &Action::Flavor(3, Flavor::Live), 0.0);
        assert!(e.decks[3].live && app.test_state(&mut run, &e).contains("D live input"));
        app.test_action(&mut run, &ctx, &mut e, &Action::Flavor(2, Flavor::Track), 0.0);
        assert!(!e.decks[2].rmx.on && !app.prefs.remix_flavor[2]);
        app.test_action(&mut run, &ctx, &mut e, &Action::StemsLibrary(true), 0.0);
        assert!(app.prefs.stems_library);
    }

    fn args(v: &[&str]) -> Vec<String> {
        std::iter::once("harvesta").chain(v.iter().copied()).map(String::from).collect()
    }

    #[test]
    fn the_commands_are_read_from_the_arguments() {
        assert!(TestCmds::parse(&args(&["--soak", "30"])).unwrap().is_none());
        let c = TestCmds::parse(&args(&["--soak", "5", "--load", "A=C:\\m\\a.mp3,B=C:\\m\\b b.mp3", "--stem", "--fx", "2=pattern:kick,3", "--stemdeck", "C=C:\\m\\s.stem.mp4"])).unwrap().unwrap();
        assert_eq!(c.loads, vec![(0, PathBuf::from("C:\\m\\a.mp3")), (1, PathBuf::from("C:\\m\\b b.mp3"))]);
        assert_eq!(c.as_stem, Some(true));
        assert_eq!(c.fx, vec![FxSpec { unit: 1, sample: Some(0), pattern: Some(2) }]);
        assert_eq!(c.stemdecks, vec![(2, PathBuf::from("C:\\m\\s.stem.mp4"))]);
        let c = TestCmds::parse(&args(&["--fx", "1=pattern:closed hat", "--track"])).unwrap().unwrap();
        assert_eq!(c.fx[0].sample, Some(4));
        assert_eq!(c.as_stem, Some(false));
        assert_eq!(TestCmds::parse(&args(&["--fx", "1=pattern:7,2"])).unwrap().unwrap().fx[0], FxSpec { unit: 0, sample: Some(6), pattern: Some(1) });
        // a comma in a file name, quoted or not, does not split it
        let c = TestCmds::parse(&args(&["--soak", "5", "--load", "A=C:\\m\\one, two.mp3,B=\"C:\\m\\x,B=y.mp3\",C=C:\\m\\c.mp3"])).unwrap().unwrap();
        assert_eq!(c.loads, vec![(0, PathBuf::from("C:\\m\\one, two.mp3")), (1, PathBuf::from("C:\\m\\x,B=y.mp3")), (2, PathBuf::from("C:\\m\\c.mp3"))]);
        for bad in [&["--load", "E=x.mp3"][..], &["--load", "x.mp3"], &["--fx", "5=pattern"], &["--fx", "1=delay"], &["--fx", "1=pattern:cowbell"], &["--fx", "1=pattern:1,9"], &["--load"]] {
            assert!(TestCmds::parse(&args(bad)).is_err(), "{bad:?}");
        }
    }

    #[test]
    fn hv099_cue_and_loop_actions_parse_and_log_their_grid_offset() {
        let s = parse_script("t=1 snap on\nt=1 quant off\nt=2 cue A\nt=3 hotcue B 3\nt=4 hotcue B 3 clear\nt=5 loop A auto 7\nt=6 loop A in\nt=7 loop A out\nt=8 loop A off\nt=9 beatjump A -4\nt=9.5 beatjump B +0.5\n").unwrap();
        assert_eq!(
            s,
            vec![
                (1.0, Action::Snap(true)),
                (1.0, Action::Quant(false)),
                (2.0, Action::Transport(0, TransportOp::Cue)),
                (3.0, Action::Transport(1, TransportOp::Hotcue(2))),
                (4.0, Action::Transport(1, TransportOp::HotcueClear(2))),
                (5.0, Action::Transport(0, TransportOp::LoopAuto(Some(7)))),
                (6.0, Action::Transport(0, TransportOp::LoopIn)),
                (7.0, Action::Transport(0, TransportOp::LoopOut)),
                (8.0, Action::Transport(0, TransportOp::LoopOff)),
                (9.0, Action::Transport(0, TransportOp::BeatJump(-4.0))),
                (9.5, Action::Transport(1, TransportOp::BeatJump(0.5))),
            ]
        );
        for bad in ["t=1 hotcue A 9", "t=1 loop A sideways", "t=1 beatjump A many", "t=1 snap maybe", "t=1 loop A auto 99"] {
            assert!(parse_script(bad).is_err(), "{bad}");
        }
        // a press logs where it landed against the grid, in samples
        let mut e = Engine::new(44100.0);
        e.decks[0].load(crate::rt::tests::clicks(60.0, 120.0), Some(0));
        e.push_switches();
        let d = &mut e.decks[0];
        d.pos = 22050.0 * 8.3;
        d.playing = true;
        let l = transport_press(d, &TransportOp::Hotcue(0));
        assert!(l.contains("hotcue 1 set at frame 176400.000, beat 8.0000, +0.000 samples off the grid"), "{l}");
        let l = transport_press(d, &TransportOp::LoopAuto(Some(7)));
        assert!(l.contains("auto loop 4 beats: in at frame 176400.000") && l.contains("out at frame 264600.000"), "{l}");
        transport_press(d, &TransportOp::LoopOff);
        d.pos = 22050.0 * 20.6;
        let l = transport_press(d, &TransportOp::Hotcue(0));
        assert!(l.contains("hotcue 1 jump: QUANT jump waits for frame 463050.000, beat 21.0000") && l.contains("target frame 176400.000"), "{l}");
        assert_eq!(grid_off_samples(d, 22050.0 * 3.0 + 7.0), 7.0);
        // the script for Harvesta-test's Yoga check parses: 20 sets, 4 QUANT jumps, 4 beat jumps
        let s = parse_script(include_str!("../../tools/test-scripts/hv099-grid-sets.txt")).unwrap();
        let n = |f: &dyn Fn(&TransportOp) -> bool| s.iter().filter(|(_, a)| matches!(a, Action::Transport(_, op) if f(op))).count();
        assert_eq!(n(&|o| matches!(o, TransportOp::Hotcue(_))), 16);
        assert_eq!(n(&|o| matches!(o, TransportOp::LoopAuto(_) | TransportOp::LoopOut)), 8);
        assert_eq!(n(&|o| matches!(o, TransportOp::BeatJump(_))), 4);
    }

    #[test]
    fn a_script_reads_its_timed_actions_in_time_order() {
        let s = parse_script(
            "# items 24-28\n\
             t=10 sync A\n\
             t=20 master clock   # the clock takes over\n\
             t=5 play B\n\
             \n\
             t=30 pp play 1\n\
             t=31 sync B off\n\
             t=32 clock 124.5\n\
             t=33 stem A 2 0\n\
             t=33.5 keylock A on\n\
             t=33.6 tempo B +12.5\n\
             t=33.7 fx 2 on C\n\
             t=34 log every 0.5\n\
             t=35 load C C:\\music\\a song.mp3\n\
             t=36 master B\n\
             t=40 end\n",
        )
        .unwrap();
        assert_eq!(
            s,
            vec![
                (5.0, Action::Play(1, true)),
                (10.0, Action::Sync(0, None)),
                (20.0, Action::Master(None)),
                (30.0, Action::Pp(0, true)),
                (31.0, Action::Sync(1, Some(false))),
                (32.0, Action::Clock(124.5)),
                (33.0, Action::Stem(0, 1, 0.0)),
                (33.5, Action::Keylock(0, true)),
                (33.6, Action::Tempo(1, 12.5)),
                (33.7, Action::Fx(1, 2, true)),
                (34.0, Action::LogEvery(0.5)),
                (35.0, Action::Load(2, PathBuf::from("C:\\music\\a song.mp3"))),
                (36.0, Action::Master(Some(1))),
                (40.0, Action::End),
            ]
        );
        for bad in ["10 play A", "t=x play A", "t=1 jump A", "t=1 play E", "t=1 clock fast", "t=1 pp go 1", "t=1 stem A 5 1", "t=1 sync A maybe", "t=1 keylock A maybe", "t=1 tempo A fast", "t=1 fx 9 on A", "t=1 fx 1 on"] {
            assert!(parse_script(bad).is_err(), "{bad}");
        }
    }

    /// HV-156: the `lane` lines (one loop of a Loop Deck) parse, with every verb, and the four-loop soak script parses.
    #[test]
    fn the_lane_lines_parse_and_the_hv156_soak_script_parses() {
        use crate::ui_remix::Flavor;
        let s = parse_script(
            "t=1 lane A 1 record
t=2 lane B 4 play
t=3 lane A 2 undo
t=4 lane A 3 delete
t=5 lane A 3 mute on
t=6 lane A 1 size 16
t=7 lane A 2 src C
t=8 lane A 4 src main
t=9 lane A 4 level 0.4
",
        )
        .unwrap();
        assert_eq!(s[0].1, Action::Lane(0, 0, LaneAct::Record));
        assert_eq!(s[1].1, Action::Lane(1, 3, LaneAct::Play));
        assert_eq!(s[2].1, Action::Lane(0, 1, LaneAct::Undo));
        assert_eq!(s[3].1, Action::Lane(0, 2, LaneAct::Delete));
        assert_eq!(s[4].1, Action::Lane(0, 2, LaneAct::Mute(true)));
        assert_eq!(s[5].1, Action::Lane(0, 0, LaneAct::Size(16)));
        assert_eq!(s[6].1, Action::Lane(0, 1, LaneAct::Src(Some(2))));
        assert_eq!(s[7].1, Action::Lane(0, 3, LaneAct::Src(None)));
        assert_eq!(s[8].1, Action::Lane(0, 3, LaneAct::Level(0.4)));
        assert_eq!(parse_script("t=0 lane A 4 src ext
").unwrap()[0].1, Action::Lane(0, 3, LaneAct::SrcExt));
        assert_eq!(parse_script("t=0 lane A 2 trigger
t=1 lane A 2 triggernow
t=2 lane A 2 swap
").unwrap().iter().map(|a| a.1.clone()).collect::<Vec<_>>(), vec![Action::Lane(0, 1, LaneAct::Trigger(false)), Action::Lane(0, 1, LaneAct::Trigger(true)), Action::Lane(0, 1, LaneAct::Swap)]);
        for bad in ["t=1 lane A 9 record", "t=1 lane A 0 record", "t=1 lane A 1 size 5", "t=1 lane A 1 mute maybe", "t=1 lane A 1 level 2", "t=1 lane A 1 jump", "t=1 lane E 1 record"] {
            assert!(parse_script(bad).is_err(), "{bad}");
        }
        let text = include_str!("../../tools/test-scripts/hv156-lanes-sample.txt");
        let s = parse_script(text).unwrap();
        assert!(s.len() > 200);
        assert!(s.iter().any(|(_, a)| matches!(a, Action::Flavor(0, Flavor::Loop))));
        for k in 0..4 {
            assert!(s.iter().any(|(_, a)| *a == Action::Lane(0, k, LaneAct::Record)), "loop {k} is recorded");
        }
        assert!(s.windows(2).all(|w| w[0].0 <= w[1].0), "in time order");
        assert!(s.iter().any(|(_, a)| matches!(a, Action::End)), "it ends itself");
        // the External-mixing Ext soak: the same script with loop 4 on the External Input
        let ext = parse_script(include_str!("../../tools/test-scripts/hv156-ext-lanes-sample.txt")).unwrap();
        assert!(ext.iter().any(|(_, a)| *a == Action::Lane(0, 3, LaneAct::SrcExt)), "loop 4 records the External Input");
        assert!(!ext.iter().any(|(_, a)| *a == Action::Lane(0, 3, LaneAct::Src(None))), "and not the main mix");
        assert_eq!(ext.len(), s.len(), "otherwise the same lines");
    }

    #[test]
    fn a_deck_becomes_a_loop_deck_and_goes_back() {
        use crate::ui_remix::Flavor;
        let _g = crate::visual_tests::render_lock().lock().unwrap_or_else(|e| e.into_inner());
        crate::app::HEADLESS.store(true, std::sync::atomic::Ordering::SeqCst);
        let ctx = eframe::egui::Context::default();
        let cc = eframe::CreationContext::_new_kittest(ctx.clone());
        let mut app = crate::app::App::new(&cc, Some(PathBuf::from("headless.png")), false);
        let engine = app.engine.clone();
        let mut run = TestRun::new(TestCmds::default());
        let mut e = engine.lock().unwrap();
        app.test_action(&mut run, &ctx, &mut e, &Action::Flavor(1, Flavor::Loop), 0.0);
        assert!(app.prefs.loop_flavor[1] && e.decks[1].loopdeck && app.deck_flavor(1) == Flavor::Loop, "deck B is a Loop Deck");
        assert!(e.decks[1].track.is_none() && e.decks[1].sounds(), "no track, and the deck counts as sounding");
        // a Remix Deck on another deck does not disturb it, and a Loop Deck is never also a Remix or Live deck
        app.test_action(&mut run, &ctx, &mut e, &Action::Flavor(1, Flavor::Remix), 0.0);
        assert!(!app.prefs.loop_flavor[1] && !e.decks[1].loopdeck && app.prefs.remix_flavor[1]);
        app.test_action(&mut run, &ctx, &mut e, &Action::Flavor(1, Flavor::Loop), 0.0);
        assert!(app.prefs.loop_flavor[1] && !app.prefs.remix_flavor[1] && !e.decks[1].rmx.on);
        app.test_action(&mut run, &ctx, &mut e, &Action::Flavor(1, Flavor::Track), 0.0);
        assert!(!app.prefs.loop_flavor[1] && !e.decks[1].loopdeck && app.deck_flavor(1) == Flavor::Track);
    }

    #[test]
    fn the_busy_load_script_parses() {
        let text = include_str!("../../tools/test-scripts/hv144-busy-load.txt");
        let s = parse_script(text).unwrap();
        assert!(s.len() > 100);
        assert!(s.iter().any(|(_, a)| matches!(a, Action::Jump(0, _))));
        assert!(s.iter().any(|(_, a)| matches!(a, Action::Scratch(0, _))));
        assert!(s.iter().any(|(_, a)| matches!(a, Action::GenStems(_))));
    }


    /// HV-144(b), the stream-1 crash (a streamed song's first-sound/grid placement read the empty sample buffer): a song over 10
    /// minutes goes through the REAL load path (`start_load` then `App::poll`) with "Initially cue to the first beat" on, SNAP on and
    /// off, in every deck flavour; it plays, cues, jumps and loops without a crash, and the flavours that take no track refuse it.
    #[test]
    fn a_streamed_song_loads_plays_cues_jumps_and_loops_in_every_deck_flavour_without_a_crash() {
        use crate::ui_remix::Flavor;
        let _g = crate::visual_tests::render_lock().lock().unwrap_or_else(|e| e.into_inner());
        crate::app::HEADLESS.store(true, std::sync::atomic::Ordering::SeqCst);
        // a mono 8-bit WAV of 11 minutes at 11025 Hz (7 MB): two seconds of silence, then a click every half second
        let sr = 11025u32;
        let n = sr as usize * 660;
        let mut b: Vec<u8> = Vec::new();
        b.extend(b"RIFF");
        b.extend(((36 + n) as u32).to_le_bytes());
        b.extend(b"WAVEfmt ");
        b.extend(16u32.to_le_bytes());
        b.extend(1u16.to_le_bytes());
        b.extend(1u16.to_le_bytes());
        b.extend(sr.to_le_bytes());
        b.extend(sr.to_le_bytes());
        b.extend(1u16.to_le_bytes());
        b.extend(8u16.to_le_bytes());
        b.extend(b"data");
        b.extend((n as u32).to_le_bytes());
        for i in 0..n {
            let t = i as f64 / sr as f64;
            let in_click = t >= 2.0 && (t * 2.0).fract() < 0.02;
            b.push(if in_click { if i % 2 == 0 { 230 } else { 26 } } else { 128 });
        }
        let dir = std::env::temp_dir().join(format!("hv-stream-real-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let song = dir.join("long.wav");
        std::fs::write(&song, &b).unwrap();
        let ctx = eframe::egui::Context::default();
        let cc = eframe::CreationContext::_new_kittest(ctx.clone());
        let mut app = crate::app::App::new(&cc, Some(PathBuf::from("headless.png")), false);
        let engine = app.engine.clone();
        let mut run = TestRun::new(TestCmds::default());
        let mut e = engine.lock().unwrap();
        let mut buf = vec![0.0f32; 2 * 512];
        for (flavor, deck) in [(Flavor::Track, 0usize), (Flavor::Stem, 1), (Flavor::Remix, 2), (Flavor::Live, 3)] {
            for snap in [true, false] {
                app.prefs.cue_first_beat = true;
                app.test_action(&mut run, &ctx, &mut e, &Action::Flavor(deck, flavor), 0.0);
                e.decks[deck].snap = snap;
                e.decks[deck].first_sound_cue = true;
                // its own copy per load: the whole-song analysis of the previous load saves its result by path, and a load that finds it never says "analysing" (a race with that job)
                let song = dir.join(format!("long-{deck}-{snap}.wav"));
                std::fs::write(&song, &b).unwrap();
                let idx = app.add_file_entry(&song);
                // (the flavours that take no track refuse through the menu path, which is `request_load`)
                if matches!(flavor, Flavor::Track | Flavor::Stem) {
                    app.start_load(deck, idx, false, true);
                } else {
                    app.request_load(deck, idx, &mut e, false);
                }
                let t0 = std::time::Instant::now();
                while app.loading[deck].is_some() && t0.elapsed().as_secs() < 60 {
                    std::thread::sleep(std::time::Duration::from_millis(5));
                    app.poll(&mut e);
                }
                match flavor {
                    Flavor::Track | Flavor::Stem => {
                        // a Stem Deck load of a song stems may be made for (up to 20 minutes) loads WHOLE: the stems path stays whole-song
                        let streamed = flavor == Flavor::Track;
                        assert!(e.decks[deck].track.as_ref().is_some_and(|t| t.stream.is_some() == streamed && (streamed || !t.data.is_empty())), "{flavor:?} snap {snap}: loaded {}", if streamed { "streamed" } else { "whole" });
                        if streamed {
                            // the first sound is found in the stream (the stream-1 crash read the empty buffer here)
                            let t = e.decks[deck].track.clone().unwrap();
                            let fs = t.first_sound_frame().expect("a first sound");
                            assert!((fs as f64 / t.sr as f64 - 2.0).abs() < 0.05, "{flavor:?} snap {snap}: first sound at {} s", fs as f64 / t.sr as f64);
                            // the analysis lands later: the deck is placed then (first sound with SNAP off, a beat with SNAP on), no panic
                            assert!(e.decks[deck].analysing);
                            crate::app::land_on_streamed_decks(&mut e, idx, &song, &crate::track::Detected { bpm: 120.0, grid_offset: 0.0, key: None }, 0, false, None, false);
                            assert!(!e.decks[deck].analysing && e.decks[deck].pos >= 1.9 * t.sr as f64, "{flavor:?} snap {snap}: placed past the silence at {}", e.decks[deck].pos / t.sr as f64);
                        }
                        // play, cue, jump and loop (the engine renders between)
                        let d = &mut e.decks[deck];
                        d.toggle_play();
                        for _ in 0..40 {
                            e.render(&mut buf, 2);
                        }
                        let d = &mut e.decks[deck];
                        d.cue_down();
                        d.cue_up();
                        d.pos = 300.0 * sr as f64;
                        d.loop_in_press();
                        for _ in 0..40 {
                            e.render(&mut buf, 2);
                        }
                        let d = &mut e.decks[deck];
                        d.loop_out_press();
                        d.beat_jump(4.0);
                        d.start_auto_loop();
                        for _ in 0..40 {
                            e.render(&mut buf, 2);
                        }
                        e.decks[deck].eject();
                    }
                    _ => {
                        assert!(e.decks[deck].track.is_none(), "{flavor:?}: a deck that takes no track refuses the load");
                    }
                }
                app.loading[deck] = None;
            }
        }
        let _ = std::fs::remove_dir_all(&dir);
    }




    /// HV-144(b), Yoga check of 24 Nov: the auto gain found after a streamed load is stored in the song's entry (+8.3 dB) and must still be there
    /// at the NEXT LOAD of the song (Traktor's rule). The load of a streamed song cannot measure a gain (it has no samples), and its 0 dB used to
    /// overwrite the stored one in `prepare_loaded`.
    #[test]
    fn the_gain_found_after_a_streamed_load_is_still_stored_at_the_next_load_of_the_song() {
        let _g = crate::visual_tests::render_lock().lock().unwrap_or_else(|e| e.into_inner());
        crate::app::HEADLESS.store(true, std::sync::atomic::Ordering::SeqCst);
        let sr = 11025u32;
        let n = sr as usize * 660;
        let mut b: Vec<u8> = Vec::new();
        b.extend(b"RIFF");
        b.extend(((36 + n) as u32).to_le_bytes());
        b.extend(b"WAVEfmt ");
        b.extend(16u32.to_le_bytes());
        b.extend(1u16.to_le_bytes());
        b.extend(1u16.to_le_bytes());
        b.extend(sr.to_le_bytes());
        b.extend(sr.to_le_bytes());
        b.extend(1u16.to_le_bytes());
        b.extend(8u16.to_le_bytes());
        b.extend(b"data");
        b.extend((n as u32).to_le_bytes());
        for i in 0..n {
            let t = i as f64 / sr as f64;
            let in_click = t >= 2.0 && (t * 2.0).fract() < 0.02;
            b.push(if in_click { if i % 2 == 0 { 230 } else { 26 } } else { 128 });
        }
        let dir = std::env::temp_dir().join(format!("hv-stream-gain-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let song = dir.join("long.wav");
        std::fs::write(&song, &b).unwrap();
        let ctx = eframe::egui::Context::default();
        let cc = eframe::CreationContext::_new_kittest(ctx.clone());
        let mut app = crate::app::App::new(&cc, Some(PathBuf::from("headless.png")), false);
        let engine = app.engine.clone();
        let mut e = engine.lock().unwrap();
        let idx = app.add_file_entry(&song);
        for pass in 0..2 {
            app.start_load(0, idx, false, true);
            let t0 = std::time::Instant::now();
            while app.loading[0].is_some() && t0.elapsed().as_secs() < 60 {
                std::thread::sleep(std::time::Duration::from_millis(5));
                app.poll(&mut e);
            }
            assert!(e.decks[0].track.as_ref().is_some_and(|t| t.stream.is_some()), "pass {pass}: the 11-minute song is streamed");
            if pass == 0 {
                // the whole-song analysis lands later and stores its gain in the entry (what `poll_stream_analysis` does)
                app.entries[idx].gain_db = Some(8.3);
                app.entries[idx].analyzed = true;
            } else {
                assert_eq!(app.entries[idx].gain_db, Some(8.3), "the second load must not overwrite the found gain with the streamed track's 0 dB");
            }
            app.loading[0] = None;
        }
        let _ = std::fs::remove_dir_all(&dir);
    }
    #[test]
    fn the_hv144_nextload_script_parses_with_a_second_load_after_the_analysis() {
        let text = include_str!("../../tools/test-scripts/hv144-nextload.txt");
        let s = parse_script(text).unwrap();
        assert_eq!(s.len(), 5, "volume, play, sync, load, end");
        assert!(s.iter().any(|(t, a)| *t == 3.5 && *a == Action::Sync(0, Some(true))), "SYNC armed at 3.5 s");
        assert!(s.iter().any(|(t, a)| *t == 40.0 && matches!(a, Action::Load(0, p) if p.ends_with("long.mp3"))), "the second load, after the analysis lands (about 28 s)");
        assert!(s.iter().any(|(_, a)| matches!(a, Action::End)));
        assert!(s.windows(2).all(|w| w[0].0 <= w[1].0), "in time order");
    }
    #[test]
    fn the_hv179_acceptance_script_parses() {
        let text = include_str!("../../tools/test-scripts/hv179-acceptance-sample.txt");
        let s = parse_script(text).unwrap();
        assert!(s.len() > 50);
        assert_eq!(s.iter().filter(|(_, a)| matches!(a, Action::GenStems(_))).count(), 4);
        assert_eq!(s.iter().filter(|(_, a)| matches!(a, Action::Clock(_))).count(), 5);
        assert!(s.windows(2).all(|w| w[0].0 <= w[1].0), "in time order");
    }

}
