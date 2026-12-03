-- Schema 5 (forward-only, additive): the track length in milliseconds, as the sources give it.
-- record.duration_ms INTEGER NULL: the importer writes round(length_s * 1000); convert_pending refines it from
-- frames and the real sample rate. duration_frames stays as it is. The Length sort uses (duration_ms, id).
-- Backfill: rows that already have frames and a sample rate get round(frames * 1000 / sample_rate); the rest
-- stay NULL. writer_min is not raised: an older build ignores the new column and keeps the index right.
ALTER TABLE record ADD COLUMN duration_ms INTEGER;
UPDATE record SET duration_ms = CAST(round(duration_frames * 1000.0 / sample_rate) AS INTEGER) WHERE duration_frames IS NOT NULL AND sample_rate > 0;
DROP INDEX record_length;
CREATE INDEX record_length ON record(duration_ms, id);
