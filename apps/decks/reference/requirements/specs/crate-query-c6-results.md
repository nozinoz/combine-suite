# Crate: search grammar and the smart-playlist compiler (V2-C6), results

This covers V2-010 (search grammar) and V2-011 (smart playlists with nested groups): IR-005, IR-036, IR-037 and crate-record.md 3.10.
- **Who and where:** DEV2, 14 Nov 2026, on the mini PC.
- **What it is:** a standalone Rust crate, `crate_query`, using rusqlite on V2-C4's schema 1; about 1,600 lines with the tests.
- **Where it is:** outside the repo, in `C:\Claude\ArtCraft\v2-measure\c6-crate-query\` (`src\lib.rs` parser and canonical text, `src\compile.rs`, `src\keys.rs`, `src\v1.rs`, `src\tests.rs`, `SOURCES.txt`).
- **Tests:** 10, all passing.

## 1. One grammar (IR-037)

The same text works in the search box, the browser panel and smart playlists. A smart playlist stores its rule **as search text in canonical form**, so there is no separate JSON rule format to keep in step. The parser makes three things:
- the rule tree of 3.10: groups `all`, `any` and `none` (written `-( … )`), at most 8 deep;
- the **chips** the screen shows, each with its place in the text;
- the canonical text, which `parse(to_text(tree))` turns back into the same tree. That is tested on 369 queries.

| Write | Means |
|---|---|
| `deep house` | each word somewhere in title, artist, album, label, genre, comment or remixer. 3+ characters use the FTS5 trigram index (C1); shorter words a plain contains |
| `"deep house"` | the phrase |
| `artist:kerri` · `artist:=Moodymann` · `title:^Call` · `title:Night$` | contains · is (case ignored) · starts with · ends with |
| `genre:""` · `-genre:""` · `genre:house,techno` | empty · not empty · in set |
| `bpm:124` (124.00–124.99) · `bpm:120-126` · `bpm:>120` · `bpm:<=126` · `rating:4,5` | numbers: equal, range, compare, in set |
| `duration:5:00-7:30` | m:ss or seconds |
| `~bpm:100` | ±6% (pitch range 8% × search range 75%, IR-036), with half and double time |
| `key:8A` · `key:Am` · `key:1m` · `~key:8A` | the key in Camelot, musical or Open Key; harmonic = the key, one step either way on the wheel, and the relative major or minor |
| `added:30d` · `played:2w` · `added:>2026-01-01` · `played:<2025-06-01` | in the last N days (d, w, m, y) · after · before |
| `analyzed: locked: constant: missing: edited: stems: trellis: hotcue: playedmark:` + `yes`/`no` | yes/no fields (IR-036's locked and constant grid filters included) |
| `crate:Saturday` · `tag:Peak` · `tag:Mood/Happy` | in a list, folder (with its sub-folders) or smart list · has a tag (or group/tag) |
| `-x` · `a OR b` · `( … )` | not · or (AND binds tighter) · a group |

The operator set covers rekordbox's eleven (IR-005) and v1's fourteen, plus empty, not empty and in set (3.10). The parser names what is wrong: an open quote, a bad key, `~` on a text field, a non-number, groups more than 8 deep, an unmatched bracket.

## 2. The compiler

A tree becomes **one parameterised SQL condition** on `record`:
- Field names come only from a fixed table, and every value is bound. An injection attempt is just a title that matches nothing, and the SQL text never contains it (tested).
- **Every rule is wrapped in `coalesce(…, 0)`.** A missing value makes a rule false, never NULL, so `-genre:house` keeps the songs that have no genre, as a user expects. Plain SQL `NOT` would silently drop them.
- **Playlists.** `crate:` of a list uses its items; of a folder, every list under it (a recursive query); of a smart list, its own rule is compiled in place.
  - Smart lists that name each other in a circle are refused, with the chain (`Loop A → Loop B → Loop A`), as is a smart list naming itself.
  - References go at most 8 levels deep.
- **Yes/no fields** that are not columns (stems, Trellis, hot cues, locked or constant grid) use `EXISTS` on their tables. This is 3.10's "fallback path" for fields that live outside `record`.

## 3. Tests

| Test | What it proves |
|---|---|
| `every_operator_gives_the_same_rows_as_the_reference` | 69 queries covering every operator and field kind give exactly the rows a separate Rust evaluator gives, on 600 synthetic songs. The songs have paths, cues, grids, stems, Trellis sections, three tags, a list, a folder holding a list and a sub-folder, and smart lists naming smart lists. The words include `café`, `o'brien`, `50%` and `a_b`, to test the LIKE escaping. Each query's canonical text parses back to the same tree |
| `random_nested_trees_match_the_reference_and_round_trip` | 300 random trees, up to 4 deep, with NOT groups, AND and OR mixed: the same rows as the reference, and the canonical text round-trips |
| `values_are_bound_never_pasted` | A `'); DROP TABLE record; --` title matches nothing, the table is intact, and the SQL text does not contain the value |
| `smart_lists_that_name_each_other_in_a_circle_are_refused` | A two-list cycle with its chain; self-reference; an unknown list |
| `the_parser_says_what_is_wrong` | 11 bad inputs, each with its reason; 8 levels allowed, 9 refused; `12:30` is a word; empty text matches everything |
| `chips_cover_each_part_of_the_text` | Spans and labels (`key:Am` shows as `key:8A`), with negation marked |
| `harvesta_1_smartlists_map_with_no_loss_except_session_state` | A v1 smartlist of 14 rules becomes stored text that parses back the same. 13 rules each select what the reference says. All 31 v1 fields map except "Played This Session" and "Media Source", which are reported |
| `speed_on_a_bigger_library` | 20,000 songs: every query in 1.7–4.7 ms |
| keys: `names_map_to_one_key`, `harmonic_neighbours` | All 24 keys round-trip through Camelot; Open Key and musical names; 12B wraps to 1B |

