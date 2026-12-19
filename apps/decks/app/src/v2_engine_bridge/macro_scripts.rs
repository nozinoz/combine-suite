//! Hot-reloadable deterministic controller macro scripting runtime.
//!
//! Defines a clean [`MacroScriptRuntime`] trait aligned with `combine-engine::script_vm`
//! alongside a safe, fuel-bounded [`LocalMacroScriptEngine`] that watches `scripts/*.cscript`
//! files and dispatches validated [`ScriptCommand`] hooks onto the DECKS command bus.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

const MAX_SCRIPT_STEPS_PER_DISPATCH: usize = 64;

/// Safe, bounded controller macro actions emitted onto DECKS's command bus.
#[derive(Debug, Clone, PartialEq)]
pub enum ScriptCommand {
    PlayToggle { deck: usize },
    SetDeckVolume { deck: usize, value: f32 },
    SetCrossfader { value: f32 },
    TriggerDrumFill { on: bool },
    SetDrumFillDensity { density: f32 },
    TriggerBuildup,
    ToggleEhBank { on: bool },
    SetEhSlotActive { slot: usize, active: bool },
    TriggerEhQuantized { slot: usize, grid: super::clock_quant::QuantGrid },
    TogglePerfRecord,
    StatusMessage { text: String },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScriptMetadata {
    pub path: PathBuf,
    pub name: String,
    pub rule_count: usize,
}

/// Clean trait boundary so upstream `combine-engine::script_vm` plugs in cleanly alongside local hooks.
pub trait MacroScriptRuntime {
    fn reload_dir(&mut self, dir: &Path) -> Result<usize, String>;
    fn poll_hot_reload(&mut self) -> Result<usize, String>;
    fn dispatch_trigger(&mut self, trigger: &str, value: f32) -> Vec<ScriptCommand>;
    fn loaded_scripts(&self) -> Vec<ScriptMetadata>;
}

#[derive(Debug, Clone)]
struct ScriptFileCache {
    mtime: SystemTime,
    meta: ScriptMetadata,
    rules: HashMap<String, Vec<ScriptActionTemplate>>,
}

#[derive(Debug, Clone)]
enum ScriptActionTemplate {
    PlayToggle(usize),
    SetDeckVolume(usize, Option<f32>),
    SetCrossfader(Option<f32>),
    TriggerDrumFill(bool),
    SetDrumFillDensity(Option<f32>),
    TriggerBuildup,
    ToggleEhBank(bool),
    SetEhSlotActive(usize, bool),
    TriggerEhQuantized(usize, super::clock_quant::QuantGrid),
    TogglePerfRecord,
    StatusMessage(String),
}

/// Safe hot-reloadable `.cscript` macro runtime watching a local directory.
pub struct LocalMacroScriptEngine {
    dir: Option<PathBuf>,
    scripts: HashMap<PathBuf, ScriptFileCache>,
    pub last_error: Option<String>,
    pub last_reload_count: usize,
}

impl Default for LocalMacroScriptEngine {
    fn default() -> Self {
        Self::new(None)
    }
}

impl LocalMacroScriptEngine {
    pub fn new(dir: Option<PathBuf>) -> Self {
        let mut engine = Self {
            dir: dir.clone(),
            scripts: HashMap::new(),
            last_error: None,
            last_reload_count: 0,
        };
        if let Some(d) = dir {
            let _ = engine.reload_dir(&d);
        }
        engine
    }

    pub fn dir(&self) -> Option<&Path> {
        self.dir.as_deref()
    }
}

impl MacroScriptRuntime for LocalMacroScriptEngine {
    fn reload_dir(&mut self, dir: &Path) -> Result<usize, String> {
        self.dir = Some(dir.to_path_buf());
        let Ok(entries) = std::fs::read_dir(dir) else {
            self.scripts.clear();
            return Ok(0);
        };
        let mut next = HashMap::new();
        for ent in entries.flatten() {
            let path = ent.path();
            if path.extension().and_then(|s| s.to_str()) != Some("cscript") {
                continue;
            }
            let mtime = std::fs::metadata(&path)
                .and_then(|m| m.modified())
                .unwrap_or(SystemTime::UNIX_EPOCH);
            let txt = std::fs::read_to_string(&path).map_err(|e| format!("read {}: {e}", path.display()))?;
            let rules = parse_cscript(&txt)?;
            let name = path.file_stem().and_then(|s| s.to_str()).unwrap_or("macro").to_string();
            let rule_count = rules.values().map(Vec::len).sum();
            next.insert(
                path.clone(),
                ScriptFileCache {
                    mtime,
                    meta: ScriptMetadata { path, name, rule_count },
                    rules,
                },
            );
        }
        self.last_reload_count = next.len();
        self.scripts = next;
        self.last_error = None;
        Ok(self.last_reload_count)
    }

