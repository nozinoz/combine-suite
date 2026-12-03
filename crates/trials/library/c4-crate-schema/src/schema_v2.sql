-- Schema 2 (forward-only): undo rows for imports live in the library, written in the same
-- transaction as each import batch (T2 Write::ApplyImport). Opaque `extra` is packed by the importer.
-- Retention: the undo rows of the last 5 finished runs are kept; older runs get undo_state 'expired'
-- (their backup_id stays listed) and their rows are deleted; a finished undo sets 'used' and deletes them.
CREATE TABLE import_undo_row (
  run INTEGER NOT NULL REFERENCES import_run(id) ON DELETE CASCADE,
  seq INTEGER NOT NULL,
  op INTEGER NOT NULL,        -- 1 F field filled/changed | 2 C cue added | 3 G grid added | 4 P playlist created | 5 I playlist item added | 6 R record created (record = the new record.id; key = its 16-byte uid; old/new/extra NULL; documented with schema 3, no DDL change: op has no CHECK)
  record INTEGER,             -- record.id; NULL for P
  key BLOB,                   -- F: column name UTF-8; C/P: the 16-byte uid; G/I: NULL
  old, new,                   -- untyped; F rows (NULL old = was empty); undo replays old only where the current value still equals new
  extra,                      -- untyped, opaque to the schema (C: pos/end/name; G: kind/bpm/first_frame/anchor_count; I: playlist id + position)
  written_rev INTEGER,        -- C/G/P/I rows: the row's rev right after the import wrote it (a later edit bumps rev); NULL for F
  PRIMARY KEY (run, seq)
) WITHOUT ROWID;
ALTER TABLE import_run ADD COLUMN undo_state TEXT NOT NULL DEFAULT 'none';  -- none | available | used | expired
