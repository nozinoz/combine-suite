//! External CLAP / VST3 / DevKit out-of-process plugin insert slot hosting, lock-free RT ring audio,
//! directory discovery, and native Win64 HWND editor lifecycle (`combine_io::plugin_host`).

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use combine_api::plugin_host::{
    ParameterId, ParameterValue, PluginBoundaryError, PluginDescriptor, PluginFormat, PluginId,
};
use combine_engine::plugin_runtime::{
    ClapFilterBlock, ClapGainBlock, ParameterSpec, PluginBlock, PluginCatalogEntry, PluginHost,
    Vst3BridgeTransport,
};
use combine_io::plugin_host::{
    DiscoveredPlugin, EditorLifecycleState, EditorSize, LoadedPluginLibrary,
    LockFreePluginRingStream, NativeClapPluginBlock, NativeWindowHandle, PluginEditorSession,
    PluginEditorView, PluginScanConfig, RingStreamMetrics, SubprocessPluginBridge, WorkerLaunchSpec,
    scan_plugin_directories, stable_plugin_id,
};

/// Insert chain target: Master bus or one of Decks `A..H` (`0..8`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum PluginTarget {
    Master,
    Deck(usize),
}

impl PluginTarget {
    pub fn label(self) -> String {
        match self {
            Self::Master => "MASTER".to_string(),
            Self::Deck(d) => format!("DECK {}", (b'A' + (d as u8).min(7)) as char),
        }
    }
}

/// Lock-free UI -> Audio-thread plugin rack mutation command.
pub enum PluginSlotOp {
    Attach {
        target: PluginTarget,
        block: Box<dyn PluginBlock>,
    },
    Detach {
        target: PluginTarget,
        slot_idx: usize,
    },
    SetBypass {
        target: PluginTarget,
        slot_idx: usize,
        bypassed: bool,
    },
    QueueParam {
        target: PluginTarget,
        plugin_id: PluginId,
        param_id: ParameterId,
        value: ParameterValue,
        ramp_samples: u32,
    },
}

/// Zero-allocation RT audio-thread `PluginBlock` backed by [`LockFreePluginRingStream`].
///
/// Audio callbacks submit and pull stereo blocks over lock-free SPSC rings without touching
/// IPC sockets or shared-memory synchronization on the audio thread; if the worker subprocess
/// is priming or crashes, `process_block` safely bypasses.
pub struct RingStreamPluginBlock {
    descriptor: PluginDescriptor,
    name: String,
    specs: Vec<ParameterSpec>,
    stream: LockFreePluginRingStream,
    cached_params: [f32; 32],
}

impl RingStreamPluginBlock {
    pub fn new(
        descriptor: PluginDescriptor,
        name: impl Into<String>,
        specs: Vec<ParameterSpec>,
        stream: LockFreePluginRingStream,
    ) -> Self {
        let mut cached_params = [0.0f32; 32];
        for s in &specs {
            if (s.id.0 as usize) < cached_params.len() {
                cached_params[s.id.0 as usize] = s.default.0;
            }
        }
        Self {
            descriptor,
            name: name.into(),
            specs,
            stream,
            cached_params,
        }
    }

    pub fn metrics(&self) -> RingStreamMetrics {
        self.stream.metrics()
    }
}

impl PluginBlock for RingStreamPluginBlock {
    fn descriptor(&self) -> PluginDescriptor {
        self.descriptor
    }

    fn name(&self) -> &str {
        &self.name
    }

    fn parameter_specs(&self) -> &[ParameterSpec] {
        &self.specs
    }

    fn set_parameter(
        &mut self,
        id: ParameterId,
        value: ParameterValue,
    ) -> Result<(), PluginBoundaryError> {
        if !value.0.is_finite() {
            return Err(PluginBoundaryError::InvalidParameter);
        }
        let clamped = ParameterValue(value.0.clamp(0.0, 1.0));
        if (id.0 as usize) < self.cached_params.len() {
            self.cached_params[id.0 as usize] = clamped.0;
        }
        if self.stream.queue_parameter(id, clamped) {
            Ok(())
        } else {
            Err(PluginBoundaryError::InvalidParameter)
        }
    }

