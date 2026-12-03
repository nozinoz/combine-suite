# Live broadcasting from DJ software: deep dive for Harvesta

Date: 2026-11-17. Trigger, the user verbatim: "Traktor currently has broadcast. and my thoughts are that Broadcast should send a stream to a server (hosted internally or not) this needs a deep dive".

Sources: the Traktor Pro 4 manual (reference/manuals, text lines cited), a static strings pass over Traktor Pro 4.exe (never run; the pass is in section 1.3), the Mixxx source (GitHub main, commit dc4bf99, 15 Nov 2026), vendor and project pages (section 7). Facts are marked **confirmed** (read in manual or code), **inferred** (from strings or behaviour) or **unverified**.

## 0. The distinction that matters

The user decided on 16 Nov that we build no hosted or multi-user server product. Broadcast as the user describes it is the other thing:

| | Our own hosted product (ruled out) | Harvesta Broadcast (this report) |
|---|---|---|
| What we run | A server farm, accounts, sessions, listeners | Nothing. Harvesta is only the **source client** |
| Where the stream goes | Our servers | A server the user chooses: the same laptop, another PC or NAS on the LAN, a friend's, a radio station's, a paid radio host |
| What we ship | A service | A feature in the app (encoder plus a network client), like Traktor's |
| Who owns uptime, listeners, bandwidth | Us | The server's owner |

So "hosted internally or not" is a setting (an address), not a product. It is the same code path in all cases.

## 1. Traktor Pro 4 Broadcasting

### 1.1 What the manual says (confirmed)

- Position: "Basically everything that is audible from the Master Out can be streamed" (manual 4761-4763). Broadcasting is done **through the AUDIO RECORDER**: the Broadcast button is control (1) of the AUDIO RECORDER strip, "Starts broadcasting your mix once a server has been installed and configured" (917-918). The Mix Recorder preference must be set to Source = Internal for the walkthrough (4770-4773), and the recorder's GAIN knob sets the level that goes out (4806-4815).
- Protocol: "Traktor uses a streaming protocol called Icecast. The Traktor software contains an Icecast client" (4830-4831). Server advice: at least 128 kb/s upstream (4833). Icecast "works only on Windows and Linux", macOS users are pointed to a third-party app (4840-4842).
- Preferences > Broadcasting (7342-7394), three groups:
  - Proxy Settings: Custom / Default / None, Proxy Address, Port.
  - Server Settings: Address (host name or IP), Port (default 8000), Mount Path, Password, Format ("the sound quality you want to broadcast").
  - Metadata Settings: Stream URL, Stream Name, Stream Description, Stream Genre.
- Status: the Broadcast button is highlighted when connected; **flashing = the connection to the Icecast server could not be established** (4821-4823). Two states plus flashing, nothing more.
- MIDI: a "Broadcasting On" global control, In/Out (6069).
- Settings export/import includes the Broadcasting page (6526).
- The manual does **not** name the codec, the sample rate, the list of bitrates, the user name, how now-playing is sent, or what happens on reconnect. Everything below on those is from the binary.

### 1.2 Relation to the Audio Recorder (confirmed in manual, confirmed in binary)

Same strip, same capture, same gain. The binary has a class `BroadcastStorageAudioRecorder` beside `StorageAudioRecorder` and `AudioRecorderSink` (existing REA note reference/parity/rea/waveform-recorders.md line 44): the broadcast is a second consumer of the recorder's capture, with an encoder behind it. That REA note also records the capture shape: 32-bit float stereo, two rings of 131072 frames, 4096-frame blocks handed to the encoder. Recording and broadcasting can run at the same time (they are separate buttons).

External mixing: the manual's broadcast walkthrough only says Source = Internal. The Audio Recorder itself can take External (an input pair, e.g. the hardware mixer's own return; manual 7297-7301), and because broadcast sits on the recorder, External very likely feeds the stream too. **Unverified** (never exercised, and Traktor must not be run). It is exactly what the DB2 setup needs and what Harvesta's Mix Recorder already does (HV-031, app/src/recorder.rs).

### 1.3 Binary facts (static strings only; Traktor not run)

