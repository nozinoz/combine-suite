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
pub use engines_dsp::{
    AudioLoopEngine, AudioLoopParams, BassSynthParams, BassSynthVoice, DrumSynthKind,
    DrumSynthParams, DrumSynthVoice,
};
pub use forage_audio::{
    bounce_project_wav, compute_swung_step, enumerate_output_devices_safe, AudioSnapshot,
    ForageAudioHost, ForageTelemetry, FxSlotCmd, PrehearRequest, SoundGeneratorCmd, SoundSnapshot,
    TriggerRequest, ZoneSnapshot, MAX_FX_SLOTS,
};
pub use fx_dsp::{
    hz_to_log_norm, log_norm_to_hz, BeatDelayParams, BeatDelayProcessor, BeatDivision,
    ChorusParams, ChorusProcessor, CompressorParams, CompressorProcessor, DistortionParams,
    DistortionProcessor, EqParams, EqProcessor, FilterMode, FilterParams, FilterProcessor,
    FlangerParams, FlangerProcessor, FreqShifterParams, FreqShifterProcessor, LimiterParams,
    LimiterProcessor, LoFiParams, LoFiProcessor, PerformFxMode, PerformFxParams,
    PerformFxProcessor, PhaserParams, PhaserProcessor, ReflexParams, ReflexProcessor,
    SaturatorParams, SaturatorProcessor, TransientDesignerParams, TransientDesignerProcessor,
};
pub use groovebox::{
    bounce_groovebox_wav, default_pad_kit, render_groovebox_to_samples, ChordVoicing,
    CscriptSummary, GroovePadSpec, GrooveStep, GrooveboxEngine, GrooveboxPattern, PadParams,
    PadVoiceKind, SynthLaneStep, CORE_DRUM_LANES, GROOVEBOX_PATTERN_SCHEMA, NUM_PADS,
};
pub use model::{
    apply_sample_edit, default_crate_db_path, export_pattern_midi_bytes, write_pattern_midi_file,
    BrowserCategory, BrowserItem, BrowserState, BrowserTab, ChainAreaMode, ChannelSubPage,
    ChordMode, ColorTarget, CrateTrackEntry, ExportAudioConfig, ExportSource, ForageProject,
    ForageProjectFile, Group, GroupLeftMode, InsertSlot, MacroBinding, ModPoint, ModulationLane,
    NoteEvent, NoteRepeatRate, Pattern, PatternEditMode, PatternEditorMode, PatternTool,
    PreferencesState, ProjectData, QuantizeGrid, SampleEditOp, SamplingTab, ScaleChordConfig,
    ScaleType, Scene, SlotCatalogEntry, SlotParamDesc, SlotPlugin, SlotScope, SongSection,
    SongViewMode, SoundChannel, FORAGE_PROJECT_SCHEMA, MAX_GROUPS, SOUNDS_PER_GROUP,
};
pub use presets::{SynthHostEngine, SynthPresetBank, SynthPresetEntry, SYNTH_PRESET_BANK_SCHEMA};
pub use sample_bank::{
    compute_grid_slices, detect_transient_slices, fade_in_buffer, fade_out_buffer,
    is_supported_audio_path, normalize_buffer, reverse_buffer, silence_range, trim_buffer,
    SampleBank, SampleBuffer, SampleEditStack, ZoneEntry, ZoneMap, AUDIO_EXTENSIONS,
};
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
