//! Combine:Forage (`combine-synth`) library interface for standalone app and external host embedding (`DECKS`).

pub mod audio;
pub mod dsp;
pub mod engines_dsp;
pub mod forage_audio;
pub mod fx_dsp;
pub mod groovebox;
pub mod model;
pub mod presets;
pub mod sample_bank;
pub mod sequencer;
pub mod sync;
pub mod theme;

pub use audio::{
    AudioBridge, AudioCommand, CommandRing, EngineMode, GroovePatternParams, RtAudioState,
    SynthAudioEngine, SCOPE_LEN,
};
pub use dsp::{
    midi_note_name, midi_to_hz, AdsrEnv, AdsrParams, EnvStage, PatchParams, PolySynth, SynthPatch,
    Waveform, MAX_VOICES,
};
pub use forage_audio::{AudioSnapshot, ForageAudioHost, ForageTelemetry, TriggerRequest};
pub use fx_dsp::{
    hz_to_log_norm, log_norm_to_hz, EqParams, EqProcessor, FreqShifterParams, FreqShifterProcessor,
    ReflexParams, ReflexProcessor,
};
pub use groovebox::{
    bounce_groovebox_wav, default_pad_kit, render_groovebox_to_samples, ChordVoicing,
    CscriptSummary, GroovePadSpec, GrooveStep, GrooveboxEngine, GrooveboxPattern, PadParams,
    PadVoiceKind, SynthLaneStep, CORE_DRUM_LANES, GROOVEBOX_PATTERN_SCHEMA, NUM_PADS,
};
pub use model::{
    default_crate_db_path, BrowserCategory, BrowserItem, BrowserState, BrowserTab,
    CrateTrackEntry, ForageProject, Group, InsertSlot, ModPoint, ModulationLane, NoteEvent,
    Pattern, PatternEditMode, ProjectData, QuantizeGrid, Scene, SlotPlugin, SlotScope,
    SongViewMode, SoundChannel, MAX_GROUPS, SOUNDS_PER_GROUP,
};
pub use presets::{SynthHostEngine, SynthPresetBank, SynthPresetEntry, SYNTH_PRESET_BANK_SCHEMA};
pub use sequencer::{
    bounce_stem_wav, render_pattern_to_samples, write_wav_pcm16_stereo, BounceResult, SeqStep,
    Sequencer, SynthProject, NUM_STEPS,
};
pub use sync::{
    decode_clnk_beacon, default_combine_link_status_path, encode_clnk_beacon,
    export_forage_audiolink_bundle, AudioLinkPresetBank, EhDeckPresetBinding, EhDeckTarget,
    MasterClockReceiver, MasterClockSnapshot, SampleClockLock, StemChopKind, StemChopMacroSpec,
    AUDIOLINK_PRESET_BANK_SCHEMA, DEFAULT_STAGE_CLOCK_PORT,
};
