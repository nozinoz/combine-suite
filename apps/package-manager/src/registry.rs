//! Local and Ed25519-signed Community Preset, Controller-Map, and Theme Registry.

use crate::delta::sha256_hex;
use crate::manifest::{default_install_root, resolve_install_root, RELEASE_PUBLIC_KEY_ED25519};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RegistryItemKind {
    Preset,
    ControllerMap,
    Theme,
}

impl RegistryItemKind {
    pub const fn slug(self) -> &'static str {
        match self {
            Self::Preset => "presets",
            Self::ControllerMap => "controller-maps",
            Self::Theme => "themes",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TrustTier {
    SignedOfficial,
    SignedCommunity,
    BuiltIn,
    LocalUnverified,
}

/// A Preset, Controller Map, or Theme item managed by the Community Registry.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct CommunityItem {
    pub id: String,
    pub name: String,
    pub kind: RegistryItemKind,
    pub target_app: String,
    pub version: String,
    pub author: String,
    pub description: String,
    #[serde(default)]
    pub hardware_verified: bool,
    #[serde(default)]
    pub license: String,
    pub payload_filename: String,
    pub payload_content: String,
    pub sha256: String,
    #[serde(default)]
    pub signature_ed25519: Option<String>,
    #[serde(default = "default_local_tier")]
    pub trust_tier: TrustTier,
    #[serde(default)]
    pub signature_verified: bool,
    #[serde(default)]
    pub installed: bool,
    #[serde(default)]
    pub installed_path: Option<String>,
}

fn default_local_tier() -> TrustTier {
    TrustTier::LocalUnverified
}

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq, Eq)]
pub struct CommunityRegistryStore {
    pub schema_version: u32,
    pub items: Vec<CommunityItem>,
}

#[derive(Serialize)]
struct CanonicalCommunityPayload<'a> {
    id: &'a str,
    kind: RegistryItemKind,
    target_app: &'a str,
    version: &'a str,
    payload_filename: &'a str,
    sha256: &'a str,
}

fn decode_hex(hex: &str) -> Result<Vec<u8>, String> {
    let clean = hex.trim();
    if clean.len() % 2 != 0 {
        return Err("Odd hex length in signature".to_string());
    }
    (0..clean.len())
        .step_by(2)
        .map(|i| {
            u8::from_str_radix(&clean[i..i + 2], 16)
                .map_err(|_| "Invalid hex byte in signature".to_string())
        })
        .collect()
}

