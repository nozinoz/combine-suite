//! HV-092 amalgam: a per-part choice between the decompiled DSP (`orig_dsp.rs`) and Harvesta's
//! own textbook DSP (`clean_dsp.rs`) for the EQ, the channel filter, the effects' dry/wet and the
//! limiter.
//!
//! The user's rule (15 Nov 2026): a part uses clean when it is within 0.5 dB of Traktor and no
//! more expensive; a tie goes to clean. The bench-off (`dsp_bench.rs`) measured clean against
//! orig only; these picks are NOT yet checked against a Traktor capture.
//! - EQ: orig (clean is 5.2 dB off orig at worst and dearer).
//! - Filter: orig (clean is 1.1 dB off orig at worst).
//! - Dry/wet: orig. The user picked clean when orig was the decompiled cos^2 law, which clean
//!   matched to 1.2e-7. Since HV-059 part 6 (DEV4, 15 Nov) the Group-mode D/W is Traktor 4.4.1's
//!   linear law (dry 1 - w, wet w, 64-sample ramp, fx-algorithms.md H3); against it the raised
//!   cosine is 4.6 dB off at w = 0.25, so by the user's 0.5 dB rule orig stays (flagged to the
//!   user via Packaging). Clean is one constant away.
//! - Limiter: orig (clean is 0.6 dB off orig and about 6x dearer).
//!
//! With the orig picks the audio paths are the ones from before the selector, sample for sample.

/// Which implementation a part uses.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pick {
    Orig,
    Clean,
}

/// The pick for each part.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Picks {
    /// The Classic three-band EQ.
    pub eq: Pick,
    /// The Z channel filter (Filter Mixer FX).
    pub filter: Pick,
    /// The FX units' Group-mode dry/wet.
    pub dry_wet: Pick,
    /// The Classic limiter.
    pub limiter: Pick,
}

/// The current picks (HV-092, 15 Nov 2026): orig for every part (see the module notes on dry/wet).
pub const DEFAULT_PICKS: Picks = ALL_ORIG;
/// Every part orig: the DSP as it was before the selector.
pub const ALL_ORIG: Picks = Picks { eq: Pick::Orig, filter: Pick::Orig, dry_wet: Pick::Orig, limiter: Pick::Orig };
/// Every part clean.
pub const ALL_CLEAN: Picks = Picks { eq: Pick::Clean, filter: Pick::Clean, dry_wet: Pick::Clean, limiter: Pick::Clean };

impl Default for Picks {
    fn default() -> Self {
        DEFAULT_PICKS
    }
}

/// The clean dry/wet gains for knob x (0..1): the raised cosine, dry + wet = 1.
#[inline]
pub fn clean_dry_wet(x: f32) -> (f32, f32) {
    let (d, w) = crate::clean_dsp::DryWetLaw::RaisedCosine.gains(x as f64);
    (d as f32, w as f32)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clean_dry_wet_is_the_decompiled_cos2_law_and_sums_to_one() {
        for i in 0..=1000 {
            let x = i as f32 / 1000.0;
            let (a, b) = (crate::orig_dsp::dry_wet(x), clean_dry_wet(x));
            assert!((a.0 - b.0).abs() < 1e-6 && (a.1 - b.1).abs() < 1e-6, "x {x}: {a:?} vs {b:?}");
            assert!((b.0 + b.1 - 1.0).abs() < 1e-6);
        }
        assert_eq!(clean_dry_wet(0.0), (1.0, 0.0));
        let (d, w) = clean_dry_wet(1.0);
        assert!(d < 1e-12 && w == 1.0, "{d} {w}");
    }

    #[test]
    fn default_picks_are_all_orig() {
        assert_eq!(Picks::default(), ALL_ORIG);
        assert_eq!(ALL_CLEAN, Picks { eq: Pick::Clean, filter: Pick::Clean, dry_wet: Pick::Clean, limiter: Pick::Clean });
    }
}
