//! The beat grid (crate-record.md 3.5): anchors on cp1 frames, packed into one blob.

/// One anchor: from `frame` on, beat `beat` (may be negative for lead-in beats), at `bpm`
/// until the next anchor. `beat_in_bar` is 1 to 4, or 0 for none.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Anchor {
    pub frame: i64,
    pub beat: i32,
    pub bpm: f64,
    pub beat_in_bar: u8,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Grid {
    pub anchors: Vec<Anchor>,
}

const MAGIC: &[u8; 4] = b"CPG1";
const ANCHOR_LEN: usize = 8 + 4 + 8 + 1;

impl Grid {
    pub fn constant(frame: i64, bpm: f64) -> Grid {
        Grid { anchors: vec![Anchor { frame, beat: 0, bpm, beat_in_bar: 1 }] }
    }
    pub fn kind(&self) -> &'static str {
        if self.anchors.len() <= 1 { "constant" } else { "variable" }
    }
    pub fn bpm(&self) -> Option<f64> {
        self.anchors.first().map(|a| a.bpm)
    }

    /// `CPG1`, a u32 count, then each anchor: frame i64, beat i32, bpm f64, beat_in_bar u8, all
    /// little-endian. 21 bytes an anchor.
    pub fn pack(&self) -> Vec<u8> {
        let mut b = Vec::with_capacity(8 + self.anchors.len() * ANCHOR_LEN);
        b.extend_from_slice(MAGIC);
        b.extend_from_slice(&(self.anchors.len() as u32).to_le_bytes());
        for a in &self.anchors {
            b.extend_from_slice(&a.frame.to_le_bytes());
            b.extend_from_slice(&a.beat.to_le_bytes());
            b.extend_from_slice(&a.bpm.to_le_bytes());
            b.push(a.beat_in_bar);
        }
        b
    }

    pub fn unpack(b: &[u8]) -> Result<Grid, String> {
        if b.len() < 8 || &b[0..4] != MAGIC {
            return Err("not a packed grid".into());
        }
        let n = u32::from_le_bytes([b[4], b[5], b[6], b[7]]) as usize;
        if b.len() != 8 + n * ANCHOR_LEN {
            return Err(format!("packed grid of {n} anchors has {} bytes", b.len()));
        }
        let mut anchors = Vec::with_capacity(n);
        for k in 0..n {
            let a = &b[8 + k * ANCHOR_LEN..8 + (k + 1) * ANCHOR_LEN];
            anchors.push(Anchor {
                frame: i64::from_le_bytes(a[0..8].try_into().unwrap()),
                beat: i32::from_le_bytes(a[8..12].try_into().unwrap()),
                bpm: f64::from_le_bytes(a[12..20].try_into().unwrap()),
                beat_in_bar: a[20],
            });
        }
        let g = Grid { anchors };
        g.check()?;
        Ok(g)
    }

    /// Anchors in order of frame and of beat, each with a positive tempo.
    pub fn check(&self) -> Result<(), String> {
        if self.anchors.is_empty() {
            return Err("a grid needs an anchor".into());
        }
        for w in self.anchors.windows(2) {
            if w[1].frame <= w[0].frame || w[1].beat <= w[0].beat {
                return Err(format!("anchors out of order at frame {}", w[1].frame));
            }
        }
        if self.anchors.iter().any(|a| !(a.bpm > 0.0 && a.bpm.is_finite())) {
            return Err("an anchor's tempo is not positive".into());
        }
        Ok(())
    }

    /// The anchor in force at `frame` (the first one for frames before it).
    fn at_frame(&self, frame: f64) -> &Anchor {
        let k = self.anchors.partition_point(|a| (a.frame as f64) <= frame);
        &self.anchors[k.saturating_sub(1)]
    }
    fn at_beat(&self, beat: f64) -> &Anchor {
        let k = self.anchors.partition_point(|a| (a.beat as f64) <= beat);
        &self.anchors[k.saturating_sub(1)]
    }

    /// The beat (fractional) at a frame.
    pub fn beat_at(&self, frame: f64, sr: f64) -> f64 {
        let a = self.at_frame(frame);
        a.beat as f64 + (frame - a.frame as f64) * a.bpm / (60.0 * sr)
    }
    /// The frame (fractional) of a beat.
    pub fn frame_at(&self, beat: f64, sr: f64) -> f64 {
        let a = self.at_beat(beat);
        a.frame as f64 + (beat - a.beat as f64) * 60.0 * sr / a.bpm
    }

    /// The same grid `d` frames later.
    pub fn shifted(&self, d: i64) -> Grid {
        Grid { anchors: self.anchors.iter().map(|a| Anchor { frame: a.frame + d, ..*a }).collect() }
    }
}