fn encode_hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn is_safe_slug(s: &str) -> bool {
    !s.is_empty()
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

fn is_safe_filename(name: &str) -> bool {
    !name.is_empty()
        && !name.contains(['/', '\\', ':', '\0'])
        && name != "."
        && name != ".."
}

/// Sign a `CommunityItem` using a PKCS8 Ed25519 key (hex-encoded) and populate `sha256` & `signature_ed25519`.
pub fn sign_community_item(
    item: &mut CommunityItem,
    pkcs8_hex: &str,
    tier: TrustTier,
) -> Result<String, String> {
    use ring::signature::Ed25519KeyPair;
    item.sha256 = sha256_hex(item.payload_content.as_bytes());
    let payload = serde_json::to_vec(&CanonicalCommunityPayload {
        id: &item.id,
        kind: item.kind,
        target_app: &item.target_app,
        version: &item.version,
        payload_filename: &item.payload_filename,
        sha256: &item.sha256,
    })
    .map_err(|e| format!("Failed serializing community item payload: {e}"))?;

    let key_bytes = decode_hex(pkcs8_hex)?;
    let kp = Ed25519KeyPair::from_pkcs8(&key_bytes)
        .map_err(|_| "Invalid Ed25519 PKCS8 key".to_string())?;
    let sig_hex = encode_hex(kp.sign(&payload).as_ref());
    item.signature_ed25519 = Some(sig_hex.clone());
    item.trust_tier = tier;
    item.signature_verified = true;
    Ok(sig_hex)
}

/// Verify SHA-256 and optional/required Ed25519 signature of a `CommunityItem`.
pub fn verify_community_item(
    item: &CommunityItem,
    pubkey_opt: Option<&[u8]>,
    require_signed: bool,
) -> Result<TrustTier, String> {
    if !is_safe_slug(&item.id) {
        return Err(format!("Unsafe community item id '{}'", item.id));
    }
    if !is_safe_filename(&item.payload_filename) {
        return Err(format!(
            "Unsafe community payload filename '{}'",
            item.payload_filename
        ));
    }
    let actual_sha = sha256_hex(item.payload_content.as_bytes());
    if !actual_sha.eq_ignore_ascii_case(item.sha256.trim()) {
        return Err(format!(
            "SHA-256 mismatch for '{}': expected {}, got {actual_sha}",
            item.id, item.sha256
        ));
    }

    let sig_opt = item
        .signature_ed25519
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty());

    match (sig_opt, require_signed) {
        (None, true) => Err(format!(
            "Community item '{}' is missing required Ed25519 signature",
            item.id
        )),
        (None, false) => Ok(if item.trust_tier == TrustTier::BuiltIn {
            TrustTier::BuiltIn
        } else {
            TrustTier::LocalUnverified
        }),
        (Some(sig_hex), _) => {
            let payload = serde_json::to_vec(&CanonicalCommunityPayload {
                id: &item.id,
                kind: item.kind,
                target_app: &item.target_app,
                version: &item.version,
                payload_filename: &item.payload_filename,
                sha256: &item.sha256,
            })
            .map_err(|e| format!("Failed serializing community item payload: {e}"))?;
            let sig_bytes = decode_hex(sig_hex)?;
            let pk_bytes = pubkey_opt.unwrap_or(&RELEASE_PUBLIC_KEY_ED25519);
            let pk = ring::signature::UnparsedPublicKey::new(&ring::signature::ED25519, pk_bytes);
            pk.verify(&payload, &sig_bytes)
                .map_err(|_| format!("Ed25519 signature verification failed for '{}'", item.id))?;
            Ok(if pubkey_opt.is_none() {
                TrustTier::SignedOfficial
            } else {
                TrustTier::SignedCommunity
            })
        }
    }
}

fn make_builtin_item(
    id: &str,
    name: &str,
    kind: RegistryItemKind,
    target_app: &str,
    version: &str,
    author: &str,
    description: &str,
    hardware_verified: bool,
    license: &str,
    payload_filename: &str,
    payload_content: &str,
) -> CommunityItem {
    CommunityItem {
        id: id.to_string(),
        name: name.to_string(),
        kind,
        target_app: target_app.to_string(),
        version: version.to_string(),
        author: author.to_string(),
        description: description.to_string(),
        hardware_verified,
        license: license.to_string(),
        payload_filename: payload_filename.to_string(),
        payload_content: payload_content.to_string(),
        sha256: sha256_hex(payload_content.as_bytes()),
        signature_ed25519: None,
        trust_tier: TrustTier::BuiltIn,
        signature_verified: false,
        installed: false,
        installed_path: None,
    }
}

