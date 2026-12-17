use super::*;

#[cfg(test)]
mod shot_repaint_tests {
    use super::*;

    /// With no input at all, frames driven like screenshot_step's reach 120 only if each step asks for the next one; a normal run asks for none.
    #[test]
    fn a_screenshot_run_gets_its_frames_without_any_input_and_a_normal_run_asks_for_none() {
        let frames_for = |screenshot_run: bool| {
            let ctx = egui::Context::default();
            let mut frames = 0u32;
            for _ in 0..400 {
                // like eframe: the next frame only when a repaint was asked for (the first always runs)
                if frames > 0 && !ctx.has_requested_repaint() {
                    break;
                }
                let _ = ctx.run_ui(egui::RawInput::default(), |ui| {
                    frames += 1;
                    shot_keep_drawing(ui.ctx(), screenshot_run);
                });
            }
            frames
        };
        assert!(frames_for(true) >= 120, "the screenshot run stalled after {} frames", frames_for(true));
        assert!(frames_for(false) < 10, "a normal run must not ask for extra frames");
    }
}

#[cfg(test)]
mod mixer_shown_tests {
    use super::*;

    fn shown(layout: Layout, mixing: MixingMode, ext: ExtOptions) -> MixerShown {
        // all three Mixer Layout rows ticked (a fresh install ticks only the middle one: HV-078)
        let mut p = Prefs::default();
        [p.mixer_eq_fader, p.mixer_fkgcb, p.mixer_xfader] = [true; 3];
        MixerShown::new(layout, mixing, &ext, &p)
    }
    fn ext_on() -> ExtOptions {
        ExtOptions { eq_gain: true, mixer_fx: true, ..ExtOptions::default() }
    }

    /// 3 Dec ruling: no outer-column setting in the default mixer (Traktor has three ticks only); the outer column is always there.
    #[test]
    fn the_outer_column_is_always_drawn() {
        let mut p = Prefs::default();
        for (eq, outer) in [(true, true), (true, false), (false, false)] {
            p.mixer_eq_fader = eq;
            p.mixer_outer = outer;
            assert!(MixerShown::new(Layout::Mixer, MixingMode::Internal, &ExtOptions::default(), &p).outer_col());
        }
    }

    #[test]
    fn the_mixer_layout_ticks_decide_in_every_layout_with_a_mixer() {
        // HV-016 M1: Mixer, Parallel and Extended draw what Preferences > Mixer > Mixer Layout
        // ticks (Extended starts with EQ + Fader and Crossfader off: layouts.rs)
        let int = MixingMode::Internal;
        for l in [Layout::Mixer, Layout::Parallel, Layout::Extended] {
            let s = shown(l, int, ExtOptions::default());
            assert!(s.gain_knob && s.eq && s.fader && s.filter && s.key && s.cue, "{l:?}");
            assert!(s.xf_assign && s.xfader_row && s.inner_column(), "{l:?}");
            assert!(s.gain_on && s.eq_on && s.fader_on && s.filter_on && s.cue_on && s.pan_on && s.xfader_on, "{l:?}");
        }
        let mut p = Prefs::default();
        [p.mixer_eq_fader, p.mixer_fkgcb, p.mixer_xfader] = Layout::Extended.default_mixer();
        let s = MixerShown::new(Layout::Extended, int, &ExtOptions::default(), &p);
        assert!(!s.eq && !s.fader && !s.inner_column() && !s.xfader_row, "Extended's own ticks: the compact mixer");
        assert!(s.gain_knob && s.filter && s.key && s.cue);
        // no mixer in these layouts: no crossfader row either
        for l in [Layout::Browser, Layout::Essential, Layout::Preparation] {
            assert!(!shown(l, int, ExtOptions::default()).xfader_row, "{l:?}");
        }
    }

