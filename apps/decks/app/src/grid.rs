//! Beat grid with tempo zones, cue points, tap tempo and key helpers for the track decks.
//! Rules from the original's manual (line numbers in MECHANICS.md, "Decks and transport (manual)").

/// Cue point types in the original's enum order (QtEnumCueType 0..5).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum CueType {
    Cue,
    FadeIn,
    FadeOut,
    Load,
    Grid,
    Loop,
}
pub const CUE_TYPES: [CueType; 6] = [CueType::Cue, CueType::FadeIn, CueType::FadeOut, CueType::Load, CueType::Grid, CueType::Loop];
/// The Cue Type menu: "---" (no cue selected) first, then the types (1.F8).
pub const CUE_MENU: [Option<CueType>; 7] = [None, Some(CueType::Cue), Some(CueType::FadeIn), Some(CueType::FadeOut), Some(CueType::Load), Some(CueType::Grid), Some(CueType::Loop)];
/// Menu / button text of a Cue Type entry; `None` is "---".
pub fn cue_menu_name(t: Option<CueType>) -> &'static str {
    t.map(CueType::name).unwrap_or("---")
}

impl CueType {
    pub fn index(self) -> u8 {
        CUE_TYPES.iter().position(|&t| t == self).unwrap_or(0) as u8
    }
    pub fn from_index(i: u8) -> Option<CueType> {
        CUE_TYPES.get(i as usize).copied()
    }
    /// Names in the Cue Type menu (manual 2611-2615; Grid from the assignable Cue Type Selector, 6442).
    pub fn name(self) -> &'static str {
        match self {
            CueType::Cue => "Cue",
            CueType::FadeIn => "Fade-In",
            CueType::FadeOut => "Fade-Out",
            CueType::Load => "Load",
            CueType::Grid => "Grid",
            CueType::Loop => "Loop",
        }
    }
    /// Marker colours (manual 2520-2540): Cue blue, Fade In / Fade Out orange, Load yellow,
    /// Loop green; grid markers white like the floating cue.
    pub fn rgb(self) -> [u8; 3] {
        match self {
            CueType::Cue => [38, 110, 214],
            CueType::FadeIn | CueType::FadeOut => [232, 128, 24],
            CueType::Load => [230, 200, 30],
            CueType::Grid => [235, 235, 235],
            CueType::Loop => [96, 192, 128],
        }
    }
}

/// Name a new stored cue gets (the original's placeholder name, **estimated**).
pub const NEW_CUE_NAME: &str = "n.n.";
/// Name shown for grid markers in the cue list.
pub const BEAT_MARKER_NAME: &str = "Beat Marker";

/// A stored cue point. On a deck `pos` and `len` are in track frames; in the collection
/// (library::Entry::cues) they are in seconds.
#[derive(Clone, Debug, PartialEq)]
pub struct CuePoint {
    pub kind: CueType,
    pub pos: f64,
    /// Loop length (Loop type only).
    pub len: f64,
    pub name: String,
    /// Hotcue button 0..7 this cue is mapped to.
    pub hotcue: Option<usize>,
}

impl CuePoint {
    pub fn new(kind: CueType, pos: f64, len: f64) -> CuePoint {
        CuePoint { kind, pos, len, name: NEW_CUE_NAME.to_string(), hotcue: None }
    }
    /// The same cue with positions multiplied by `k` (frames <-> seconds).
    pub fn scaled(&self, k: f64) -> CuePoint {
        CuePoint { pos: self.pos * k, len: self.len * k, ..self.clone() }
    }
}

fn enc(s: &str) -> String {
    s.replace('%', "%25").replace(';', "%3B").replace(',', "%2C")
}
fn dec(s: &str) -> String {
    s.replace("%2C", ",").replace("%3B", ";").replace("%25", "%")
}

/// "type,pos,len,hotcue,name;..." (hotcue -1 = none), for the collection file.
pub fn cues_text(cues: &[CuePoint]) -> String {
    cues.iter()
        .map(|c| format!("{},{:.6},{:.6},{},{}", c.kind.index(), c.pos, c.len, c.hotcue.map(|h| h as i64).unwrap_or(-1), enc(&c.name)))
        .collect::<Vec<_>>()
        .join(";")
}
pub fn parse_cues(s: &str) -> Vec<CuePoint> {
    s.split(';')
        .filter_map(|p| {
            let f: Vec<&str> = p.splitn(5, ',').collect();
            if f.len() < 5 {
                return None;
            }
            let kind = CueType::from_index(f[0].parse().ok()?)?;
            let hot: i64 = f[3].parse().ok()?;
            Some(CuePoint {
                kind,
                pos: f[1].parse().ok()?,
                len: f[2].parse().ok()?,
                hotcue: (0..8).contains(&hot).then_some(hot as usize),
                name: dec(f[4]),
            })
        })
        .collect()
}

