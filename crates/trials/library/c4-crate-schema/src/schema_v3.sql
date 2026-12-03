-- Schema 3 (forward-only): blob bytes live INSIDE the library file, next to their metadata row in `blob`.
-- For raw imported entries (a Traktor ENTRY, ~1-2 KB each) and variable-grid anchors, so a library file
-- (and its backup) is complete by itself. `blob` stays small and scannable (no bytes in it); the bytes are
-- here, linked by the same key (blob.hash is the table's key: it has no integer id).
--   enc 0: data is the bytes as they are (blob.size = length(data)); enc 1: data is zstd-compressed
--   (blob.size stays the PLAIN size). The hash is always of the PLAIN bytes.
-- Blobs that are files in the blobs folder (waveforms etc.) simply have no row here.
CREATE TABLE blob_content (
  hash BLOB PRIMARY KEY REFERENCES blob(hash) ON DELETE CASCADE,
  enc INTEGER NOT NULL DEFAULT 0,
  data BLOB NOT NULL
) WITHOUT ROWID;

-- Grid: Traktor's grid start as written, in milliseconds, kept alongside the frames (Strategy ruling B).
-- first_frame stays NULL while pending = 1 (converted at first load; first_ms stays after conversion, so a
-- Traktor re-export is exact). unverified = 1: not checked against the audio (e.g. MP3). Cue ms live in
-- cue.extra JSON {"pos_ms","len_ms"} (pending = 1 with pos_frames NULL already exists): no cue columns.
ALTER TABLE grid ADD COLUMN first_ms REAL;
ALTER TABLE grid ADD COLUMN pending INTEGER NOT NULL DEFAULT 0;
ALTER TABLE grid ADD COLUMN unverified INTEGER NOT NULL DEFAULT 0;
