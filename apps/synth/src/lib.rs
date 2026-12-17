//! Combine Synth library interface for standalone app and external host embedding (`DECKS`).

pub mod audio;
pub mod dsp;
pub mod presets;
pub mod sequencer;

pub use audio::{SharedAudioState, SynthAudioEngine};
pub use dsp::{
    midi_note_name, midi_to_hz, AdsrEnv, AdsrParams, EnvStage, PolySynth, SynthPatch, Waveform,
    MAX_VOICES,
};
pub use presets::{SynthHostEngine, SynthPresetBank, SynthPresetEntry, SYNTH_PRESET_BANK_SCHEMA};
pub use sequencer::{
    bounce_stem_wav, render_pattern_to_samples, write_wav_pcm16_stereo, BounceResult, SeqStep,
    Sequencer, SynthProject, NUM_STEPS,
};