/// Curated offline-ready catalog of community controller maps, presets, and suite themes.
pub fn default_community_catalog() -> Vec<CommunityItem> {
    vec![
        make_builtin_item(
            "denon-mc7000-community",
            "Denon DJ MC7000 (Community Map)",
            RegistryItemKind::ControllerMap,
            "decks",
            "1.0.0",
            "Combine / Mixxx Community",
            "From community mapping (Mixxx), not checked on hardware: Decks 1-2 play, cue, sync, PFL, key lock, loops, gain, 3-band EQ, filter, faders & crossfader.",
            false,
            "GPL-2.0-or-later",
            "denon-mc7000.combine-map.json",
            r#"{"controller":"Denon DJ MC7000","source":"community mapping (Mixxx)","hardware_verified":false,"decks":[1,2],"controls":["play","cue","sync","pfl","keylock","loop_halve","loop_double","gain","eq_3band","filter","fader","crossfader"]}"#,
        ),
        make_builtin_item(
            "reloop-beatmix4-mk2-community",
            "Reloop Beatmix 4 MK2 (Community Map)",
            RegistryItemKind::ControllerMap,
            "decks",
            "1.0.0",
            "Combine / Mixxx Community",
            "From community mapping (Mixxx), not checked on hardware: Decks 1-2 (wire channels 2-3) sync, cue/play, hot cue 1, loops, PFL, gain, 3-band EQ, faders & headphones.",
            false,
            "GPL-2.0-or-later",
            "reloop-beatmix4-mk2.combine-map.json",
            r#"{"controller":"Reloop Beatmix 4 MK2","source":"community mapping (Mixxx)","hardware_verified":false,"decks":[1,2],"controls":["sync","cue_play","cue","play","hotcue_1","loop_halve","loop_double","pfl","gain","eq_3band","fader","crossfader","master","headphone_mix"]}"#,
        ),
        make_builtin_item(
            "behringer-cmd-studio-4a-community",
            "Behringer CMD Studio 4a (Community Map)",
            RegistryItemKind::ControllerMap,
            "decks",
            "1.0.0",
            "Combine / Mixxx Community",
            "From community mapping (Mixxx), not checked on hardware: Decks A-B play, sync, key lock, load, PFL, gain, filter, 3-band EQ, pitch bend & crossfader.",
            false,
            "GPL-2.0-or-later",
            "behringer-cmd-studio-4a.combine-map.json",
            r#"{"controller":"Behringer CMD Studio 4a","source":"community mapping (Mixxx)","hardware_verified":false,"decks":["A","B"],"controls":["play","sync","keylock","load","pfl","gain","filter","eq_3band","fader","pitch_bend","crossfader","headphone_mix","headphone_vol"]}"#,
        ),
        make_builtin_item(
            "x1-mk1-stems-4deck-map",
            "NI Kontrol X1 MK1 — 4-Deck Stems Layer",
            RegistryItemKind::ControllerMap,
            "decks",
            "1.2.0",
            "Combine Team",
            "Dual-X1 4-deck transport + Vocal/Drums/Bass/Other stem mute layer.",
            true,
            "PROPRIETARY",
            "x1-mk1-stems-4deck.combine-map.json",
            r#"{"controller":"NI Kontrol X1 MK1","hardware_verified":true,"decks":["A","B","C","D"],"layers":["transport","stems_mute_4band","hotcues_1_4"]}"#,
        ),
        make_builtin_item(
            "foh-warm-club-master",
            "FOH Warm Club Master (-14 LUFS)",
            RegistryItemKind::Preset,
            "console",
            "1.1.0",
            "Combine Soundbooth",
            "ITU-R BS.1770-4 -14 LUFS integrated target, -1.0 dBTP True Peak limiter, subtle 35 Hz HPF and 2.5 kHz clarity shelf.",
            true,
            "MIT",
            "foh-warm-club-master.preset.json",
            r#"{"target_lufs":-14.0,"true_peak_ceiling_dbtp":-1.0,"hpf_hz":35.0,"eq_bands":[{"freq":110,"gain_db":1.2,"q":0.9},{"freq":2500,"gain_db":0.8,"q":1.1}]}"#,
        ),
        make_builtin_item(
            "synth-909-acid-kit",
            "909 Acid & Sub Groovebox Bank",
            RegistryItemKind::Preset,
            "synth",
            "1.0.0",
            "Combine Synth Lab",
            "16-pad punchy 909 drum + 2-op FM acid bass bank synced to Combine Link beat clock.",
            true,
            "MIT",
            "synth-909-acid-kit.bank.json",
            r#"{"bank":"909 Acid & Sub","bpm_sync":true,"pads":16,"fm_ratio":2.0,"acid_cutoff_hz":680.0,"resonance":0.74}"#,
        ),
        make_builtin_item(
            "theme-analog-amber",
            "Analog Console Amber Theme",
            RegistryItemKind::Theme,
            "package-manager",
            "1.0.0",
            "Combine Design",
            "Studio dark slate (#121214) with warm amber metering accents (#F59E0B).",
            true,
            "MIT",
            "analog-amber.theme.json",
            r##"{"name":"Analog Console Amber","bg_canvas":"#121214","bg_surface":"#1A1A1E","accent":"#F59E0B","play":"#22C55E","cue":"#38BDF8"}"##,
        ),
        make_builtin_item(
            "theme-club-high-contrast",
            "Booth High-Contrast OLED Theme",
            RegistryItemKind::Theme,
            "decks",
            "1.0.0",
            "Combine Design",
            "Pure black OLED background with high-contrast cue pills for dark clubs.",
            true,
            "MIT",
            "club-high-contrast.theme.json",
            r##"{"name":"Booth High-Contrast OLED","bg_canvas":"#000000","bg_surface":"#0A0A0C","accent":"#FBBF24","play":"#4ADE80","cue":"#38BDF8"}"##,
        ),
    ]
}

