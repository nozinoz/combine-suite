//! External CLAP / DevKit / out-of-process VST3 plugin insert slot configuration & discovery.

use std::path::{Path, PathBuf};

use combine_api::plugin_host::{
    ParameterId, ParameterValue, PluginFormat, PluginId,
};
use combine_engine::plugin_runtime::{
    ClapFilterBlock, ClapGainBlock, PluginBlock, PluginCatalogEntry, PluginHost,
};

#[derive(Debug, Clone, PartialEq)]
pub struct PluginSlotSummary {
    pub slot_idx: usize,
    pub plugin_id: u64,
    pub name: String,
    pub format: PluginFormat,
    pub latency_samples: u32,
    pub bypassed: bool,
}

/// Build the pre-allocated zero-alloc master/deck insert [`PluginHost`] with 2 default slots.
pub fn build_default_insert_host(sample_rate: u32, max_block_frames: u32) -> PluginHost {
    let mut host = PluginHost::new(sample_rate.max(8_000), max_block_frames.max(64));

    let gain_id = PluginId(0x434C_4150_0001);
    let gain = ClapGainBlock::new(gain_id, "CLAP Master Trim");
    let _ = host.registry.register(PluginCatalogEntry {
        descriptor: gain.descriptor(),
        name: "CLAP Master Trim".to_string(),
        vendor: "Combine".to_string(),
        version: env!("CARGO_PKG_VERSION").to_string(),
        parameters: gain.parameter_specs().to_vec(),
    });
    host.insert_block(Box::new(gain));

    let filter_id = PluginId(0x434C_4150_0002);
    let filter = ClapFilterBlock::new(filter_id, PluginFormat::DevKit, "DevKit Tilt Shaper", 0);
    let _ = host.registry.register(PluginCatalogEntry {
        descriptor: filter.descriptor(),
        name: "DevKit Tilt Shaper".to_string(),
        vendor: "Combine".to_string(),
        version: env!("CARGO_PKG_VERSION").to_string(),
        parameters: filter.parameter_specs().to_vec(),
    });
    host.insert_block(Box::new(filter));
    host
}

/// Discovered native external `.vst3` / `.clap` bundle entry on disk (scanned off audio thread).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiscoveredPluginBundle {
    pub name: String,
    pub path: PathBuf,
    pub format: PluginFormat,
}

/// UI-thread plugin rack controller holding catalog discovery, bypass flags, and queued parameter automation.
pub struct PluginInsertRack {
    pub host: PluginHost,
    pub chain_enabled: bool,
    pub discovered: Vec<DiscoveredPluginBundle>,
    pub scan_dirs: Vec<PathBuf>,
}

impl PluginInsertRack {
    pub fn new(sample_rate: u32, max_block_frames: u32) -> Self {
        let host = build_default_insert_host(sample_rate, max_block_frames);
        let scan_dirs = default_plugin_dirs();
        Self {
            host,
            chain_enabled: false,
            discovered: Vec::new(),
            scan_dirs,
        }
    }

    /// Scan known `.vst3` / `.clap` bundle directories synchronously on the UI/worker thread (never audio thread).
    pub fn scan_directories(&mut self) -> usize {
        self.discovered.clear();
        for dir in &self.scan_dirs {
            scan_dir_into(dir, &mut self.discovered);
        }
        self.discovered.len()
    }

    pub fn scan_custom_dir(&mut self, dir: &Path) -> usize {
        let before = self.discovered.len();
        scan_dir_into(dir, &mut self.discovered);
        self.discovered.len().saturating_sub(before)
    }

    pub fn summaries(&self) -> Vec<PluginSlotSummary> {
        let mut out = Vec::new();
        let mut idx = 0usize;
        while let Some(slot) = self.host.get_slot(idx) {
            let desc = slot.block.descriptor();
            out.push(PluginSlotSummary {
                slot_idx: idx,
                plugin_id: desc.id.0,
                name: slot.block.name().to_string(),
                format: desc.format,
                latency_samples: desc.latency_samples,
                bypassed: slot.bypassed,
            });
            idx += 1;
        }
        out
    }

    pub fn set_slot_bypass(&mut self, slot_idx: usize, bypassed: bool) -> bool {
        self.host.set_bypass(slot_idx, bypassed).is_ok()
    }

    pub fn queue_slot_param(&mut self, slot_idx: usize, param_id: u32, value: f32) -> bool {
        let Some(slot) = self.host.get_slot(slot_idx) else {
            return false;
        };
        let pid = slot.block.descriptor().id;
        self.host
            .queue_parameter(pid, ParameterId(param_id), ParameterValue(value), 64)
            .is_ok()
    }
}

fn default_plugin_dirs() -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    if let Ok(cf) = std::env::var("CommonProgramFiles") {
        dirs.push(PathBuf::from(&cf).join("VST3"));
        dirs.push(PathBuf::from(&cf).join("CLAP"));
    }
    if let Ok(la) = std::env::var("LOCALAPPDATA") {
        dirs.push(PathBuf::from(&la).join("Programs").join("Common").join("CLAP"));
    }
    dirs
}

fn scan_dir_into(dir: &Path, out: &mut Vec<DiscoveredPluginBundle>) {
    let Ok(rd) = std::fs::read_dir(dir) else {
        return;
    };
    for ent in rd.flatten() {
        let p = ent.path();
        let Some(ext) = p.extension().and_then(|e| e.to_str()) else {
            continue;
        };
        let fmt = if ext.eq_ignore_ascii_case("vst3") {
            Some(PluginFormat::Vst3Adapter)
        } else if ext.eq_ignore_ascii_case("clap") {
            Some(PluginFormat::Clap)
        } else {
            None
        };
        if let Some(format) = fmt {
            let name = p
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("plugin")
                .to_string();
            out.push(DiscoveredPluginBundle { name, path: p, format });
        }
    }
}