// ---------------------------------------------------------------- beat grid

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GridMarker {
    /// Position in frames.
    pub pos: f64,
    /// Tempo of the zone from this marker to the next one.
    pub bpm: f64,
}

/// A beat grid made of one or more Grid Markers, each one setting the tempo until the next
/// (manual 1735-1738). Every marker sits on a beat and the zones between markers hold a whole
/// number of beats, so the phase never skips (manual 1449-1451, 3574-3580).
#[derive(Clone, Debug, PartialEq)]
pub struct Grid {
    pub markers: Vec<GridMarker>,
    /// Tempo used when every marker has been deleted (beat lines then start at frame 0).
    pub base_bpm: f64,
    pub sr: f64,
    /// Track length in frames (the last zone runs to here).
    pub end: f64,
}

impl Default for Grid {
    fn default() -> Self {
        Grid { markers: Vec::new(), base_bpm: 120.0, sr: 44100.0, end: 0.0 }
    }
}

/// Markers closer than this (seconds) count as the same marker.
const SAME_MARKER_SECS: f64 = 0.001;

impl Grid {
    pub fn single(pos: f64, bpm: f64, sr: f64, end: f64) -> Grid {
        Grid { markers: vec![GridMarker { pos, bpm }], base_bpm: bpm, sr, end }
    }
    fn bl(&self, bpm: f64) -> f64 {
        60.0 * self.sr / bpm.max(1.0)
    }
    fn n(&self) -> usize {
        self.markers.len().max(1)
    }
    /// Marker i, or a virtual marker at frame 0 when the grid has none.
    pub fn m(&self, i: usize) -> GridMarker {
        self.markers.get(i).copied().unwrap_or(GridMarker { pos: 0.0, bpm: self.base_bpm })
    }
    /// Index of the tempo zone at `p`: the marker on or to the left of it (the first one before it).
    pub fn zone(&self, p: f64) -> usize {
        let mut z = 0;
        for (i, m) in self.markers.iter().enumerate() {
            if m.pos <= p + 1e-6 {
                z = i;
            } else {
                break;
            }
        }
        z
    }
    pub fn bpm_at(&self, p: f64) -> f64 {
        self.m(self.zone(p)).bpm
    }
    pub fn beat_len_at(&self, p: f64) -> f64 {
        self.bl(self.bpm_at(p))
    }
    /// Length of zone z in frames (to the next marker, or to the track end for the last one).
    pub fn zone_len(&self, z: usize) -> f64 {
        let start = self.m(z).pos;
        if z + 1 < self.markers.len() { self.markers[z + 1].pos - start } else { (self.end - start).max(0.0) }
    }
    /// Beat lines in zone z.
    pub fn zone_beat_count(&self, z: usize) -> f64 {
        self.zone_len(z) / self.bl(self.m(z).bpm)
    }
    /// Beats from the first marker to the start of zone z (whole beats per inner zone).
    pub fn zone_beats(&self, z: usize) -> f64 {
        (0..z.min(self.n() - 1)).map(|i| self.zone_beat_count(i).round().max(1.0)).sum()
    }
    /// Beat position at frame `p` (0 at the first marker).
    pub fn beats(&self, p: f64) -> f64 {
        let z = self.zone(p);
        let m = self.m(z);
        self.zone_beats(z) + (p - m.pos) / self.bl(m.bpm)
    }
    /// Frame of beat position `b`.
    pub fn pos_of_beat(&self, b: f64) -> f64 {
        let mut z = 0;
        let mut zb = 0.0;
        for i in 1..self.markers.len() {
            let nb = zb + self.zone_beat_count(i - 1).round().max(1.0);
            if nb <= b + 1e-9 {
                z = i;
                zb = nb;
            } else {
                break;
            }
        }
        let m = self.m(z);
        m.pos + (b - zb) * self.bl(m.bpm)
    }
    pub fn phase(&self, p: f64) -> f64 {
        self.beats(p).rem_euclid(1.0)
    }
    pub fn nearest_beat(&self, p: f64) -> f64 {
        self.pos_of_beat(self.beats(p).round())
    }

    // ---- editing (GRID page, manual 1412-1451, 3553-3612)

