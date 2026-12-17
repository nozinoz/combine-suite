//! The effects: FX units 1-4 (Single and Group mode, Insert / Post Fader routing, snapshots,
//! pre-selection) with every effect of the manual's Effect Reference, and the per-channel Mixer FX.
//! Values and their sources are listed in MECHANICS.md, section "Effects (manual Effect Reference)".
//! Effect ids are the original's (EffectsManager::initFXDescriptors, sub_1405a2b10); the Mixer FX
//! table (four-letter codes and ids) is sub_140599660. Where the manual gives a behaviour but no
//! algorithm, a standard DSP method is used and marked "estimated method" in MECHANICS.md.

use std::collections::HashMap;
use std::f32::consts::PI;

use crate::pattern::{PpCtl, PpRt};

/// Decks feeding the FX units (A-D).
pub const NCH: usize = 4;
/// FX units in the original (manual 805: "Traktor offers four FX Units").
pub const NUNITS: usize = 4;
/// Beats per bar: the manual's rates are "fractions of bars" (4/4 = one bar).
pub(crate) const BAR: f64 = 4.0;

mod catalog;
mod dsp_blocks;
mod proc;
mod rack;
#[cfg(test)]
mod tests;

#[allow(unused_imports)]
pub(crate) use catalog::*;
#[allow(unused_imports)]
pub(crate) use dsp_blocks::*;
#[allow(unused_imports)]
pub(crate) use proc::*;
#[allow(unused_imports)]
pub(crate) use rack::*;
