# HV-180 design: MusicBrainz + Cover Art Archive (design only, 24 Nov 2026)

Ruling (user via Strategy): MusicBrainz for metadata, Cover Art Archive for artwork, NO Discogs, no AcoustID. Sent: artist, title and, only if already in the library's own tags, a MusicBrainz release id; never audio, paths, file names beyond tags, user or machine names, emails, library stats. User-Agent generic "Harvesta/1.1", no contact. 1 request/s, backoff on 503. Design only: no code, no network call made.

## 0. Most of it already exists (read from origin/v1.2-metadata, 661d54b0)
DEV2 built the whole feature on v1.2-metadata: 3,392 added lines, `app/src/meta/` (client, lookup, matcher, json, sources, related, fingerprint, app, mod) plus `ui_meta.rs` (638 lines), `specs/hv180-metadata-format.md`, 39 tests on recorded fixtures, no live call in the suite. So this is a NARROWING and a merge, not a build from nothing.

What exists and matches the ruling: the `client::Fetch` trait with `Online` (real) and `Fixtures` (tests); per-host minimum gaps (MusicBrainz at least 1 s); 429/503 handling; image cap 2 MB; the matcher (85 and over applied, 55-84 to a review list, never silent without an artist tag); a per-song lookup of 5 requests (search, release, cover, label, artist); the whole-library run as a heavy job with request, time and cover-MB shown first, with Stop, off by default; fields fill only where empty, hand edits kept, "Forget" clears; DJ power mode refuses; data in Harvesta's own folder (`metadata.txt`, `Covers\mb-<key>`), keyed by a hash of the song reference (never a path); music files never written; online only on request.

What does NOT match the ruling and must change: the Discogs code and its token field; the AcoustID key field and the fingerprinter (`fingerprint.rs`, and the Chromaprint crates in Cargo.lock: rubato, realfft, rusty-chromaprint); the User-Agent (today "Harvesta-PRO/<ver> (releases repo URL)", ruled now "Harvesta/1.1"); the label and artist requests and the "More on this label / by this artist" lists (built for Discogs ids and HV-181; the ruling asks for label, year, catalogue number, credits and artwork only).

