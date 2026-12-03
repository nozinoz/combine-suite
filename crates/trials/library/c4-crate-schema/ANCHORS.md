# The `grid.anchors` blob (blob kind `grid_anchors`)

Status: ruled by Strategy, 27 Nov 2026. Documentation only: no schema change. The reader and writer,
with the round-trip tests, are `combine-adapters/src/anchors.rs`.

Used when `grid.kind = 'variable'`. The grid row holds `anchor_count` and `anchors` (a `blob.hash`);
the blob table's key is the BLAKE3 hash of the bytes below, `blob.kind = 'grid_anchors'`.
A constant grid does not use it (`first_frame` and `bpm` are inline in the grid row).

All numbers are little-endian.

| offset | size | field | value |
|---|---|---|---|
| 0 | 4 | magic | the bytes `CGRD` |
| 4 | 2 | version | u16, 1 |
| 6 | 2 | reserved | u16, 0 (a reader of version 1 refuses anything else) |
| 8 | 4 | count | u32, the number of anchors; equals `grid.anchor_count` |
| 12 | 16 x count | anchors | repeated: i64 `frame`, f64 `bpm` |

Meaning: an anchor is a beat position, in frames at the record's `sample_rate`, where the tempo from
that beat up to the next anchor is `bpm`. Anchors are strictly ascending by frame. Every `bpm` is finite
and greater than zero. The first anchor is the first beat. A reader refuses (never guesses): short
input, wrong magic, an unknown version, non-zero reserved, a count above 1,000,000, a length that is not
exactly 12 + 16 x count, a non-finite or non-positive bpm, frames that do not ascend.

A later version adds fields by raising `version`; an older reader refuses a newer version with a plain
message (the forward-only rule of the shared file format).

Not this blob: `raw_import` (untouched bytes as read from another app) and `import_undo` (the per-run
undo data, referenced from `import_run.report`) are separate blob kinds.
