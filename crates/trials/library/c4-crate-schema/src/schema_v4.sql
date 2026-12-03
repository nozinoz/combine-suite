-- Schema 4 (forward-only, index-only): the sort orders the Crate picker offers that had no index.
-- Each index is (sort value, record id): the keyset paging order (WHERE (value, id) > (?, ?) ORDER BY value, id).
-- Already indexed in schema 1: title, artist, album, genre, label, bpm, key_index, rating, first_imported,
-- last_played, modified_at. Added here: year, length, play count, colour, and the primary path.
CREATE INDEX record_year ON record(year, id);
CREATE INDEX record_length ON record(duration_frames, id);
CREATE INDEX record_play_count ON record(play_count, id);
CREATE INDEX record_colour ON record(colour, id);
-- sorting by path: the record's one primary path (record_path_one_primary); the query must say is_primary = 1
CREATE INDEX record_path_sort ON record_path(path_key, record) WHERE is_primary = 1;
