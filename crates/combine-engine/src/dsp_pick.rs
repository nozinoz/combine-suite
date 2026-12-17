//! HV-092 / Phase 1 Clean-Room Cutover: all mixer DSP parts default to Combine's textbook
//! clean-room implementations in `clean_dsp.rs`. `orig_dsp.rs` is retired.

/// Which implementation a part uses.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pick {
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

/// Clean-room DSP defaults for every part.
pub const DEFAULT_PICKS: Picks = ALL_CLEAN;
/// Every part clean.
pub const ALL_CLEAN: Picks = Picks { eq: Pick::Clean, filter: Pick::Clean, dry_wet: Pick::Clean, limiter: Pick::Clean };

impl Default for Picks {
    fn default() -> Self {
        DEFAULT_PICKS
    }
}

/// The clean dry/wet gains for knob x (0..1): linear crossfade (`dry = 1 - x`, `wet = x`).
#[inline]
pub fn clean_dry_wet(x: f32) -> (f32, f32) {
    let (d, w) = crate::clean_dsp::DryWetLaw::Linear.gains(x as f64);
    (d as f32, w as f32)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clean_dry_wet_is_linear_and_sums_to_one() {
        for i in 0..=1000 {
            let x = i as f32 / 1000.0;
            let (d, w) = clean_dry_wet(x);
            assert!((d - (1.0 - x)).abs() < 1e-6 && (w - x).abs() < 1e-6, "x {x}: ({d},{w})");
            assert!((d + w - 1.0).abs() < 1e-6);
        }
        assert_eq!(clean_dry_wet(0.0), (1.0, 0.0));
        let (d, w) = clean_dry_wet(1.0);
        assert!(d < 1e-12 && (w - 1.0).abs() < 1e-12, "{d} {w}");
    }

    #[test]
    fn default_picks_are_all_clean() {
        assert_eq!(Picks::default(), ALL_CLEAN);
        assert_eq!(ALL_CLEAN, Picks { eq: Pick::Clean, filter: Pick::Clean, dry_wet: Pick::Clean, limiter: Pick::Clean });
    }
}