## 1. Data model and where fields live
- Per track, in `metadata.txt` (Harvesta's own data, one data format shared with Crate V2-120): status (applied, review, rejected, notfound), label, year, catalogue number, credits (text, as offered), MusicBrainz recording and release ids, cover file name, looked-up date, score. Keyed by the song-reference hash (no path, no file name).
- Covers: `Covers\mb-<key>.jpg|png` in the data folder.
- Collection fields (label, catalogue number, year) are filled ONLY when empty. The stored record keeps what the service said, so Forget can remove exactly that. A field the user typed is never overwritten (tested today).
- Removed: Discogs fields and ids, the AcoustID key, fingerprint results (format version bump; unknown keys in an old file are ignored, so no migration).

## 2. HTTP layer
Keep the `Fetch` trait (request: host, path and query, image flag; response: status, bytes). `Online` is built only for a user request and refuses in DJ power mode. Changes:
- Allowed hosts reduced to `musicbrainz.org`, `coverartarchive.org` and the image host the Archive redirects to (`archive.org`, `*.us.archive.org`).
- Gap 1.0 s for MusicBrainz and for the Archive (the Archive states no limit; the same gap to be safe).
- On 503 or 429: wait 5, 15, 45 s (honour Retry-After, cap 60 s), at most 3 tries, then the song is reported "service busy, try later" and nothing is stored.
- User-Agent exactly `Harvesta/1.1` (generic, no contact; the 1.1 line, not the build number).
- One request builder takes ONLY (artist, title, release id) and makes every query string, so a path, file name, user name or stats cannot reach a URL (tested with hostile values: the URL carries only the escaped artist, title and id).
Note for the user and lawyer, not a decision here: MusicBrainz asks clients to identify themselves with a contact. "Harvesta/1.1" without contact is the ruling; the service may rate-limit or block such a client more readily.

## 3. Match rules
Keep the existing scoring (title and artist similarity, length when the file's duration is known, release data).
- 85 or more: applied automatically (fields shown, cover fetched).
- 55 to 84: the review list ("Accept" / "Not this one"; a rejection is remembered).
- Below 55, or no artist tag: not found, nothing stored.
- A MusicBrainz release id already in the library's own tags goes straight to that release (score 100, shown as applied).
- The search uses artist and title only; the file name is never a query.

## 4. Artwork size, cache, disk budget
- Front cover only, the Archive's 500 px thumbnail (about 50-150 KB; the existing estimate is 150 KB per cover), never the original. Cap 2 MB per image (already enforced).
- Stored once per release (several tracks of one release share it).
- Disk budget: a setting "Covers up to N MB", default 500 MB. A whole-library run shows the estimated MB first (songs x 150 KB) and stops at the budget. "Clear all covers" in the panel removes the cache.
- Nothing is written into music files.

## 5. UI
- Where: the existing "Online song info" panel (File Management, closed by default) holds the per-song and whole-library switches. The per-track button "Look up this song" sits on the song's info row and in the browser right-click; for a selection "Look up N songs" (on demand, one at a time at 1 request/s).
- The plain note, beside the button and in the panel: "A lookup sends the artist and title to MusicBrainz (and asks the Cover Art Archive for the cover). Nothing else is sent." (HV-148 wording, no hardware names.)
- "Clear" per track (the existing Forget): removes that track's stored fields and cover reference; the collection fields it filled are emptied only if they still hold what the lookup put there.
- Whole-library run: OFF by default; first shows "N songs, about N x 5 requests, about X minutes at one request a second, about Y MB of covers"; starts only on Start; Stop available.
- A status line while running; the review list opens from the panel.
- Removed from the UI: the Discogs token box, the AcoustID key box, "More on this label / by this artist", and the similar lists that depend on Discogs ids (the HV-181 offline lists stay only if they need no Discogs data; check at the split).

## 6. Tests
The existing 39 meta tests stay except the Discogs and AcoustID ones (removed with their code). Added:
1. The request builder sends only artist, title and release id (hostile inputs).
2. The User-Agent is exactly "Harvesta/1.1".
3. Gap and backoff: a 503 then a 200 succeeds on the second try; three 503s end the song with "busy" and store nothing; Retry-After honoured and capped.
4. Only the allowed hosts are reachable (any other host is refused before sending).
5. A known release id skips the search.
6. Applied, review, rejected, not found, with fixtures.
7. Fills only empty fields; Forget removes only what the lookup put; a hand-typed field survives both.
8. The cover cap and the disk budget (stops at the budget).
9. DJ power mode refuses; on a fresh install the whole-library run is off.
10. An old `metadata.txt` with Discogs keys loads without error and the keys are dropped.
No test makes a network call; the Fixtures fetcher is the only one used.

## 7. Size and split
M overall (the code exists).
- Step A (S-M): merge v1.2-metadata onto the 1.1 line, remove Discogs, AcoustID, the fingerprinter and the related-lists UI with their Cargo.lock crates, set the User-Agent, restrict the hosts. Full suite at the tip. Files: meta/*.rs (delete fingerprint.rs, trim sources.rs, related.rs, client.rs), ui_meta.rs, prefs_summary.rs, ui_dialogs.rs, ui_settings.rs, Cargo.toml and Cargo.lock.
- Step B (S): backoff and Retry-After, the three-input request builder, the disk budget setting and "Clear all covers", the plain note wording, the added tests.
- Step C (S): the Yoga live check of one real song, about 5 requests 1-2 s apart on a test copy. The user's OK of 18 Nov covered a one-song lookup; re-confirm for the narrowed client, since its User-Agent changes.
Open points for the user (via Strategy), none blocking: the no-contact User-Agent risk above; the disk budget default (500 MB proposed); whether the HV-181 offline lists stay.