Method: `strings -a` over C:\Program Files\Native Instruments\Traktor Pro 4\Traktor Pro 4.exe (570 MB), then searched. No decompiler session was opened; function-level questions are listed as follow-ups in section 9.

| Fact | Evidence (string) | Reading |
|---|---|---|
| Protocol is the **old Icecast "SOURCE" method**, over HTTP/1.0 | `SOURCE `, ` HTTP/1.0`, `Authorization: Basic `, `Host: `, `User-Agent: ` | Not HTTP PUT. Icecast 2.4 and 2.5 still accept SOURCE, so it works. **Confirmed** presence, **inferred** use |
| The client is **NI's own**, not libshout | No `shout_` or `libshout` string anywhere; a bespoke "Native Instruments HTTP Client" string; user agent `Native Instruments IceCast Uplink` | **Confirmed**: libshout is not used. A small hand-written client |
| User name is `source` | the literal `source` beside the header strings | **Inferred**: fixed user, only the password is a setting (matches the prefs page, which has no user field) |
| Codec is **Ogg Vorbis only** | `content-type: application/ogg`; `Ogg Vorbis, %d Hz, %d kBit/s`; no LAME, no Opus, no AAC-encoder strings in the broadcast block | **Confirmed**: Vorbis is the only broadcast format. No MP3, no Opus, no AAC, so no SHOUTcast (ICY) either |
| Vorbis library is the reference **libvorbis 1.3.6 (2018-03-16)** | `Xiph.Org libVorbis I 20180316 (Now 100% fewer shells)` | **Confirmed** (it is also what the tag reader uses; the encoder is the same build, **inferred**) |
| Stream headers | `ice-name`, `ice-url`, `ice-genre`, `ice-description`, `ice-public: 1`, `ice-private: 0`, `ice-bitrate: Quality 0`, `ice-audio-info: ice-samplerate=...;ice-bitrate=Quality 0;ice-channels=...` | **Confirmed** header set. "Quality 0" says the encoder runs **quality-based VBR**, and the header claims quality rather than a bitrate. Defaults when a field is empty: "Unknown", "n/a", "Traktor LiveStream", "Unknown Genre" |
| Settings keys | `Broadcast.IcecastServer.Address / Port / MountPath / Password / Samplerate / Bitrate`, `Broadcast.IcecastMetadata.Name / Description / URL / Genre` | **Confirmed**. So Format is stored as **sample rate plus bitrate** (two keys), shown as one label `Ogg Vorbis, %d Hz, %d kBit/s`. The list of choices is not a plain string; not extracted yet |
| Proxy | `CONNECT `, `IDS_BROADCASTING_PROXY_CUSTOM / DEFAULT / NONE / ADDRESS` | **Confirmed**: HTTP CONNECT through a proxy |
| Now-playing | `NI-StreamURL`, `NI-StreamName`, `NI-StreamDescription`, `NI-StreamGenre`, `NI-TrackArtist`, `NI-TrackName`, and log lines `MetaData - Artist changed to %1%.` / `MetaData - Title changed to %1%` | **Inferred**: artist and title are written as **Vorbis comment tags** (the `NI-` names), and a track change starts a new Ogg logical stream (chained Ogg) with fresh comments. This is the standard way to put metadata into an Ogg stream. There is **no** `admin/metadata` or `updinfo` string, so no out-of-band update call |
| Reconnect | `Connecting to icecast-server %1% (PW: %2%).`, `Re-Connecting to icecast-server %1% (PW: %2%).`, `Remotely disconnected from icecast-server %1%.`, `Starting broadcast.`, `Stopping broadcast.` | **Confirmed**: it detects a remote drop and retries. Retry count, interval and give-up behaviour are not known (the manual says a failed connect makes the button flash) |
| TLS | an `https` string next to the client strings; OpenSSL-derived assembly is linked in the exe (other features) | **Unverified**. No evidence the Icecast uplink wraps TLS. Treat Traktor as plain HTTP/1.0 to the server |
| Format list is fixed to Vorbis | no MP3-streaming, no SHOUTcast strings | Traktor cannot feed SHOUTcast, Mixcloud, Twitch or YouTube directly |

Note: the strings log even prints the password in the status line (`(PW: %2%)`). Harvesta should not copy that.

### 1.4 Traktor's limits, in one list