pub fn community_root_for(install_root: &Path) -> PathBuf {
    install_root.join("community")
}

pub fn default_community_registry_path() -> PathBuf {
    default_install_root().join("community").join("registry.json")
}

fn item_install_dir(install_root: &Path, item: &CommunityItem) -> PathBuf {
    community_root_for(install_root)
        .join(item.kind.slug())
        .join(&item.id)
}

/// Load built-in + custom local registry items, marking which ones are installed on disk
/// and ensuring trust tiers accurately reflect actual Ed25519 verification.
pub fn load_community_registry(registry_path: &Path, install_root: &Path) -> Vec<CommunityItem> {
    let mut items = default_community_catalog();
    let builtin_ids: std::collections::HashSet<String> =
        items.iter().map(|i| i.id.clone()).collect();
    if let Ok(raw) = fs::read_to_string(registry_path) {
        if let Ok(store) = serde_json::from_str::<CommunityRegistryStore>(&raw) {
            for custom in store.items {
                if let Some(existing) = items.iter_mut().find(|i| i.id == custom.id) {
                    *existing = custom;
                } else {
                    items.push(custom);
                }
            }
        }
    }

    for item in &mut items {
        let is_builtin = builtin_ids.contains(&item.id);
        let has_sig = item
            .signature_ed25519
            .as_deref()
            .map(str::trim)
            .is_some_and(|s| !s.is_empty());
        if has_sig && verify_community_item(item, None, true).is_ok() {
            item.trust_tier = TrustTier::SignedOfficial;
            item.signature_verified = true;
        } else {
            item.signature_verified = false;
            item.trust_tier = if is_builtin {
                TrustTier::BuiltIn
            } else {
                TrustTier::LocalUnverified
            };
        }

        let target = item_install_dir(install_root, item).join(&item.payload_filename);
        if target.is_file() {
            item.installed = true;
            item.installed_path = Some(target.to_string_lossy().to_string());
        } else {
            item.installed = false;
            item.installed_path = None;
        }
    }
    items
}

/// Install a catalog item into `<install_root>/community/<kind>/<id>/` after verifying SHA-256
/// and (optionally) Ed25519 signature.
pub fn install_community_item(
    item_id: &str,
    registry_path: &Path,
    install_root: &Path,
    pubkey_opt: Option<&[u8]>,
    require_signed: bool,
) -> Result<CommunityItem, String> {
    let items = load_community_registry(registry_path, install_root);
    let mut item = items
        .into_iter()
        .find(|i| i.id == item_id)
        .ok_or_else(|| format!("Community item '{item_id}' not found in registry"))?;

    let verified_tier = verify_community_item(&item, pubkey_opt, require_signed)?;
    let dir = item_install_dir(install_root, &item);
    fs::create_dir_all(&dir)
        .map_err(|e| format!("Failed creating community dir {}: {e}", dir.display()))?;

    let payload_path = dir.join(&item.payload_filename);
    let tmp_path = payload_path.with_extension("tmp");
    fs::write(&tmp_path, item.payload_content.as_bytes())
        .map_err(|e| format!("Failed writing community payload: {e}"))?;
    let _ = fs::remove_file(&payload_path);
    fs::rename(&tmp_path, &payload_path)
        .map_err(|e| format!("Failed placing community payload: {e}"))?;

    item.trust_tier = verified_tier;
    item.signature_verified = matches!(
        verified_tier,
        TrustTier::SignedOfficial | TrustTier::SignedCommunity
    );
    item.installed = true;
    item.installed_path = Some(payload_path.to_string_lossy().to_string());
    let meta_json = serde_json::to_string_pretty(&item)
        .map_err(|e| format!("Failed serializing metadata: {e}"))?;
    let _ = fs::write(dir.join("item.meta.json"), meta_json);

    Ok(item)
}

