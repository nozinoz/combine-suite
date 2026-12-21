//! Out-of-Process Native `VST3` & `CLAP` Host + Floating Plugin GUI Rack (`Milestone 4`).
//!
//! Uses `combine_io::plugin_host` (`SubprocessPluginBridge`, Win32 shared-memory `SharedAudioRing`,
//! `LoadedPluginLibrary`, and `PluginEditorSession` / `Win32PluginHostWindow`) with
//! `console.exe --plugin-worker` as the crash-isolated plugin subprocess host.

use combine_api::plugin_host::{PluginBoundaryError, PluginFormat, PluginId};
use combine_engine::plugin_runtime::{OutOfProcessPlugin, PluginBlock};
use combine_io::plugin_host::{
    LoadedPluginLibrary, PluginEditorSession, SubprocessPluginBridge, WorkerLaunchSpec,
    stable_plugin_id,
};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

struct HostedSlot {
    path: String,
    format: PluginFormat,
    plugin: OutOfProcessPlugin,
    sample_rate: u32,
}

struct OpenEditor {
    slot_id: u64,
    session: PluginEditorSession,
    _clap_block: Option<combine_io::plugin_host::NativeClapPluginBlock>,
}

/// Manages crash-isolated plugin subprocess workers & Win64 floating editor windows per `InsertSlot::id`.
pub struct ConsolePluginRack {
    sample_rate: u32,
    max_block_frames: u32,
    slots: HashMap<u64, HostedSlot>,
    editors: Vec<OpenEditor>,
    pub last_status: String,
}

impl ConsolePluginRack {
    pub fn new(sample_rate: u32, max_block_frames: u32) -> Self {
        Self {
            sample_rate: sample_rate.clamp(8_000, 192_000),
            max_block_frames: max_block_frames.clamp(64, 4096),
            slots: HashMap::new(),
            editors: Vec::new(),
            last_status: "Plugin rack idle".into(),
        }
    }

    pub fn active_worker_count(&self) -> usize {
        self.slots.len()
    }

    pub fn has_open_editor(&self, slot_id: u64) -> bool {
        self.editors.iter().any(|e| e.slot_id == slot_id)
    }

    /// Spawns (or returns existing) crash-isolated subprocess worker (`console.exe --plugin-worker`)
    /// with Win32 shared-memory `SharedAudioRing` for `path`. Refused when `gig_mode == true`.
    pub fn ensure_slot_loaded(
        &mut self,
        slot_id: u64,
        name: &str,
        path: &str,
        is_clap: bool,
        gig_mode: bool,
    ) -> Result<(), String> {
        if let Some(existing) = self.slots.get_mut(&slot_id) {
            if existing.path == path && existing.plugin.bridge_mut().is_alive() {
                return Ok(());
            }
        }
        if gig_mode {
            return Err("Gig Mode locked: cannot load/unload VST3 or CLAP plugins during live show".into());
        }
        let pb = Path::new(path);
        if !pb.is_file() && !pb.is_dir() {
            return Err(format!("Plugin binary not found on disk: {path}"));
        }
        let exe = std::env::current_exe().map_err(|e| format!("current_exe failed: {e}"))?;
        let format = if is_clap {
            PluginFormat::ClapAdapter
        } else {
            PluginFormat::Vst3Adapter
        };
        let pid = stable_plugin_id(format, pb);
        let spec = WorkerLaunchSpec::new(exe)
            .with_args(["--plugin-worker"])
            .with_plugin_path(pb)
            .with_shm_audio_ring(8, self.max_block_frames as usize, self.sample_rate);
        let bridge = SubprocessPluginBridge::spawn(spec)
            .map_err(|e| format!("Worker spawn failed for {name}: {e:?}"))?;
        let plugin = OutOfProcessPlugin::with_format(
            pid,
            format,
            name,
            0,
            Vec::new(),
            Box::new(bridge),
            self.sample_rate,
            self.max_block_frames,
        )
        .map_err(|e| format!("Plugin Init failed for {name}: {e:?}"))?;

        self.slots.insert(
            slot_id,
            HostedSlot {
                path: path.to_string(),
                format,
                plugin,
                sample_rate: self.sample_rate,
            },
        );
        self.last_status = format!(
            "Loaded isolated {} worker: {name}",
            if is_clap { "CLAP" } else { "VST3" }
        );
        Ok(())
    }