    fn get_parameter(&self, id: ParameterId) -> Result<ParameterValue, PluginBoundaryError> {
        if let Some(&v) = self.cached_params.get(id.0 as usize) {
            Ok(ParameterValue(v))
        } else {
            Err(PluginBoundaryError::NotFound)
        }
    }

    fn process_block(&mut self, left: &mut [f32], right: &mut [f32]) {
        let _ = self.stream.process_rt_block(left, right);
    }

    fn reset(&mut self) {
        let _ = self.stream.queue_reset();
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct PluginSlotSummary {
    pub slot_idx: usize,
    pub plugin_id: u64,
    pub name: String,
    pub format: PluginFormat,
    pub latency_samples: u32,
    pub bypassed: bool,
    pub bundle_path: Option<PathBuf>,
    pub editor_open: bool,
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

/// Active native Win64 HWND editor window paired with its plugin editor view.
///
/// Field drop order is strictly `session` BEFORE `_clap_block` so `clap_gui.destroy()` runs
/// before `NativeClapPluginBlock` tears down the plugin instance.
pub struct ActivePluginEditor {
    pub target: PluginTarget,
    pub slot_idx: usize,
    pub title: String,
    pub session: PluginEditorSession,
    _clap_block: Option<NativeClapPluginBlock>,
}

/// UI-thread plugin rack controller holding catalog discovery, bypass flags, queued parameter
/// automation, lock-free RT attach/detach rings, and native Win64 HWND plugin editors.
pub struct PluginInsertRack {
    pub host: PluginHost,
    pub chain_enabled: bool,
    pub discovered: Vec<DiscoveredPluginBundle>,
    pub discovered_plugins: Vec<DiscoveredPlugin>,
    pub scan_dirs: Vec<PathBuf>,
    pub selected_target: PluginTarget,
    pub sample_rate: u32,
    pub max_block_frames: u32,
    pub last_error: Option<String>,
    target_slots: BTreeMap<PluginTarget, Vec<PluginSlotSummary>>,
    op_tx: Option<rtrb::Producer<PluginSlotOp>>,
    trash_rx: Option<rtrb::Consumer<Box<dyn PluginBlock>>>,
    editors: Vec<ActivePluginEditor>,
}

impl PluginInsertRack {
    pub fn new(sample_rate: u32, max_block_frames: u32) -> Self {
        let sr = sample_rate.max(8_000);
        let max_f = max_block_frames.max(64);
        let host = build_default_insert_host(sr, max_f);
        let scan_dirs = default_plugin_dirs();
        let master_defaults: Vec<PluginSlotSummary> = (0..)
            .map_while(|idx| host.get_slot(idx).map(|s| (idx, s)))
            .map(|(idx, s)| {
                let d = s.block.descriptor();
                PluginSlotSummary {
                    slot_idx: idx,
                    plugin_id: d.id.0,
                    name: s.block.name().to_string(),
                    format: d.format,
                    latency_samples: d.latency_samples,
                    bypassed: s.bypassed,
                    bundle_path: None,
                    editor_open: false,
                }
            })
            .collect();
        let mut target_slots = BTreeMap::new();
        target_slots.insert(PluginTarget::Master, master_defaults);
        Self {
            host,
            chain_enabled: false,
            discovered: Vec::new(),
            discovered_plugins: Vec::new(),
            scan_dirs,
            selected_target: PluginTarget::Master,
            sample_rate: sr,
            max_block_frames: max_f,
            last_error: None,
            target_slots,
            op_tx: None,
            trash_rx: None,
            editors: Vec::new(),
        }
    }

    /// Connect the UI rack to the audio thread's lock-free `rtrb` plugin op & trash rings.
    pub fn attach_rt_channels(
        &mut self,
        endpoints: (rtrb::Producer<PluginSlotOp>, rtrb::Consumer<Box<dyn PluginBlock>>),
    ) {
        self.op_tx = Some(endpoints.0);
        self.trash_rx = Some(endpoints.1);
    }

    /// Drop any retired `PluginBlock` instances returned from the audio thread safely off-RT.
    pub fn drain_trash(&mut self) -> usize {
        let Some(ref mut rx) = self.trash_rx else {
            return 0;
        };
        let mut count = 0usize;
        while let Ok(blk) = rx.pop() {
            drop(blk);
            count += 1;
        }
        count
    }

    /// Scan known `.vst3` / `.clap` bundle directories synchronously on the UI/worker thread (never audio thread).
    pub fn scan_directories(&mut self) -> usize {
        self.discovered.clear();
        self.discovered_plugins.clear();
        let mut cfg = PluginScanConfig::windows_defaults();
        for dir in &self.scan_dirs {
            if !cfg.vst3_dirs.contains(dir) {
                cfg.vst3_dirs.push(dir.clone());
            }
            if !cfg.clap_dirs.contains(dir) {
                cfg.clap_dirs.push(dir.clone());
            }
        }
        let report = scan_plugin_directories(&cfg);
        report.register_into(&mut self.host.registry);
        for p in report.plugins {
            if p.blacklisted {
                continue;
            }
            let fmt = match p.format {
                PluginFormat::ClapAdapter => PluginFormat::Clap,
                other => other,
            };
            self.discovered.push(DiscoveredPluginBundle {
                name: p.name.clone(),
                path: p.binary_path.clone(),
                format: fmt,
            });
            self.discovered_plugins.push(p);
        }
        for dir in &self.scan_dirs {
            scan_dir_into(dir, &mut self.discovered);
        }
        self.discovered.len()
    }

    pub fn scan_custom_dir(&mut self, dir: &Path) -> usize {
        let before = self.discovered.len();
        let cfg = PluginScanConfig::custom_only(vec![dir.to_path_buf()], vec![dir.to_path_buf()]);
        let report = scan_plugin_directories(&cfg);
        report.register_into(&mut self.host.registry);
        for p in report.plugins {
            if p.blacklisted {
                continue;
            }
            let fmt = match p.format {
                PluginFormat::ClapAdapter => PluginFormat::Clap,
                other => other,
            };
            if !self.discovered.iter().any(|d| d.path == p.binary_path) {
                self.discovered.push(DiscoveredPluginBundle {
                    name: p.name.clone(),
                    path: p.binary_path.clone(),
                    format: fmt,
                });
            }
            if !self
                .discovered_plugins
                .iter()
                .any(|d| d.binary_path == p.binary_path)
            {
                self.discovered_plugins.push(p);
            }
        }
        // Fallback for flat bundle entries / test stubs without full x64 PE headers.
        scan_dir_into(dir, &mut self.discovered);
        self.discovered.len().saturating_sub(before)
    }

    pub fn summaries(&self) -> Vec<PluginSlotSummary> {
        self.target_summaries(PluginTarget::Master)
    }

    pub fn target_summaries(&self, target: PluginTarget) -> Vec<PluginSlotSummary> {
        if let Some(list) = self.target_slots.get(&target) {
            list.iter()
                .enumerate()
                .map(|(idx, s)| {
                    let mut item = s.clone();
                    item.slot_idx = idx;
                    item.editor_open = self.has_open_editor(target, idx);
                    item
                })
                .collect()
        } else if target == PluginTarget::Master {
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
                    bundle_path: None,
                    editor_open: self.has_open_editor(target, idx),
                });
                idx += 1;
            }
            out
        } else {
            Vec::new()
        }
    }

