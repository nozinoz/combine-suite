//! HV-126: the Mix Recorder's tracklist, its .cue sheets and the markers on the recording.
//!
//! While a mix is recorded, each deck's play starts are noted against the recording's own clock; the track that
//! started is the one a listener would hear. When the recording stops, a tracklist (one per set) and a .cue sheet
//! (one per WAV file: a long set is several) are written next to the WAV, and the recording's collection entry gets a
//! marker at every track start. Nothing is written into music files, and the recordings folder is never a music
//! folder (HV-050).
//!
//! THE FORMAT AND THE NAMES are in the first section only (`cue_path`, `tracklist_path`, `cue_time`, `cue_sheet`,
//! `tracklist_text`): a difference found by comparing with other recorders is a change in this one place. The .cue
//! layout follows the one Mixxx's recorder writes (header PERFORMER and TITLE with the quotes escaped, FILE "name"
//! WAVE, then per track TRACK nn AUDIO, TITLE, PERFORMER, INDEX 01 mm:ss:ff at 75 frames a second; a new sheet,
//! counting from 1 again, for every split file).

use std::path::{Path, PathBuf};
use std::time::Instant;

use crate::engine::NDECKS;

// ---- the format and the names -----------------------------------------------------------------------------------

/// The .cue sheet of a WAV file: beside it, same name.
pub fn cue_path(wav: &Path) -> PathBuf {
    wav.with_extension("cue")
}

/// The tracklist of a set: beside its first WAV, named after it.
pub fn tracklist_path(first_wav: &Path) -> PathBuf {
    let stem = first_wav.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_else(|| "Mix".into());
    first_wav.with_file_name(format!("{stem} tracklist.txt"))
}

/// "mm:ss:ff": minutes (two digits, more when the set is longer than 99 minutes), seconds, and 1/75 s frames, as .cue
/// sheets count.
pub fn cue_time(secs: f64) -> String {
    let total_frames = (secs.max(0.0) * 75.0).floor() as u64;
    let (f, s) = (total_frames % 75, total_frames / 75);
    format!("{:02}:{:02}:{:02}", s / 60, s % 60, f)
}

/// "h:mm:ss" for the tracklist.
pub fn clock_time(secs: f64) -> String {
    let s = secs.max(0.0) as u64;
    format!("{}:{:02}:{:02}", s / 3600, s % 3600 / 60, s % 60)
}

fn quoted(s: &str) -> String {
    // one line each: a title with a line break in it would break the sheet
    let one: String = s.chars().map(|c| if c == '\r' || c == '\n' { ' ' } else { c }).collect();
    format!("\"{}\"", one.replace('"', "\\\""))
}

/// One track of the set: when it started (seconds from the start of the recording, or of the file) and what it is.
#[derive(Clone, Debug, PartialEq)]
pub struct SetTrack {
    pub at: f64,
    pub artist: String,
    pub title: String,
}

impl SetTrack {
    /// "Artist - Title" (just the title when there is no artist).
    pub fn label(&self) -> String {
        if self.artist.trim().is_empty() { self.title.clone() } else { format!("{} - {}", self.artist, self.title) }
    }
}

/// The .cue sheet of one WAV file; `tracks` count from the start of that file. V1+ REQ's rules (after the rekordbox study): CRLF line
/// ends; INDEX times MM:SS:FF at 75 frames a second; the only FILE line is the mix recording itself, by its file name, NEVER the path of
/// a source song (rekordbox writes every song's full path; Harvesta must not); PERFORMER per track only where the artist is known.
pub fn cue_sheet(wav_name: &str, set_title: &str, tracks: &[SetTrack]) -> String {
    let wav_name = wav_name.rsplit(['/', '\\']).next().unwrap_or(wav_name);
    let mut lines: Vec<String> = vec![
        "PERFORMER \"Harvesta\"".into(),
        format!("TITLE {}", quoted(set_title)),
        format!("FILE {} WAVE", quoted(wav_name)),
    ];
    for (n, t) in tracks.iter().enumerate() {
        lines.push(format!("  TRACK {:02} AUDIO", n + 1));
        lines.push(format!("    TITLE {}", quoted(&t.title)));
        if !t.artist.trim().is_empty() {
            lines.push(format!("    PERFORMER {}", quoted(&t.artist)));
        }
        lines.push(format!("    INDEX 01 {}", cue_time(t.at)));
    }
    let mut o = lines.join("\r\n");
    o.push_str("\r\n");
    o
}

/// The hint beside the Mix Recorder's Source setting when a set can only be listed by deck play: the mixing is
/// external and the recording is of Harvesta's own mix, so what is heard cannot be checked.
pub const LISTED_BY_PLAY_HINT: &str = "With an outside mixer, record its input so the tracklist lists only what is heard.";

/// Says whether a set is listed by deck play alone: external mixing, with the recording Source Internal.
pub fn listed_by_play(external_mixing: bool, source_external: bool) -> bool {
    external_mixing && !source_external
}

/// V1+ REQ's hint (1.1) under the Mix Recorder's Source: Source External with Internal mixing records the sound card's input, not the
/// record bus. As in Traktor 4.4.1 (manual: the External source records an outside source) the combination is allowed; the hint only says
/// what it records.
pub const EXTERNAL_SOURCE_INTERNAL_MIXING_HINT: &str = "This records the sound card's input, not Harvesta's own mix.";