/// Remove an installed community item from `<install_root>/community/<kind>/<id>/`.
pub fn uninstall_community_item(
    item_id: &str,
    registry_path: &Path,
    install_root: &Path,
) -> Result<String, String> {
    let items = load_community_registry(registry_path, install_root);
    let item = items
        .into_iter()
        .find(|i| i.id == item_id)
        .ok_or_else(|| format!("Community item '{item_id}' not found"))?;
    let dir = item_install_dir(install_root, &item);
    if dir.exists() {
        fs::remove_dir_all(&dir)
            .map_err(|e| format!("Failed removing {}: {e}", dir.display()))?;
    }
    Ok(format!("Removed {} ({})", item.name, item.id))
}

/// Import a local preset, controller map, or theme file into the local registry and install it.
pub fn import_local_community_file(
    src_path: &Path,
    kind: RegistryItemKind,
    target_app: &str,
    custom_name: Option<&str>,
    registry_path: &Path,
    install_root: &Path,
) -> Result<CommunityItem, String> {
    if !src_path.is_file() {
        return Err(format!("Local file not found: {}", src_path.display()));
    }
    let payload_content = fs::read_to_string(src_path)
        .map_err(|e| format!("Failed reading {}: {e}", src_path.display()))?;
    let payload_filename = src_path
        .file_name()
        .and_then(|n| n.to_str())
        .filter(|n| is_safe_filename(n))
        .ok_or_else(|| "Invalid local community filename".to_string())?
        .to_string();

    let stem = src_path
        .file_stem()
        .and_then(|n| n.to_str())
        .unwrap_or("custom-item");
    let id: String = stem
        .to_ascii_lowercase()
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .collect::<String>()
        .trim_matches('-')
        .to_string();
    let id = if id.is_empty() {
        "local-custom-item".to_string()
    } else {
        format!("local-{id}")
    };

    let display_name = custom_name
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(stem)
        .to_string();

    let new_item = CommunityItem {
        id: id.clone(),
        name: display_name,
        kind,
        target_app: target_app.trim().to_string(),
        version: "1.0.0".to_string(),
        author: "Local User".to_string(),
        description: format!("Imported from local file {payload_filename}"),
        hardware_verified: false,
        license: "LOCAL".to_string(),
        payload_filename,
        sha256: sha256_hex(payload_content.as_bytes()),
        payload_content,
        signature_ed25519: None,
        trust_tier: TrustTier::LocalUnverified,
        signature_verified: false,
        installed: false,
        installed_path: None,
    };

    let mut store = if let Ok(raw) = fs::read_to_string(registry_path) {
        serde_json::from_str::<CommunityRegistryStore>(&raw).unwrap_or_default()
    } else {
        CommunityRegistryStore {
            schema_version: 1,
            items: Vec::new(),
        }
    };
    store.schema_version = 1;
    store.items.retain(|i| i.id != new_item.id);
    store.items.push(new_item);
    if let Some(parent) = registry_path.parent() {
        fs::create_dir_all(parent)
            .map_err(|e| format!("Failed creating registry dir: {e}"))?;
    }
    let json = serde_json::to_string_pretty(&store)
        .map_err(|e| format!("Failed serializing local registry: {e}"))?;
    fs::write(registry_path, json).map_err(|e| format!("Failed writing registry: {e}"))?;

    install_community_item(&id, registry_path, install_root, None, false)
}