    pub fn set_slot_bypass(&mut self, slot_idx: usize, bypassed: bool) -> bool {
        self.set_target_slot_bypass(PluginTarget::Master, slot_idx, bypassed)
    }

    pub fn set_target_slot_bypass(
        &mut self,
        target: PluginTarget,
        slot_idx: usize,
        bypassed: bool,
    ) -> bool {
        let mut ok = false;
        if target == PluginTarget::Master {
            ok = self.host.set_bypass(slot_idx, bypassed).is_ok();
        }
        if let Some(list) = self.target_slots.get_mut(&target)
            && let Some(s) = list.get_mut(slot_idx)
        {
            s.bypassed = bypassed;
            ok = true;
        }
        if ok && let Some(ref mut tx) = self.op_tx {
            let _ = tx.push(PluginSlotOp::SetBypass {
                target,
                slot_idx,
                bypassed,
            });
        }
        ok
    }

    pub fn queue_slot_param(&mut self, slot_idx: usize, param_id: u32, value: f32) -> bool {
        self.queue_target_slot_param(PluginTarget::Master, slot_idx, param_id, value)
    }

    pub fn queue_target_slot_param(
        &mut self,
        target: PluginTarget,
        slot_idx: usize,
        param_id: u32,
        value: f32,
    ) -> bool {
        let pid = self
            .target_slots
            .get(&target)
            .and_then(|l| l.get(slot_idx))
            .map(|s| PluginId(s.plugin_id))
            .or_else(|| {
                if target == PluginTarget::Master {
                    self.host.get_slot(slot_idx).map(|s| s.block.descriptor().id)
                } else {
                    None
                }
            });
        let Some(pid) = pid else {
            return false;
        };
        let mut ok = if target == PluginTarget::Master {
            self.host
                .queue_parameter(pid, ParameterId(param_id), ParameterValue(value), 64)
                .is_ok()
        } else {
            true
        };
        if let Some(ref mut tx) = self.op_tx {
            let _ = tx.push(PluginSlotOp::QueueParam {
                target,
                plugin_id: pid,
                param_id: ParameterId(param_id),
                value: ParameterValue(value),
                ramp_samples: 64,
            });
            ok = true;
        }
        ok
    }