/// The hint for this Source and Mixing Mode: shown only when the Source is External and the mixing is Internal (not in the other three).
pub fn external_source_hint(external_mixing: bool, source_external: bool) -> Option<&'static str> {
    (source_external && !external_mixing).then_some(EXTERNAL_SOURCE_INTERNAL_MIXING_HINT)
}

/// The tracklist of the set: a header (with a note when it is listed by deck play), then one line per track with its
/// time from the start of the recording.
pub fn tracklist_text(set_title: &str, started: &str, by_play: bool, tracks: &[SetTrack]) -> String {
    let mut o = format!("{set_title}\nRecorded from {started}\n");
    if by_play {
        o.push_str("Listed by deck play\n");
    }
    o.push('\n');
    for t in tracks {
        o.push_str(&format!("{}  {}\n", clock_time(t.at), t.label()));
    }
    o
}

// ---- splitting a set over its files -----------------------------------------------------------------------------

/// The tracks of each file, with times from the start of that file. `frames` is the length of each finished file
/// (frames at `sr`); the last file has no end. A track still playing when a file begins is listed at 0:00 of it.
pub fn split_over_files(tracks: &[SetTrack], frames: &[u64], sr: u32) -> Vec<Vec<SetTrack>> {
    let sr = sr.max(1) as f64;
    let mut starts = Vec::with_capacity(frames.len().max(1));
    let mut acc = 0.0;
    starts.push(0.0);
    for f in frames.iter().take(frames.len().saturating_sub(1)) {
        acc += *f as f64 / sr;
        starts.push(acc);
    }
    (0..starts.len())
        .map(|k| {
            let (from, to) = (starts[k], starts.get(k + 1).copied().unwrap_or(f64::INFINITY));
            let mut v: Vec<SetTrack> = tracks.iter().filter(|t| t.at >= from && t.at < to).map(|t| SetTrack { at: t.at - from, ..t.clone() }).collect();
            if k > 0 && v.first().is_none_or(|t| t.at > 0.5) {
                if let Some(prev) = tracks.iter().rev().find(|t| t.at < from) {
                    v.insert(0, SetTrack { at: 0.0, ..prev.clone() });
                }
            }
            v
        })
        .collect()
}

/// What a finished recording leaves: the markers of each WAV (seconds from its start, "Artist - Title") for the
/// collection.
pub struct FileMarkers {
    pub wav: PathBuf,
    pub markers: Vec<(f64, String)>,
}

/// Writes the tracklist and the .cue sheets of a finished set; no tracks, no files. Returns the markers per WAV.
pub fn write_sheets(wavs: &[PathBuf], frames: &[u64], sr: u32, set_title: &str, started: &str, by_play: bool, tracks: &[SetTrack]) -> Vec<FileMarkers> {
    if tracks.is_empty() || wavs.is_empty() {
        return Vec::new();
    }
    let _ = std::fs::write(tracklist_path(&wavs[0]), tracklist_text(set_title, started, by_play, tracks));
    let per = split_over_files(tracks, frames, sr);
    let mut out = Vec::new();
    for (wav, list) in wavs.iter().zip(per.iter()) {
        let name = wav.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
        let title = wav.file_stem().map(|n| n.to_string_lossy().to_string()).unwrap_or_else(|| set_title.to_string());
        if list.is_empty() {
            continue;
        }
        let _ = std::fs::write(cue_path(wav), cue_sheet(&name, &title, list));
        out.push(FileMarkers { wav: wav.clone(), markers: list.iter().map(|t| (t.at, t.label())).collect() });
    }
    out
}

// ---- noting the set while it is recorded ------------------------------------------------------------------------

/// A deck's level (its own meter, after the EQ, kills and filter) above which it is heard: -50 dBFS.
pub const AUDIBLE_FLOOR: f32 = 0.003_16;

/// How long a deck may fall below the floor (a quiet bar, a breakdown) without the song's heard time starting over.
const AUDIBLE_GAP: f64 = 1.5;

/// The level the recorded return (the mix coming back from an external mixer) must be above for anything to be heard.
pub const RETURN_FLOOR: f32 = 0.003_16;

/// Where "is this deck heard?" comes from, by mixer. One place to plug a new source in.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum MixerSource {
    /// Harvesta's own mixer: the channel fader, the crossfader and the deck's level.
    Internal,
    /// An external mixer Harvesta cannot read: the deck's own output and the recorded return must both carry sound.
    NoMidi,
    /// A mixer whose faders, crossfader and kills are read over MIDI (read only, never sent to). NOT BUILT: it listens
    /// like `NoMidi` until it is (waits for the sitting that confirms which controls send, and its release).
    Midi,
}

/// The source for the mixing mode in use.
pub fn mixer_source(eng: &Engine) -> MixerSource {
    if eng.mixing == crate::outputs::MixingMode::External { MixerSource::NoMidi } else { MixerSource::Internal }
}

/// Is deck `d` heard in the mix? `return_peak` is the recorded return's level since the last look, None when no return
/// is being recorded (then only the deck's own output counts).
/// Internal: its channel fader and crossfader let it through (`on_air`) and its own level is above the floor (an EQ or
/// kill at zero shows in the level). NoMidi / Midi: the deck's own output is above the floor AND the return is.
pub fn audible(eng: &Engine, d: usize, source: MixerSource, return_peak: Option<f32>) -> bool {
    match source {
        MixerSource::Internal => eng.on_air(d) && eng.decks[d].meter > AUDIBLE_FLOOR,
        MixerSource::NoMidi | MixerSource::Midi => eng.decks[d].meter > AUDIBLE_FLOOR && return_peak.is_none_or(|r| r > RETURN_FLOOR),
    }
}

