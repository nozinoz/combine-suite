//! Combine Synth library interface for standalone app and external host embedding (`DECKS`).

pub mod audio;
pub mod dsp;
pub mod groovebox;
pub mod presets;
pub mod sequencer;
pub mod sync;

pub use audio::{
    AudioBridge, AudioCommand, CommandRing, EngineMode, GroovePatternParams, RtAudioState,
    SynthAudioEngine, SCOPE_LEN,
};
pub use dsp::{
    midi_note_name, midi_to_hz, AdsrEnv, AdsrParams, EnvStage, PatchParams, PolySynth, SynthPatch,
    Waveform, MAX_VOICES,
};
pub use groovebox::{
    bounce_groovebox_wav, default_pad_kit, render_groovebox_to_samples, ChordVoicing,
    CscriptSummary, GroovePadSpec, GrooveStep, GrooveboxEngine, GrooveboxPattern, PadParams,
    PadVoiceKind, SynthLaneStep, CORE_DRUM_LANES, GROOVEBOX_PATTERN_SCHEMA, NUM_PADS,
};
pub use presets::{SynthHostEngine, SynthPresetBank, SynthPresetEntry, SYNTH_PRESET_BANK_SCHEMA};
pub use sequencer::{
    bounce_stem_wav, render_pattern_to_samples, write_wav_pcm16_stereo, BounceResult, SeqStep,
    Sequencer, SynthProject, NUM_STEPS,
};
pub use sync::{
    decode_clnk_beacon, encode_clnk_beacon, AudioLinkPresetBank, EhDeckPresetBinding, EhDeckTarget,
    MasterClockReceiver, MasterClockSnapshot, SampleClockLock, StemChopKind, StemChopMacroSpec,
    AUDIOLINK_PRESET_BANK_SCHEMA, DEFAULT_STAGE_CLOCK_PORT,
};