    /// Mount an already-initialized [`Vst3BridgeTransport`] (such as [`SubprocessPluginBridge`])
    /// onto `target` via a background [`LockFreePluginRingStream`].
    #[allow(clippy::too_many_arguments)]
    pub fn attach_transport_slot(
        &mut self,
        target: PluginTarget,
        plugin_id: PluginId,
        format: PluginFormat,
        name: impl Into<String>,
        bundle_path: Option<PathBuf>,
        specs: Vec<ParameterSpec>,
        transport: Box<dyn Vst3BridgeTransport>,
    ) -> Result<PluginSlotSummary, PluginBoundaryError> {
        let name = name.into();
        let desc = PluginDescriptor {
            id: plugin_id,
            format,
            latency_samples: 0,
            in_process: false,
        };
        let stream = LockFreePluginRingStream::start(transport, 8, self.max_block_frames as usize);
        let block = Box::new(RingStreamPluginBlock::new(desc, name.clone(), specs.clone(), stream));
        let _ = self.host.registry.register(PluginCatalogEntry {
            descriptor: desc,
            name: name.clone(),
            vendor: "External".to_string(),
            version: "1.0".to_string(),
            parameters: specs,
        });

        let slots = self.target_slots.entry(target).or_default();
        let slot_idx = slots.len();
        let summary = PluginSlotSummary {
            slot_idx,
            plugin_id: plugin_id.0,
            name,
            format,
            latency_samples: 0,
            bypassed: false,
            bundle_path,
            editor_open: false,
        };
        slots.push(summary.clone());

        if let Some(ref mut tx) = self.op_tx {
            if tx.push(PluginSlotOp::Attach { target, block }).is_err() {
                slots.pop();
                return Err(PluginBoundaryError::LoadFailed);
            }
        } else if target == PluginTarget::Master {
            self.host.insert_block(block);
        }
        self.chain_enabled = true;
        self.last_error = None;
        Ok(summary)
    }

    /// Spawn a crash-isolated [`SubprocessPluginBridge`] (with Win32 SHM audio ring) for `bundle`
    /// and attach it to `target` behind a lock-free [`LockFreePluginRingStream`].
    pub fn attach_bundle_with_worker(
        &mut self,
        target: PluginTarget,
        bundle: &DiscoveredPluginBundle,
        worker_exe: &Path,
        worker_args: &[&str],
    ) -> Result<PluginSlotSummary, PluginBoundaryError> {
        let id = stable_plugin_id(bundle.format, &bundle.path);
        let spec = WorkerLaunchSpec::new(worker_exe)
            .with_args(worker_args.iter().copied())
            .with_plugin_path(&bundle.path)
            .with_shm_audio_ring(8, self.max_block_frames as usize, self.sample_rate);
        let mut bridge = SubprocessPluginBridge::spawn(spec)?;
        let desc = PluginDescriptor {
            id,
            format: bundle.format,
            latency_samples: 0,
            in_process: false,
        };
        bridge.send_init(desc, self.sample_rate, self.max_block_frames)?;
        self.attach_transport_slot(
            target,
            id,
            bundle.format,
            bundle.name.clone(),
            Some(bundle.path.clone()),
            Vec::new(),
            Box::new(bridge),
        )
    }