Icecast only (SOURCE method, HTTP/1.0); Ogg Vorbis only, quality VBR; no MP3, no Opus, no AAC; no SHOUTcast v1 or v2; no TLS evidence; one server at a time (one set of fields); source user not editable; no auto-reconnect settings; two-state indicator; metadata via Ogg comments only. The "Format" choice is a sample-rate plus bitrate pair.

## 2. Mixxx Live Broadcasting (source read)

Files: src/broadcast/broadcastmanager.cpp, src/engine/sidechain/shoutconnection.cpp (1098 lines), enginenetworkstream.cpp, networkoutputstreamworker.cpp, src/encoder/*, src/preferences/broadcastprofile.cpp, defs_broadcast.h.

- **Library**: the **libshout-idjc** fork, vendored in lib/ (the client does connect, send, TLS, queue). The Windows build is the same.
- **Protocols** (defs_broadcast.h): `Icecast2` (libshout `SHOUT_PROTOCOL_HTTP`), `Shoutcast` (`SHOUT_PROTOCOL_ICY`, v1 style), `Icecast1` (`SHOUT_PROTOCOL_XAUDIOCAST`). There is no explicit SHOUTcast v2 stream-id mode. SHOUTcast is refused unless the format is MP3 or AAC ("Shoutcast only supports MP3 and AAC encoders").
- **Codecs** (encoder.cpp): MP3 (LAME), Ogg Vorbis (libvorbisenc, or FFmpeg), Opus (libopus, compiled in only with `__OPUS__`), AAC / HE-AAC / HE-AACv2 (fdk-aac, found at run time). Bitrate choices 32 to 320 kbps (defs_broadcast.h), default 128, default 2 channels.
- **Opus rules**: only at 48 kHz (code refuses other rates, `kMainSampleRate = 48000`), 60 ms frames, complexity 10, music signal. Ogg Vorbis at 96 kHz is refused (issue 5701).
- **Multiple outputs**: yes, up to `BROADCAST_MAX_CONNECTIONS` = 16 "profiles", each its own `ShoutConnection` with its **own thread, own FIFO, own encoder**. Enabling needs at least one enabled profile.
- **Metadata** (shoutconnection.cpp ~770-900): a user-set format string `$artist - $title`, also `$year $album $genre $bpm`; charset option; default off for "static" custom metadata. MP3 and AAC: dynamic update by `shout_set_metadata` (the Icecast `admin/metadata` call or ICY update). **Ogg: tags only written once** (the code comment warns that changing Ogg metadata mid-stream is troublesome), with an "Ogg dynamic update" checkbox that is off by default. Stream name, description, genre, URL, public flag are set from the profile. Default name "Mixxx", genre "Live Mix", public off.
- **Reconnect** (waitForRetry, tryReconnect): enabled by default; first retry immediate, then every **5 s**; **10 retries** then stops (limit can be turned off); failure after **3** consecutive send errors; connect attempts retry up to 30 times; a send queue above **491,520 bytes** (10 s of 192 kbit/s MP3) counts as lost and triggers a reconnect. A dialog is shown when it gives up.
- **Status**: per profile (unconnected, connecting, connected, failure) and a global indicator with a fifth state, **warning** (some profiles failed, some live).
- **TLS**: libshout-idjc can do TLS when built with it, but Mixxx **explicitly sets `SHOUT_TLS_DISABLED`** after a metadata bug under auto-detect (issue 9599) and the preferences dialog has no TLS option. So Mixxx broadcasts plain.
- **Threading** (the part to copy): the audio callback copies the main mix into a fixed buffer (`m_sidechainMix`), then `EngineNetworkStream` writes into a **lock-free FIFO per connection** (`FIFO<CSAMPLE>`, 4 x 8192 frames, 743 ms at 44.1 kHz). Each `ShoutConnection` is a `QThread` that waits on a semaphore (1 s timeout), reads the FIFO, **encodes and sends on its own thread**. The send is non-blocking (`shout_set_nonblocking`), with a 10 ms retry if the socket is busy. The audio thread never waits on the network. The recorder uses a similar "sidechain" thread at high priority. Overrun on the FIFO only increments a counter.
- **Source**: the master mix, or an external "Record/Broadcast" input from a sound-card input (the same idea as Traktor's External source). A fixed network latency of 8192 frames (185 ms at 44.1 kHz) is used.

## 3. Others, briefly

| App | Broadcast to a radio server? | Notes |
|---|---|---|
| **Traktor Pro 4** | Yes, Icecast only, Ogg Vorbis | section 1 |
| **Mixxx** | Yes, Icecast 2/1, SHOUTcast, 16 outputs | section 2 |
| **VirtualDJ** | Yes. Broadcast tab with four ways; Icecast (Ogg) and Shoutcast (MP3); needs a Pro licence per a third-party page (**unverified**, vendor manual says only the formats). Video broadcasting can go to an RTMP URL plus stream key ("Other"), so it is the one mainstream DJ app with built-in RTMP (per hosting-vendor guides, **unverified** in VirtualDJ's own docs). Behaviour only; not a covered vendor | |
| **Serato DJ Pro / Lite** | No built-in radio broadcast. Official route: route audio to a virtual audio device and run OBS or similar; a "Now Playing" overlay for Twitch (Serato page) | Serato Video is a separate product. No RTMP in the DJ app |
| **rekordbox** | No broadcast to a stream server that I could find. Its streaming services are inbound (Beatport, SoundCloud, etc.). The usual route is OBS capturing the output. Not exhaustively checked: **unverified** | |
| **djay (Algoriddim)** | Not verified. djay is known for streaming inbound and for Twitch overlays; any radio-server output **unverified** | |
| **Twitch / YouTube Live** | RTMP ingest (stream key). DJs use OBS with the mixer or a virtual cable as audio source; a video track is needed by the platform, even if it is a still image | |
| **Mixcloud Live** | RTMP only (`rtmp://rtmp.mixcloud.com/broadcast`), needs Mixcloud Pro, 320k recommended, wired connection, 3 Mbps up. Mixcloud's own help says Icecast, SHOUTcast and BUTT "don't provide an RTMP connection", so they can't feed it directly | |

Pattern: radio-server broadcast (Icecast, SHOUTcast) is the DJ-app norm; RTMP to platforms goes through OBS, except VirtualDJ's video output.

## 4. Servers: what "hosted internally" looks like

**Icecast 2** is the free, simple default. Free, open source, one config file (icecast.xml): `<source-password>`, `<admin-password>`, port 8000, mounts, max listeners. Source clients connect with user `source` and that password and take a mount name (e.g. `/live.ogg`); listeners open `http://host:8000/live.ogg` in a browser, VLC, a phone, or any internet-radio app. Windows builds exist from the Icecast project; it runs as a console program or a service.

| Setup | In practice | Good for | Catch |
|---|---|---|---|
| Same laptop | `localhost:8000`, Harvesta sends to 127.0.0.1 | Testing; listeners on the same Wi-Fi/LAN reach `http://<laptop LAN IP>:8000/live.ogg` | Adds CPU and a service on the gig laptop (a heavy-ish thing on the minimum-spec Yoga); firewall prompt on first run |
| Another PC on the LAN | Mini PC or spare laptop runs Icecast; Harvesta sends to its address over wired LAN | Keeps the gig laptop clean. The mini PC already exists in this project | One more box to power at the venue |
| NAS | Icecast runs as a container or package on the NAS | Always on at home; a friend can listen over the internet via a port forward | Port forwarding and a dynamic DNS name are the user's job |
| Friend's / club server | Just an address, port, mount, password | Zero hosting for the user | The owner controls it |
| Hosted radio host (paid) | The host gives address, port, mount and password; Icecast or SHOUTcast type per plan | Many listeners; public listing | SHOUTcast plans need SHOUTcast protocol (MP3/AAC) |
| Relaying elsewhere | A server-side tool (or Icecast's own relay) takes the Icecast stream and pushes RTMP to Mixcloud, Twitch, YouTube | Reaching platforms without Harvesta doing RTMP | An extra service; outside Harvesta |

Server protocol facts (from search, public project notes): Icecast 2.4 added HTTP PUT for source clients and keeps accepting the old SOURCE method; a client "should try PUT first, then fall back to SOURCE"; PUT sources must send a proper Content-Type. 2.5 beta added chunked PUT and native TLS contexts. Icecast 2.4.4 support is announced to end on 2026-12-31; 2.5.x reads 2.4 config files. The server-side metadata update call is `/admin/metadata?mode=updinfo&song=...` for MP3 and AAC mounts; Ogg mounts take metadata in the stream. Opus-in-Ogg works on Icecast 2.4+.

**SHOUTcast** (the Radionomy-era DNAS): v1 ICY protocol (MP3/AAC), v2 adds a stream ID and different handshake. Needed only when a host forces it.

**RTMP ingest** (Twitch, YouTube, Mixcloud, Facebook): needs an FLV-wrapped AAC stream (audio-only is accepted by some, video track required or expected by others), stream key authentication, usually TLS (RTMPS). A different protocol; the platform, not the user, owns the server.

## 5. Rust building blocks

Maturity is my judgement from crate pages and age; check each before adopting. Versions come from search snippets and may be stale.

| Need | Option | Maturity and notes |
|---|---|---|
| Source client, Icecast | **Write our own**: SOURCE (Traktor does exactly this) and PUT are both a few hundred lines on `std::net::TcpStream` | Low risk. Nothing mature is needed. Ogg stream is just bytes after one HTTP request |
| libshout | `shout`/`libshout` bindings crates exist | Thin FFI to a C library; nonblocking and TLS are the library's. Not recommended: it brings a C build to Windows for little code |
| Ogg Vorbis encode | **`vorbis_rs`** 0.5.x (aoTuV and Lancer patches, high-level, documented, actively updated per its page) | Best Rust option; wraps C libvorbis, so a C build step |
| Opus encode | `opus` crate (libopus bindings), or `audiopus` (last release candidate 2021, Opus 1.3, looks stale) | `opus` is the safer pick; both need the C library. Opus in Ogg needs an Ogg muxer (`ogg` crate, pure Rust) |
| MP3 encode | `mp3lame-encoder` (LAME bindings), maintained | Simple push API. Needed only for SHOUTcast and for old listeners |
| AAC encode | `fdk-aac` bindings, or Windows Media Foundation's AAC encoder via `windows` crate | The WMF route needs no extra library on Windows but is awkward to drive |
| Ogg muxing | `ogg` crate | Pure Rust, stable |
| RTMP | `rml_rtmp` (v0.8.0, last update 2023; one health aggregator scores it low) | Usable for a simple publisher, thin maintenance. A FLV mux for AAC is also hand work. A bigger job than the Icecast path |
| TLS | `rustls` (with `webpki-roots`, or the Windows native store) | Mature and the standard. Gives HTTPS and RTMPS |
| Retry/timers | std threads, `std::sync::mpsc`, existing `rtrb` ring (already used in recorder.rs) | Nothing new |

So: **Icecast over plain TCP with our own client plus `vorbis_rs` (or `opus`) plus rustls for later** is a small, low-risk stack. MP3, AAC and RTMP are the heavier, later pieces.

## 6. Design notes for Harvesta

1. **Source in External mixing.** The DB2's master return over ASIO is already captured by the Mix Recorder (recorder.rs: input callback copies the pair into a lock-free ring, a pump thread moves it on; HV-031). Broadcast should be a second consumer of that same ring, as Traktor's `BroadcastStorageAudioRecorder` is of its recorder. That is both the External source (the true mix, including the hardware EQ and any gear after) and the Internal source (the record bus). No new audio-thread code beyond the existing copy; add a second ring or fan-out on the pump thread, so the audio callback still does one copy.
2. **Same level path as the recorder.** The recorder GAIN decides what goes out; keep that (Traktor parity, and the user has the DB2 standard position for levels).
3. **Latency.** Broadcast is not live monitoring; 0.5 to 3 s is normal and fine (Mixxx 185 ms plus encoder plus server buffer; Icecast adds its burst buffer). Choose a 2 to 4 s ring so a slow network blip does not drop audio. Document that listeners hear the mix several seconds late.
4. **Threads.** One broadcast worker thread: reads the ring, resamples if needed, encodes, writes to the socket. A second small thread (or the same, with non-blocking sockets) handles connect and reconnect. The audio callback must never lock, allocate, log or wait. When the ring is full the **encoder side** drops (and counts) its oldest audio; the callback never stalls. Lower thread priority than audio, never higher; do not take the cores the audio engine needs.
5. **Network loss.** Detect: write error, three failed sends, or send queue larger than N seconds (Mixxx uses 10 s). Then close, wait, reconnect with a gap-free new stream (a new Ogg stream with fresh headers; listeners usually reconnect themselves). Defaults: reconnect on, 5 s interval, unlimited tries during a gig (Mixxx stops at 10; for a 3-hour set unlimited with backoff to 30 s is safer). Never show a modal dialog in the middle of a gig; use the status indicator and the log.
6. **CPU on the minimum-spec Yoga.** Vorbis or Opus stereo encoding at 44.1 or 48 kHz is a small fraction of one core on a modern laptop (rule of thumb, **not measured here**); Opus is cheaper than Vorbis at similar quality. It must be measured on the Yoga with DJ power mode on, with recording on at the same time (the worst case a DJ will use: record plus broadcast), against the audio dropout counters. A local Icecast on the same laptop adds more than the encoder does.
7. **Gig safety rules.** Broadcast defaults off; starting it never opens a dialog or a firewall prompt without warning (the firewall prompt belongs to a local Icecast, not Harvesta); a failure in any broadcast thread (panic, DNS hang, TLS error) is caught and shown as red status, never reaching the audio engine; connect with timeouts (e.g. 5 s) so a dead host cannot hang a thread; no blocking DNS on a UI or audio path. Never log the password (Traktor's status line prints it).
8. **Metadata from the decks.** Now-playing = the track at the master fader, not "last loaded". Harvesta already knows the master deck and channel levels (what Traktor's "master deck" notion uses). Send on track change only, with a minimum interval, and debounce while the DJ is still mixing (use the dominant deck for more than N seconds). For Ogg: new logical stream or chained comment at the track change (Traktor's approach, **inferred**; Mixxx avoids it by default because of player and server quirks). For MP3/AAC: `admin/metadata` update. Optional: the same text to a local file or a small localhost HTTP endpoint for OBS overlays (Serato's "Now Playing" idea). Keep stream name/URL/description/genre as Traktor does.
9. **Status indicator.** Traktor's two-state-plus-flash is the parity floor. Better and cheap: off, connecting, live (with elapsed time and bytes sent), reconnecting (with count), failed (reason in plain words: DNS failed, refused, wrong password, mount in use, timeout, server closed).
10. **Security basics.** Store the stream password with the other settings in the user's profile, not in logs or exported diagnostics. Plain HTTP means the password crosses the network in clear to the server (Basic auth); on a LAN that is fine, over the internet it is weak. TLS is the fix and needs server support (a reverse proxy or Icecast 2.5). Say this in the settings text.
11. **Test plan.** Icecast on the mini PC (C:\HvCapture) as the server; listener test with VLC; pull-the-cable test; kill-the-server test; 3-hour soak with recording on; dropout counters before and after. Use the Yoga as the source.

## 7. Source list

- Traktor Pro 4 manual (local): lines 905-929, 4716-4842, 6069, 6526, 7289-7309, 7342-7394.
- Traktor Pro 4.exe, static strings (local, not run).
- Existing REA note: reference/parity/rea/waveform-recorders.md (BroadcastStorageAudioRecorder, capture rings).
- Mixxx source, github.com/mixxxdj/mixxx, commit dc4bf99: src/broadcast, src/encoder, src/engine/sidechain, src/preferences.
- VirtualDJ manual, Broadcast settings: virtualdj.com/manuals/virtualdj8/settings/broadcast; hosting-vendor guides (shoutcastnet.com, primcast.com) for video-to-RTMP and the Pro licence note.
- Serato: serato.com/dj/pro/live-streaming; the-drop.serato.com live-streaming how-to.
- Mixcloud help centre (Mixcloud Live requirements): help.mixcloud.com.
- Icecast: icecast.org news (2.5 beta2, TLS, chunked PUT), icecast 2.4.x changes (PUT), Debian sources NEWS for 2.5.0.
- Rust crates: docs.rs/vorbis_rs, github.com/ComunidadAylas/vorbis-rs, rml_rtmp pages, audiopus page. Others (opus, ogg, mp3lame-encoder, rustls, fdk-aac) from general knowledge; not re-checked today.

## 8. Recommended scope

### (a) Traktor parity (1.x)

A page and a button that match Traktor, no more:
- Preferences > Broadcasting with the same three groups: Proxy (Custom/Default/None, address, port), Server (Address, Port 8000, Mount Path, Password, Format), Metadata (Stream URL, Name, Description, Genre).
- Broadcast button on the AUDIO RECORDER strip, MIDI control "Broadcasting On" (In/Out).
- Icecast source client, **both SOURCE (Traktor's) and PUT with SOURCE fallback**, user `source`, HTTP Basic, ice-* headers as in section 1.3.
- Ogg Vorbis, quality VBR, sample-rate plus bitrate Format list. Source = the recorder's source (Internal record bus, or External input pair) with the recorder GAIN.
- Artist and title sent as Ogg comments on track change; the master deck is the source of "now playing".
- Status: lit when connected, flashing when it cannot connect (Traktor), plus the better status text from design note 9 inside the same indicator's tooltip.
- Reconnect after a remote drop; never blocks audio; settings export/import covers the page.

Two Traktor details that stay open until a function trace: the exact Format list, and the retry timing.

### (b) Beyond Traktor (later)

1. Opus (smaller, better at low bitrates) and MP3 formats; SHOUTcast (ICY) mode for hosts that insist. Opus needs 48 kHz resampling when the device is 44.1.
2. TLS (rustls) for HTTPS servers; Basic auth over TLS.
3. Several outputs at once (home server plus a station), as Mixxx does.
4. Status page with elapsed time, bytes, listeners (Icecast `status-json.xsl` poll), reconnect log.
5. Now-playing to a local file or HTTP endpoint for OBS overlays; dynamic metadata for MP3/AAC mounts.
6. Direct RTMP/RTMPS (Mixcloud, Twitch, YouTube): AAC in FLV, stream key. Or, cheaper, document the Icecast-then-relay route.
7. A "Broadcast" test button (connect, send two seconds of silence, report the mount and any error) before the gig.

None of (b) creates a hosted service; all of it only changes how the one source client talks to a server the user picked.

## 9. Open questions for the user

1. Does broadcasting need to work during **External mixing with the DB2** in 1.x (the recorder's External source), or is the Internal source enough for the first release? (My reading: both, since the gig setup is External.)
2. Is Icecast-only enough for 1.x, as in Traktor, or do you want a second format (Opus, or MP3 for SHOUTcast) as soon as possible?
3. Where will the server normally be: the same laptop, the mini PC on the LAN, a NAS, or a friend/station's? (It decides whether TLS matters and whether we document a local Icecast setup.)
4. Should we ship a short "set up your own Icecast" guide in the app's help (Windows, five steps), or leave that to Icecast's own docs?
5. Reconnect during a gig: retry forever quietly (my suggestion), or stop after a limit like Mixxx?
6. Do you want RTMP for Mixcloud/Twitch/YouTube at all, or is "Icecast now, relay later" fine?

## 10. Size estimate

Assuming the existing recorder capture ring is reused and one developer works in app/:

| Piece | Estimate |
|---|---|
| Broadcasting prefs page, settings keys, export/import | 1 day |
| Icecast client (SOURCE and PUT, proxy CONNECT, timeouts, reconnect state machine) | 2 to 3 days |
| Vorbis encoder wrapper on a worker thread, ring fan-out, resample, headers, track-change comments | 2 days |
| Button, status indicator, MIDI control, now-playing from master deck | 1 day |
| Tests (fake local Icecast server in a test, loss and reconnect tests), Yoga CPU and dropout measurement, soak | 2 to 3 days |
| **(a) Traktor parity total** | **about 8 to 10 working days** (about 2 weeks with review and a soak) |
| Opus plus MP3 and SHOUTcast ICY | 3 to 4 days |
| TLS with rustls | 2 days |
| Multiple outputs and richer status | 3 days |
| RTMP/RTMPS with AAC | 8 to 10 days (the largest and the least mature stack) |

Follow-ups that need a decompiler session on Traktor (allowed, not run): the Format list values, the retry timing, whether External source feeds the stream, and whether chained Ogg is how the comments change.