/// What one deck is doing now.
#[derive(Clone, Debug, Default)]
pub struct DeckNow {
    pub playing: bool,
    /// Heard in the mix (`audible`).
    pub audible: bool,
    /// The song's identity (its library reference); None: nothing loaded.
    pub key: Option<String>,
    pub artist: String,
    pub title: String,
}

#[derive(Clone, Debug)]
struct Edge {
    at: f64,
    key: String,
    artist: String,
    title: String,
    logged: bool,
    /// When the current stretch of being heard began, and when the deck was last heard.
    heard_from: Option<f64>,
    last_heard: f64,
}

/// The running recording's set.
pub struct RecSession {
    started: Instant,
    pub started_label: String,
    /// The set is listed by deck play alone (external mixing, Source Internal).
    pub by_play: bool,
    pub tracks: Vec<SetTrack>,
    edges: [Option<Edge>; NDECKS],
}

impl RecSession {
    /// The recording starts now; whatever plays is the set's first track at 0:00 (a marker at the very start).
    pub fn new(now: Instant, started_label: String, decks: &[DeckNow; NDECKS]) -> RecSession {
        let mut s = RecSession { started: now, started_label, by_play: false, tracks: Vec::new(), edges: Default::default() };
        for (d, n) in decks.iter().enumerate() {
            if let (true, Some(key)) = (n.playing, n.key.clone()) {
                s.edges[d] = Some(Edge { at: 0.0, key, artist: n.artist.clone(), title: n.title.clone(), logged: false, heard_from: n.audible.then_some(0.0), last_heard: 0.0 });
                // heard when the recording starts: listed at once; a deck playing unheard waits to be heard
                if n.audible {
                    s.log(d, 0.0);
                }
            }
        }
        s
    }

    fn log(&mut self, d: usize, _now_secs: f64) {
        let Some(e) = self.edges[d].as_mut() else { return };
        if e.logged {
            return;
        }
        e.logged = true;
        // a song that is already the last one listed is not listed again (a pause, a scratch, a fader flick)
        if self.tracks.last().is_some_and(|t| t.artist == e.artist && t.title == e.title) {
            return;
        }
        let t = SetTrack { at: e.at, artist: e.artist.clone(), title: e.title.clone() };
        let at = self.tracks.iter().position(|x| x.at > t.at).unwrap_or(self.tracks.len());
        self.tracks.insert(at, t);
    }

