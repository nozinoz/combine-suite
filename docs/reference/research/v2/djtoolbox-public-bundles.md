# thedjtoolbox.com: static analysis of the public front-end bundles

Date: 2026-11-16. Method: static read only (Read, Grep, node regex slicing) of files already downloaded; nothing executed, no network requests. The owner gave permission to analyse the site's code. Facts only; no code copied beyond short identifiers.

Labels: **observed** = in the files; **inferred** = reasoned from what the files show.

Files read (all under the session scratchpad `djtoolbox-site\`): `assets_index-CdS__JV9.js` (1.09 MB React bundle), `boxes.js`, `beacon.js`, `beta-note.js`, `genres.js`, `library_lib.js`, `prepdesk_pocket.js`, `decks_qr.js`, `factory_melodymill.js`, `cratebox_index.html` (141 KB, inline script), `decks_vendor_SignalsmithStretch.js`, `library_vendor_lame.min.js`.

## 0. Coverage limits (read this first)

- `cleaner_index.html`, `dupes_index.html`, `factory_index.html`, `prepdesk_index.html`, `stems_index.html` are **byte-identical** (same md5, 4650 bytes): the React SPA shell, not the real tool pages. The real pages (Duplicate Finder, Library Cleaner, Prep Desk, Stem Splitter, Sound Factory, plus BoothBox `/decks/`, `/b2b`, `/pocket/`, Edit Studio, Intro maker, Vault, Relink, Playlist tools) were therefore **not captured**. Their inline scripts hold most of the DJ algorithms the brief asked about (duplicate rules, name cleaning, BPM/key analysis, auto cues, stem model, rekordbox XML, USB check).
- Consequence: items 2 (stems model), 3 (duplicate rule, key detection, auto cues, rekordbox XML) are **not answerable from this set**. Where the site's own text states something (privacy page, tool blurbs) it is quoted as a claim and marked so.
- A prior partial note `djtoolbox-tool-pages.md` in this folder lists Prep Desk function names (parseTag, parseM1/parseM2, geobM2, mp3SeratoShift, rewriteMp3, makePeaks, checkFile, wavInfo ...) from the real `/prepdesk/index.html` (about 94 KB inline script). Re-capturing that and `/dupes/`, `/stems/`, `/cleaner/`, `/factory/`, `/decks/` is the next step to close the gaps.

## 1. Architecture

**Front end (observed)**
- React 19.3.0 + react-router 7.18.4 (`__reactRouterVersion`), Tailwind-style utility classes, built with Vite on Rolldown (comment link `rolldown.rs`). Footer stamps "Frontend built 2026-11-11T15:06:30Z".
- One SPA (`/assets/index-*.js`) for the account, billing and job-based PrepBox tools. Everything else is **separate static HTML/JS apps** loaded by hard redirect (component `G`) or an iframe: `/decks/` (BoothBox, in an iframe with `allow="autoplay; midi; fullscreen"`), `/cratebox/`, `/factory/`, `/prepdesk/`, `/dupes/`, `/cleaner/`, `/stems/`, `/relink/`, `/playlist-match/`, `/playlist-import/`, `/edit-studio/`, `/intros/`, `/vault/`, `/presskit/`, `/b2b`, `/pocket/`, `/gigs/`, `/links/`, `/studio/`, `/clips/`, `/posts/`, `/owner/`, `/learn/`.
- Shared plain-JS layer on every page: `boxes.js` (custom elements `<box-switch>`, `<site-menu>`, `<box-nav>`, welcome/backup/beta banners), `beacon.js`, `beta-note.js`, `genres.js`. Shadow-DOM styled web components so pages cannot break the menu.
- PWA: manifest, "Add to Home Screen" prompt and iOS instructions; no service worker registration found in the bundle (BoothBox "offline mode" is a plan feature sold separately, "open online once every 30 days").

**Routes in the SPA (observed)**: `/`, `/home`, `/all`, `/login`, `/signup`, `/early-access`, `/reset-password`, `/prepbox`, `/prepbox/{clean,mix,transition,convert,bpm-lock,crate-converter,batch-rename,drops,master}` each with `/:id` for the job page, `/prepbox/job/:id`, `/boothbox`, `/boothbox/start`, `/virtual-decks`, `/billing`, `/pricing`, `/account`, `/support`, `/troubleshoot`, `/bugs`, `/privacy`, `/terms`. Redirect-only routes: `/toolbox`, `/app`, `/beatbox`, `/poolbox`, `/owners`, `/soundfactory`, `/cleaner`, `/dupes`, `/stems`, `/cues`, `/prepdesk`, `/relink`, `/intros`, `/playlist-*`, `/presskit`.

**Site structure (observed, `zr` "All tools" list)**: six "boxes". PrepBox (studio tools), BoothBox (browser decks, Live, B2B, AI MIX, phone remote, club CDJ view, request QR, MC Box, Phone Controller), CrateBox (independent-artist music), BeatBox (Sound Factory, Drum Kit Forge, Chop Shop, Melody Mill), BizBox (press kit PDF, gig calendar, contracts, invoices, link-in-bio, DJ Booker), ContentBox (video studio, mix clip maker, post/story makers).

**Tools and price (observed `Pr` list)**
| Tool | Price shown | What it does (per blurb) |
|---|---|---|
| Edit Studio | free in beta, then $1.99/mo, included in DJ Producer | tracks on a beat grid, "tempo matching that keeps the key", stems, mixer, effects, export WAV/MP3 |
| Intro & Outro Maker | 3 credits (first free) | beat intros/outros cut on the bar grid |
| Clean Edit Maker | 1 credit per song | lyrics box, tap words to mute, clean version |
| Stem Splitter | free for subscribers, 2 free tries | 2 or 4 stems, "runs on your computer, nothing uploaded" |
| Transition Maker | 1 credit | blend two songs |
| Batch Genre Sorter & Name Cleaner | 1 credit, up to 100 songs | filename clean, genre sort, ZIP |
| Audio Converter | free | MP3/WAV/FLAC/M4A/OGG |
| BPM Lock | 1 credit per batch, up to 10 songs | stretch to one target BPM |
| Duplicate Finder, Prep Desk, Library Cleaner, Missing Song Fixer, Playlist to Crate, Playlist Importer | free | browser-side library tools |
| Crate Vault | free in beta | online backup of music and library files |
| Serato/Rekordbox crate converter | 2 credits | four directions (see below) |
| Cocktail/Dinner Mix | 1 credit | up to 50 songs into one MP3 with fades |
| Mastering Studio | 2 credits per song | loudness master |
| DJ Drop Maker | coming soon | |

**Backend API (observed from the client; methods per code)**. Server looks like FastAPI/Python (comments cite `api/app/routers/live.py`, `api/app/routers/pool.py`, `worker/pipeline/toolbox/crateconvert.py`) with a job worker and queue lanes (inferred).
- Auth: `POST /api/auth/{request,signup,signup-verify,signup-resend,login,logout,reset-request,reset-verify,complete-account}`, `GET /api/auth/{config,me}`, `POST /api/auth/account/{username,password}`, `POST /api/early-access`.
- Jobs: `GET /api/jobs`, `POST /api/jobs` (clean edit), `GET /api/jobs/:id`, `POST /api/jobs/{mix,transition,convert,bpmlock,crateconvert,batchrename,stage}`, `POST /api/jobs/:id/{lyrics,transition-preview,beat-grid,master-preview}`, `PATCH /api/jobs/:id/review`, `GET /api/jobs/:id/{download,original,editlab,input/N}`.
- Billing: `GET /api/billing/{catalog,client-token,bizaddon,history}`, `POST /api/billing/{buy-credits,subscribe,cancel-subscription,bizaddon/subscribe,bizaddon/cancel}`.
- Misc: `POST /api/bugs` (+ `GET /api/bugs/{mine,all}`, `PATCH /api/bugs/:id`, screenshot), `POST /api/support`, `POST /api/troubleshoot/chat` (LLM help bot), `GET /healthz`, `POST /api/beacon`, `POST /api/factory/melody/start`, `/api/messages/unread`.
- BoothBox remote: `POST /api/decks/remote/pocket/new`, `POST /api/decks/remote/:code/to-phone?k=`, `GET (SSE) /api/decks/remote/:code/host-events?k=`.
- CrateBox: `/api/pool/{start,me,picks,charts,stats,notifications,notifications/count,notifications/read,feedback}`, `/api/pool/tracks[...]` (list, get, post multipart, delete, `/play`, `/played`, `/report`, `/comments`, `/feedback`, `/unlock`, `/download-all`), `/api/pool/files/:id/{preview,download}`, `/api/pool/stems/:id/{preview,download}`, `/api/pool/artists/:u` (follow), `/api/pool/challenges[...]`.
- Job model (observed): status values `queued, separating, transcribing, flagging, building, review, rendering, done, failed, expired`; `queue_position`, `lane`, `progress`, `analysis`, `options`, `flags`, `preview_url`. Client polls `GET /api/jobs/:id` every 3-4 s (Pi poll helper: 2 s step, 180 s timeout for previews). Two-step flow: upload, server analyses, user reviews (`review` state), then `PATCH review` starts the paid render.

**Auth (observed)**: email + username + password, or magic link; sign-up needs an emailed code (`signup-verify`); Cloudflare Turnstile widget (site key delivered at runtime by `/api/auth/config`, not in the bundle); `invite_only` flag from config sends logged-out users to `/early-access`; session cookie (`credentials: include`). `GET /api/auth/me` returns `plan, total_credits, sub_credits, purchased_credits, queue_lane, beta, is_master, cratebox_open, batch_upload, username`. Cookie `djtb_view_as=user` lets the owner preview as a member.

**Credits and billing (observed)**
- Credit packs: Single 1 = $1.99 (regular $2.99), 5 = $7.49, 10 = $12.49, 25 = $24.99, 50 = $42.49, 100 = $75 ("launch prices"; regular $2.99 per credit). Credits bought never expire.
- Plans: The Opener $9.99 (20 credits/mo), The Headliner $19.99 (40, WAV, batch upload, offline BoothBox), The DJ Producer $29.99 (60, 2 GB CrateBox, Melody Mill unlimited, 110 BeatBox sounds), DJ Business Owner $44.98; Business add-on $14.99. File retention 1 / 7 / 30 / 90 days (`Mr`). Queue lane per plan (priority, top priority).
- Two balances: monthly "sub" credits and "purchased" credits; 3 free trial credits go to purchased. "Credits are deducted only when the job finishes" (UI title) and "charged when the render completes" (BPM lock); crate converter: analysis free, charge when the converted library is ready; batch rename: "Nothing is charged until you press Zip everything".
- BeatBox sound currency (separate allowance): one-shot 1, loop 4, bass/melody 6, 16-pad kit 16; beyond allowance 1 credit = 10 sound units. MC Box line: 1 credit past allowance.
- Client sends only `pack_sku` / `plan` plus a Braintree payment-method nonce; the price is decided by the server. 402 + code `insufficient_credits` (with `needed`) is surfaced.
- Payment: Braintree Drop-in with client token from `/api/billing/client-token`; SDK pieces bundled: braintree-web 3.123.2 (client, hosted-fields, paypal-checkout, venmo, apple-pay, google-payment, three-d-secure, vault-manager). Text: "Secured by Braintree. PayPal, Apple Pay, cards."
- Error codes handled in the client (so enforced server side, inferred): `insufficient_credits, attestation_required, no_files, too_many_files, file_too_large, unsupported_file_type, captcha_required, captcha_failed, rate_limited, batch_not_allowed, need_two_files, not_found`. Every upload needs a rights-attestation checkbox (`attestation=true` form field). 429 text: "started a lot of jobs in the last hour".

**Analytics (`beacon.js`, observed)**: random id (`crypto.randomUUID`) in localStorage `djVid`; `POST /api/beacon` JSON `{vid, path, ref, utm, camp, tz, mobile}`; `ref/utm/campaign` only on the first ping of a visit (sessionStorage `djVisit`); pings on load, on path change (2 s poll for SPA navigation), every 60 s, and on tab-visible; skips pings when hidden; skips the BoothBox iframe. Header says "no cookies, no outside services"; it sends same-origin credentials, and the privacy page says visits are linked to the account when signed in. No third-party analytics SDK (no GA, Sentry, PostHog) in any file.

## 2. Browser versus server, per tool

Source of truth here: the privacy page text inside the bundle plus tool blurbs and the API calls. Marked claim = site's own statement.

| Tool | Where it runs | Evidence |
|---|---|---|
| Stem Splitter, BoothBox stems | **Browser** (claim: "runs on your computer, fastest with a graphics card"; engine "downloaded from Hugging Face" per privacy table) | No stem endpoint in the API list for the standalone tool. Model name, ONNX/WASM, size, URL: **not in captured files** (stems page not captured). "Fastest with a graphics card" suggests WebGPU (inferred). |
| Clean Edit Maker | **Server** (upload) | Statuses `separating, transcribing, flagging`. Privacy table: Deepgram and Groq speech-to-text on the song audio, Genius lyric lookup; user can paste lyrics (`/lyrics`). A **server-made stem pair** (mix + instrumental) is fetched to the browser; the browser then plays a clean preview by crossfading between them (below). RunPod "when used" for heavy jobs. |
| BPM Lock | **Server** | Upload, `detected_bpm` per track returned in `analysis.tracks`, user can correct, then render. |
| Transition Maker | **Hybrid** | Songs uploaded; browser re-downloads both inputs (`/input/0`, `/input/1`), decodes with Web Audio and draws waveforms and markers; the render and the 30 s preview (`transition-preview`) are server. |
| Mastering | **Server** | Analysis returns `lufs, true_peak_dbtp, crest_factor, original_peaks, preview_peaks`; 30 s free preview rendered server side; browser only draws peaks and A/B plays. |
| Mix maker | **Server** | up to 50 files (staged upload `/api/jobs/stage` with token and XHR progress, timeout 900 s). |
| Converter | **Server** | formats mp3/wav/flac/m4a/ogg; bitrates 128/192/256/320k; WAV bit depth sent as `wav_bitdepth` (default 16); sample rates keep/44.1/48/96 kHz; 10 files max, 250 MB each. |
| Batch rename + genre sort | **Server** (uploads the audio files) | returns per file `suggested` name and `genre`; client then lets the user override, create "boxes" and download ZIP. |
| Crate converter | **Server** (uploads the `_Serato_` folder as ZIP up to 100 MB, or rekordbox.xml) | Directions s2r, r2s, s2t (Traktor), s2m (VirtualDJ / Engine DJ / djay playlists). Text: crates/playlists and track locations only, "Cue points and loops don't transfer in this version". Windows needs a drive letter C-Z, Mac an external volume name. |
| Dupes, Prep Desk, Cleaner, Relink, Playlist tools | **Browser** (claim "nothing is uploaded") | `library_lib.js` and `prepdesk_pocket.js` use File System Access API, no upload. |
| Pocket Crates | **Browser + direct device link** | WebRTC data channel, server only brokers the handshake (section 4). |
| Melody Mill | **Browser** | Rule-based generator, no AI, MIDI export (section 6). |
| Sound Factory / Drum Kit Forge | **Server, third-party AI** (claim) | Privacy table: ElevenLabs "new sounds for the BeatBox, from descriptions you type". Page not captured. |
| Chop Shop, BoothBox decks, analysis | **Browser** (claim: "BPM, key, beat grid" analysis and Chop Shop run in the browser) | Page not captured. |

Does anything upload audio? Yes: all job tools (clean, bpm-lock, transition, master, mix, convert, batch-rename, crate-convert zip), CrateBox uploads (up to 40 MB per version file, WAV/MP3), BoothBox Live audio stream, and an owner-only "Send for study" feature. Library tools and stems are claimed to be local. Outputs of job tools are kept 1 to 90 days by plan.

**Time-stretch library**: Signalsmith Stretch 1.3.2 (npm `signalsmith-stretch`, WASM + AudioWorklet), MIT, Geraint Luff / Signalsmith Audio; comment says "used by BoothBox for KEY LOCK / MASTER TEMPO and key shift". Its API shows `inputTime, schedule, configure, presetDefault/presetCheaper, splitComputation, blockMs`. This is almost certainly also what "tempo matching that keeps the key" uses in the Edit Studio (inferred, Edit Studio not captured).
**MP3 encoding**: `library_vendor_lame.min.js` is lamejs (`Mp3Encoder`, `WavHeader`, LAME 3.98 era port, LGPL upstream; no licence header in the file; version not stated). Used by the library/prep pages for in-browser MP3 (inferred from filename `library_vendor`).

## 3. DJ-specific algorithms visible in the code

### 3.1 Clean Edit "find repeats" (spectral self-similarity) - bundle functions `ui`, `di`, `li`
Used so one tap on a flagged word can also mute the same word when the chorus repeats (observed: `findRepeats(t)` on the preview ref).
- Mono mix: all channels averaged; resampled by **decimation (take every `sampleRate/11025`-th sample, no low-pass)** to 11025 Hz (`ri`).
- Frames: 512-sample Hann window (`ai`), hop 256 (`ii`), so about 43.07 feature frames per second.
- Per frame: radix-2 FFT (`li`, in place), then **24 log-spaced bands from 60 Hz to 5 kHz** (`oi`=24; band edges `floor(60*(5000/60)^(k/24) / (11025/512))` FFT bins, at least 1 bin wide), feature = `ln(sum power + 1e-9)` per band. Result cached per AudioBuffer.
- Search (`di`): take a **4 s window** (172 frames) centred on the clicked time; slide over the whole song; score each position by **Pearson correlation** of the 24-band log-energy windows (window length x 24 values flattened); skip positions within one window of the query (`-1`); keep scores **>= 0.82**; sort by score; greedy non-maximum suppression (accept a hit only if no earlier hit is within one window). Returns the times of the repeats.
- This is a cheap chroma-free "same music" matcher; it needs the repeats to be near sample-identical (loop-based tracks).

### 3.2 Clean-preview playback (Clean Edit page)
- Two buffers (full mix, server instrumental/vocal-removed) played in lockstep, two gain nodes. For each muted span the mix is ramped to 0 and the instrumental ramped to 1 with a **10 ms** (`fi=.01`) linear ramp both ways, so a muted word drops out of the vocals only while the music continues.
- Mute span padding (`Ci`): **60 ms** each side for word-timed words, **120 ms** when the timing source is `line` or `estimated`, clamped by neighbouring words.
- Word match: lowercase, strip non `a-z0-9*`, match flag label by overlap; "echo" flags (`echo_of`) are repeats of a flagged word (the 3.1 matches). User-marked spans get label "marked by you".

### 3.3 Mastering presets and "smart" recommendation (client side, observed)
- Presets: Club Loud (target -8 LUFS, loudness 7, punch 7, brightness 6), Clean & Balanced (-10, 5/5/5), Gentle Lift (-12, 4/4/5). Three sliders loudness, punch ("glue compression and drive"), brightness ("top-end presence and air").
- Recommendation rule from analysis (`lufs`, `crest_factor` default 10, `true_peak_dbtp` default -3): LUFS < -14 -> Club (7,7,6); LUFS < -11 -> Balanced (6,6,5); LUFS > -9 -> Gentle (4, punch 3 if crest < 6 else 4, 5); true peak > -1.5 dBTP -> Balanced (4,5,5); else Balanced (5,5,5).
- CDJ-safe option -> WAV 44.1 kHz/16 bit ("Club Safe"). The loudness measurement itself is server-side.

### 3.4 BPM Lock rules (observed)
- Target BPM input range **60 to 200**, default 128 (`ra, ia, aa`), clamp function on blur. Source BPM per track from server `detected_bpm`, editable (min 1, step 0.1). Ratio = target / source; **flag if outside 0.5 to 2.0**; shows `x0.xxx`. "Pitch stays put" (time-stretch only). Detection algorithm itself is server-side, not visible.

### 3.5 Genres and sorting
- `genres.js`: one list for Live, B2B, BoothBox and CrateBox: 4 main groups (EDM 34 styles, Open Format 24, Hip Hop 13, Other 9). Server keeps an identical list (`STYLES` in live.py), "change both together" (observed comment).
- Batch sorter fixed "boxes" (26): Unsorted, House, Tech House, Techno, Trance, EDM, Hip-Hop, R&B, Pop, Top 40, Throwbacks, Latin, Reggaeton, Afrobeats, Amapiano, Drum & Bass, Dubstep, Disco, Funk, Soul, Jazz, Rock, Country, Remix, Mashup, Other; `Unsorted` always sorted last; user can rename or add boxes ("New box N") and drag songs. How genre is **detected** is server-side ("detect genres from your files" - likely from tags); name-cleaning rule is server-side ("no underscores, no junk tags"). Not in captured files.

### 3.6 Title and artist matching (Playlist to Crate), `library_lib.js` `LibTools.match` (observed, exact)
- `fold`: Unicode NFKD, strip combining marks, lowercase, `&` -> "and", apostrophes removed.
- `baseTitle`: drop everything after " - " (hyphen with spaces), drop any `()[]{}` group, drop from `feat|ft|featuring|with` to the end, keep alnum words.
- `VERSION_WORDS` (27 words and phrases): clean, dirty, explicit, intro, outro, extended, edit, radio, quick hit, short, acapella, instrumental, remix, mix, version, redrum, transition, club, dub, vip, bootleg, rework, remaster(ed), live, acoustic, hype, intro/outro.
- `artists()`: split on `, ; / & and x vs feat ft featuring with`, words > 1 char.
- `score(want, have)` 0-100: title equal 70; one is a prefix of the other 52; word overlap ratio >= 0.8 gives 45, else 0 (no match). Artist: any artist substring in either direction (library side also searches the title text, for "Artist - Title" file names) +30; artists present on both sides but none match -25. Remix/rework/bootleg/vip/dub flag differs between wanted and library -15. Clamp 0-100.
- `version(title)` returns booleans clean, dirty (dirty|explicit), intro, extended (extended|club mix), quick hit - used to pick the DJ version of a song.
- `parseList`: header-aware CSV (column names track name / title / song / artist name(s) ...), Spotify export style; else lines "Artist - Title" (also tab separated, strips leading "1." and trailing "3:45").
- The Duplicate Finder rule (length within 2 s, quality ranking) is **not in these files**.

### 3.7 Waveform (two observed methods)
- Pocket Crates colour waveform (`peaks`): 600 buckets over the whole song; per bucket step 4 samples: **amplitude = max |x|** (normalised by the song max to 0-255) and **brightness = sum |x[i]-x[i-4]| / sum |x|**, scaled by 1/1.2 and clamped to 0-255. Base64 of 1200 bytes goes into the song's metadata JSON. Phone colours "bass red ... highs blue" from the second value (first-difference ratio is a crude spectral-centroid proxy).
- CrateBox upload waveform: 600 peaks, channel 0 only, stride 8 inside each bucket, max |x|, normalised by global max; a movable **90 s preview window** (`PREV=90`) drawn orange over a canvas; playback uses an `<audio>` element.
- Mastering and Transition waveforms: canvas, per-pixel min/max over `samples/pixel`, step `max(1, window/64)`, centred bar of height `(max-min)/2*(h-10)`.

### 3.8 Hot cues, cue handling (Pocket Crates side only)
- Cues travel as `[time_seconds (3 decimals), colour, name]` per hot-cue slot (null for empty slots) taken from `PrepDesk.cues(song).hot`; no auto cue point generation or Serato GEOB cue parsing in captured files (it is in the uncaptured Prep Desk script: `parseM1/parseM2, geobM2`).
- Phone side changes come back as ops applied with `PrepDesk.apply(list, resolver)`; songs resolved by id, else by file name only if unique.

### 3.9 Key, beat grid, auto cues, USB check, rekordbox XML
Not in the captured files. Server-side beat grid exists (`POST /api/jobs/:id/beat-grid` "setManualBeatGrid" lets the user fix it by hand). Key shown only as stored string in CrateBox (`key` free text field).

### 3.10 Misc exact numbers
- Pocket quality presets: Tiny 16 kbps AAC-HE (mp4a.40.5, 44.1 kHz mono; fallback AAC-LC 22.05 kHz mono 24 kbps), Small 32 kbps (HE stereo; fallback LC 22.05 kHz mono), Medium 64 kbps AAC-LC stereo 44.1, High 96 kbps. Size estimate: WAV/AIFF bytes/176400 s, FLAC bytes/90000, other bytes*8/256000; rough time: 0.8 s shrink per song, 4 MB/s Wi-Fi.
- QR maker: byte mode, EC level M, versions 1-6 (max 106 chars), Reed-Solomon over GF(256) (0x11d), follows ISO 18004 as in Nayuki's reference, "finder-look-alike penalty left out".
- ZIP writer in browser: stored (no compression), CRC-32 table, UTF-8 names flag.

## 4. Library formats: Serato, Pocket Crates (`library_lib.js`, `prepdesk_pocket.js`)

**Serato (observed, exact method)**
- Records = 4-byte ASCII tag + 4-byte big-endian length + payload. Tag first letter gives type: `o` nested records, `t`/`p` UTF-16BE text, `u` u32, `s` u16, `b` byte. Source credited in the header: Mixxx `seratofeature.cpp` and the site's own `crateconvert.py`.
- `database V2`: first record must be `vrsn` (else error "not a Serato database V2 file"); one `otrk` per song with `pfil` (path), `tsng` title, `tart` artist, `talb`, `tgen`, `tbpm`, `tkey`, `tlen`, `tsiz`, `bmis` (missing flag byte).
- `.crate`: `vrsn "1.0/Serato ScratchLive Crate"`, `osrt` (`tvcn song`, `brev 0`), `ovct` column records for song, artist, bpm, key, album, length, comment (each `tvcw "0"`), then one `otrk` -> `ptrk` per song. Crate name = file name only; sub-crates use `%%` (`House%%Deep.crate`).
- Paths: no leading slash, relative to the drive of the `_Serato_` folder; separator guessed from the first 500 paths (more backslash than slash -> `\`).
- **Never destroys what it does not understand**: the parser keeps every record, changed fields are rewritten and **every unknown record is written back byte for byte**; truncated files raise "looks damaged". Relink only changes `ptrk`/`pfil` and clears `bmis`.
- Writing safety: crates saved into `_Serato_/Subcrates` **never overwrite** (name taken -> "Name (2).crate"); the walker skips `_Serato_`, `_Serato_Backup` and dot folders; a persistent amber banner before every library tool says "Back up your library files first (not your music); keep the copy off the drive the tool is reading"; "close Serato first". On browsers without a writable folder picker the tool offers a ZIP with a READ ME ("Close Serato, put the .crate files in `_Serato_/Subcrates`").
- Folder access: File System Access `showDirectoryPicker` (Chrome/Edge, read and write); fallback `<input webkitdirectory>` (read-only). Audio regex: mp3, m4a, aac, mp4, wav, aif(f), flac, ogg, alac.
- Prep Desk "Save to Serato" with backup, ID3/GEOB cue writing and rekordbox export are in the uncaptured script (the prior partial note lists function names).

**Pocket Crates transfer (observed)**
- Computer side: songs decoded (`OfflineAudioContext.decodeAudioData`), encoded to **AAC in ADTS via WebCodecs `AudioEncoder`**, cached in the browser's **OPFS** (`pocket-cache/<quality>/<id>.aac` + `.json`), id = FNV-style 2x32-bit hash of `relativePath.toLowerCase() + '|' + size`, 2 parallel workers. Wake Lock on. Resumable (phone sends "have" list).
- Wi-Fi send: `POST /api/decks/remote/pocket/new` returns `{code, host_key, ice}`; link `/pocket/#code`, valid 6 h; server relays only SDP/ICE over POST `to-phone` and an **SSE** stream `host-events`. Data channel "pocket", ordered, 64 KB chunks, back-pressure at 4 MB buffered and ack window of 3 songs. "STUN, never our TURN relay" (comment): audio never touches the server.
- AirDrop bundle: file `Pocket Crates <date> [n of m].pocket` = `PCRATES1` + u32 header length + JSON `{v,part,parts,made,lib,songs:[{meta,off,len}]}` + song bytes; parts split at 1.9 GB.
- Round trip: crate edits made on the phone return as `.json` (`pocketChanges`) or over the channel, are applied in Prep Desk, then saved to Serato. Mac hidden "._" and long-path checks are in the USB check (from the earlier partial note).

## 5. BoothBox / decks / live (limited: app not captured)

Observed: `/boothbox` is an iframe of `/decks/` (query `open=phone|cdj|aimix|requests|mcbox|software` deep-links panels); requires login; viewport locked on small screens. Features named in blurbs: decks with MIDI mapping of any controller, stems, effects, AI MIX, phone remote (QR), "BoothBox Club" (two CDJ-style players + club mixer), request QR with tips, MC Box (type a line, an MC voice reads it, ElevenLabs), Phone Controller for Serato/Rekordbox/VirtualDJ (hot cues, play, loops, FX, faders), B2B Box (up to 3 DJs, each from home), Live feed with a globe, genre filters, chat (BoxChat), reactions, GIF search (GIPHY), song requests, recorded mix with tracklist, mixes on profile page `/dj/<name>`, web push notifications ("notify me when this DJ goes live").
Streaming: how the audio is carried is **not in the captured files** (WebRTC or WebSocket unknown). Privacy text: "the audio of your live set while it streams" goes to the site; "Live sets: not kept on our servers after the set ends"; "Listeners never see the names of the songs you play". The remote-control room is WebRTC data-channel with a server-brokered handshake (SSE+POST) as shown in section 4; the same pattern may carry the phone controller (inferred).
Request QR codes: `decks_qr.js` draws the QR locally ("the link is never sent to an outside QR service"); tipping provider not visible (Braintree is the only payment processor named; inferred).
Key lock: Signalsmith Stretch (section 2). Tracks can be opened in BoothBox from jobs (`/decks/index.html?job=<id>`) and CrateBox (`?pool=<fileId>`, `?poolstem=<stemId>`).

## 6. Melody Mill (`factory_melodymill.js`) and BeatBox

Melody Mill is **rule-based, no AI, fully in browser**; no samples (WebAudio oscillators + a noise buffer + DynamicsCompressor, threshold -14 dB, ratio 4). Parameters (observed):
- Key (12 pitch classes) and mode major/minor; scales as semitone sets; BPM per genre default (House 124, Tech House 126, Trap 140, Hip-Hop 90, R&B 84, Pop 118, Afrobeats 108, Drum & Bass 172, Reggaeton 95, Lo-fi 80), user can change BPM.
- Progressions as scale degrees (6 per mode, e.g. major I-V-vi-IV style `[0,4,5,3]`, minor `[0,5,2,6]`); one progression chosen at random, one chord per bar.
- Genre patterns as 16-step strings (`x` = hit) for chords, bass (also "808" mode that follows the kick hits and sometimes goes up a fifth, "roll" mode with octave jump every third note), drums kick/snare/clap/hat/open hat; swing 0 to 0.2; melody density 0.3-0.45.
- Chords: triads (7ths for R&B/Lo-fi) voiced between MIDI 53 and 70 with smooth voice leading (jump > 6 semitones pulls the top/bottom note an octave).
- Melody: 2-bar random rhythm motif (32 sixteenths, strong beats get 1.5x hit probability), repeated as A A' A'' B blocks; strong beats snap to the nearest chord tone (including +-7 degrees), others random-walk the scale (steps -2..+2), range clamped 2..11 degrees, final note on the root.
- Song mode: INTRO 8 bars (chords + hats), BUILD 8 (chords, bass, drums), HOOK 8 (all), BREAK 4 (melody + chords), OUTRO 4 (bass + drums).
- MIDI export: SMF format 1, division 96 ticks per quarter (24 per sixteenth), tempo and 4/4 meta, track per part, GM programs lead 81, pad 89, bass 38, drums on channel 10 (kick 36, snare 38, clap 39, hat 42, open hat 46), note length shortened by 2 ticks, swing added to odd sixteenths.
- Access gate: `POST /api/factory/melody/start` starts a 1-week free try; generation never calls the server again.
- Sound Factory (AI one-shots/loops "in your key and tempo") and Chop Shop are in uncaptured pages; only the privacy table (ElevenLabs) and the credit table (one-shot 1, loop 4, bass/melody 6, kit 16) describe them. How loops are tuned to key and tempo is **not visible**.

## 7. CrateBox (`cratebox_index.html`)

- Single-page hash app (`#feed #track/<id> #artist/<u> #upload #notes #me #edit/<id> #policy #charts #picks #live #challenges`), API `/api/pool`.
- Listing: feed with filters (genre list from `genres.js`, moods, energy, vocal, BPM, key as free text), Fresh picks, charts by period, artist pages with follow, comments, notifications (follows, plays, downloads at 10/50/100, remixes, votes), direct messages (`/api/messages/unread`), remix challenges (now closed: "original music only").
- Upload: multiple version files per song (versions list: Extended Mix, Original Mix, Intro Edit, Radio Edit, Clean, Dirty, Instrumental, Acapella, Dub), each MP3 or WAV up to **40 MB**, XHR with progress; fields: title, licence, access (free, follow, follow_or_pay with price default 1.50), ownership (own / uses others), genre, mood, energy, vocal, explicit, **bpm and key typed by the artist (no detection)**, description, `preview_start`, remix_of/challenge, wants_feedback. Own-music attestation box required. Free space: 300 MB, 2 GB on Producer.
- Play: `<audio>` element; "listening = the full song at 128 kbps" (comment, 2026-10-27), server re-encodes (inferred) and serves `/files/:id/preview`; waveform from server-supplied `peaks` (the 90 s preview window is the older design); play counted with `POST /tracks/:id/play` and `/played` ("tell the artist you played it"). Download = original DJ-ready files via `/files/:id/download` and `download-all`, plus stems packs `/stems/:id/download` and ZIP.
- "Free for a follow": artist can lock a download until the DJ follows them on the site and ticks platforms (Facebook, Instagram, TikTok, YouTube, SoundCloud). `POST /tracks/:id/unlock {platforms:[...]}`; code comment: **honour system**. After unlock "this song stays unlocked for you". Client intercepts download links (`gateClick`), server decides (`t.locked`).
- Moderation: reports (3 reports hides a track), strikes (1 warning + hidden, 2 uploads paused 30 days, 3 banned), payouts freeze exists in the moderator code (payout system implied, not visible), takedown by email. Owner-only tab `#mod`.
- Third parties on this page: none beyond the shared scripts (no CDN; fonts inline/system).

## 8. Third-party services (from the site's own privacy table and the code)

Observed in the privacy text: DigitalOcean (hosting, DB, files, USA), Braintree/PayPal (payments), ElevenLabs (MC/drop voices and BeatBox sound generation), Deepgram and Groq (speech to text for clean edits), Genius (lyrics lookup), Google Gemini (help chatbot, gear troubleshooter), Cloudflare Turnstile, Resend (email), GIPHY (BoxChat GIFs), RunPod (heavy audio jobs, "when used"), Hugging Face (stem engine model download to the browser) and Google Fonts (Inter, JetBrains Mono; the only third-party call visible in the page heads). Observed in bundle URLs: `challenges.cloudflare.com/turnstile/v0/api.js`, Braintree and PayPal SDK hosts (`js.braintreegateway.com`, `assets.braintreegateway.com`, `api.braintreegateway.com`, sandbox variants, `paypalobjects.com`, `venmo.com`, `pay.google.com/gp/p/js/pay.js`). No Stripe, no GA/Sentry/PostHog. The privacy page states audio is not used to train AI models.

## 9. Quality and risk observations (factual, none exploited, nothing was run)

1. **No secrets found in client code (observed)**. Searched all files for key patterns (sk_, AKIA, AIza, eyJ, token/secret assignments, Turnstile `0x4...` site key, Braintree sandbox/production tokens): none. The Turnstile site key and the Braintree client token come from the API at runtime. Good.
2. **Owner/admin flags are UI-only on the client (observed)**: `is_master` shows the "Owners Box" tile and hides owner tools in the "All tools" list; `cratebox_open`, `beta`, `batch_upload` change labels and buttons. The owner menu is a separate script `/owner/menu.js` "served to the owner only, so nobody else can find them in this file" (comment). Whether `/owner/*` and `/api/*` owner endpoints enforce the check server-side cannot be told from the client; the pattern of error codes (`batch_not_allowed`) suggests enforcement exists for at least batch. Worth a server-side review, not a finding.
3. **Client-side size and count limits** (250 MB file, 10 files converter, 100 batch rename, 50 mix, 100 MB crate zip, 40 MB CrateBox file) are repeated in the UI; server error codes `file_too_large`, `too_many_files` exist, so presumably enforced twice (inferred).
4. **Entitlements for browser-side tools are inherently soft (inferred)**: Melody Mill's 1-week trial and "2 free tries" for stems gate a generator/model that executes entirely on the user's machine. The server records the start (`/api/factory/melody/start`) but cannot stop a user from running the downloaded logic. Not a defect, a product consequence of client-side compute.
5. **Capability tokens in URLs (observed)**: Pocket Crates host key is sent as `?k=<host_key>` on POST and on the SSE URL; such query values appear in server and proxy logs and browser history. The code is valid 6 h. Moving the key to a header or body (EventSource cannot set headers; a fetch-based stream can) would reduce exposure.
6. **Unauthenticated endpoints visible from the client (inferred from calls and routing)**: `GET /api/auth/config`, `GET /api/auth/me` (returns 401 when signed out), `POST /api/beacon`, `POST /api/early-access` and sign-up/login/reset (Turnstile protected), `GET /healthz`, probably `GET /api/billing/catalog`. `POST /api/decks/remote/pocket/new` is called with no visible auth header (cookie behaviour unknown); the server answers "busy" (`j.message`), so it has a capacity limit. Standard rate limiting is implied by `rate_limited` and `captcha_required` codes.
7. **Prices are duplicated** in the bundle (`Cr`, `Tr`) and in `/api/billing/catalog`. Purchases send only the SKU, so the server price wins; a mismatch would only mislead the UI. Mention for consistency.
8. **Source comments leak internal paths and dated owner quotes (observed)**: shipped JS contains server file paths (`api/app/routers/live.py`, `pool.py`, `worker/pipeline/toolbox/crateconvert.py`) and quotes of the owner's instructions with dates. Low risk, but a minify step that strips comments would tidy it.
9. **Placeholders left in legal pages (observed)**: `[OWNER: insert support email]` and `[OWNER: insert dmca email]` in the privacy/terms text, while the privacy page promises data-access requests to that address. The owner will want to fix that before public launch.
10. **Privacy wording versus code**: `beacon.js` says "no cookies, no outside services"; it sends the session cookie on same-origin requests, which the privacy page discloses (visits linked to the account when signed in). Consistent in substance; the file header is slightly narrower than the policy. The beacon runs on every page including logged-in pages, with a 2 s timer loop.
11. **User audio goes to third parties for clean edits (observed in privacy table)**: Deepgram, Groq, and RunPod receive song audio; the policy discloses this and says audio is not used for AI training "as far as their terms allow us to control". Reasonable, and it is exactly the area where DJs ask questions.
12. **CrateBox rights model**: original-music attestation, 3-report auto-hide, takedown flow, strikes: sensible. The follow-gate uses self-reported platform ticks (honour system, stated in the code comment): fine as a social mechanic, not as a verified follow.
13. **Hygiene positives (observed)**: HTML-escaping helper `esc` used in templated HTML in CrateBox, boxes.js and the Pocket page, `postMessage` origin check in the CrateBox live iframe, Shadow DOM for the shared menu, `noopener` on the BoothBox link, payments by Braintree nonce only (the site never sees card data).

## 10. Ideas to bring home for Harvesta and Crate (in spirit, no code)

1. **Never-destructive Serato library handling** (byte-preserving record parser, rewrite only what changed, never overwrite crates, skip `_Serato_Backup`, mandatory "backup first" banner, "(2)" suffix on name clash). Why: the exact trust model a library/prep tool (Crate) needs; add a pre-write snapshot and a dry-run diff.
2. **Per-bucket "brightness" colour waveform from a first-difference ratio** (loudness + a 1-byte colour value, 600 buckets, base64 in metadata). Why: cheap, no FFT, gives a Serato-like bass-red/high-blue wave; compare with Harvesta's own band-split waveform.
3. **Title/artist/version scorer with a numeric 0-100 score** (base title strip, remix flag penalty, version-word list, artist split on `x`, `vs`, `feat`). Why: Crate's playlist-to-crate, duplicate and "have I got the clean version?" features need a transparent scoring rule; the weights here (70/52/45, +30/-25, -15) are a usable starting table.
4. **Pocket Crates**: phone preview library via AAC-HE shrink, direct WebRTC link with server-brokered handshake only, resumable "have list", AirDrop bundle format. Why: a no-cloud "prep on the phone" path is a strong Crate story and avoids storing the user's music.
5. **Two-step jobs with free analysis and charge on completion** (upload, free analysis, review screen, then paid render; credits deducted when the job finishes; free 30 s preview for mastering). Why: removes purchase anxiety; the same review-then-commit flow fits Harvesta's edit/export features.
6. **Mastering advisor from three measurements** (LUFS, crest factor, true peak) mapped to three named presets with a plain-language reason string. Why: tells the DJ why; easy to copy for a loudness-match feature.
7. **Spectral repeat finder** (24 log bands 60 Hz-5 kHz, 11.025 kHz decimated, 4 s window, Pearson >= 0.82, NMS) as a cheap way to find "the same chorus again" for loop-based tracks. Why: could drive auto-loop/auto-cue suggestions for repeated sections without full beat tracking.
8. **Clean-preview by stem swap with 10 ms ramps and 60/120 ms padding**; mute only the vocal stem. Why: a real-time "clean mode" for Harvesta decks if stems are available; the numbers are a good first guess.
9. **BPM lock with a visible ratio and a "x0.5 to x2.0" warning, user-correctable source BPM**. Why: simple UX that stops silent bad stretches; Harvesta's sync could show the same ratio.
10. **Melody Mill style rule-based generators as a free, offline feature** (genre pattern strings, voice-leading rule, MIDI export). Why: tiny code, no AI cost, useful for a future Combine Pro "block"; the pattern-string format is easy to author.
11. **Crate converter scope honesty** ("crates and locations only, cues and loops do not transfer") and four targets (Serato, Rekordbox, Traktor, VirtualDJ/Engine/djay playlists). Why: confirms demand for cross-DJ-app moves; state the limits up front as they do.
12. **Operational practices worth copying**: shared header script for all pages with a beta tag per tool, a "tell us" bug link on every tool, queue lanes by plan, file retention by plan, clear per-tool price tags. Why: low-cost trust and support signals.
13. **Genre list as one shared file used by the front end and server** (with a "change both together" note). Why: avoid drift; for Crate keep one canonical taxonomy and map tags to it.

## Appendix: quick identifiers
`ui/di/li` (repeat finder), `ri/ii/ai/oi` (11025, 256, 512, 24), `fi=.01`, `xi=.06`, `Si=.12`, `Aa` (mastering advice), `ra/ia/aa` (60/200/128), `V` (API client), `B` (fetch wrapper), `Vn` (error text map), `Cr/Tr` (packs/plans), `Pr/zr` (tool lists), `LibTools.serato/folder/match/zip`, `PocketSend`, `window.vdQr`, `DJT_GENRES`, `<box-switch>`, `<site-menu>`, `<box-nav>`.