    fn poll_hot_reload(&mut self) -> Result<usize, String> {
        let Some(dir) = self.dir.clone() else {
            return Ok(0);
        };
        let Ok(entries) = std::fs::read_dir(&dir) else {
            return Ok(0);
        };
        let mut changed = false;
        let mut disk_count = 0usize;
        for ent in entries.flatten() {
            let path = ent.path();
            if path.extension().and_then(|s| s.to_str()) != Some("cscript") {
                continue;
            }
            disk_count += 1;
            let mtime = std::fs::metadata(&path)
                .and_then(|m| m.modified())
                .unwrap_or(SystemTime::UNIX_EPOCH);
            if self.scripts.get(&path).is_none_or(|c| c.mtime != mtime) {
                changed = true;
                break;
            }
        }
        if !changed && disk_count == self.scripts.len() {
            return Ok(0);
        }
        match self.reload_dir(&dir) {
            Ok(n) => Ok(n),
            Err(e) => {
                self.last_error = Some(e.clone());
                Err(e)
            }
        }
    }

    fn dispatch_trigger(&mut self, trigger: &str, value: f32) -> Vec<ScriptCommand> {
        let v = if value.is_finite() { value.clamp(0.0, 1.0) } else { 0.0 };
        let key = trigger.trim().to_ascii_lowercase();
        let mut out = Vec::new();
        let mut budget = MAX_SCRIPT_STEPS_PER_DISPATCH;
        let mut keys: Vec<&PathBuf> = self.scripts.keys().collect();
        keys.sort();
        for p in keys {
            let Some(cache) = self.scripts.get(p) else { continue };
            let Some(actions) = cache.rules.get(&key) else { continue };
            for act in actions {
                if budget == 0 {
                    self.last_error = Some("macro script fuel budget exceeded".to_string());
                    return out;
                }
                budget -= 1;
                out.push(match act {
                    ScriptActionTemplate::PlayToggle(d) => ScriptCommand::PlayToggle { deck: *d },
                    ScriptActionTemplate::SetDeckVolume(d, fixed) => ScriptCommand::SetDeckVolume {
                        deck: *d,
                        value: fixed.unwrap_or(v).clamp(0.0, 1.0),
                    },
                    ScriptActionTemplate::SetCrossfader(fixed) => ScriptCommand::SetCrossfader {
                        value: fixed.unwrap_or(v * 2.0 - 1.0).clamp(-1.0, 1.0),
                    },
                    ScriptActionTemplate::TriggerDrumFill(on) => ScriptCommand::TriggerDrumFill { on: *on },
                    ScriptActionTemplate::SetDrumFillDensity(fixed) => ScriptCommand::SetDrumFillDensity {
                        density: fixed.unwrap_or(v).clamp(0.0, 1.0),
                    },
                    ScriptActionTemplate::TriggerBuildup => ScriptCommand::TriggerBuildup,
                    ScriptActionTemplate::ToggleEhBank(on) => ScriptCommand::ToggleEhBank { on: *on },
                    ScriptActionTemplate::SetEhSlotActive(slot, on) => ScriptCommand::SetEhSlotActive {
                        slot: *slot,
                        active: *on,
                    },
                    ScriptActionTemplate::TriggerEhQuantized(slot, grid) => ScriptCommand::TriggerEhQuantized {
                        slot: *slot,
                        grid: *grid,
                    },
                    ScriptActionTemplate::TogglePerfRecord => ScriptCommand::TogglePerfRecord,
                    ScriptActionTemplate::StatusMessage(text) => ScriptCommand::StatusMessage {
                        text: text.clone(),
                    },
                });
            }
        }
        out
    }