    /// Every frame: a deck that starts playing a song is noted once it has been HEARD for `min_play` seconds (so a cue
    /// stab, a preview or a deck under a closed fader is not a track), at the moment it first became audible.
    pub fn tick(&mut self, now: Instant, decks: &[DeckNow; NDECKS], min_play: f64) {
        let t = now.duration_since(self.started).as_secs_f64();
        for (d, n) in decks.iter().enumerate() {
            let Some(key) = n.key.clone().filter(|_| n.playing) else {
                self.edges[d] = None;
                continue;
            };
            match self.edges[d].as_mut() {
                Some(e) if e.key == key => {
                    if n.audible {
                        e.last_heard = t;
                        e.heard_from.get_or_insert(t);
                    } else if t - e.last_heard > AUDIBLE_GAP {
                        e.heard_from = None;
                    }
                    if !e.logged && e.heard_from.is_some_and(|h| t - h >= min_play) {
                        // V1+ REQ (after the rekordbox fader measurement): a track is stamped when it FIRST BECOMES AUDIBLE (the start of the
                        // heard stretch that reached the minimum), not when the deck started; a brief blip under the minimum, followed by
                        // silence longer than AUDIBLE_GAP, is forgotten, so the later real start is the stamp
                        if let Some(h) = e.heard_from {
                            e.at = h;
                        }
                        self.log(d, t);
                    }
                }
                _ => self.edges[d] = Some(Edge { at: t, key, artist: n.artist.clone(), title: n.title.clone(), logged: false, heard_from: n.audible.then_some(t), last_heard: t }),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    fn tr(at: f64, a: &str, t: &str) -> SetTrack {
        SetTrack { at, artist: a.into(), title: t.into() }
    }

    #[test]
    fn the_cue_sheet_has_mixxxs_layout_and_75_frames_a_second() {
        assert_eq!(cue_time(0.0), "00:00:00");
        assert_eq!(cue_time(61.5), "01:01:37");
        assert_eq!(cue_time(3.0 * 3600.0 + 5.0), "180:05:00");
        let s = cue_sheet("Mix 2026-11-17 20-00-00.wav", "Mix", &[tr(0.0, "A \"Q\"", "One"), tr(125.2, "B", "Two")]);
        assert_eq!(
            s,
            "PERFORMER \"Harvesta\"\r\nTITLE \"Mix\"\r\nFILE \"Mix 2026-11-17 20-00-00.wav\" WAVE\r\n  TRACK 01 AUDIO\r\n    TITLE \"One\"\r\n    PERFORMER \"A \\\"Q\\\"\"\r\n    INDEX 01 00:00:00\r\n  TRACK 02 AUDIO\r\n    TITLE \"Two\"\r\n    PERFORMER \"B\"\r\n    INDEX 01 02:05:15\r\n"
        );
        // V1+ REQ rules: CRLF only, one FILE line that is the recording's name even when given a path, no PERFORMER for an unknown artist
        let s = cue_sheet("D:\\Rec\\Mix 1.wav", "Mix", &[tr(1.0, "", "No artist"), tr(2.0, "  ", "Blank artist")]);
        assert!(!s.replace("\r\n", "").contains('\n') && s.ends_with("\r\n"), "CRLF only");
        assert_eq!(s.lines().filter(|l| l.starts_with("FILE ")).count(), 1);
        assert!(s.contains("FILE \"Mix 1.wav\" WAVE\r\n") && !s.contains("D:") && !s.contains('/'), "{s}");
        assert_eq!(s.matches("PERFORMER").count(), 1, "only the sheet's own PERFORMER: {s}");
        assert!(s.contains("INDEX 01 00:01:00\r\n") && s.contains("INDEX 01 00:02:00\r\n"));
        // a title with a line break stays on one line
        assert_eq!(cue_sheet("a.wav", "x", &[tr(0.0, "A", "Two\nLines")]).matches("\r\n").count(), 7);
        assert_eq!(cue_path(Path::new("D:/R/Mix 1.wav")), PathBuf::from("D:/R/Mix 1.cue"));
        assert_eq!(tracklist_path(Path::new("D:/R/Mix 1.wav")), PathBuf::from("D:/R/Mix 1 tracklist.txt"));
        let t = tracklist_text("Mix 1", "2026-11-17 20-00-00", false, &[tr(0.0, "A", "One"), tr(3725.0, "", "Two")]);
        assert!(t.contains("0:00:00  A - One\n") && t.contains("1:02:05  Two\n"), "{t}");
        assert!(!t.contains("deck play"));
        // external mixing with the Internal source: the header says the set is listed by deck play, and the hint is shown
        assert!(listed_by_play(true, false) && !listed_by_play(true, true) && !listed_by_play(false, false) && !listed_by_play(false, true));
        let t = tracklist_text("Mix 1", "2026-11-17 20-00-00", true, &[tr(0.0, "A", "One")]);
        assert!(t.contains("Listed by deck play\n"), "{t}");
        assert!(LISTED_BY_PLAY_HINT.starts_with("With an outside mixer, record its input"));
        // V1+ REQ: the Source hint shows with Source External and Internal mixing, and in none of the other three combinations
        assert_eq!(external_source_hint(false, true), Some("This records the sound card's input, not Harvesta's own mix."));
        assert_eq!(external_source_hint(false, false), None, "Internal mixing, Source Internal");
        assert_eq!(external_source_hint(true, true), None, "External mixing, Source External");
        assert_eq!(external_source_hint(true, false), None, "External mixing, Source Internal");
        // and it never shows together with the listed-by-play hint (that one is External mixing and Source Internal)
        for m in [false, true] {
            for s in [false, true] {
                assert!(!(listed_by_play(m, s) && external_source_hint(m, s).is_some()));
            }
        }
    }

    #[test]
    fn a_set_is_split_over_its_files_with_the_track_in_progress_at_each_start() {
        let tracks = vec![tr(0.0, "A", "One"), tr(100.0, "B", "Two"), tr(250.0, "C", "Three")];
        // two files: 200 s and the rest, at 1000 Hz for easy numbers
        let per = split_over_files(&tracks, &[200_000, 90_000], 1000);
        assert_eq!(per.len(), 2);
        assert_eq!(per[0].iter().map(|t| t.at).collect::<Vec<_>>(), vec![0.0, 100.0]);
        // file 2 starts at 200 s: Two is still playing (0:00), Three is at 50 s
        assert_eq!(per[1].iter().map(|t| (t.at, t.title.as_str())).collect::<Vec<_>>(), vec![(0.0, "Two"), (50.0, "Three")]);
        // a track starting right at the new file is not doubled
        let per = split_over_files(&[tr(0.0, "A", "One"), tr(200.2, "B", "Two")], &[200_000, 90_000], 1000);
        assert_eq!(per[1].iter().map(|t| t.title.as_str()).collect::<Vec<_>>(), vec!["Two"]);
        // one file, no frames known yet
        assert_eq!(split_over_files(&tracks, &[], 1000).len(), 1);
    }

    #[test]
    fn a_play_start_counts_after_the_minimum_playtime_and_at_the_moment_it_first_became_audible() {
        let t0 = Instant::now();
        let deck = |playing: bool, k: &str| DeckNow { playing, audible: true, key: Some(k.into()), artist: "Art".into(), title: k.into() };
        let idle = DeckNow::default();
        // deck A is playing when the recording starts: listed at 0:00 at once
        let mut s = RecSession::new(t0, "x".into(), &[deck(true, "One"), idle.clone(), idle.clone(), idle.clone()]);
        assert_eq!(s.tracks.len(), 1);
        assert_eq!((s.tracks[0].at, s.tracks[0].title.as_str()), (0.0, "One"));
        // deck B starts at 60 s; after 5 s it is only a stab, at 12 s a track, listed at 60 s
        s.tick(t0 + Duration::from_secs(60), &[deck(true, "One"), deck(true, "Two"), idle.clone(), idle.clone()], 10.0);
        s.tick(t0 + Duration::from_secs(65), &[deck(true, "One"), deck(true, "Two"), idle.clone(), idle.clone()], 10.0);
        assert_eq!(s.tracks.len(), 1);
        s.tick(t0 + Duration::from_secs(72), &[deck(true, "One"), deck(true, "Two"), idle.clone(), idle.clone()], 10.0);
        assert_eq!(s.tracks.len(), 2);
        assert_eq!((s.tracks[1].at, s.tracks[1].title.as_str()), (60.0, "Two"));
        // a stab on deck C that stops before the minimum is never listed
        s.tick(t0 + Duration::from_secs(80), &[idle.clone(), deck(true, "Two"), deck(true, "Stab"), idle.clone()], 10.0);
        s.tick(t0 + Duration::from_secs(83), &[idle.clone(), deck(true, "Two"), idle.clone(), idle.clone()], 10.0);
        assert_eq!(s.tracks.len(), 2);
        // deck A pauses and plays on: the same song is not listed again
        s.tick(t0 + Duration::from_secs(90), &[idle.clone(), deck(true, "Two"), idle.clone(), idle.clone()], 10.0);
        s.tick(t0 + Duration::from_secs(95), &[deck(true, "One"), deck(true, "Two"), idle.clone(), idle.clone()], 10.0);
        s.tick(t0 + Duration::from_secs(110), &[deck(true, "One"), deck(true, "Two"), idle.clone(), idle.clone()], 10.0);
        assert_eq!(s.tracks.iter().map(|t| t.title.as_str()).collect::<Vec<_>>(), vec!["One", "Two", "One"]);
    }

    /// V1+ REQ (rekordbox fader measurement): the INDEX time is the track's first audible moment, not the deck start; a deck never audible is
    /// never listed; a blip under the minimum followed by real play is stamped at the real start.
    #[test]
    fn a_track_is_stamped_when_it_first_becomes_audible() {
        let t0 = Instant::now();
        let deck = |audible: bool, k: &str| DeckNow { playing: true, audible, key: Some(k.into()), artist: "Art".into(), title: k.into() };
        let idle = DeckNow::default();
        let at = |s: f64| t0 + Duration::from_secs_f64(s);
        let rest = || [idle.clone(), idle.clone(), idle.clone()];
        let four = |a: DeckNow| { let r = rest(); [a, r[0].clone(), r[1].clone(), r[2].clone()] };
        // (1) fader down at the deck start (20 s), opened 15 s later: stamped at 35 s
        let mut s = RecSession::new(t0, "x".into(), &four(idle.clone()));
        for sec in 20..60 {
            s.tick(at(sec as f64), &four(deck(sec >= 35, "One")), 10.0);
        }
        assert_eq!(s.tracks.iter().map(|t| (t.at, t.title.as_str())).collect::<Vec<_>>(), vec![(35.0, "One")]);
        // (2) playing for minutes, never audible: never listed
        let mut s = RecSession::new(t0, "x".into(), &four(idle.clone()));
        for sec in 0..300 {
            s.tick(at(sec as f64), &four(deck(false, "Hidden")), 10.0);
        }
        assert!(s.tracks.is_empty());
        // a blip of 3 s (under the 10 s minimum), silence over 1.5 s, then real play from 50 s: stamped at 50 s, not at the blip (20 s)
        let mut s = RecSession::new(t0, "x".into(), &four(idle.clone()));
        for sec in 10..90 {
            s.tick(at(sec as f64), &four(deck((20..23).contains(&sec) || sec >= 50, "Blip")), 10.0);
        }
        assert_eq!(s.tracks.iter().map(|t| t.at).collect::<Vec<_>>(), vec![50.0]);
        // a dip under 1.5 s inside the heard stretch does not move the stamp
        let mut s = RecSession::new(t0, "x".into(), &four(idle.clone()));
        for sec in 10..40 {
            s.tick(at(sec as f64), &four(deck(sec != 14, "Dip")), 10.0);
        }
        assert_eq!(s.tracks.iter().map(|t| t.at).collect::<Vec<_>>(), vec![10.0]);
    }

    /// The same stamp through the real `audible` of both mixer paths: (3) a deck on the closed side of the crossfader, then crossfaded in
    /// (Internal), and (4) External mixing (the simple rule: the deck's output and the recorded return both carry sound).
    #[test]
    fn the_stamp_follows_the_crossfader_and_the_external_return() {
        let t0 = Instant::now();
        for external in [false, true] {
            let mut e = Engine::new(44100.0);
            e.mixing = if external { crate::outputs::MixingMode::External } else { crate::outputs::MixingMode::Internal };
            let d0 = &crate::library::DEMOS[0];
            e.decks[0].load(std::sync::Arc::new(crate::track::demo_track(d0.title, d0.bpm, d0.bars, d0.root, d0.style)), None);
            e.decks[0].playing = true;
            e.decks[0].volume = 1.0;
            e.decks[0].xf_side = crate::engine::XfSide::Left;
            e.xfader = 1.0; // the closed side (Internal)
            let mut buf = vec![0.0f32; 2 * 512];
            let src = mixer_source(&e);
            assert_eq!(src, if external { MixerSource::NoMidi } else { MixerSource::Internal });
            let mut s = RecSession::new(t0, "x".into(), &[DeckNow::default(), DeckNow::default(), DeckNow::default(), DeckNow::default()]);
            for sec in 0..40u64 {
                for _ in 0..8 {
                    e.render(&mut buf, 2);
                }
                // the opening comes at 25 s: the crossfader (Internal), the recorded return coming up (External)
                let open = sec >= 25;
                e.xfader = if open { 0.0 } else { 1.0 };
                let ret = Some(if open { 0.5 } else { 0.0 });
                let now = DeckNow { playing: true, audible: audible(&e, 0, src, ret), key: Some("K".into()), artist: "A".into(), title: "Song".into() };
                s.tick(t0 + Duration::from_secs(sec), &[now, DeckNow::default(), DeckNow::default(), DeckNow::default()], 5.0);
            }
            assert_eq!(s.tracks.iter().map(|t| t.at).collect::<Vec<_>>(), vec![25.0], "external {external}");
        }
    }

    #[test]
    fn the_sheets_are_written_beside_the_recording_and_only_when_there_is_a_track() {
        let d = std::env::temp_dir().join(format!("hv-rectracklist-{}-{}", std::process::id(), std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |t| t.as_nanos())));
        std::fs::create_dir_all(&d).unwrap();
        let (a, b) = (d.join("Mix 1.wav"), d.join("Mix 1 (2).wav"));
        assert!(write_sheets(&[a.clone()], &[1000], 1000, "Mix 1", "x", false, &[]).is_empty());
        assert!(!cue_path(&a).exists() && !tracklist_path(&a).exists());
        let tracks = vec![tr(0.0, "A", "One"), tr(20.0, "B", "Two")];
        let m = write_sheets(&[a.clone(), b.clone()], &[10_000, 30_000], 1000, "Mix 1", "x", false, &tracks);
        assert_eq!(m.len(), 2);
        assert_eq!(m[0].markers, vec![(0.0, "A - One".to_string())]);
        assert_eq!(m[1].markers, vec![(0.0, "A - One".to_string()), (10.0, "B - Two".to_string())]);
        assert!(std::fs::read_to_string(cue_path(&b)).unwrap().contains("FILE \"Mix 1 (2).wav\" WAVE"));
        assert!(std::fs::read_to_string(tracklist_path(&a)).unwrap().contains("0:00:20  B - Two"));
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn only_a_song_that_is_heard_for_the_minimum_playtime_is_listed() {
        let t0 = Instant::now();
        let deck = |playing: bool, audible: bool, k: &str| DeckNow { playing, audible, key: Some(k.into()), artist: "Art".into(), title: k.into() };
        let idle = DeckNow::default();
        let at = |s: u64| t0 + Duration::from_secs(s);
        let mut s = RecSession::new(t0, "x".into(), &[idle.clone(), idle.clone(), idle.clone(), idle.clone()]);
        // deck B plays from 10 s under a closed fader for a minute: never listed
        for sec in 10..70 {
            s.tick(at(sec), &[idle.clone(), deck(true, false, "Hidden"), idle.clone(), idle.clone()], 10.0);
        }
        assert!(s.tracks.is_empty());
        // deck C starts at 80 s and is heard from 90 s (the fader comes up): stamped when it became audible (90 s), after 10 s heard
        for sec in 80..105 {
            s.tick(at(sec), &[idle.clone(), deck(true, false, "Hidden"), deck(true, sec >= 90, "Late"), idle.clone()], 10.0);
        }
        assert_eq!(s.tracks.iter().map(|t| (t.at, t.title.as_str())).collect::<Vec<_>>(), vec![(90.0, "Late")]);
        // a heard song that dips below the floor for a second (a breakdown) is still counted; one that goes quiet for
        // longer starts its heard time again
        let mut s = RecSession::new(t0, "x".into(), &[idle.clone(), idle.clone(), idle.clone(), idle.clone()]);
        for sec in 0..12 {
            s.tick(at(sec), &[deck(true, sec != 4, "Dip"), idle.clone(), idle.clone(), idle.clone()], 10.0);
        }
        assert_eq!(s.tracks.len(), 1, "a one-second dip does not restart the count");
        let mut s = RecSession::new(t0, "x".into(), &[idle.clone(), idle.clone(), idle.clone(), idle.clone()]);
        for sec in 0..14 {
            s.tick(at(sec), &[deck(true, !(3..6).contains(&sec), "Gone"), idle.clone(), idle.clone(), idle.clone()], 10.0);
        }
        assert!(s.tracks.is_empty(), "three silent seconds start the heard time again");
        // playing but unheard at the recording's start: listed when heard
        let mut s = RecSession::new(t0, "x".into(), &[deck(true, false, "A"), idle.clone(), idle.clone(), idle.clone()]);
        assert!(s.tracks.is_empty());
        for sec in 1..30 {
            s.tick(at(sec), &[deck(true, sec >= 5, "A"), idle.clone(), idle.clone(), idle.clone()], 10.0);
        }
        assert_eq!(s.tracks.len(), 1);
        assert_eq!(s.tracks[0].at, 5.0, "stamped when heard, not at the deck start");
    }

    #[test]
    fn a_deck_is_heard_through_its_fader_crossfader_and_eq_in_internal_mixing() {
        let mut e = Engine::new(44100.0);
        e.mixing = crate::outputs::MixingMode::Internal;
        let d0 = &crate::library::DEMOS[0];
        e.decks[0].load(std::sync::Arc::new(crate::track::demo_track(d0.title, d0.bpm, d0.bars, d0.root, d0.style)), None);
        e.decks[0].playing = true;
        e.decks[0].volume = 1.0;
        let mut buf = vec![0.0f32; 2 * 512];
        let mut run = |e: &mut Engine, blocks: usize| {
            for _ in 0..blocks {
                e.render(&mut buf, 2);
            }
        };
        let heard = |e: &Engine| audible(e, 0, MixerSource::Internal, None);
        run(&mut e, 40);
        assert!(heard(&e), "fader up, nothing cut: heard (meter {})", e.decks[0].meter);
        // the channel fader down: not heard
        e.decks[0].volume = 0.0;
        run(&mut e, 4);
        assert!(!heard(&e), "fader down");
        e.decks[0].volume = 1.0;
        run(&mut e, 4);
        assert!(heard(&e));
        // the crossfader on the other side
        e.decks[0].xf_side = crate::engine::XfSide::Left;
        e.xfader = 1.0;
        run(&mut e, 4);
        assert!(!heard(&e), "crossfader on the other side");
        e.xfader = 0.0;
        e.decks[0].xf_side = crate::engine::XfSide::Thru;
        run(&mut e, 4);
        assert!(heard(&e));
        // all three EQ bands killed: the deck's own level falls under the floor
        e.decks[0].kill = [true; 3];
        run(&mut e, 80);
        assert!(!heard(&e), "kills at zero (meter {})", e.decks[0].meter);
    }

    /// HV-126, a mixer Harvesta cannot read: a song counts when the deck's own output AND the recorded return carry sound.
    #[test]
    fn without_midi_a_song_counts_when_its_deck_and_the_return_both_carry_sound() {
        let mut e = Engine::new(44100.0);
        e.mixing = crate::outputs::MixingMode::External;
        assert_eq!(mixer_source(&e), MixerSource::NoMidi);
        let (d0, d1) = (&crate::library::DEMOS[0], &crate::library::DEMOS[1]);
        e.decks[0].load(std::sync::Arc::new(crate::track::demo_track(d0.title, d0.bpm, d0.bars, d0.root, d0.style)), None);
        e.decks[1].load(std::sync::Arc::new(crate::track::demo_track(d1.title, d1.bpm, d1.bars, d1.root, d1.style)), None);
        e.decks[0].playing = true;
        e.decks[1].playing = true;
        let mut buf = vec![0.0f32; 2 * 512];
        for _ in 0..60 {
            e.render(&mut buf, 2);
        }
        let loud = Some(0.5);
        // two decks playing, the return loud: both heard
        assert!(audible(&e, 0, MixerSource::NoMidi, loud) && audible(&e, 1, MixerSource::NoMidi, loud));
        // the return silent (a hardware fader down, the speakers muted): neither
        assert!(!audible(&e, 0, MixerSource::NoMidi, Some(0.0)) && !audible(&e, 1, MixerSource::NoMidi, Some(0.0)));
        // no return recorded: the deck's own output decides
        assert!(audible(&e, 0, MixerSource::NoMidi, None));
        // a deck that is silent (a song of silence: the kills and faders of an external mixer are out of sight, a deck's
        // own output is what Harvesta sees): not heard though the return carries the other deck
        let mut quiet = crate::track::demo_track(d1.title, d1.bpm, d1.bars, d1.root, d1.style);
        quiet.data.iter_mut().for_each(|x| *x = 0.0);
        e.decks[1].load(std::sync::Arc::new(quiet), None);
        e.decks[1].playing = true;
        for _ in 0..80 {
            e.render(&mut buf, 2);
        }
        assert!(audible(&e, 0, MixerSource::NoMidi, loud) && !audible(&e, 1, MixerSource::NoMidi, loud), "meters {} {}", e.decks[0].meter, e.decks[1].meter);
        // the Midi source is not built: it listens like NoMidi
        assert_eq!(audible(&e, 1, MixerSource::Midi, loud), audible(&e, 1, MixerSource::NoMidi, loud));
        // and the set lists what is heard: both decks listed when both are heard, only deck A when deck B is silent
        let t0 = Instant::now();
        let now = |a: bool, b: bool| {
            [
                DeckNow { playing: true, audible: a, key: Some("A".into()), artist: "a".into(), title: "A".into() },
                DeckNow { playing: true, audible: b, key: Some("B".into()), artist: "b".into(), title: "B".into() },
                DeckNow::default(),
                DeckNow::default(),
            ]
        };
        let mut both = RecSession::new(t0, "x".into(), &now(false, false));
        for sec in 1..14 {
            both.tick(t0 + Duration::from_secs(sec), &now(true, true), 10.0);
        }
        assert_eq!(both.tracks.len(), 2, "two decks playing, both heard: both listed");
        let mut one = RecSession::new(t0, "x".into(), &now(false, false));
        for sec in 1..14 {
            one.tick(t0 + Duration::from_secs(sec), &now(true, false), 10.0);
        }
        assert_eq!(one.tracks.iter().map(|t| t.title.as_str()).collect::<Vec<_>>(), vec!["A"]);
        let mut none = RecSession::new(t0, "x".into(), &now(false, false));
        for sec in 1..14 {
            none.tick(t0 + Duration::from_secs(sec), &now(false, false), 10.0);
        }
        assert!(none.tracks.is_empty(), "a silent return: none listed");
    }

}

// ---- the app's side ---------------------------------------------------------------------------------------------

use crate::app::App;
use crate::engine::Engine;

impl App {
    /// What each deck is doing now, for the set.
    pub fn rec_deck_now(&self, eng: &Engine, return_peak: Option<f32>) -> [DeckNow; NDECKS] {
        let source = mixer_source(eng);
        std::array::from_fn(|d| {
            let deck = &eng.decks[d];
            let Some(t) = deck.track.as_ref() else { return DeckNow::default() };
            match deck.lib_idx.and_then(|i| self.entries.get(i)) {
                Some(e) => DeckNow { playing: deck.playing, audible: audible(eng, d, source, return_peak), key: Some(crate::library::entry_ref(e)), artist: e.artist.clone(), title: e.title.clone() },
                None => DeckNow { playing: deck.playing, audible: audible(eng, d, source, return_peak), key: Some(format!("{}\u{1}{}", t.artist, t.title)), artist: t.artist.clone(), title: t.title.clone() },
            }
        })
    }

    /// Every frame: the running recording notes the decks' play starts; "start at the first play" fires once; a finished
    /// set's markers reach the collection.
    pub fn poll_rec_set(&mut self, eng: &mut Engine) {
        if self.rec_set.is_some() {
            // the recorded return (Source External only) tells whether anything comes back from an external mixer
            let ret = (self.prefs.rec_external && self.rec_capture.is_some()).then(crate::recorder::capture_set_peak);
            let now = self.rec_deck_now(eng, ret);
            let min = self.prefs.min_playtime;
            if let Some(s) = self.rec_set.as_mut() {
                s.tick(Instant::now(), &now, min);
            }
        } else if self.prefs.rec_auto_start && !self.rec_auto_done && self.recording.is_none() && (0..NDECKS).any(|d| eng.decks[d].playing && eng.decks[d].track.is_some()) {
            self.rec_auto_done = true;
            self.auto_record(eng);
        }
        self.take_rec_markers(eng);
    }

    /// "Start at the first play": quiet. A refusal (a music folder, the External input not ready) is a note on the
    /// status line, never a window, and the music goes on.
    fn auto_record(&mut self, eng: &mut Engine) {
        let dir = self.rec_dir();
        let music = crate::recorder::music_folders(&self.entries, &self.lib.prefs.music_folders);
        if let Some(why) = crate::recorder::refusal(&dir, &music) {
            self.message = format!("Recording did not start by itself: {why}");
            return;
        }
        if self.prefs.rec_external {
            if let Err(e) = crate::recorder::capture_ready() {
                self.message = format!("Recording did not start by itself: the External Input is not ready ({e}).");
                return;
            }
        }
        self.toggle_recording(eng);
        if self.recording.is_some() {
            crate::health::event("recorder", "started by itself at the first play");
        }
    }

    /// After a stop: wait for the writer to finish its files, then write the tracklist and the .cue sheets beside them
    /// and hand the markers back (`take_rec_markers`).
    pub fn finish_set_sheets(&mut self, info: crate::recorder::RecInfo, set: RecSession, sr: u32) {
        let (tx, rx) = std::sync::mpsc::channel();
        let h = std::thread::spawn(move || {
            let t0 = Instant::now();
            while !info.finished.load(std::sync::atomic::Ordering::SeqCst) && t0.elapsed().as_secs() < 120 {
                std::thread::sleep(std::time::Duration::from_millis(20));
            }
            let wavs = info.done.lock().map(|g| g.clone()).unwrap_or_default();
            let frames = info.frames.lock().map(|g| g.clone()).unwrap_or_default();
            let title = wavs.first().and_then(|w| w.file_stem()).map(|s| s.to_string_lossy().to_string()).unwrap_or_else(|| "Mix".into());
            let markers = write_sheets(&wavs, &frames, sr, &title, &set.started_label, set.by_play, &set.tracks);
            crate::health::event("recorder", &format!("set: {} track(s) in {} file(s); sheets {}", set.tracks.len(), wavs.len(), if markers.is_empty() { "not written (no track)" } else { "written" }));
            let _ = tx.send(markers);
        });
        self.rec_sheets = Some((rx, h));
    }

    /// The markers of a finished set go onto the recordings' collection entries: a memory cue named "Artist - Title" at
    /// every track start (none twice). The recording joins the collection with them.
    pub fn take_rec_markers(&mut self, eng: &mut Engine) {
        let list = match self.rec_sheets.as_ref().map(|(rx, _)| rx.try_recv()) {
            Some(Ok(l)) => l,
            Some(Err(std::sync::mpsc::TryRecvError::Disconnected)) => {
                self.rec_sheets = None;
                return;
            }
            _ => return,
        };
        self.rec_sheets = None;
        for fm in list {
            let i = self.add_file_entry(&fm.wav);
            self.ensure_in_collection(i);
            for (at, name) in fm.markers {
                let have = self.entries[i].cues.iter().any(|c| c.kind == crate::grid::CueType::Cue && c.name == name && (c.pos - at).abs() < 0.5);
                if !have {
                    let mut c = crate::grid::CuePoint::new(crate::grid::CueType::Cue, at, 0.0);
                    c.name = name.clone();
                    self.entries[i].cues.push(c);
                }
                // a deck that has this recording loaded already gets them too, so storing its cues back cannot lose them
                for deck in eng.decks.iter_mut().filter(|d| d.lib_idx == Some(i)) {
                    let Some(sr) = deck.track.as_ref().map(|t| t.sr as f64) else { continue };
                    if !deck.cues.iter().any(|c| c.kind == crate::grid::CueType::Cue && c.name == name && (c.pos - at * sr).abs() < 0.5 * sr) {
                        let mut c = crate::grid::CuePoint::new(crate::grid::CueType::Cue, at * sr, 0.0);
                        c.name = name.clone();
                        deck.cues.push(c);
                    }
                }
            }
            self.mark_dirty();
        }
    }
}
