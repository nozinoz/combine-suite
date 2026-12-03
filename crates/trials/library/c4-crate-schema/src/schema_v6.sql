-- Schema 6 (forward-only, index-only): indexes on the child side of foreign keys that had none.
-- With foreign_keys = ON, deleting a parent row (a blob, a song) makes SQLite look in every child table for rows
-- that point at it; without an index that is a scan of the whole child table PER deleted row, so deleting a
-- 100k-song import run was quadratic (1,878 s; with three of these indexes 238 s). Also used by the
-- "is this blob still used?" checks of undo. Partial where the column is mostly NULL (small).
CREATE INDEX origin_raw ON origin(raw) WHERE raw IS NOT NULL;
CREATE INDEX grid_anchors ON grid(anchors) WHERE anchors IS NOT NULL;
CREATE INDEX record_fuzzy_fp ON record(fuzzy_fp) WHERE fuzzy_fp IS NOT NULL;
CREATE INDEX analysis_result_blob ON analysis(result_blob) WHERE result_blob IS NOT NULL;
CREATE INDEX section_history_payload ON section_history(payload_blob);
CREATE INDEX import_run_report ON import_run(report) WHERE report IS NOT NULL;
-- children of record(id) that pointed at a song without an index
CREATE INDEX recording_track_track ON recording_track(track);
CREATE INDEX clip_rendered ON clip(rendered) WHERE rendered IS NOT NULL;
CREATE INDEX sound_info_clip_of ON sound_info(clip_of) WHERE clip_of IS NOT NULL;
-- origin.import_run (found by the foreign-key audit test), as a COMPOSITE (import_run, record, target): the foreign-key
-- check and "delete a run" use its leftmost column; undo's `DELETE FROM origin WHERE import_run = ? AND record = ?
-- AND target = ?` is point-selective on all three. (Alone on import_run the planner picked it for that delete, and a
-- run's ~200k origin rows all share one value: the 100k undo went from 236 s to 1,129 s.)
CREATE INDEX origin_import_run ON origin(import_run, record, target) WHERE import_run IS NOT NULL;