## 4. Findings for the spec

1. **The stored rule is the text, not JSON.** IR-037 ("the saved text is the rule") makes a separate JSON tree unnecessary: one canonical text, one parser, and the chips come free. crate-record.md 3.10 lists `playlist.rule` as json; proposal: text in canonical form. It is exact and readable, and an older build that knows fewer fields can still show it.
2. **NULL must never reach NOT.** Without `coalesce`, `-genre:house` silently drops every song with no genre. This is the kind of bug users report as "my smart list is missing songs". The rule now holds for every field.
3. **`bpm:124` means 124.00 to 124.99.** A tempo shows as its whole part, so equality on a stored 124.37 would surprise users. The same applies to duration and loudness. Other numbers (rating, plays) are exact.
4. **Two of v1's 31 fields have no library meaning.** "Played This Session" is the running app's state, and "Media Source" is v1's file-or-demo origin. The migration reports them and keeps the raw text (6.3 already says so). Harvesta 2 could offer a session filter in its own browser if the user wants one; it doesn't belong in a stored rule.
5. **Harmonic matching follows the common Camelot rule:** the key, one step either way, and the relative major or minor. IR-036 notes that other apps don't document theirs; the rule is one function if the user wants it wider (for example ±2 steps, or energy boosts).
6. **Case folding is ASCII for field matches.** `LIKE` folds only A–Z, while the trigram index folds Unicode. `artist:ÉDITH` would miss "édith" in a field search but find it as a word. A Unicode `lower()` function registered on the connection would make both the same; it is cheap to add when Crate is built.
7. **Speed is not a concern.** At 20,000 songs every query takes under 5 ms, and C1 measured the index paths at 100,000.

## 4a. After V2.0 REQ's answers (14 Nov 2026)

All six findings were accepted. Finding 6 is now built:
- `compile::register(conn)` adds `ulower()`, a Unicode lower case, to the connection, and every text comparison goes through it: contains, is, starts with, ends with, in set, file path and tags.
- The test library's words now include `Édith`, `ÜBER` and `café`, and seven more queries use them (`CAFÉ`, `album:CAFÉ`, `title:=ÉDITH`, `album:über,café` and others). All match the reference, which also folds Unicode.
- A new test, `field_matches_fold_unicode_case_like_word_search`, shows that `album:CAFÉ` and `album:café` select the same songs, and that a word search and its seven-field equivalent agree. It also shows SQLite's own `lower()` misses them.
- 11 tests pass. At 20,000 songs every query still takes under 7 ms, because the function call costs a little.

## 5. Not done here

- **Saved-search UI, Live Update and the refresh button (IR-022).** These are screen work; the parser's chips are ready for it.
- **"Played in the last N gigs" and "never played" (V2-011).** They need `gig` and `play` rows, which this task's tests don't fill; each is one more rule kind on the same compiler.
- **New fields from 3.10.** "Duplicate likely" (it needs the fuzzy fingerprint, later), "in playlist" across shelves, and "has stems" by mode.