    fn loaded_scripts(&self) -> Vec<ScriptMetadata> {
        let mut out: Vec<ScriptMetadata> = self.scripts.values().map(|c| c.meta.clone()).collect();
        out.sort_by(|a, b| a.name.cmp(&b.name));
        out
    }
}

fn parse_cscript(text: &str) -> Result<HashMap<String, Vec<ScriptActionTemplate>>, String> {
    let mut map: HashMap<String, Vec<ScriptActionTemplate>> = HashMap::new();
    for (idx, raw) in text.lines().enumerate() {
        let line = raw.split('#').next().unwrap_or("").trim();
        if line.is_empty() {
            continue;
        }
        // Syntax: on <trigger> -> <action> [arg1] [arg2]
        let Some(rest) = line.strip_prefix("on ") else {
            return Err(format!("line {}: expected `on <trigger> -> <action>`", idx + 1));
        };
        let Some((trig, rhs)) = rest.split_once("->") else {
            return Err(format!("line {}: missing `->`", idx + 1));
        };
        let trig = trig.trim().to_ascii_lowercase();
        if trig.is_empty() {
            return Err(format!("line {}: empty trigger", idx + 1));
        }
        let parts: Vec<&str> = rhs.split_whitespace().collect();
        if parts.is_empty() {
            return Err(format!("line {}: missing action", idx + 1));
        }
        let cmd = match parts[0].to_ascii_lowercase().as_str() {
            "play_toggle" => {
                let deck = parts.get(1).and_then(|s| s.parse::<usize>().ok()).filter(|&d| d < 8).ok_or_else(|| format!("line {}: invalid deck", idx + 1))?;
                ScriptActionTemplate::PlayToggle(deck)
            }
            "deck_volume" => {
                let deck = parts.get(1).and_then(|s| s.parse::<usize>().ok()).filter(|&d| d < 8).ok_or_else(|| format!("line {}: invalid deck", idx + 1))?;
                let fixed = parts.get(2).and_then(|s| s.parse::<f32>().ok());
                ScriptActionTemplate::SetDeckVolume(deck, fixed)
            }
            "crossfader" => ScriptActionTemplate::SetCrossfader(parts.get(1).and_then(|s| s.parse::<f32>().ok())),
            "drum_fill" => ScriptActionTemplate::TriggerDrumFill(parts.get(1).is_none_or(|s| *s != "off" && *s != "0")),
            "fill_density" => ScriptActionTemplate::SetDrumFillDensity(parts.get(1).and_then(|s| s.parse::<f32>().ok())),
            "buildup" => ScriptActionTemplate::TriggerBuildup,
            "eh_bank" => ScriptActionTemplate::ToggleEhBank(parts.get(1).is_none_or(|s| *s != "off" && *s != "0")),
            "eh_slot" => {
                let slot = parts.get(1).and_then(|s| s.parse::<usize>().ok()).filter(|&d| d < 4).ok_or_else(|| format!("line {}: invalid E-H slot (0..3)", idx + 1))?;
                let on = parts.get(2).is_none_or(|s| *s != "off" && *s != "0");
                ScriptActionTemplate::SetEhSlotActive(slot, on)
            }
            "eh_trig" | "quant" => {
                let slot = parts.get(1).and_then(|s| s.parse::<usize>().ok()).filter(|&d| d < 4).ok_or_else(|| format!("line {}: invalid E-H slot (0..3)", idx + 1))?;
                let grid = parts
                    .get(2)
                    .map(|g| super::clock_quant::QuantGrid::from_name(g).ok_or_else(|| format!("line {}: unknown quant grid `{g}`", idx + 1)))
                    .transpose()?
                    .unwrap_or(super::clock_quant::QuantGrid::Quarter);
                ScriptActionTemplate::TriggerEhQuantized(slot, grid)
            }
            "perf_record" => ScriptActionTemplate::TogglePerfRecord,
            "status" => ScriptActionTemplate::StatusMessage(parts[1..].join(" ")),
            other => return Err(format!("line {}: unknown script action `{other}`", idx + 1)),
        };
        map.entry(trig).or_default().push(cmd);
    }
    Ok(map)
}
