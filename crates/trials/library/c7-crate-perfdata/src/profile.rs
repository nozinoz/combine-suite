//! Per-app profiles (crate-record.md 7.3): unit, rounding, slot base, slot limits and the MP3
//! offset between the app's timeline and cp1. A profile is a small text file in `profiles/`.
//!
//! The MP3 offset is not one constant per class. It depends on the file: the app's timeline
//! (`timeline`) says what the app does with the tag frame and the codec delay, and the file's
//! head says how long those are. Then `extra_offset_frames.<class>` adds any known constant.
//! The positions relate as `app frames = cp1 frames + offset(file)`.

use crate::cp1::{self, Mp3Head};
use crate::units::{Rounding, Unit};
use std::collections::BTreeMap;
use std::path::Path;

/// Where an app's MP3 timeline starts, against what the file holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Timeline {
    /// cp1 itself.
    Cp1,
    /// Every audio frame, nothing cut (codec delay kept), tag frame not counted.
    Plain,
    /// Every frame, the tag frame played as one frame of silence, nothing cut (Traktor).
    AllFrames,
    /// symphonia 0.6.1's gapless decode (Harvesta 1 before its Traktor timeline).
    SymphoniaGapless,
}

impl Timeline {
    pub fn key(self) -> &'static str {
        match self {
            Timeline::Cp1 => "cp1",
            Timeline::Plain => "plain",
            Timeline::AllFrames => "all_frames",
            Timeline::SymphoniaGapless => "symphonia_gapless",
        }
    }
    fn parse(s: &str) -> Option<Timeline> {
        [Timeline::Cp1, Timeline::Plain, Timeline::AllFrames, Timeline::SymphoniaGapless].into_iter().find(|t| t.key() == s)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Profile {
    pub id: String,
    pub app: String,
    pub versions: String,
    pub unit: Unit,
    pub rounding: Rounding,
    pub slot_base: i64,
    /// None: no limit.
    pub hot_cues: Option<u32>,
    pub loops: Option<u32>,
    pub timeline: Timeline,
    pub extra_offset_frames: BTreeMap<char, i64>,
    /// `measured`, `published` or `unverified`.
    pub confidence: String,
    pub test_set: String,
    pub note: String,
}

impl Profile {
    pub fn parse(text: &str) -> Result<Profile, String> {
        let mut kv = BTreeMap::new();
        for (n, line) in text.lines().enumerate() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let (k, v) = line.split_once('=').ok_or(format!("line {}: no '='", n + 1))?;
            kv.insert(k.trim().to_string(), v.trim().to_string());
        }
        let get = |k: &str| kv.get(k).cloned().ok_or(format!("profile has no {k}"));
        let limit = |k: &str| -> Result<Option<u32>, String> {
            match kv.get(k).map(|s| s.as_str()) {
                None | Some("unlimited") => Ok(None),
                Some(v) => v.parse().map(Some).map_err(|_| format!("{k}: {v:?}")),
            }
        };
        let mut extra = BTreeMap::new();
        for c in ['a', 'b', 'c'] {
            if let Some(v) = kv.get(&format!("extra_offset_frames.{c}")) {
                extra.insert(c, v.parse().map_err(|_| format!("extra_offset_frames.{c}: {v:?}"))?);
            }
        }
        let confidence = get("confidence")?;
        if !["measured", "published", "unverified"].contains(&confidence.as_str()) {
            return Err(format!("confidence {confidence:?}"));
        }
        Ok(Profile {
            id: get("id")?,
            app: get("app")?,
            versions: kv.get("versions").cloned().unwrap_or_default(),
            unit: Unit::parse(&get("unit")?).ok_or("unknown unit")?,
            rounding: Rounding::parse(&get("rounding")?).ok_or("unknown rounding")?,
            slot_base: get("slot_base")?.parse().map_err(|_| "slot_base")?,
            hot_cues: limit("hot_cues")?,
            loops: limit("loops")?,
            timeline: Timeline::parse(&get("timeline")?).ok_or("unknown timeline")?,
            extra_offset_frames: extra,
            confidence,
            test_set: kv.get("test_set").cloned().unwrap_or_default(),
            note: kv.get("note").cloned().unwrap_or_default(),
        })
    }

    pub fn load(path: &Path) -> Result<Profile, String> {
        Profile::parse(&std::fs::read_to_string(path).map_err(|e| e.to_string())?)
    }

    /// Every profile in a folder, by id.
    pub fn load_dir(dir: &Path) -> Result<BTreeMap<String, Profile>, String> {
        let mut out = BTreeMap::new();
        for e in std::fs::read_dir(dir).map_err(|e| e.to_string())? {
            let p = e.map_err(|e| e.to_string())?.path();
            if p.extension().is_some_and(|x| x == "profile") {
                let pr = Profile::load(&p).map_err(|e| format!("{}: {e}", p.display()))?;
                out.insert(pr.id.clone(), pr);
            }
        }
        Ok(out)
    }

    /// `app frames - cp1 frames` for a file (`head` is None for anything that is not an MP3).
    pub fn offset(&self, head: Option<&Mp3Head>) -> i64 {
        let Some(h) = head else { return 0 };
        let base = match self.timeline {
            Timeline::Cp1 => 0,
            Timeline::Plain => cp1::plain_to_cp1(h),
            Timeline::AllFrames => cp1::all_frames_to_cp1(h),
            Timeline::SymphoniaGapless => cp1::symphonia_gapless_to_cp1(h),
        };
        base + h.class.and_then(|c| self.extra_offset_frames.get(&c)).copied().unwrap_or(0)
    }
}
