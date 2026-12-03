# Mixer spec: sources used

Planning repo `C:\Claude\Combine\1-planning\reference\`
- requirements/ROADMAP.md: rows 28 Nov (user mixer decision), 29 Nov (option B; "make it pixel perfect to look like this"), 16 Nov (filter FX On default), 3 Dec (1.2.0 RC test; "100% pixel perfect"), 30 Nov (Vinyl mixer, excluded)
- requirements/BACKLOG.md: HV-290, HV-291, HV-292, HV-293, HV-302, HV-303
- requirements/plan-1.1.2.md: gates (no A/B/C/D letters)
- requirements/sprint-2026-11-08.md: the 7 Nov "like for like" manual rule
- visual/traktor-4.4.1/p2/prefs-11-mixer.png, 02-mixer/mixer-layout-2ch.png, p2/global-mixerlayout.png (viewed)
- visual/parity-2026-11-08.md, visual/regions.toml (mirrored in the Harvesta repo under reference/visual/)
- manuals/Traktor-Pro-4-Manual-English.txt (mixer channel and crossfade sections, lines 1520-1600)

Harvesta repo, worktree `C:\Claude\ArtCraft\wt-integ-12` at 42304b92 (read-only)
- app/src/ui_main.rs (constants, `full_mixer`, `full_mixer_compact`, `strip`, `xfader_row`, `xfader_row_knobs`, `mixer2_width`)
- app/src/app.rs (`MixerShown` and its tests)
- app/src/layouts.rs (default mixer ticks per layout)
- app/src/ui_prefs2.rs (`page_mixer`: Mixer Layout, Crossfader, Internal and External Mixing Mode)
- app/src/engine.rs (`knob_gain`, `GAIN_MAX_DB`, `KEY_SHIFT_MAX`, EQ defaults), app/src/mixer.rs (`HEADROOMS`, EQ types)
- app/src/visual_tests.rs (`hv290_default_mixer_picture`)

Not used: the mixer layout options canvas MBrqtKTbkvaN4obFQPx5VT (option B was superseded by the 29 Nov pixel-perfect ruling; its numbers 34 px knobs / 44 px columns / 208 px strip are the starting point the user rejected).