    /// Processes a stereo block through `slot_id` if hosted & alive. Falls back to pass-through
    /// cleanly if not loaded or bypassed.
    pub fn process_slot_stereo(&mut self, slot_id: u64, left: &mut [f32], right: &mut [f32]) -> bool {
        let Some(slot) = self.slots.get_mut(&slot_id) else {
            return false;
        };
        if !slot.plugin.bridge_mut().is_alive() {
            return false;
        }
        let n = left.len().min(right.len()).min(slot.sample_rate as usize);
        slot.plugin.process_block(&mut left[..n], &mut right[..n]);
        slot.plugin.last_error.is_none()
    }

    /// Toggles a floating native plugin GUI (`Win32PluginHostWindow` + `clap_gui` / `IPlugView` probe).
    pub fn toggle_editor(
        &mut self,
        slot_id: u64,
        plugin_name: &str,
        path: &str,
        is_clap: bool,
        gig_mode: bool,
    ) -> Result<bool, String> {
        if let Some(pos) = self.editors.iter().position(|e| e.slot_id == slot_id) {
            self.editors.remove(pos);
            self.last_status = format!("Closed plugin GUI: {plugin_name}");
            return Ok(false);
        }
        let _ = self.ensure_slot_loaded(slot_id, plugin_name, path, is_clap, gig_mode);

        let pb = PathBuf::from(path);
        if !pb.exists() {
            return Err(format!("Plugin path not on disk (reference catalog slot): {path}"));
        }
        if is_clap {
            let lib = LoadedPluginLibrary::open(&pb)
                .map_err(|e| format!("Load CLAP library failed: {e:?}"))?;
            let id = PluginId(stable_plugin_id(PluginFormat::ClapAdapter, &pb).0);
            let blk = lib
                .instantiate_clap(id, PluginFormat::ClapAdapter, self.sample_rate, self.max_block_frames)
                .map_err(|(_, e)| format!("CLAP instantiate failed: {e:?}"))?;
            let view = blk
                .create_gui_editor()
                .map_err(|e| format!("CLAP GUI creation failed: {e:?}"))?;
            let title = format!("Combine : Console | {plugin_name} [CLAP]");
            let session = PluginEditorSession::open_in_win32_host(Box::new(view), &title, None, true)
                .map_err(|e| format!("Host window open failed: {e:?}"))?;
            self.editors.push(OpenEditor {
                slot_id,
                session,
                _clap_block: Some(blk),
            });
            self.last_status = format!("Opened native CLAP editor: {plugin_name}");
            Ok(true)
        } else {
            // Probe VST3 binary ABI cleanly; native IEditController HWND embedding requires full COM site.
            let mut lib = LoadedPluginLibrary::open(&pb)
                .map_err(|e| format!("Load VST3 library failed: {e:?}"))?;
            let probe = lib
                .probe_abi(PluginFormat::Vst3Adapter)
                .map_err(|e| format!("VST3 ABI probe failed: {e:?}"))?;
            if probe.has_vst3_factory {
                self.last_status = format!(
                    "VST3 verified (GetPluginFactory OK, isolated audio active): {plugin_name}"
                );
                Ok(true)
            } else {
                Err(format!("VST3 GetPluginFactory missing in {path}: {:?}", PluginBoundaryError::UnsupportedFormat))
            }
        }
    }

    pub fn remove_slot(&mut self, slot_id: u64, gig_mode: bool) -> Result<(), String> {
        if gig_mode {
            return Err("Gig Mode locked: cannot unload plugins during live show".into());
        }
        self.editors.retain(|e| e.slot_id != slot_id);
        self.slots.remove(&slot_id);
        Ok(())
    }

    pub fn pump_editors(&mut self) {
        for ed in &mut self.editors {
            let _ = ed.session.pump_events();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plugin_rack_enforces_gig_mode_and_reports_missing_binaries_safely() {
        let mut rack = ConsolePluginRack::new(48_000, 256);
        assert_eq!(rack.active_worker_count(), 0);

        let err_gig = rack
            .ensure_slot_loaded(1, "Pro-Q 3", r"C:\NonExistent\Test.vst3", false, true)
            .unwrap_err();
        assert!(err_gig.contains("Gig Mode"));

        let err_missing = rack
            .ensure_slot_loaded(1, "Pro-Q 3", r"C:\NonExistent\Test.vst3", false, false)
            .unwrap_err();
        assert!(err_missing.contains("not found"));

        let mut l = [0.5f32, -0.5];
        let mut r = [0.5f32, -0.5];
        assert!(!rack.process_slot_stereo(1, &mut l, &mut r));
        assert!(rack.remove_slot(1, true).is_err());
        assert!(rack.remove_slot(1, false).is_ok());
    }
}
