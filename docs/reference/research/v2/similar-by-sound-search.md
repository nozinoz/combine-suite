# Similar-by-sound search and set analysis (DigDeeper-style)

Research only, 2026-11-18. Public pages only; DigDeeper was not reverse-engineered. Nothing downloaded or signed up. "UNVERIFIED" = not confirmed from a source. Not legal advice.

## Summary
1. DigDeeper (public page): give a track, link or set; get 100 tracks ranked by audio similarity from a ~12.3M-track catalogue (Bandcamp, Traxsource, Discogs, shops), with previews and set track-ID timelines. Small free tier; Pro 9.99 EUR/month.
2. Own-library similarity is technically small: one embedding per song (about 2.5-5 KB), a Rust HNSW index, all offline. The main blocker is model licence: most strong music models have non-commercial weights (CC BY-NC / CC BY-NC-SA); MTG sells a proprietary licence.
3. Catalogue-wide search needs audio from stores. No store was found offering a public audio-analysis API; Beatport's API is partner-gated, Bandcamp's terms are personal/non-commercial, Juno Download has closed. That means agreements.
4. Set analysis (track ID in a mix) is fingerprinting plus matching; AcoustID is free for non-commercial use only (3 req/s); Shazam-type tools handle single tracks; no tool IDs unreleased tracks.
5. Four options below with size, needs and risks. Whole-library analysis must be off by default, with time and disk cost shown first.

## 1. How sound similarity is done today

General shape: cut audio into windows, run a pretrained network, average the vectors per song, compare by cosine distance, search with an approximate nearest-neighbour index.

| Model | Licence | Size / dims | Notes |
|---|---|---|---|
| Essentia Discogs-EffNet, MAEST, MusiCNN | MTG models "CC BY-NC-SA 4.0"; proprietary licence on request. https://essentia.upf.edu/models.html | Discogs-EffNet label embedding output is 64 x 1280 (batch 64), so 1280 dims: https://essentia.upf.edu/models/feature-extractors/discogs-effnet/discogs_label_embeddings-effnet-bs64-1.json . MAEST and MusiCNN dims not stated on the page (UNVERIFIED). | Trained on Discogs labels, so a good fit for electronic music (https://replicate.com/mtg/effnet-discogs ; MAEST paper https://arxiv.org/pdf/2309.16418). ONNX versions exist. |
| MERT-v1-95M | CC BY-NC 4.0. https://huggingface.co/m-a-p/MERT-v1-95M | 95M params, 768 dims per time step, 24 kHz | Per-frame output; must be pooled. |
| LAION-CLAP | Repo shows CC0-1.0. https://github.com/LAION-AI/CLAP | Music checkpoints use HTSAT-base; dims and file sizes not on the page (UNVERIFIED). Page calls the release temporary, own risk. | Joint text+audio space (text queries possible). Check weights licence separately. |
| MuQ / MuQ-MuLan | Code MIT; weights CC-BY-NC 4.0. https://huggingface.co/openmuq/muq-mulan-large , https://www.github.com/tencent-ailab/MuQ | 24 kHz input | Newer (Jan 2025): https://arxiv.org/abs/2501.01108 |
| OpenL3 | MIT badge on PyPI. https://pypi.org/project/openl3/0.4.1 | 512 or 6144 dims (MathWorks docs: https://www.mathworks.com/help/audio/ref/openl3block.html) | Music variant exists. Weights licence not checked (UNVERIFIED). |

Laptop-CPU speed: no sourced per-song timings found (UNVERIFIED). It needs a bench on the Yoga before any promise. Cost is dominated by the model, not the index.

Rust nearest-neighbour options:
- hnsw_rs: Apache-2.0 or MIT; portable SIMD needs nightly in some versions. https://docs.rs/crate/hnsw_rs/0.3.3
- instant-distance: pure-Rust HNSW; docs.rs lists MIT OR Apache-2.0, one third-party review says the README lacks a licence, so check the repo. https://docs.rs/instant-distance , https://github.com/djc/instant-distance
- usearch, hora: licences not confirmed (UNVERIFIED).
- For a personal library, a brute-force cosine scan is likely fast enough (my arithmetic, not sourced).

Disk per song (my arithmetic): 1280 dims x 4 bytes = 5 KB (f32), 2.5 KB (f16). 10,000 songs is about 50 MB at f32; 100,000 about 500 MB. The index adds a fraction on top.

## 2. What DigDeeper says publicly
Sources: https://digdeeper.fm (page text); third-party listing https://www.saashub.com/digdeeper .
- Input: a track, a link, or a DJ set (YouTube/SoundCloud). Output: 100 similar tracks with a match percentage.
- Method: a "deep audio model" builds a fingerprint of rhythm, drums, bass and texture; genre tags, play counts and charts are not used. No model name, size or training details.
- Catalogue: nearly 12.3 million tracks from Bandcamp, Traxsource, Discogs and record shops (shares on the page add to more than 100%).
- Previews: previews of all 100 results play in the list. Whether the analysis itself uses previews is not stated (UNVERIFIED).
- Own collection: connect Bandcamp, Discogs, playlists, own files, YouTube, SoundCloud. Uploads capped at 50 (free) / 10,000 (Pro).
- Set analysis: track IDs on a timeline, similar tracks per passage, 100 tracks for the set's overall sound.
- Pricing: 3 digs without account, then one per day free; Pro 9.99 EUR/month or 65.88 EUR/year. Founders per the listing: Antonio Haas and Marc Becker.
- The Terms page content was not read.