    #[test]
    fn external_mixing_greys_what_does_nothing() {
        // HV-016 M2: drawn as in Internal mode (the screen keeps its shape), but deactivated
        let ext = MixingMode::External;
        for l in [Layout::Mixer, Layout::Parallel, Layout::Extended] {
            let s = shown(l, ext, ExtOptions::default());
            assert!(s.fader && s.cue && s.xf_assign && s.xfader_row && s.eq && s.filter && s.key, "{l:?}: still drawn");
            assert!(!s.fader_on && !s.cue_on && !s.xfader_on && !s.pan_on, "{l:?}: faders, cue, balance and crossfader are bypassed");
            assert!(!s.eq_on && !s.filter_on, "{l:?}: EQ and Mixer FX need their External options");
            assert!(s.gain_knob && !s.gain_on, "{l:?}: the GAIN knob, dark (Traktor Pro 4)");
        }
        // Enable EQ + GAIN and Enable Mixer FX make those work; the faders still do not
        let s = shown(Layout::Mixer, ext, ext_on());
        assert!(s.eq_on && s.gain_knob && s.gain_on && s.filter_on);
        assert!(!s.fader_on && !s.cue_on && !s.xfader_on);
        // no autogain: the GAIN knob, greyed
        let s = shown(Layout::Mixer, ext, ExtOptions { autogain: false, ..ExtOptions::default() });
        assert!(s.gain_knob && !s.gain_on);
    }

    #[test]
    fn pan_only_with_the_advanced_panel_open() {
        let s = shown(Layout::Mixer, MixingMode::Internal, ExtOptions::default());
        assert!(s.pan(true) && !s.pan(false));
        let mut p = Prefs::default();
        p.mixer_fkgcb = false;
        let s = MixerShown::new(Layout::Mixer, MixingMode::Internal, &ExtOptions::default(), &p);
        assert!(!s.pan(true) && !s.gain_knob && !s.filter && !s.key && !s.cue);
    }

    #[test]
    fn both_channel_groups_off_leaves_no_mixer_column() {
        let mut p = Prefs::default();
        p.mixer_eq_fader = false;
        p.mixer_fkgcb = false;
        for mixing in [MixingMode::Internal, MixingMode::External] {
            assert!(MixerShown::new(Layout::Mixer, mixing, &ExtOptions::default(), &p).no_channels());
        }
        p.mixer_fkgcb = true;
        assert!(!MixerShown::new(Layout::Mixer, MixingMode::External, &ExtOptions::default(), &p).no_channels());
    }

    #[test]
    fn preferences_mixer_layout_hides_groups() {
        let mut p = Prefs::default();
        p.mixer_eq_fader = false;
        p.mixer_xfader = false;
        let s = MixerShown::new(Layout::Mixer, MixingMode::Internal, &ExtOptions::default(), &p);
        assert!(!s.eq && !s.fader && !s.xfader_row && !s.xf_assign && s.gain_knob);
    }
}

#[cfg(test)]
mod stems_default_tests {
    use super::*;

    #[test]
    fn stems_load_as_traktor_by_default_and_standard_is_the_model() {
        // rc.33: Load as Stem on the default gesture (Traktor's default); stems only exist for
        // songs whose stems were made (Generate Stems); Standard is the model
        let p = Prefs::default();
        // HV-122: a plain load gives a Track Deck; Load as Stem is on Shift
        assert!(p.stem_on_alt);
        assert!(!p.stems_vocal);
        assert_eq!(p.stem_flavor, [false; NDECKS]);
    }