    /// Attach discovered bundle index `bundle_idx` onto `target` using the current DECKS
    /// binary in `--plugin-worker` mode.
    pub fn attach_discovered_to_slot(
        &mut self,
        target: PluginTarget,
        bundle_idx: usize,
    ) -> Result<PluginSlotSummary, PluginBoundaryError> {
        let Some(bundle) = self.discovered.get(bundle_idx).cloned() else {
            return Err(PluginBoundaryError::NotFound);
        };
        let exe = std::env::current_exe().map_err(|_| PluginBoundaryError::LoadFailed)?;
        let res = self.attach_bundle_with_worker(target, &bundle, &exe, &["--plugin-worker"]);
        if let Err(ref e) = res {
            self.last_error = Some(format!("Attach {} failed: {e:?}", bundle.name));
        }
        res
    }

    /// Detach a slot from `target` (closing any open native editor window first).
    pub fn detach_slot(&mut self, target: PluginTarget, slot_idx: usize) -> bool {
        self.close_editor(target, slot_idx);
        // Shift editor indices above `slot_idx` on the same target.
        for ed in &mut self.editors {
            if ed.target == target && ed.slot_idx > slot_idx {
                ed.slot_idx -= 1;
            }
        }
        let removed = if let Some(list) = self.target_slots.get_mut(&target)
            && slot_idx < list.len()
        {
            list.remove(slot_idx);
            true
        } else {
            false
        };
        if target == PluginTarget::Master {
            let _ = self.host.remove_slot(slot_idx);
        }
        if removed && let Some(ref mut tx) = self.op_tx {
            let _ = tx.push(PluginSlotOp::Detach { target, slot_idx });
        }
        removed
    }

    pub fn has_open_editor(&self, target: PluginTarget, slot_idx: usize) -> bool {
        self.editors
            .iter()
            .any(|e| e.target == target && e.slot_idx == slot_idx)
    }

    pub fn open_editor_count(&self) -> usize {
        self.editors.len()
    }

    /// Open a native Win64 HWND editor window for an attached CLAP/VST3 slot on the UI thread.
    pub fn open_editor_for_slot(
        &mut self,
        target: PluginTarget,
        slot_idx: usize,
        outer_parent: Option<NativeWindowHandle>,
        visible: bool,
    ) -> Result<EditorSize, PluginBoundaryError> {
        if let Some(existing) = self
            .editors
            .iter()
            .position(|e| e.target == target && e.slot_idx == slot_idx)
        {
            let _ = self.editors[existing].session.set_visible(visible);
            return self.editors[existing].session.view().get_size();
        }
        let Some(summary) = self
            .target_slots
            .get(&target)
            .and_then(|l| l.get(slot_idx))
            .cloned()
        else {
            return Err(PluginBoundaryError::NotFound);
        };
        let Some(path) = summary.bundle_path.as_ref() else {
            return Err(PluginBoundaryError::UnsupportedFormat);
        };
        if !path.is_file() {
            return Err(PluginBoundaryError::NotFound);
        }

        match summary.format {
            PluginFormat::Clap | PluginFormat::ClapAdapter => {
                let lib = LoadedPluginLibrary::open(path)?;
                let blk = lib
                    .instantiate_clap(
                        PluginId(summary.plugin_id),
                        summary.format,
                        self.sample_rate,
                        self.max_block_frames,
                    )
                    .map_err(|(_lib, e)| e)?;
                let view = blk.create_gui_editor()?;
                let title = format!("DECKS | {} - {}", target.label(), summary.name);
                let session = PluginEditorSession::open_in_win32_host(
                    Box::new(view),
                    &title,
                    outer_parent,
                    visible,
                )?;
                let size = match session.state() {
                    EditorLifecycleState::Attached { size, .. } => size,
                    _ => session.view().get_size()?,
                };
                self.editors.push(ActivePluginEditor {
                    target,
                    slot_idx,
                    title,
                    session,
                    _clap_block: Some(blk),
                });
                Ok(size)
            }
            PluginFormat::Vst3Adapter => {
                // Verify the VST3 binary exports GetPluginFactory; full VST3 COM IEditController
                // instantiation requires a component host instance.
                let mut lib = LoadedPluginLibrary::open(path)?;
                let probe = lib.probe_abi(PluginFormat::Vst3Adapter)?;
                if !probe.has_vst3_factory {
                    return Err(PluginBoundaryError::UnsupportedFormat);
                }
                Err(PluginBoundaryError::UnsupportedFormat)
            }
            PluginFormat::DevKit => Err(PluginBoundaryError::UnsupportedFormat),
        }
    }

