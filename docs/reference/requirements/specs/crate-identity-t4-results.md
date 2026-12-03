# Crate T4: track identity (V2-C5), results

This is task T4 of [crate-record.md](crate-record.md), section 2.
- **Who and where:** DEV2, 14 Nov 2026, on the mini PC.
- **What it is:** a standalone Rust crate, `crate_identity`, using blake3 1.8.7 from crates.io; about 1,130 lines with the tests and the timing program.
- **Where it is:** outside the repo, in `C:\Claude\ArtCraft\v2-measure\c5-crate-identity\` (`src\lib.rs`, `src\hasher.rs`, `src\watch.rs`, `src\tests.rs`, `src\bin\sample_run.rs`, `SOURCES.txt`, `results\run1\`).
- **Tests:** 10, all passing.
- **Timing run:** strictly read-only, on 299 of the 714 audio files in `C:\HvCapture\carbon-music-stage`, the user's music copy.
  - Files were opened for reading only, and each file's size and modified time were checked unchanged afterwards: 0 changed.
  - The output was written only to the private folder.

## 1. What is built

| Part | What it does | Spec |
|---|---|---|
| Payload readers | **MP3**: from the end of the ID3v2 tag (repeated tags and the footer flag handled) to the start of the ID3v1, APEv2 or Lyrics3v2 tags at the end, in any order. **FLAC**: the frames after the last metadata block (a stray ID3v2 in front or an ID3v1 at the end also handled), plus STREAMINFO's MD5 as `pcm_md5`; an all-zero MD5 is not kept. **WAV**: the `data` chunk (odd-size padding, RF64 with `ds64`). **AIFF**: the sound data of `SSND` after its offset field. **M4A**: every `mdat` box, in order (32-bit, 64-bit and to-end sizes) | 2.2 "what audio payload means" |
| Level 0, stat key | Size and modified time in ns | 2.2 |
| Level 1, `quick_id` | BLAKE3 of the payload length plus three 64 KiB samples (start, middle, end); the whole payload when it is under 192 KiB | 2.2 |
| Level 2, `audio_hash` | BLAKE3 over the whole payload in 1 MiB reads, with a stop check between reads | 2.2 |
| MP3 class | a: no Xing/Info frame. b: Info with a LAME tag whose CRC-16 checks. c: Info with no LAME tag, a Lavc/Lavf encoder, or a bad CRC. The LAME delay and padding are read | 3.3, IR-078 |
| Background hasher | Level 2 for a file list, in Windows background mode (lower CPU and I/O priority), with progress counters, a stop flag, and an append-only journal. The next run skips files already done (same size and time) and hashes again files that changed. A stop in the middle of a file leaves that file for next time | 2.2 "Cost" |
| Stat watcher | The start-up check: one stat per known path, giving unchanged, changed, or missing | 2.4 |

## 2. Tests

| Test | What it proves |
|---|---|
| `blake3_is_the_reference_one` | The empty-input BLAKE3 vector |
| `mp3_tag_edits_keep_the_identity_and_an_audio_change_does_not` | Same `quick_id` and `audio_hash` with no tags, with ID3v2 + ID3v1, and with a 50 KB ID3v2 + APEv2 + ID3v1. The payload hash equals BLAKE3 of exactly the audio frames. One audio byte changed changes both hashes |
| `quick_id_is_a_candidate_not_proof` | A byte changed between the samples leaves `quick_id` equal and changes `audio_hash`, as the spec says ("not proof") |
| `mp3_classes` | b (valid LAME CRC), c (bad CRC), c (Lavc), a (no Info frame); delay 576 and padding 1234 read back |
| `flac_metadata_edits_keep_the_identity_and_its_md5_is_read` | A larger VORBIS_COMMENT and an ID3v1 at the end leave the identity unchanged; the MD5 is read; an all-zero MD5 is not kept |
| `wav_and_aiff_keep_the_identity_across_info_chunks` | LIST chunks before and after `data`, and an odd-length chunk; AIFF NAME chunk; the same sample bytes give the same hash in WAV and AIFF |
| `m4a_keeps_the_identity_across_metadata_and_handles_large_and_several_mdat` | A bigger `udta`, a 64-bit `mdat`, and two `mdat` boxes hashed in order |
| `the_background_hasher_continues_where_it_stopped` | 3 files, then a torn journal line, then the rest only; missing and non-audio files are reported; nothing left to do; a changed file is hashed again; a stop flag stops it |
| `the_stat_watcher_sees_unchanged_changed_and_missing` | All three verdicts |
| `files_that_are_not_what_they_say_are_refused` | A broken FLAC, WAV and M4A are refused with a reason; a .txt is "not an audio format" |

## 3. The timing run (mini PC, warm OS cache)

| Measure | Result |
|---|---|
| Stat watcher, all 714 files | 14–16 ms the whole folder (20 µs a file); 714 unchanged |
| Payload reader (headers and tags) | median 0.75 ms, p99 1.2 ms, max 1.7 ms |
| `quick_id` (192 KB read) | median 0.70 ms, p99 0.99 ms, max 1.4 ms |
| `audio_hash` (whole payload) | median 10.4 ms, p99 36 ms, max 130 ms; 8,664 MB in 4.5 s, so **about 1.9 GB/s**. It is CPU-bound in BLAKE3 here: FLAC and WAV 2.4 GB/s, MP3 1.8 GB/s, M4A 1.7 GB/s |
| Payload share of the file | FLAC 99.2%, MP3 99.0%, WAV 100%, M4A 93.8% |
| FLAC STREAMINFO MD5 set | 137 of 137 |
| MP3 classes | a 6, b 113, c 15. Of the c files: 10 are Lavc/Lavf encodes (their tag CRC is valid), 4 have a LAME tag whose CRC does not check, and 1 has an Info frame with no LAME tag. Every LAME tag has delay 576 |
| Same `audio_hash` | 1 group: two FLACs whose files differ by 27 KB of metadata but whose audio is byte for byte the same. It is **one record with two paths** (2.5), and it shows the tag-independence on real files |
| `quick_id` equal but `audio_hash` different | 0 |
| Unreadable | 0 |

The OS file cache held most of the files: the mini PC has 28 GB of memory and the folder is 22 GB. A first read from a cold disk is limited by the disk, not the hash. The Yoga run should measure one pass right after a restart.

## 4. Findings for the spec

1. **Tag-independence holds on the user's own files.** Two copies of one FLAC with different tags get the same identity.
2. **Level 2 is cheap on an SSD.** At about 1.9 GB/s, hashing is CPU-bound, so a 100,000-file library (about 800 GB) takes roughly 7 minutes if the disk keeps up. A hard disk at 100–200 MB/s takes 1–2 hours, which is why it runs in the background, as 2.2 says.
3. **Level 1 at scan time costs about 1.5 ms a file warm** (the payload walk plus 192 KB read). That is about 2.5 minutes for 100,000 files. Proposal: show the library while level 1 fills in, oldest first, rather than waiting for it.
4. **`pcm_md5` is always there for FLAC** (137 of 137). Cross-container matching (a WAV and a FLAC of one rip, Q8) needs only a decoded-audio MD5 for the other formats, so it is cheap to add later for WAVs, whose payload is the decoded audio.
5. **MP3 class c is 11% of the MP3s** (15 of 134): Lavc encodes, bad LAME CRCs, and an Info frame with no LAME tag. They take the "class c" import profile for the cp1 offset (T7).
6. **The journal must survive a torn last line.** A first version glued the next entry onto a line a crash had cut short, losing that entry; the hasher now ends a torn line first. The same applies to any append-only journal in Crate.
7. **An M4A's payload is all its `mdat` boxes, in order.** Files with more than one exist, and the spec's "the `mdat` box" should say "the `mdat` boxes".

## 5. Not done here

- **The Yoga run.** The same program, about 2 minutes, including one pass right after a restart for cold-disk numbers.
- **Relink matching.** Steps 3 to 5 of 2.4 (name and duration, fuzzy fingerprint) belong to later tasks; this task gives steps 1–2 their hashes.
- **A real directory watcher.** `ReadDirectoryChangesW` for live changes while Crate runs is not built; the start-up stat check is.
