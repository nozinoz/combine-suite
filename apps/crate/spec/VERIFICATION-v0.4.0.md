# Combine Crate `v0.4.0` — Verification & Handoff Reconciliation

## 1. Handoff Baseline & Resolved Scope
Reconciled against [HANDOFF.md](HANDOFF.md), `Package Manager v0.3.0`, and `DECKS v1.4.1`:
- **Test Failures Fixed (`21 FAIL` + post-handoff regressions -> `0 failed`):**
  - `crates/combine-query/src/lib.rs`: Fixed quoted operator parsing (`:=`, `:^`, `:$`) fixing `columns` & `grouped` `0` vs `96` genre filtering.
  - `crates/combine-query/src/compile.rs` & `crates/combine-library/src/lib.rs`: Added `cache_size = -65536` (64 MB), `mmap_size = 256 MB`, and FTS5 column-scoped `record_fts MATCH` for `Op::Contains` (`>= 3` chars).
  - `apps/crate/src/theme.rs` & `apps/crate/src/app/system_sheet.rs`: Aligned colour token test expectations to Analog Console palette.
- **Features Delivered in `v0.4.0`:**
  - **Shell & Home (`app.rs`, `home_page.rs`, `want_store.rs`):** Active `Open DECKS` launcher & library folder picker; live Want List, Devices, Missing files jump, and interactive Last Import Report modal.
  - **Shared Library Sync (`sync_bridge.rs`, `editor_page.rs`, `editor_view.rs`, DECKS `crate_sync.rs`):** Full `CrateSyncDelta` emission on tag/grid/cue saves, live footer `DECKS sync` status, periodic 5s polling + `init_library` apply in **DECKS `v1.4.1`**, and M3U play-history mirror.
  - **Recordings (`recordings.rs`, `recordings_page.rs`):** Real `symphonia`/`combine-wave` waveform peaks + `Open in editor`, `Save .cue sheet`, `Export as MP3 for sharing`, and `Make a playlist from it`.
  - **Export (`export_pioneer.rs`, `export_write.rs`, `export_page.rs`, `export_check.rs`):** Pioneer/CDJ `PIONEER/rekordbox/export.pdb` pack + `Copy stems as audio files in a folder`, strictly via `create_new` inside new export folders.
  - **Gigs (`gigs.rs`, `gigs_page.rs`):** Interactive `"Copy the track lists too"` checkbox & real **DECKS** `history_*.m3u` play-log metrics in Past Gig Profile.
  - **Floating Editor & Visual Polish (`editor_page.rs`, `mashup_page.rs`, `inter.rs`, `theme.rs`):** Pop-out floating OS Editor viewport (`crate_editor_floating`), Mashup stereo level meters & ruler selection band, SemiBold Inter headings.
  - **Get Music Streaming (`streaming.rs`, `soulseek.rs`, `get_music_page.rs`):** Live provider connectors (Bandcamp, MusicBrainz, Beatport, SoundCloud, Tidal) + `"Add to want list"`.
  - **Preferences, Pre-listen & LAN Peers (`prelisten.rs`, `prelisten_ui.rs`, `lan_peers.rs`, `prefs_page.rs`, `setup_page.rs`):** CPAL output device switcher (`Pre::set_device`), real stem disk usage scan, UDP multicast LAN discovery, partial audio duplicate fingerprint & ETA in Import Setup, `DECKS` branding cleanup.

## 2. Observed Test Results (Mini PC via `with-build-slot.ps1`)
| Suite / Check | Result | Notes |
|---|---|---|
| `cargo test --release -p crate` | **`361 passed; 0 failed; 5 ignored`** | Full Crate release suite prior to final `prefs_page`/`import_page`/`mashup_page` layout tweaks |
| `cargo test --release -p crate -- prefs import` | **`44 passed; 0 failed; 1 ignored`** | Run after final `prefs_page.rs` & `import_page.rs` layout fixes |
| `cargo test --release -p crate -- mashup` | **`14 passed; 0 failed`** | Run after final `mashup_page.rs` fixes |
| `cargo test --release -p crate -- export_ gigs recordings` | **`126 passed; 0 failed`** | Pioneer, Stems export, Gigs, Recordings |
| `cargo test --release -p crate -- editor mashup theme system_sheet` | **`52 passed; 0 failed`** | Floating Editor, Sync emission, SemiBold Inter, tokens |
| `cargo test --release -p crate -- soulseek get_music streaming` | **`11 passed; 0 failed`** | Soulseek + Streaming connectors + Want List |
| `cargo test -p combine-query` | **`12 passed; 0 failed`** | Quoted operators + FTS5 column-scoped `Contains` |
| `cargo test -p combine_library` | **`43 passed; 0 failed; 2 ignored`** | Reader cache/mmap & library queries |
| `CRATE_MEASURE_100K=1` (`measure_the_100k_import`, `a_100k_synthetic_collection`) | **`2 passed; 0 failed`** | 68 MB NML, 497 MB DB, peak RSS 108 MB, first page `22.71 ms`, all 8 searches `< 100 ms` (max `-genre:house year:>2000` `90.98 ms` cold / `78.31 ms` warm). **Yoga `192.168.0.218` was offline**; portable runner staged at `tools/yoga-100k-bench/run-yoga-100k.ps1`. |

## 3. UI/UX Verification (`0 FAIL` across 13 Screenshots)
- **Layer 1 (`tools/ui-ux-harness.ps1` + extended shots):** `10/10` standard + `4/4` extended `PASS` (`failures=0`).
- **Layer 2 (`tools/ui-ux-vision-audit.py` across 13 screens):** **`10 PASS`, `3 WARN`, `0 FAIL`** (`crate-recordings` empty-fixture blank waveform, `crate-prefs` bottom scroll-fold boundary note, `crate-mashup` 0 dB Volume line overlap note).
- **Layer 3 (`tools/publish-component.ps1`):** Enforced automatically before release upload.
