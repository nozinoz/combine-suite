//! Combine Package Manager: suite manifest, component registry, and update planning.

pub mod delta;
pub mod diagnostics;
pub mod manifest;
pub mod registry;

use serde::{Deserialize, Serialize};
use std::fmt;

/// The 9 suite components managed by the unified installer/updater.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ComponentId {
    Decks,
    Crate,
    Console,
    Trellis,
    Kit,
    Assist,
    Link,
    PackageManager,
    Synth,
}

impl ComponentId {
    pub const ALL: [Self; 9] = [
        Self::Decks,
        Self::Crate,
        Self::Console,
        Self::Trellis,
        Self::Kit,
        Self::Assist,
        Self::Link,
        Self::PackageManager,
        Self::Synth,
    ];

    pub const fn slug(self) -> &'static str {
        match self {
            Self::Decks => "decks",
            Self::Crate => "crate",
            Self::Console => "console",
            Self::Trellis => "trellis",
            Self::Kit => "kit",
            Self::Assist => "assist",
            Self::Link => "link",
            Self::PackageManager => "package-manager",
            Self::Synth => "synth",
        }
    }

    pub const fn display_name(self) -> &'static str {
        match self {
            Self::Decks => "DECKS",
            Self::Crate => "Crate",
            Self::Console => "Combine Console",
            Self::Trellis => "Trellis",
            Self::Kit => "Combine Kit",
            Self::Assist => "Combine Assist",
            Self::Link => "Combine Link",
            Self::PackageManager => "Package Manager",
            Self::Synth => "Combine:Forage",
        }
    }

    pub const fn description(self) -> &'static str {
        match self {
            Self::Decks => "Live 4-deck DJ performance, stems, mixer & ASIO engine.",
            Self::Crate => "100k-track library, pre-listen, gigs & export tool.",
            Self::Console => "Companion desk & live monitor.",
            Self::Trellis => "Controller cue & automation sequences.",
            Self::Kit => "Block contract, dev host & test bench.",
            Self::Assist => "Local MCP assistant for set prep.",
            Self::Link => "LAN library/gig sync, audio, MIDI, telemetry & Combine Assist bridge.",
            Self::PackageManager => "Unified suite installer & updater.",
            Self::Synth => "Beat-making workstation, 16-Sound sampler/synth, and FX rack (FreqShifter, Reflex, EQ).",
        }
    }

    pub fn from_slug(slug: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|id| id.slug() == slug)
    }
}

/// Simple semantic version (major.minor.patch) for component update checks.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct SemVer {
    pub major: u32,
    pub minor: u32,
    pub patch: u32,
}

impl SemVer {
    pub fn parse(s: &str) -> Option<Self> {
        let mut parts = s.trim().trim_start_matches('v').split('.');
        let major = parts.next()?.parse().ok()?;
        let minor = parts.next()?.parse().ok()?;
        let patch = parts.next()?.parse().ok()?;
        if parts.next().is_some() {
            return None;
        }
        Some(Self {
            major,
            minor,
            patch,
        })
    }
}

impl fmt::Display for SemVer {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}.{}.{}", self.major, self.minor, self.patch)
    }
}

/// Release entry for a single suite component.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ComponentRelease {
    pub id: ComponentId,
    pub version: SemVer,
    pub min_api_version: u32,
    pub sha256: String,
    pub download_url: String,
}

/// Update status comparing installed vs. available manifest version.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UpdateStatus {
    NotInstalled,
    UpToDate,
    UpdateAvailable,
    IncompatibleApi,
}

pub fn check_update(installed: Option<SemVer>, available: &ComponentRelease) -> UpdateStatus {
    if available.min_api_version > combine_api::API_VERSION {
        return UpdateStatus::IncompatibleApi;
    }
    match installed {
        None => UpdateStatus::NotInstalled,
        Some(cur) if available.version > cur => UpdateStatus::UpdateAvailable,
        Some(_) => UpdateStatus::UpToDate,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn semver_parses_and_compares() {
        let a = SemVer::parse("1.2.0").unwrap();
        let b = SemVer::parse("v1.2.1").unwrap();
        assert!(b > a);
        assert_eq!(SemVer::parse("1.2"), None);
    }

    #[test]
    fn update_check_detects_upgrade_and_api_mismatch() {
        let rel = ComponentRelease {
            id: ComponentId::Decks,
            version: SemVer::parse("1.2.1").unwrap(),
            min_api_version: combine_api::API_VERSION,
            sha256: "47ab77ce".into(),
            download_url: "https://github.com/nozinoz/combine-suite/releases/download/decks-v1.2.1/decks.zip".into(),
        };
        assert_eq!(check_update(None, &rel), UpdateStatus::NotInstalled);
        assert_eq!(check_update(Some(SemVer::parse("1.2.0").unwrap()), &rel), UpdateStatus::UpdateAvailable);
        assert_eq!(check_update(Some(SemVer::parse("1.2.1").unwrap()), &rel), UpdateStatus::UpToDate);

        let future = ComponentRelease {
            min_api_version: combine_api::API_VERSION + 1,
            ..rel
        };
        assert_eq!(check_update(Some(SemVer::parse("1.2.0").unwrap()), &future), UpdateStatus::IncompatibleApi);
    }

    #[test]
    fn synth_component_uses_forage_branding_with_synth_slug() {
        assert_eq!(ComponentId::Synth.slug(), "synth");
        assert_eq!(ComponentId::Synth.display_name(), "Combine:Forage");
        assert!(ComponentId::Synth.description().contains("FX rack"));
    }
}
