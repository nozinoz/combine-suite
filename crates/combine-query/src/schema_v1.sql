-- Crate library schema 1 (crate-record.md sections 2 to 4; settings from the T1 spike, C1).
-- Conventions: uid = BLOB(16) (time-ordered 128-bit id); ts = INTEGER, UTC milliseconds;
-- hash = BLOB(32) (BLAKE3); blobref = BLOB(32) (a blob's hash); json = TEXT; enum = TEXT, never
-- checked by SQL: an unknown value is stored as 'x:<text>' and never rejected (3.1).
-- Every table carries rev (the library-wide change counter) and modified_at.

-- ---- the library itself -------------------------------------------------------------------
CREATE TABLE library_meta (
  k TEXT PRIMARY KEY,
  v TEXT NOT NULL
) WITHOUT ROWID;
-- keys: library_id, created_at, schema, standard, writer_min, reader_min, kind (library | gig_copy),
-- source_library, source_rev, rev (the change counter), build (the last writer)

CREATE TABLE migration_log (
  id INTEGER PRIMARY KEY,
  kind TEXT NOT NULL,            -- schema | data | section
  name TEXT NOT NULL,
  from_v INTEGER NOT NULL,
  to_v INTEGER NOT NULL,
  started INTEGER NOT NULL,
  finished INTEGER,
  result TEXT,                   -- ok | failed: <why> | rolled_back: <why> | resumed
  backup_id TEXT
);

CREATE TABLE migration_state (
  migration INTEGER PRIMARY KEY, -- the migration's number
  last_key INTEGER NOT NULL,     -- the last row done (the batch marker)
  done INTEGER NOT NULL DEFAULT 0,
  started INTEGER NOT NULL,
  backup_id TEXT
);

CREATE TABLE blob (
  hash BLOB PRIMARY KEY,
  kind TEXT NOT NULL,            -- waveform_overview | grid_anchors | raw_import | fuzzy | section_data | ...
  size INTEGER NOT NULL,
  first_seen INTEGER NOT NULL,
  rev INTEGER NOT NULL DEFAULT 0
) WITHOUT ROWID;

-- ---- identity (2) ---------------------------------------------------------------------------
CREATE TABLE record (
  id INTEGER PRIMARY KEY,        -- local row id (joins); uid is the stable id
  uid BLOB NOT NULL UNIQUE,
  shelf TEXT NOT NULL DEFAULT 'tracks',      -- tracks | recordings | sounds
  storage TEXT NOT NULL DEFAULT 'file',      -- file | pointer
  state TEXT NOT NULL DEFAULT 'ok',          -- ok | missing | hidden | changed | unreadable
  quick_id BLOB, audio_hash BLOB, pcm_md5 BLOB, fuzzy_fp BLOB REFERENCES blob(hash),
  format TEXT, codec TEXT,
  duration_frames INTEGER, sample_rate INTEGER, channels INTEGER, bit_depth INTEGER, bitrate_kbps INTEGER, file_size INTEGER,
  time_origin TEXT,
  -- facts as read (3.3), the file's own tags, never written back
  tags_read TEXT,
  mp3_class TEXT, mp3_info_frame INTEGER, mp3_lame TEXT, decoder_id TEXT, container_notes TEXT,
  -- effective tags (what the user sees); edited_fields lists the user's edits
  title TEXT, artist TEXT, album TEXT, label TEXT, genre TEXT, remixer TEXT, producer TEXT, mix TEXT,
  catalog_no TEXT, release_name TEXT, lyrics TEXT, track_no INTEGER, release_date TEXT, year INTEGER,
  comment TEXT, key_text TEXT, has_embedded_cover INTEGER NOT NULL DEFAULT 0, cover_removed INTEGER NOT NULL DEFAULT 0,
  edited_fields TEXT NOT NULL DEFAULT '[]',
  -- user data and shared values (3.5)
  rating INTEGER NOT NULL DEFAULT 0, colour INTEGER NOT NULL DEFAULT 0, colour_rgb INTEGER, track_colour_rgb INTEGER,
  comment2 TEXT, gain_trim_db REAL,
  -- analysis summary (3.4)
  bpm REAL, key_index INTEGER, loudness_lufs REAL, gain_db REAL, analyzed INTEGER NOT NULL DEFAULT 0,
  -- history summary (3.9)
  play_count INTEGER NOT NULL DEFAULT 0, last_played INTEGER, first_imported INTEGER, played_mark INTEGER NOT NULL DEFAULT 0,
  created_at INTEGER NOT NULL, modified_at INTEGER NOT NULL, rev INTEGER NOT NULL
);
CREATE INDEX record_title ON record(title COLLATE NOCASE, id);
CREATE INDEX record_artist ON record(artist COLLATE NOCASE, title COLLATE NOCASE, id);
CREATE INDEX record_album ON record(album COLLATE NOCASE, id);
CREATE INDEX record_genre ON record(genre COLLATE NOCASE, id);
CREATE INDEX record_label ON record(label COLLATE NOCASE, id);
CREATE INDEX record_bpm ON record(bpm, id);
CREATE INDEX record_key ON record(key_index, id);
CREATE INDEX record_rating ON record(rating, id);
CREATE INDEX record_imported ON record(first_imported, id);
CREATE INDEX record_played ON record(last_played, id);
CREATE INDEX record_modified ON record(modified_at, id);
CREATE INDEX record_rev ON record(rev);
CREATE INDEX record_quick_id ON record(quick_id);
CREATE INDEX record_audio_hash ON record(audio_hash);
CREATE INDEX record_shelf_state ON record(shelf, state);

CREATE TABLE identity_history (
  id INTEGER PRIMARY KEY,
  record INTEGER NOT NULL REFERENCES record(id) ON DELETE CASCADE,
  kind TEXT NOT NULL,            -- audio_hash | quick_id | alias_uid | path
  old_value BLOB, new_value BLOB,
  at INTEGER NOT NULL, why TEXT,
  rev INTEGER NOT NULL
);
CREATE INDEX identity_history_record ON identity_history(record);
CREATE INDEX identity_history_old ON identity_history(kind, old_value);

CREATE TABLE root (
  id INTEGER PRIMARY KEY,
  label TEXT, volume_serial TEXT, last_path TEXT NOT NULL, hidden INTEGER NOT NULL DEFAULT 0,
  modified_at INTEGER NOT NULL, rev INTEGER NOT NULL
);

CREATE TABLE record_path (
  id INTEGER PRIMARY KEY,
  record INTEGER NOT NULL REFERENCES record(id) ON DELETE CASCADE,
  root INTEGER REFERENCES root(id),
  rel_path TEXT NOT NULL,
  path_key TEXT NOT NULL,        -- case-folded, normalised (\\?\ forms removed)
  size INTEGER, mtime_ns INTEGER,
  status TEXT NOT NULL DEFAULT 'ok',   -- ok | missing | moved | changed
  is_primary INTEGER NOT NULL DEFAULT 0,
  last_seen INTEGER,
  modified_at INTEGER NOT NULL, rev INTEGER NOT NULL
);
CREATE INDEX record_path_record ON record_path(record);
CREATE UNIQUE INDEX record_path_key ON record_path(root, path_key);
CREATE UNIQUE INDEX record_path_one_primary ON record_path(record) WHERE is_primary = 1;

-- ---- analysis (3.4) ------------------------------------------------------------------------
CREATE TABLE analysis (
  record INTEGER NOT NULL REFERENCES record(id) ON DELETE CASCADE,
  kind TEXT NOT NULL,            -- tempo | grid_auto | key | loudness | gain | waveform_overview | ...
  algorithm TEXT NOT NULL, params TEXT, source TEXT NOT NULL DEFAULT 'computed',
  result TEXT, result_blob BLOB REFERENCES blob(hash),
  edited INTEGER NOT NULL DEFAULT 0, locked INTEGER NOT NULL DEFAULT 0,
  made_at INTEGER NOT NULL, rev INTEGER NOT NULL,
  PRIMARY KEY (record, kind)
) WITHOUT ROWID;

CREATE TABLE stem_cache (
  record INTEGER NOT NULL REFERENCES record(id) ON DELETE CASCADE,
  mode TEXT NOT NULL, model_version TEXT NOT NULL,
  folder TEXT NOT NULL, external INTEGER NOT NULL DEFAULT 0, size INTEGER,
  made_at INTEGER NOT NULL, rev INTEGER NOT NULL,
  PRIMARY KEY (record, mode, model_version)
) WITHOUT ROWID;

-- ---- shared performance data (3.5) ---------------------------------------------------------
CREATE TABLE cue (
  id INTEGER PRIMARY KEY,
  uid BLOB NOT NULL UNIQUE,
  record INTEGER NOT NULL REFERENCES record(id) ON DELETE CASCADE,
  kind TEXT NOT NULL, bank TEXT, slot INTEGER,
  pos_frames INTEGER, end_frames INTEGER, loop_num INTEGER, loop_den INTEGER,
  name TEXT, colour_rgb INTEGER, colour_palette TEXT, sort_order INTEGER NOT NULL DEFAULT 0,
  locked INTEGER NOT NULL DEFAULT 0, active INTEGER NOT NULL DEFAULT 0, auto_trigger INTEGER NOT NULL DEFAULT 0, enabled INTEGER NOT NULL DEFAULT 1,
  subtype TEXT, action TEXT, created_by TEXT NOT NULL DEFAULT 'user',
  pending INTEGER NOT NULL DEFAULT 0, extra TEXT NOT NULL DEFAULT '{}',
  modified_at INTEGER NOT NULL, rev INTEGER NOT NULL,
  CHECK (pos_frames IS NOT NULL OR pending = 1),
  CHECK (length(CAST(name AS BLOB)) <= 255)
);
CREATE INDEX cue_record ON cue(record, kind, slot);

CREATE TABLE flip (
  id INTEGER PRIMARY KEY,
  record INTEGER NOT NULL REFERENCES record(id) ON DELETE CASCADE,
  name TEXT, enabled INTEGER NOT NULL DEFAULT 1, steps TEXT NOT NULL,
  modified_at INTEGER NOT NULL, rev INTEGER NOT NULL
);
CREATE INDEX flip_record ON flip(record);

CREATE TABLE grid (
  record INTEGER PRIMARY KEY REFERENCES record(id) ON DELETE CASCADE,
  kind TEXT NOT NULL,            -- constant | variable
  bpm REAL, anchor_count INTEGER NOT NULL DEFAULT 0, anchors BLOB REFERENCES blob(hash),
  first_frame INTEGER,           -- the constant grid's one anchor, inline
  locked INTEGER NOT NULL DEFAULT 0, source TEXT NOT NULL DEFAULT 'analysis', precision_note TEXT,
  grid_rev INTEGER NOT NULL DEFAULT 1,
  modified_at INTEGER NOT NULL, rev INTEGER NOT NULL
);

-- ---- module sections (3.6) -----------------------------------------------------------------
CREATE TABLE section_registry (
  owner TEXT PRIMARY KEY,
  display_name TEXT NOT NULL, current_version INTEGER NOT NULL, capabilities TEXT NOT NULL DEFAULT '[]',
  modified_at INTEGER NOT NULL, rev INTEGER NOT NULL
) WITHOUT ROWID;

CREATE TABLE section (
  record INTEGER NOT NULL REFERENCES record(id) ON DELETE CASCADE,
  owner TEXT NOT NULL,
  section_version INTEGER NOT NULL, schema_id TEXT NOT NULL,
  payload TEXT NOT NULL,
  summary TEXT NOT NULL DEFAULT '{}',
  time_mode TEXT NOT NULL DEFAULT 'none',     -- none | beats | frames
  state TEXT NOT NULL DEFAULT 'ok',           -- ok | newer_than_build | owner_missing | migrating
  modified_by TEXT, modified_at INTEGER NOT NULL, rev INTEGER NOT NULL,
  PRIMARY KEY (record, owner),
  CHECK (length(CAST(payload AS BLOB)) <= 4194304),
  CHECK (length(CAST(summary AS BLOB)) <= 1024)
) WITHOUT ROWID;

CREATE TABLE section_history (
  id INTEGER PRIMARY KEY,
  record INTEGER NOT NULL REFERENCES record(id) ON DELETE CASCADE,
  owner TEXT NOT NULL, section_version INTEGER NOT NULL,
  payload_blob BLOB NOT NULL REFERENCES blob(hash),
  at INTEGER NOT NULL, why TEXT, rev INTEGER NOT NULL
);
CREATE INDEX section_history_record ON section_history(record, owner, at);

-- ---- origins (3.8) -------------------------------------------------------------------------
CREATE TABLE import_run (
  id INTEGER PRIMARY KEY,
  uid BLOB NOT NULL UNIQUE,
  source_app TEXT NOT NULL, source_version TEXT, source_path TEXT, source_checksum BLOB,
  profile TEXT, started INTEGER NOT NULL, finished INTEGER, counts TEXT, report BLOB REFERENCES blob(hash),
  backup_id TEXT, rev INTEGER NOT NULL
);

CREATE TABLE origin (
  id INTEGER PRIMARY KEY,
  record INTEGER NOT NULL REFERENCES record(id) ON DELETE CASCADE,
  target TEXT NOT NULL,          -- cue:<uid> | grid | field:<name> | playlist_item:<id>
  import_run INTEGER REFERENCES import_run(id),
  source_app TEXT NOT NULL, source_version TEXT,
  source_unit TEXT, source_value TEXT, source_rounding TEXT,
  source_slot INTEGER, slot_base INTEGER, source_type TEXT, source_colour TEXT,
  mp3_class TEXT, mp3_profile TEXT, mp3_offset_frames INTEGER, decoder TEXT,
  raw BLOB REFERENCES blob(hash),
  edited_since INTEGER NOT NULL DEFAULT 0,
  modified_at INTEGER NOT NULL, rev INTEGER NOT NULL
);
CREATE INDEX origin_record ON origin(record, target);

-- ---- history (3.9) -------------------------------------------------------------------------
CREATE TABLE gig (
  id INTEGER PRIMARY KEY,
  uid BLOB NOT NULL UNIQUE,
  name TEXT, started INTEGER NOT NULL, ended INTEGER, notes TEXT, library_copy TEXT,
  rev INTEGER NOT NULL
);

CREATE TABLE play (
  id INTEGER PRIMARY KEY,
  uid BLOB NOT NULL UNIQUE,      -- merging twice is safe
  record INTEGER NOT NULL REFERENCES record(id) ON DELETE CASCADE,
  played_at INTEGER NOT NULL, duration_ms INTEGER, deck TEXT,
  gig INTEGER REFERENCES gig(id), module TEXT,
  rev INTEGER NOT NULL
);
CREATE INDEX play_record ON play(record, played_at);
CREATE INDEX play_gig ON play(gig);

-- ---- playlists, tags, shelves (3.10, 3.11) -------------------------------------------------
CREATE TABLE playlist (
  id INTEGER PRIMARY KEY,
  uid BLOB NOT NULL UNIQUE,
  parent INTEGER REFERENCES playlist(id) ON DELETE CASCADE,
  name TEXT NOT NULL, kind TEXT NOT NULL,     -- folder | list | smart
  sort_order INTEGER NOT NULL DEFAULT 0, colour_rgb INTEGER,
  is_prep INTEGER NOT NULL DEFAULT 0,
  rule TEXT,                                  -- json, smart lists only
  modified_at INTEGER NOT NULL, rev INTEGER NOT NULL
);
CREATE INDEX playlist_parent ON playlist(parent, sort_order);

CREATE TABLE playlist_item (
  playlist INTEGER NOT NULL REFERENCES playlist(id) ON DELETE CASCADE,
  position INTEGER NOT NULL,     -- with gaps, so a reorder rewrites few rows
  record INTEGER NOT NULL REFERENCES record(id) ON DELETE CASCADE,
  added_at INTEGER NOT NULL, note TEXT,
  rev INTEGER NOT NULL,
  PRIMARY KEY (playlist, position)
) WITHOUT ROWID;
CREATE INDEX playlist_item_record ON playlist_item(record);

CREATE TABLE tag_group (
  id INTEGER PRIMARY KEY,
  name TEXT NOT NULL, exclusive INTEGER NOT NULL DEFAULT 0, sort_order INTEGER NOT NULL DEFAULT 0, shelf_scope TEXT,
  modified_at INTEGER NOT NULL, rev INTEGER NOT NULL
);

CREATE TABLE tag (
  id INTEGER PRIMARY KEY,
  tag_group INTEGER NOT NULL REFERENCES tag_group(id) ON DELETE CASCADE,
  name TEXT NOT NULL, colour_rgb INTEGER, sort_order INTEGER NOT NULL DEFAULT 0,
  modified_at INTEGER NOT NULL, rev INTEGER NOT NULL,
  UNIQUE (tag_group, name)
);

CREATE TABLE record_tag (
  record INTEGER NOT NULL REFERENCES record(id) ON DELETE CASCADE,
  tag INTEGER NOT NULL REFERENCES tag(id) ON DELETE CASCADE,
  added_at INTEGER NOT NULL, rev INTEGER NOT NULL,
  PRIMARY KEY (record, tag)
) WITHOUT ROWID;
CREATE INDEX record_tag_tag ON record_tag(tag);

CREATE TABLE recording_info (
  record INTEGER PRIMARY KEY REFERENCES record(id) ON DELETE CASCADE,
  session TEXT, source_module TEXT, source TEXT, started INTEGER, made_by TEXT, loudness_lufs REAL,
  rev INTEGER NOT NULL
);

CREATE TABLE recording_track (
  recording INTEGER NOT NULL REFERENCES record(id) ON DELETE CASCADE,
  track INTEGER NOT NULL REFERENCES record(id),
  start_ms INTEGER NOT NULL, end_ms INTEGER, deck TEXT,
  rev INTEGER NOT NULL,
  PRIMARY KEY (recording, start_ms, track)
) WITHOUT ROWID;

CREATE TABLE sound_info (
  record INTEGER PRIMARY KEY REFERENCES record(id) ON DELETE CASCADE,
  kind TEXT, category TEXT, kit TEXT, root_note INTEGER, tempo REAL, bars REAL, key_index INTEGER,
  licence TEXT, clip_of INTEGER REFERENCES record(id),
  rev INTEGER NOT NULL
);

CREATE TABLE clip (
  record INTEGER PRIMARY KEY REFERENCES record(id) ON DELETE CASCADE,
  source INTEGER NOT NULL REFERENCES record(id),
  start_frames INTEGER NOT NULL, end_frames INTEGER NOT NULL,
  fade_in_frames INTEGER NOT NULL DEFAULT 0, fade_out_frames INTEGER NOT NULL DEFAULT 0,
  gain_db REAL NOT NULL DEFAULT 0, stretch TEXT, is_loop INTEGER NOT NULL DEFAULT 0, slices TEXT,
  rendered INTEGER REFERENCES record(id),
  rev INTEGER NOT NULL,
  CHECK (end_frames > start_frames)
);
CREATE INDEX clip_source ON clip(source);

-- ---- search (C1: FTS5 trigram over the effective tags) -------------------------------------
CREATE VIRTUAL TABLE record_fts USING fts5(title, artist, album, label, genre, comment, remixer, content='record', content_rowid='id', tokenize='trigram');
CREATE TRIGGER record_fts_ai AFTER INSERT ON record BEGIN
  INSERT INTO record_fts(rowid, title, artist, album, label, genre, comment, remixer) VALUES (new.id, new.title, new.artist, new.album, new.label, new.genre, new.comment, new.remixer);
END;
CREATE TRIGGER record_fts_ad AFTER DELETE ON record BEGIN
  INSERT INTO record_fts(record_fts, rowid, title, artist, album, label, genre, comment, remixer) VALUES ('delete', old.id, old.title, old.artist, old.album, old.label, old.genre, old.comment, old.remixer);
END;
CREATE TRIGGER record_fts_au AFTER UPDATE OF title, artist, album, label, genre, comment, remixer ON record BEGIN
  INSERT INTO record_fts(record_fts, rowid, title, artist, album, label, genre, comment, remixer) VALUES ('delete', old.id, old.title, old.artist, old.album, old.label, old.genre, old.comment, old.remixer);
  INSERT INTO record_fts(rowid, title, artist, album, label, genre, comment, remixer) VALUES (new.id, new.title, new.artist, new.album, new.label, new.genre, new.comment, new.remixer);
END;