    /// HV-145: two settings (Speed while playing, Saved format) replace "Make stems live" and "Keep stems compact":
    /// a new install is Live + 16-bit FLAC (what a Stem Deck did before), an old file's choices map to them, and
    /// the new keys are the only ones written.
    #[test]
    fn the_stem_settings_replace_the_old_options_and_old_choices_map_to_them() {
        let fresh = Settings::from_text("");
        assert_eq!(fresh.prefs.stems_speed, StemSpeed::Live);
        assert!(!fresh.prefs.stems_compact, "16-bit FLAC by default");
        assert!(!fresh.prefs.stems_eco, "Eco stems (HV-222) is off by default");
        assert!(Settings::from_text("stems_eco=1
").prefs.stems_eco);
        assert!(Settings::from_text("stems_eco=1
").to_text().contains("stems_eco=1"), "Eco stems is saved");
        // an old file: the live checkbox (either way) is Live, Keep stems compact is Compact
        let on = Settings::from_text("stems_live=1\nstems_compact=1\n");
        assert_eq!(on.prefs.stems_speed, StemSpeed::Live);
        assert!(on.prefs.stems_compact);
        let off = Settings::from_text("stems_live=0\nstems_compact=0\n");
        assert_eq!((off.prefs.stems_speed, off.prefs.stems_compact), (StemSpeed::Live, false));
        // the new keys, and a newer format line beats an old compact line
        let new = Settings::from_text("stems_speed=wait\nstems_format=flac\nstems_compact=1\n");
        assert_eq!((new.prefs.stems_speed, new.prefs.stems_compact), (StemSpeed::Wait, false));
        let inst = Settings::from_text("stems_speed=instant\nstems_format=compact\n");
        assert_eq!((inst.prefs.stems_speed, inst.prefs.stems_compact), (StemSpeed::Instant, true));
        // an unknown speed leaves the default
        assert_eq!(Settings::from_text("stems_speed=turbo\n").prefs.stems_speed, StemSpeed::Live);
        // saved: the new keys only, and they read back
        let text = inst.to_text();
        assert!(text.contains("stems_speed=instant\n") && text.contains("stems_format=compact\n"), "{text}");
        assert!(!text.contains("stems_live=") && !text.contains("stems_compact="), "the old keys are no longer written");
        let back = Settings::from_text(&text);
        assert_eq!((back.prefs.stems_speed, back.prefs.stems_compact), (StemSpeed::Instant, true));
        // the vocal model stays a setting (never remove an option) and maps cleanly to Music4Ultra
        let vocal = Settings::from_text("stems_vocal=1\n");
        assert!(vocal.prefs.stems_vocal);
        assert_eq!(vocal.prefs.stems_algorithm, combine_engine::stems::StemAlgorithm::Music4Ultra);
    }

    #[test]
    fn stems_backend_algorithm_and_debleed_round_trip() {
        use combine_engine::stems::{DeBleedPreset, StemAlgorithm};
        use crate::stems::StemsBackend;

        let fresh = Settings::from_text("");
        assert_eq!(fresh.prefs.stems_backend, StemsBackend::Auto);
        assert_eq!(fresh.prefs.stems_algorithm, StemAlgorithm::Music4Stems);
        assert_eq!(fresh.prefs.stems_debleed, DeBleedPreset::Off);

        let mut custom = Settings::default();
        custom.prefs.stems_backend = StemsBackend::Photon;
        custom.prefs.stems_algorithm = StemAlgorithm::Music4Ultra;
        custom.prefs.stems_debleed = DeBleedPreset::VocalFocus;
        let text = custom.to_text();
        assert!(text.contains("stems_backend=photon\n"), "{text}");
        assert!(text.contains("stems_algorithm=music4ultra\n"), "{text}");
        assert!(text.contains("stems_debleed=vocal_focus\n"), "{text}");

        let back = Settings::from_text(&text);
        assert_eq!(back.prefs.stems_backend, StemsBackend::Photon);
        assert_eq!(back.prefs.stems_algorithm, StemAlgorithm::Music4Ultra);
        assert_eq!(back.prefs.stems_debleed, DeBleedPreset::VocalFocus);

        // Explicit stems_algorithm wins over legacy stems_vocal=1
        let explicit = Settings::from_text("stems_vocal=1\nstems_algorithm=htdemucs4\nstems_backend=htdemucs_onnx\nstems_debleed=balanced_4stem\n");
        assert_eq!(explicit.prefs.stems_backend, StemsBackend::HtDemucsOnnx);
        assert_eq!(explicit.prefs.stems_algorithm, StemAlgorithm::HtDemucs4);
        assert_eq!(explicit.prefs.stems_debleed, DeBleedPreset::Balanced4Stem);
        assert_eq!(explicit.prefs.effective_stem_algorithm(), StemAlgorithm::HtDemucs4);
    }

    /// HV-194: Stem Files Location is saved as `stems_dir=`, reads back, and is not written when it is the default.
    #[test]
    fn stems_dir_pref_round_trips() {
        assert_eq!(Settings::from_text("").prefs.stems_dir, None);
        let s = Settings::from_text("stems_dir=D:/Stems Elsewhere\n");
        assert_eq!(s.prefs.stems_dir, Some(PathBuf::from("D:/Stems Elsewhere")));
        let text = s.to_text();
        assert!(text.contains("stems_dir=D:/Stems Elsewhere\n"), "{text}");
        assert_eq!(Settings::from_text(&text).prefs.stems_dir, s.prefs.stems_dir);
        assert!(!Settings::default().to_text().contains("stems_dir="));
        assert_eq!(Settings::from_text("stems_dir=\n").prefs.stems_dir, None);
    }

    /// HV-145: a soak keeps testing the default (Live) stems path; Wait or Instant only when explicitly asked for.
    #[test]
    fn a_soak_runs_live_stems_unless_another_speed_is_asked_for() {
        assert_eq!(soak_stem_speed(None), StemSpeed::Live);
        assert_eq!(soak_stem_speed(Some("live")), StemSpeed::Live);
        assert_eq!(soak_stem_speed(Some("wait")), StemSpeed::Wait);
        assert_eq!(soak_stem_speed(Some(" instant ")), StemSpeed::Instant);
        assert_eq!(soak_stem_speed(Some("nonsense")), StemSpeed::Live, "an unknown word does not switch the default path off");
        // Instant: the rough pass goes ahead of a running full job (another deck's live stems, or a queued/running library job)
        for (other_live, user_busy) in [(true, false), (false, true), (true, true)] {
            assert!(!queue_behind_running(StemSpeed::Instant, other_live, user_busy, true), "Instant starts at once while a full job runs ({other_live} {user_busy})");
            assert!(queue_behind_running(StemSpeed::Live, other_live, user_busy, true), "Live still queues behind it ({other_live} {user_busy})");
        }
        assert!(!queue_behind_running(StemSpeed::Instant, false, false, true) && !queue_behind_running(StemSpeed::Live, false, false, true), "nothing running: nobody queues");
        assert!(!queue_behind_running(StemSpeed::Live, true, true, false), "without a separator there is nothing to queue");
    }

    /// HV-122: the start state. Every deck starts as a Track Deck with STEM off, whatever was saved; a fresh
    /// install has Load as Stem on the Shift gesture; an old file's old default is migrated once and the
    /// person's own later choice sticks across restarts.
    #[test]
    fn decks_start_as_track_decks_and_load_as_stem_is_off_by_default() {
        let fresh = Settings::from_text("");
        assert!(fresh.prefs.stem_on_alt && fresh.prefs.stem_flavor == [false; NDECKS]);
        // a saved Stem Deck flavour is not restored (remix and live flavours are)
        let s = Settings::from_text(&format!("defaults_v={DEFAULTS_V}
deck_flavors=stem,remix,stem,live
"));
        assert_eq!(s.prefs.stem_flavor, [false; NDECKS]);
        assert!(s.prefs.remix_flavor[1] && s.prefs.live_flavor[3]);
        // an old file (defaults_v=3) with the old default saved: migrated to off once
        let old = Settings::from_text("defaults_v=3
load_stem_alt=0
");
        assert!(old.prefs.stem_on_alt, "the old default became the new one");
        assert!(crate::health::take_events().iter().any(|(k, d)| k == "settings_migrated" && d.contains("from_v=3 to_v=6 load_stem_alt=1")), "the migration is logged once");
        // saved now with defaults_v=6: the person turns Load as Stem back to the plain gesture: it sticks
        let mut chosen = old;
        chosen.prefs.stem_on_alt = false;
        let text = chosen.to_text();
        assert!(text.contains("defaults_v=6") && text.contains("load_stem_alt=0"), "{text}");
        assert!(!Settings::from_text(&text).prefs.stem_on_alt, "the person's own choice is respected after the migration");
        // a file with no defaults_v at all (oldest) also migrates
        assert!(Settings::from_text("four_decks=1
load_stem_alt=0
").prefs.stem_on_alt);
    }

    /// HV-155 (the user's answer (a)): the overdub source of a file from before defaults version 5 was the old default, not a
    /// choice: it becomes the deck mix once; a choice saved under version 5 is respected.
    #[test]
    fn the_old_overdub_source_default_migrates_once_to_the_deck_mix() {
        let old = Settings::from_text("defaults_v=4
mx_lr_dubsrc=ext
");
        assert!(old.mx.iter().any(|(k, v)| k == "mx_lr_dubsrc" && v == "main"), "{:?}", old.mx);
        assert!(crate::health::take_events().iter().any(|(k, d)| k == "settings_migrated" && d.contains("overdub_source=deck mix")), "logged");
        // a file with no defaults_v at all migrates too
        assert!(Settings::from_text("four_decks=1
mx_lr_dubsrc=ext
").mx.iter().any(|(k, v)| k == "mx_lr_dubsrc" && v == "main"));
        // the person picks the mixer input now (saved under version 5): it stays
        let mut chosen = Settings::from_text("defaults_v=5
");
        chosen.mx.push(("mx_lr_dubsrc".into(), "ext".into()));
        let back = Settings::from_text(&chosen.to_text());
        assert!(back.mx.iter().any(|(k, v)| k == "mx_lr_dubsrc" && v == "ext"), "{:?}", back.mx);
        // a new install: the deck mix
        assert!(crate::looprec::LoopRec::default().dub_from_main);
    }

    /// HV-103 ruling: a saved keylock_engine=rubberband (the bench build's Preferences radio) loads as
    /// Signalsmith, and no setting names Rubber Band.
    #[test]
    fn a_saved_rubber_band_engine_loads_as_signalsmith() {
        let _ = Settings::from_text("keylock_engine=rubberband\n");
        if std::env::var_os("HARVESTA_KEYLOCK_ENGINE").is_none() {
            assert_eq!(crate::stretch::key_engine(), crate::stretch::KeyEngine::Signalsmith);
        }
    }
}

#[cfg(test)]
mod close_reason_tests {
    use crate::app::Settings;
    /// The first reason wins: a later one (the close request that follows a File > Exit, say) does not
    /// replace it.
    #[test]
    fn the_first_close_reason_is_kept() {
        // the reason is process-wide: another test may have noted one already, and then it stays
        let before = super::close_reason();
        super::note_close("File > Exit");
        super::note_close("a close request Harvesta did not ask for");
        assert_eq!(super::close_reason(), before.or(Some("File > Exit".to_string())));
    }

    /// HV-179: Multi-Core Processing is off by default; a file saved with the old default (on) moves to off exactly ONCE (the file cannot tell the old
    /// default from a choice), and a person's own later choice of on sticks across restarts; a file with off stays off.
    #[test]
    fn multi_core_processing_is_off_by_default_and_an_old_saved_on_moves_to_off_once() {
        let engine_from = |s: &Settings| {
            let mut e = crate::engine::Engine::new(44100.0);
            for (k, v) in &s.mx {
                crate::ui_master::load_mixer_kv(&mut e, k, v);
            }
            e
        };
        // a fresh install: off, nothing saved about it yet
        let fresh = Settings::from_text("");
        assert!(!engine_from(&fresh).multicore && !crate::engine::Engine::new(48000.0).multicore);
        let _ = crate::health::take_events();
        // an old file (defaults_v=5) with the old default saved: off once, logged once
        let old = Settings::from_text("defaults_v=5
mx_multicore=1
");
        assert!(!engine_from(&old).multicore, "moved to off");
        assert!(crate::health::take_events().iter().any(|(k, d)| k == "multicore_migrated" && d.contains("switched off once for live safety")), "logged");
        // saved now (defaults_v=6): the person turns it on: it stays on across restarts, and nothing moves it again
        let mut chosen = old;
        let mut e = engine_from(&chosen);
        e.multicore = true;
        chosen.mx = crate::ui_master::mixer_kv(&e);
        let text = chosen.to_text();
        assert!(text.contains("defaults_v=6") && text.contains("mx_multicore=1"), "{text}");
        let again = Settings::from_text(&text);
        assert!(engine_from(&again).multicore, "the person's own choice sticks");
        assert!(!crate::health::take_events().iter().any(|(k, _)| k == "multicore_migrated"), "never logged again");
        // an old file with off saved stays off; a file of the oldest kind (no defaults_v) with on moves too
        assert!(!engine_from(&Settings::from_text("defaults_v=5
mx_multicore=0
")).multicore);
        assert!(!engine_from(&Settings::from_text("four_decks=1
mx_multicore=1
")).multicore);
    }

}

#[cfg(test)]
mod stems_motion_tests {
    use super::stems_in_motion;

    #[test]
    fn a_detached_live_job_keeps_the_busy_tier() {
        assert!(!stems_in_motion(false, false, false), "nothing running: the screen may rest");
        assert!(stems_in_motion(false, false, true), "a job that left its deck is still making stems");
        assert!(stems_in_motion(true, false, false) && stems_in_motion(false, true, false));
        let s = crate::screen_rate::Sources { stems: stems_in_motion(false, false, true), ..Default::default() };
        assert!(s.any(), "and it keeps the screen out of the one-frame-a-second tick");
    }
}

#[cfg(test)]
mod end_notice_text_tests {
    use super::*;

    #[test]
    fn the_notice_says_what_to_do_and_the_event_is_throttled_to_once_a_second() {
        assert_eq!(end_notice_text("A"), "Deck A: End of the track: press CUE, move the playhead or load a track");
        let t0 = std::time::Instant::now();
        // deck 3 only: the other tests use no throttle
        assert!(end_event_due(3, t0));
        assert!(!end_event_due(3, t0 + std::time::Duration::from_millis(500)), "a second press within a second: the message shows, the log line does not");
        assert!(end_event_due(3, t0 + std::time::Duration::from_millis(1200)));
        assert!(end_event_due(2, t0), "another deck has its own clock");
    }
}
