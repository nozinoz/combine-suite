//! Suite manifest helpers for `combine-package-manager`.

use crate::{ComponentId, ComponentRelease, SemVer};

/// Build the default local suite manifest for all 8 components.
pub fn default_suite_manifest() -> Vec<ComponentRelease> {
    ComponentId::ALL
        .into_iter()
        .map(|id| {
            let ver = match id {
                ComponentId::Decks => SemVer { major: 1, minor: 2, patch: 0 },
                ComponentId::Crate => SemVer { major: 0, minor: 0, patch: 1 },
                ComponentId::PackageManager => SemVer { major: 0, minor: 1, patch: 0 },
                _ => SemVer { major: 0, minor: 0, patch: 0 },
            };
            ComponentRelease {
                id,
                version: ver,
                min_api_version: combine_api::API_VERSION,
                sha256: String::new(),
                download_url: format!(
                    "https://github.com/nozinoz/combine-suite/releases/tag/{}-v{}",
                    id.slug(),
                    ver
                ),
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_manifest_covers_all_eight_components() {
        let m = default_suite_manifest();
        assert_eq!(m.len(), 8);
        assert_eq!(m[0].id, ComponentId::Decks);
        assert_eq!(m[1].id, ComponentId::Crate);
        assert_eq!(m[7].id, ComponentId::PackageManager);
    }
}