    /// Give zone i a whole number of beats by fitting its tempo (inner zones only).
    fn fit(&mut self, i: usize) {
        if i + 1 < self.markers.len() {
            let len = self.markers[i + 1].pos - self.markers[i].pos;
            if len > 0.0 {
                let n = (len / self.bl(self.markers[i].bpm)).round().max(1.0);
                self.markers[i].bpm = n * 60.0 * self.sr / len;
            }
        }
    }
    /// Set Grid Marker at `p`; it takes the tempo of the zone it splits. Returns its index.
    pub fn add_marker(&mut self, p: f64) -> usize {
        let tol = SAME_MARKER_SECS * self.sr;
        if let Some(i) = self.markers.iter().position(|m| (m.pos - p).abs() < tol) {
            return i;
        }
        let bpm = self.bpm_at(p);
        let i = self.markers.iter().position(|m| m.pos > p).unwrap_or(self.markers.len());
        self.markers.insert(i, GridMarker { pos: p, bpm });
        if i > 0 {
            self.fit(i - 1);
        }
        self.fit(i);
        i
    }
    /// Delete marker z; the zone before it grows over the gap.
    pub fn delete_marker(&mut self, z: usize) {
        if z < self.markers.len() {
            let m = self.markers.remove(z);
            if self.markers.is_empty() {
                self.base_bpm = m.bpm;
            } else if z > 0 {
                self.fit(z - 1);
            }
        }
    }
    /// Move marker z by `d` frames (it stays between its neighbours).
    pub fn move_marker(&mut self, z: usize, d: f64) {
        if z >= self.markers.len() {
            return;
        }
        let tol = SAME_MARKER_SECS * self.sr;
        let lo = if z > 0 { self.markers[z - 1].pos + tol } else { f64::MIN };
        let hi = if z + 1 < self.markers.len() { self.markers[z + 1].pos - tol } else { f64::MAX };
        self.markers[z].pos = (self.markers[z].pos + d).clamp(lo, hi);
        if z > 0 {
            self.fit(z - 1);
        }
        self.fit(z);
    }
    /// BPM Increase / Decrease: add or remove `k` beat lines in zone z (manual 3574-3575).
    pub fn step_beats(&mut self, z: usize, k: f64) {
        if self.markers.is_empty() {
            self.base_bpm = (self.base_bpm + 0.01 * k).max(1.0);
            return;
        }
        let len = self.zone_len(z);
        if len <= 0.0 {
            self.markers[z].bpm = (self.markers[z].bpm + 0.01 * k).max(1.0);
            return;
        }
        let count = self.zone_beat_count(z);
        let last = z + 1 >= self.markers.len();
        let n = if last { count + k } else { count.round() + k };
        if n >= 1.0 {
            self.markers[z].bpm = n * 60.0 * self.sr / len;
        }
    }
    /// Set the tempo of zone z; an inner zone takes the nearest tempo that fits it.
    pub fn set_bpm(&mut self, z: usize, bpm: f64) {
        let bpm = bpm.clamp(1.0, 999.0);
        if self.markers.is_empty() {
            self.base_bpm = bpm;
            return;
        }
        if let Some(m) = self.markers.get_mut(z) {
            m.bpm = bpm;
        }
        self.fit(z);
    }
    pub fn zone_bpm(&self, z: usize) -> f64 {
        self.m(z).bpm
    }

    // ---- moving the whole grid by beats (HV-069)