/// Resolve the install root configured for Package Manager.
pub fn configured_install_root(raw_install_dir: &str) -> PathBuf {
    resolve_install_root(raw_install_dir)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::manifest::keygen_ed25519;

    #[test]
    fn signed_community_item_verifies_and_rejects_tampering() {
        let (pkcs8_hex, pub_hex) = keygen_ed25519().unwrap();
        let pub_bytes = decode_hex(&pub_hex).unwrap();

        let mut item = default_community_catalog()[0].clone();
        sign_community_item(&mut item, &pkcs8_hex, TrustTier::SignedCommunity).unwrap();

        assert_eq!(
            verify_community_item(&item, Some(&pub_bytes), true).unwrap(),
            TrustTier::SignedCommunity
        );

        let mut tampered = item.clone();
        tampered.payload_content.push_str(" ");
        assert!(verify_community_item(&tampered, Some(&pub_bytes), true).is_err());

        let mut unsigned = item;
        unsigned.signature_ed25519 = None;
        assert!(verify_community_item(&unsigned, Some(&pub_bytes), true).is_err());
        assert_eq!(
            verify_community_item(&unsigned, Some(&pub_bytes), false).unwrap(),
            TrustTier::LocalUnverified
        );
    }

    #[test]
    fn unsigned_builtin_catalog_never_claims_signed_official() {
        let root = std::env::temp_dir().join(format!("combine_pm_builtin_tier_test_{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).unwrap();
        let reg_path = root.join("community").join("registry.json");

        for item in default_community_catalog() {
            assert_eq!(item.signature_ed25519, None);
            assert_eq!(item.trust_tier, TrustTier::BuiltIn);
            assert!(!item.signature_verified);
            assert_eq!(
                verify_community_item(&item, None, false).unwrap(),
                TrustTier::BuiltIn
            );
            assert!(verify_community_item(&item, None, true).is_err());
        }

        // Forged registry.json claiming SignedOfficial without a valid Ed25519 signature must be downgraded.
        let mut forged = default_community_catalog()[0].clone();
        forged.id = "forged-local-map".to_string();
        forged.trust_tier = TrustTier::SignedOfficial;
        forged.signature_verified = true;
        forged.signature_ed25519 = None;
        fs::create_dir_all(reg_path.parent().unwrap()).unwrap();
        fs::write(
            &reg_path,
            serde_json::to_string_pretty(&CommunityRegistryStore {
                schema_version: 1,
                items: vec![forged],
            })
            .unwrap(),
        )
        .unwrap();

        let loaded = load_community_registry(&reg_path, &root);
        for item in &loaded {
            assert!(!item.signature_verified);
            assert_ne!(item.trust_tier, TrustTier::SignedOfficial);
        }
        let forged_loaded = loaded.iter().find(|i| i.id == "forged-local-map").unwrap();
        assert_eq!(forged_loaded.trust_tier, TrustTier::LocalUnverified);

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn local_import_install_and_uninstall_roundtrip() {
        let root = std::env::temp_dir().join(format!("combine_pm_reg_test_{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).unwrap();

        let reg_path = root.join("community").join("registry.json");
        let src_file = root.join("MyClubEQ.preset.json");
        fs::write(&src_file, r#"{"target_lufs":-12.5}"#).unwrap();

        let installed = import_local_community_file(
            &src_file,
            RegistryItemKind::Preset,
            "console",
            Some("My Club EQ"),
            &reg_path,
            &root,
        )
        .unwrap();
        assert!(installed.installed);
        assert_eq!(installed.trust_tier, TrustTier::LocalUnverified);
        assert!(Path::new(installed.installed_path.as_deref().unwrap()).is_file());

        let catalog = load_community_registry(&reg_path, &root);
        assert!(catalog.iter().any(|i| i.id == installed.id && i.installed));

        uninstall_community_item(&installed.id, &reg_path, &root).unwrap();
        let after = load_community_registry(&reg_path, &root);
        assert!(after.iter().any(|i| i.id == installed.id && !i.installed));

        let _ = fs::remove_dir_all(&root);
    }
}