    /// Open a Win64 [`PluginEditorSession`] with a caller-supplied [`PluginEditorView`]
    /// (supporting `Vst3PlugViewEditor`, `ClapGuiEditorView`, or `MockPluginEditorView`).
    pub fn open_editor_with_view(
        &mut self,
        target: PluginTarget,
        slot_idx: usize,
        title: impl Into<String>,
        view: Box<dyn PluginEditorView>,
        outer_parent: Option<NativeWindowHandle>,
        visible: bool,
    ) -> Result<EditorSize, PluginBoundaryError> {
        self.close_editor(target, slot_idx);
        let title = title.into();
        let session =
            PluginEditorSession::open_in_win32_host(view, &title, outer_parent, visible)?;
        let size = match session.state() {
            EditorLifecycleState::Attached { size, .. } => size,
            _ => session.view().get_size()?,
        };
        self.editors.push(ActivePluginEditor {
            target,
            slot_idx,
            title,
            session,
            _clap_block: None,
        });
        Ok(size)
    }

    pub fn resize_editor(
        &mut self,
        target: PluginTarget,
        slot_idx: usize,
        desired: EditorSize,
    ) -> Result<EditorSize, PluginBoundaryError> {
        let Some(ed) = self
            .editors
            .iter_mut()
            .find(|e| e.target == target && e.slot_idx == slot_idx)
        else {
            return Err(PluginBoundaryError::NotFound);
        };
        ed.session.resize(desired)
    }

    pub fn editor_client_size(&self, target: PluginTarget, slot_idx: usize) -> Option<EditorSize> {
        let ed = self
            .editors
            .iter()
            .find(|e| e.target == target && e.slot_idx == slot_idx)?;
        ed.session.host_window().and_then(|w| w.client_size())
    }

    pub fn close_editor(&mut self, target: PluginTarget, slot_idx: usize) -> bool {
        if let Some(pos) = self
            .editors
            .iter()
            .position(|e| e.target == target && e.slot_idx == slot_idx)
        {
            let mut ed = self.editors.remove(pos);
            let _ = ed.session.close();
            drop(ed);
            true
        } else {
            false
        }
    }

    /// Pump native Win64 HWND messages and resize requests on the UI thread every frame.
    pub fn pump_editors(&mut self) {
        self.drain_trash();
        let mut idx = 0usize;
        while idx < self.editors.len() {
            let _ = self.editors[idx].session.pump_events();
            let closed = self.editors[idx].session.state() == EditorLifecycleState::Closed
                || self.editors[idx]
                    .session
                    .host_window()
                    .is_some_and(|w| !w.is_valid());
            if closed {
                let mut ed = self.editors.remove(idx);
                let _ = ed.session.close();
            } else {
                idx += 1;
            }
        }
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
        if let Some(format) = fmt
            && !out.iter().any(|existing| existing.path == p)
        {
            let name = p
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("plugin")
                .to_string();
            out.push(DiscoveredPluginBundle { name, path: p, format });
        }
    }
}