    /// Can the anchor (the first marker) move `d` beats of its zone's tempo? It stays in the track
    /// and keeps at least one beat before the next marker.
    fn anchor_fits(&self, d: f64) -> bool {
        let m = self.m(0);
        let p = m.pos + d * self.bl(m.bpm);
        if p < 0.0 || (self.end > 0.0 && p >= self.end) {
            return false;
        }
        self.markers.len() < 2 || self.zone_beat_count(0).round() - d >= 1.0
    }
    /// Move the anchor `d` whole beats; the first zone gains or loses exactly `d` beats, so every
    /// marker stays on a beat and no tempo changes.
    fn shift_anchor(&mut self, d: f64) {
        if self.markers.is_empty() {
            self.markers.push(GridMarker { pos: 0.0, bpm: self.base_bpm });
        }
        let bl = self.bl(self.markers[0].bpm);
        self.markers[0].pos += d * bl;
    }
    /// Move Grid Left (-1) / Right (+1): the anchor moves one beat with tempo and phase kept, so
    /// the bar counter's 1 moves one beat too. With no room on that side (track start, next
    /// marker) it moves three beats the other way, which puts every bar's 1 in the same place.
    /// False when the grid cannot move.
    pub fn shift_beats(&mut self, dir: f64) -> bool {
        let d = dir.signum();
        for c in [d, -3.0 * d] {
            if d != 0.0 && self.anchor_fits(c) {
                self.shift_anchor(c);
                return true;
            }
        }
        false
    }
    /// Set Downbeat at `p`: the grid beat nearest `p` becomes beat 1 of a bar, tempo and phase kept.
    /// The anchor moves onto that beat; when it cannot (track start, next marker), it moves by
    /// the fewest beats that still make that beat a 1. False when nothing changed.
    pub fn set_downbeat(&mut self, p: f64) -> bool {
        let k = self.beats(p).round();
        let r = k.rem_euclid(4.0);
        let mut rest = [r, r - 4.0];
        rest.sort_by(|a, b| a.abs().total_cmp(&b.abs()));
        for d in [k, rest[0], rest[1]] {
            if d == 0.0 {
                return false;
            }
            if self.anchor_fits(d) {
                self.shift_anchor(d);
                return true;
            }
        }
        false
    }
    pub fn parse_markers(s: &str) -> Vec<(f64, f64)> {
        s.split(';')
            .filter_map(|p| {
                let (a, b) = p.split_once('@')?;
                Some((a.parse().ok()?, b.parse().ok()?))
            })
            .collect()
    }
    /// Grid from stored markers (seconds, bpm).
    pub fn from_secs(markers: &[(f64, f64)], sr: f64, end: f64, base_bpm: f64) -> Grid {
        let mut v: Vec<GridMarker> = markers.iter().map(|&(s, b)| GridMarker { pos: s * sr, bpm: b.max(1.0) }).collect();
        v.sort_by(|a, b| a.pos.total_cmp(&b.pos));
        Grid { markers: v, base_bpm, sr, end }
    }
    pub fn secs(&self) -> Vec<(f64, f64)> {
        self.markers.iter().map(|m| (m.pos / self.sr, m.bpm)).collect()
    }
}

// ---------------------------------------------------------------- tap tempo, keys, beats

/// TAP: the tempo from the tap times (seconds); none before the fourth tap (manual 1430).
pub fn tap_bpm(times: &[f64]) -> Option<f64> {
    if times.len() < 4 {
        return None;
    }
    let span = times[times.len() - 1] - times[0];
    if span <= 0.0 {
        return None;
    }
    Some(60.0 * (times.len() - 1) as f64 / span)
}
/// Taps further apart than this start a new count (**estimated**).
pub const TAP_RESET_SECS: f64 = 2.0;
/// Taps averaged (**estimated**).
pub const TAP_KEEP: usize = 8;

/// Key `k` (0..11 major, 12..23 minor, C..B) moved by `semis` semitones; the mode stays.
pub fn transpose_key(k: u8, semis: i32) -> u8 {
    let minor = k >= 12;
    let r = ((k % 12) as i32 + semis).rem_euclid(12) as u8;
    if minor { 12 + r } else { r }
}
/// Resulting key for a pitch change of `semis` semitones: the nearest key and how many cents
/// away the sound is from it (manual 2410-2416, "9m +48c").
pub fn resulting_key(k: u8, semis: f64) -> (u8, i32) {
    let n = semis.round();
    let cents = ((semis - n) * 100.0).round() as i32;
    (transpose_key(k, n as i32), cents)
}