## 3. Catalogue access beyond the own library (facts only)
- Bandcamp: terms say personal, non-commercial use; use of content beyond that needs written permission; "Content" includes data. Scraping and APIs are not addressed. Bandcamp says it will not let others train sound-generating models on an artist's music without that artist's permission. https://bandcamp.com/terms_of_use . No public catalogue API found (UNVERIFIED).
- Beatport: API v4 reported as gated to approved partners; developer-access requests reported unanswered; no official terms on previews found. Sources are community posts: https://groups.google.com/g/beatport-api/c/3qR1Uj1HnUk , https://github.com/Samik081/beets-beatport4 . UNVERIFIED until Beatport is asked.
- Traxsource: no API, affiliate or preview terms found (UNVERIFIED).
- Juno: Juno Download has closed (https://djtechtools.com/2026/06/02/farewell-juno-download/). Juno Records has an affiliate page (https://affiliate.juno.co.uk); feed/API terms not found.
- Discogs: API Terms (updated 2025-05-27) say commercial use is generally permitted but at Discogs' discretion; release fields (titles, tracklists, credits etc.) are CC0; "Restricted Data" may not be used commercially or passed to third parties; monthly dumps are CC0. Rate limit is a moving 60-second window; exact number not confirmed. https://support.discogs.com/hc/en-us/articles/360009334593 (direct fetch blocked; read via search summary). Discogs holds no audio.
- MusicBrainz: core dumps CC0; some derived dumps CC BY-NC-SA 3.0. https://musicbrainz.org/doc/MusicBrainz_Database/Download . No audio.

## 4. Set analysis (track ID inside a mix)
- Fingerprinting: AcoustID/Chromaprint. Free for non-commercial use only, max 3 requests/s, commercial use via acoustid.biz, application key plus per-user key for submissions. https://acoustid.org/webservice . Matching on DJ blends, pitch or tempo changes is weaker (general knowledge, UNVERIFIED for AcoustID).
- Shazam/SoundHound: single-track tools; about 20 manual tries for a 2-hour set per a vendor article. https://set79.com/blog/why-shazam-doesnt-work-on-dj-mixes
- set79: automated full-mix IDs, leaves gaps rather than guessing, also uses SoundCloud comments. Vendor claims. https://set79.com
- Others seen in search, not read: mixgraph.io, cyanite.ai.
- No tool can ID unreleased tracks (set79 article).
- Embedding-based ID: compare window embeddings of the mix to a catalogue. DigDeeper's set view looks like this, but its method is not stated. Against Crate it would only name tracks the user owns.

## 5. Options for Crate (neutral)

1. Offline similarity within the user's own library
   - Size: moderate. Embedding step, vector store, HNSW or brute-force search, "similar to this track" list in Crate (and optionally the Harvesta browser).
   - Needs: one embedding model whose licence fits (see section 1; user and lawyer decide), ONNX/Rust inference, a speed bench on the Yoga.
   - Risks: model licence; analysis time on big libraries; quality on a niche library unproven until a listening test; changing model means re-analysing everything.
   - Cost note: whole-library analysis must be OFF by default. Show estimated time and disk (about 2.5-5 KB per song plus model size) before starting; allow per-playlist or per-crate runs.

2. Hybrid: own-library similarity plus Discogs label/artist links to records not owned
   - Size: option 1 plus a Discogs lookup layer: match owned tracks to releases, then offer more-from-this-label/artist links.
   - Needs: Discogs API key, release matching (tags, MusicBrainz/AcoustID), cache, link-out to store pages.
   - Risks: Discogs terms (Restricted Data, discretion on commercial use), rate limit, matching errors; records not owned are linked by label/artist, not ranked by sound.

3. Catalogue-wide search via agreements
   - Size: large. Ingest millions of tracks, analyse previews or supplied audio, host vectors and an index, keep it updated; likely server-side, which conflicts with offline-first unless shipped as a downloadable index.
   - Needs: agreements with stores (Beatport partner access, Traxsource, Bandcamp artist/label permission), audio access terms, storage and compute, preview/sales links.
   - Risks: store terms on audio analysis unclear or restrictive; DigDeeper already covers about 12.3M tracks; ongoing cost; Bandcamp's artist-permission stance on model use.

4. Link out to DigDeeper
   - Size: very small. A "find similar on DigDeeper" action that opens the site for the selected track.
   - Needs: a browser open; no deep-link or API format found (UNVERIFIED), so ask them before relying on one or using their name.
   - Risks: third-party dependency; track details leave the app (send only what the user chooses); site and pricing can change; free tier is limited (3 digs, then one per day).

Open questions for the user: which model-licence route; target library size; whether web calls beyond Discogs are acceptable in an offline-first app.
