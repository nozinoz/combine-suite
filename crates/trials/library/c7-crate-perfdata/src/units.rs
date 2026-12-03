//! Source units and rounding (crate-record.md 3.8): an app's number as text, to and from
//! frames on that app's own timeline (the MP3 offset is the profile's business, not this).

use crate::grid::Grid;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unit {
    Ms,
    Seconds,
    /// Sample frames (one per channel pair).
    Samples,
    /// Mixxx's database: samples counted over both channels, so twice the frames.
    SamplesStereoDoubled,
    /// rekordbox's 1/150 s frames.
    Frames150,
    /// Serato's grid: seconds as a 32-bit float.
    Float32Seconds,
    /// Beats on the record's grid (Ableton warp markers, Trellis).
    Beats,
}

impl Unit {
    pub const ALL: [Unit; 7] = [Unit::Ms, Unit::Seconds, Unit::Samples, Unit::SamplesStereoDoubled, Unit::Frames150, Unit::Float32Seconds, Unit::Beats];
    pub fn key(self) -> &'static str {
        match self {
            Unit::Ms => "ms",
            Unit::Seconds => "seconds",
            Unit::Samples => "samples",
            Unit::SamplesStereoDoubled => "samples_stereo_doubled",
            Unit::Frames150 => "frames_1_150",
            Unit::Float32Seconds => "float32_seconds",
            Unit::Beats => "beats",
        }
    }
    pub fn parse(s: &str) -> Option<Unit> {
        Unit::ALL.into_iter().find(|u| u.key() == s)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Rounding {
    /// Whole milliseconds (Serato cues, rekordbox ANLZ).
    WholeMs,
    /// Six decimals of the unit (Traktor's ms, rekordbox XML's and Harvesta 1's seconds).
    Float64,
    /// The nearest 32-bit float (Serato's grid).
    Float32,
    /// An integer of the unit (samples, 1/150 s frames).
    Integer,
}

impl Rounding {
    pub fn key(self) -> &'static str {
        match self {
            Rounding::WholeMs => "whole_ms",
            Rounding::Float64 => "float64",
            Rounding::Float32 => "float32",
            Rounding::Integer => "integer",
        }
    }
    pub fn parse(s: &str) -> Option<Rounding> {
        [Rounding::WholeMs, Rounding::Float64, Rounding::Float32, Rounding::Integer].into_iter().find(|r| r.key() == s)
    }
}

fn num(text: &str) -> Result<f64, String> {
    let v: f64 = text.trim().parse().map_err(|_| format!("not a number: {text:?}"))?;
    if v.is_finite() {
        Ok(v)
    } else {
        Err(format!("not finite: {text:?}"))
    }
}

/// An app's value (as read, text) to frames on that app's timeline. `grid` is needed for beats.
pub fn to_frames(unit: Unit, text: &str, sr: u32, grid: Option<&Grid>) -> Result<i64, String> {
    let sr = sr as f64;
    let f = match unit {
        Unit::Ms => num(text)? * sr / 1000.0,
        Unit::Seconds => num(text)? * sr,
        Unit::Samples => num(text)?,
        Unit::SamplesStereoDoubled => num(text)? / 2.0,
        Unit::Frames150 => num(text)? * sr / 150.0,
        Unit::Float32Seconds => text.trim().parse::<f32>().map_err(|_| format!("not a number: {text:?}"))? as f64 * sr,
        Unit::Beats => grid.ok_or("a value in beats needs the grid")?.frame_at(num(text)?, sr),
    };
    Ok(f.round() as i64)
}

/// Six decimals, trailing zeros dropped ("1234.5", "12", "-0.25").
pub fn fmt6(v: f64) -> String {
    let s = format!("{v:.6}");
    let s = s.trim_end_matches('0').trim_end_matches('.');
    if s == "-0" { "0".into() } else { s.into() }
}

/// Frames on an app's timeline to that app's number, rounded as it rounds.
pub fn from_frames(unit: Unit, rounding: Rounding, frames: i64, sr: u32, grid: Option<&Grid>) -> Result<String, String> {
    let (f, sr) = (frames as f64, sr as f64);
    let v = match unit {
        Unit::Ms => f * 1000.0 / sr,
        Unit::Seconds => f / sr,
        Unit::Samples => f,
        Unit::SamplesStereoDoubled => f * 2.0,
        Unit::Frames150 => f * 150.0 / sr,
        Unit::Float32Seconds => f / sr,
        Unit::Beats => grid.ok_or("a value in beats needs the grid")?.beat_at(f, sr),
    };
    Ok(match rounding {
        Rounding::WholeMs => match unit {
            Unit::Ms => format!("{}", v.round() as i64),
            // whole ms expressed in the unit
            Unit::Seconds | Unit::Float32Seconds => fmt6((v * 1000.0).round() / 1000.0),
            _ => fmt6(v),
        },
        Rounding::Float64 => fmt6(v),
        Rounding::Float32 => format!("{}", v as f32),
        Rounding::Integer => format!("{}", v.round() as i64),
    })
}