/// The header's Beats field: phrase.bar.beat (1-based), or bar.beat when Bars per Phrase is 0
/// (the original's formats "{:3}.{}.{}" and "{:3}.{:1}").
pub fn beats_text(beats: f64, bars_per_phrase: u32) -> String {
    let neg = beats < 0.0;
    let b = beats.abs().floor() as i64;
    let beat = b % 4 + 1;
    let bars = b / 4;
    let s = if bars_per_phrase == 0 {
        format!("{:3}.{}", bars + 1, beat)
    } else {
        let bpp = bars_per_phrase as i64;
        format!("{:3}.{}.{}", bars / bpp + 1, bars % bpp + 1, beat)
    };
    if neg { format!("-{}", s.trim_start()) } else { s }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn multi_marker_grid_keeps_phase_and_tempo_zones() {
        let sr = 44100.0;
        // 120 BPM from frame 1000, then a second marker set off the beat grid, 10.3 beats later
        let mut g = Grid::single(1000.0, 120.0, sr, sr * 120.0);
        let bl = 22050.0;
        let p2 = 1000.0 + 10.3 * bl;
        let i = g.add_marker(p2);
        assert_eq!(i, 1);
        // the zone before it is fitted to 10 whole beats, so the marker sits on a beat
        assert!((g.zone_beat_count(0) - 10.0).abs() < 1e-9);
        assert!((g.beats(p2) - 10.0).abs() < 1e-9);
        assert!(g.phase(p2) < 1e-9 || g.phase(p2) > 1.0 - 1e-9);
        // a different tempo after the second marker: phase follows the zone at the playhead
        g.set_bpm(1, 140.0);
        let bl2 = 60.0 * sr / 140.0;
        assert!((g.bpm_at(p2 + 5.0) - 140.0).abs() < 1e-9);
        assert!((g.beats(p2 + 2.5 * bl2) - 12.5).abs() < 1e-9);
        assert!((g.phase(p2 + 2.5 * bl2) - 0.5).abs() < 1e-9);
        // pos_of_beat is the inverse across zones
        for b in [0.0, 3.25, 9.9, 10.0, 17.75] {
            assert!((g.beats(g.pos_of_beat(b)) - b).abs() < 1e-6, "beat {b}");
        }
        // round trip in seconds
        let g2 = Grid::from_secs(&g.secs(), sr, g.end, 120.0);
        assert!((g2.beats(p2 + 7.0 * bl2) - g.beats(p2 + 7.0 * bl2)).abs() < 1e-6);
    }

    #[test]
    fn bpm_buttons_add_or_remove_one_beat_line() {
        let sr = 44100.0;
        let mut g = Grid::single(0.0, 120.0, sr, sr * 60.0);
        g.add_marker(16.0 * 22050.0); // 16 beats in the first zone
        g.step_beats(0, 1.0);
        assert!((g.zone_beat_count(0) - 17.0).abs() < 1e-9);
        assert!((g.zone_bpm(0) - 127.5).abs() < 1e-9);
        g.step_beats(0, -2.0);
        assert!((g.zone_beat_count(0) - 15.0).abs() < 1e-9);
        // x2 and /2 keep the zone whole
        let b = g.zone_bpm(0);
        g.set_bpm(0, b * 2.0);
        assert!((g.zone_beat_count(0) - 30.0).abs() < 1e-9);
        g.set_bpm(0, g.zone_bpm(0) / 2.0);
        assert!((g.zone_beat_count(0) - 15.0).abs() < 1e-9);
        // an in-between tempo is not allowed in an inner zone: it snaps to a whole count
        g.set_bpm(0, 121.3);
        let c = g.zone_beat_count(0);
        assert!((c - c.round()).abs() < 1e-9);
        // deleting the second marker leaves one open zone
        g.delete_marker(1);
        assert_eq!(g.markers.len(), 1);
    }

    #[test]
    fn move_grid_by_a_beat_keeps_tempo_and_phase() {
        // HV-069: one beat left / right moves the anchor exactly one beat; the bar's 1 follows
        let sr = 44100.0;
        let bl = 22050.0;
        let mut g = Grid::single(5.0 * bl + 300.0, 120.0, sr, sr * 120.0);
        let p = 9.25 * bl + 300.0; // a fixed place in the music
        let (b0, ph0) = (g.beats(p), g.phase(p));
        assert!(g.shift_beats(1.0));
        assert!((g.markers[0].pos - (6.0 * bl + 300.0)).abs() < 1e-6);
        assert!((g.zone_bpm(0) - 120.0).abs() < 1e-12);
        assert!((g.phase(p) - ph0).abs() < 1e-9);
        assert!((g.beats(p) - (b0 - 1.0)).abs() < 1e-9);
        assert_eq!(beats_text(g.beats(6.0 * bl + 300.0), 4), "  1.1.1");
        assert!(g.shift_beats(-1.0) && g.shift_beats(-1.0));
        assert!((g.markers[0].pos - (4.0 * bl + 300.0)).abs() < 1e-6);
        assert!((g.beats(p) - (b0 + 1.0)).abs() < 1e-9);
        assert!((g.phase(p) - ph0).abs() < 1e-9);
        // no room on the left: three beats right instead, the bars' 1 lands in the same place
        let mut g = Grid::single(300.0, 120.0, sr, sr * 120.0);
        assert!(g.shift_beats(-1.0));
        assert!((g.markers[0].pos - (3.0 * bl + 300.0)).abs() < 1e-6);
        // several markers: the first zone gains a beat, every marker stays on a beat
        let mut g = Grid::single(bl, 120.0, sr, sr * 120.0);
        g.add_marker(9.0 * bl);
        g.set_bpm(1, 128.0);
        let q = 9.0 * bl + 5.5 * 60.0 * sr / 128.0;
        let (bq, phq) = (g.beats(q), g.phase(q));
        assert!(g.shift_beats(-1.0));
        assert!((g.zone_beat_count(0) - 9.0).abs() < 1e-9);
        assert!((g.zone_bpm(0) - 120.0).abs() < 1e-9 && (g.zone_bpm(1) - 128.0).abs() < 1e-9);
        assert!((g.beats(q) - (bq + 1.0)).abs() < 1e-9 && (g.phase(q) - phq).abs() < 1e-9);
    }

    #[test]
    fn set_downbeat_makes_the_nearest_beat_a_one() {
        let sr = 44100.0;
        let bl = 22050.0;
        let mut g = Grid::single(1000.0, 120.0, sr, sr * 120.0);
        // the playhead a little after beat 6: the anchor goes onto beat 6
        let p = 1000.0 + 6.2 * bl;
        assert!(g.set_downbeat(p));
        assert!((g.markers[0].pos - (1000.0 + 6.0 * bl)).abs() < 1e-6);
        assert!((g.zone_bpm(0) - 120.0).abs() < 1e-12);
        assert_eq!(beats_text(g.beats(1000.0 + 6.0 * bl), 4), "  1.1.1");
        assert!((g.phase(p) - 0.2).abs() < 1e-9);
        // already there: nothing changes
        assert!(!g.set_downbeat(p));
        // with a second marker in the way the anchor moves fewer beats, the beat still is a 1
        let mut g = Grid::single(1000.0, 120.0, sr, sr * 120.0);
        g.add_marker(1000.0 + 8.0 * bl);
        let p = 1000.0 + 13.0 * bl; // beat 13 of the grid, in the second zone
        assert!(g.set_downbeat(p));
        assert_eq!(beats_text(g.beats(p), 4).trim_start().split('.').last(), Some("1"));
        assert!((g.markers[0].pos - (1000.0 + bl)).abs() < 1e-6);
        assert!((g.markers[1].pos - (1000.0 + 8.0 * bl)).abs() < 1e-6);
    }

    #[test]
    fn tap_needs_four_taps() {
        assert_eq!(tap_bpm(&[0.0, 0.5, 1.0]), None);
        let b = tap_bpm(&[0.0, 0.5, 1.0, 1.5]).unwrap();
        assert!((b - 120.0).abs() < 1e-9);
    }

    #[test]
    fn keys_transpose_and_resulting_key() {
        // 10m (C minor) one semitone up is 5m (C# minor), as in the manual's example
        assert_eq!(crate::track::open_key_number(transpose_key(12, 1)), (5, true));
        assert_eq!(transpose_key(11, 1), 0);
        assert_eq!(transpose_key(0, -1), 11);
        // +0.48 semitones from tempo: same key, +48 cents
        assert_eq!(resulting_key(21, 0.48), (21, 48));
        assert_eq!(resulting_key(21, 0.6), (22, -40));
    }

    #[test]
    fn cue_text_round_trip() {
        let cues = vec![
            CuePoint { kind: CueType::FadeOut, pos: 12.5, len: 0.0, name: "out, here; 100%".into(), hotcue: None },
            CuePoint { kind: CueType::Loop, pos: 30.0, len: 2.0, name: "Loop".into(), hotcue: Some(3) },
        ];
        assert_eq!(parse_cues(&cues_text(&cues)), cues);
        assert_eq!(beats_text(0.0, 4), "  1.1.1");
        assert_eq!(beats_text(21.0, 4), "  2.2.2");
        assert_eq!(beats_text(5.0, 0), "  2.2");
    }

    #[test]
    fn the_cue_type_menu_starts_with_none() {
        // 1.F8: "---", Cue, Fade-In, Fade-Out, Load, Grid, Loop
        let names: Vec<&str> = CUE_MENU.iter().map(|&t| cue_menu_name(t)).collect();
        assert_eq!(names, ["---", "Cue", "Fade-In", "Fade-Out", "Load", "Grid", "Loop"]);
        // the stored type codes do not change
        assert!(CUE_MENU[1..].iter().map(|t| t.unwrap()).eq(CUE_TYPES));
        assert_eq!(CueType::from_index(0), Some(CueType::Cue));
    }
}
