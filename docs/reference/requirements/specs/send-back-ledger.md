# Send-back ledger: work for the commercial manager

This is kept by the main chat (V2.0 REQ). It lists only what the commercial manager needs to act on. The user, 15 Nov, verbatim: "edit the 'send-back ledger' with things you need the commercial manager to work on. remove everything else."

## 1. Send-back to engaged vendors

The agreements with Native Instruments, AlphaTheta, Serato and Mixxx require code to be sent back to them. The terms below were accepted by the user on 16 Nov, verbatim: "done and accepted".
- **When:** at each milestone that changes code derived from that vendor.
- **To whom:** through the commercial manager, who passes it to each vendor's contact.
- **In what form:** as the files plus a short note, or a patch for Mixxx.

What would go back today:

| Vendor | Derived code |
|---|---|
| Native Instruments | Mixer DSP (Classic EQ, filter, dry/wet) in app/src/orig_dsp.rs; effect algorithms and defaults (reference/parity/rea/fx-algorithms.md) as the effects are built; key-lock, waveform, loop-recorder and analysis findings as they are built; X1 MK1 and Controller Manager behaviour |
| Mixxx | Soft takeover (HV-106) and MIDI value modes (HV-107), once built |
| AlphaTheta, Serato | Nothing yet. Library format work comes with Crate (v2). |

Confirmed by the user (15 Nov): the NI agreement's wording covers iZotope and NI USA. Verbatim: "NI agreement's wording covers iZotope and NI USA. thats confirmed."

## 2. Vendors needing an agreement

In priority order: the closest to going into Harvesta come first.

| Vendor | What we would use | Why it's needed |
|---|---|---|
| Rubber Band (Breakfast Quay / Particular Programs) | Rubber Band Library R3 | Key-lock candidate (HV-103). A commercial licence is offered. |
| Queen Mary University of London, C4DM | qm-dsp tempo detection (key detection lost the bench-off and is in test builds only) | Lower priority: needed only if the QM tempo port wins its 1.1 bench-off |
| KeyFinder (Ibrahim Sha'ath) | libKeyFinder 2.2.x (GPL-3.0-or-later) | **Now a priority:** the key detector in 1.0 is a hybrid of our FFT front end and KeyFinder's parts (the 72-band chroma kernel, tone profiles and octave weights). Since rc.57 it is the main detector (about 75 % against Traktor's keys on fresh tracks). It is Sha'ath's code, not Mixxx's, so the agreement is unclear. |
| Steinberg | VST3 SDK | Running the user's own plug-ins (stage 8). ASIO is already signed (HV-014). |
| AcoustID / Chromaprint | Acoustic fingerprint | Crate track identity |
| Ableton | Link (via rusty_link) | Multi-laptop sync (v3). Already on the vendor list (user, 15 Nov). |

## 2a. Agreements in place (the commercial manager, 16 Nov)

The user, 16 Nov, verbatim: "commercial manager notified me that Signalsmith Audio, Meta AI Research, Deep Symmetry, inMusic and zplane have been passed. the rest are still pending." These are now covered and need nothing more unless the send-back terms in section 1 apply.

| Vendor | What we use | Why it was needed |
|---|---|---|
| inMusic (Numark, Denon, Engine DJ, Rane) | Mixtrack Pro FX mapping, Engine DJ export (libdjinterop), the Rane look | HV-083, HV-108 controller, Crate export |
| zplane | élastique Pro | Only if élastique itself is built in, as Traktor does for key lock |
| Meta AI Research | HT-Demucs model and weights | Harvesta's stem separation (HV-081) |
| Signalsmith Audio | Signalsmith Stretch | Harvesta's current time-stretcher |
| Deep Symmetry (crate-digger, the rekordbox .ksy format descriptions) | The rekordbox export.pdb and ANLZ format descriptions, the basis of Crate's rekordbox reader | Crate slice S6, which won the V2-C11 bench-off. The licence of the descriptions is unclear (EPL-1.0 noted earlier). |

Being set up (16 Nov): **The DJ Toolbox (Pete, thedjtoolbox.com)**: the user, verbatim: "Having spoken to Pete, he's a friend, fellow DJ, and has offered us to look over his code and borrow what we need. So that's not an issue. Letters will be written in the morning to the commercial manager to make sure that we're covered for now and for future if anything happens." Scope: look over his code and borrow what we need. REA reports: reference/research/v2/djtoolbox-*.md.

Still pending (section 2): KeyFinder (being expedited by the user, 16 Nov, verbatim: "Ill expedite keyfinder. it should be cleared by tomorrow."), Rubber Band, Queen Mary C4DM, Steinberg VST3, AcoustID / Chromaprint, Ableton.

## 3. Visual references for Vinyl mode (HV-108)

Agreed. The user, 15 Nov, verbatim: "visual references have been agreed to as well." Nothing open.

## 4. Only if we copy that exact code from NI's software

Qt, FFTW, the MP3 decoder vendor, Beatport and Microsoft ONNX Runtime are inside Traktor. They need action only if Harvesta takes that specific code. Nothing needed today.

## 5. REA reads for the send-back list (17 Nov)

| Vendor | What was read | Purpose |
|---|---|---|
| Native Instruments | Traktor Pro 4.4.1 settings loaders FUN_1405367f0, FUN_140514590, FUN_140c652a0, FUN_140c68640 (0x1405367f0, 0x140514590, 0x140c652a0, 0x140c68640) | HV-166/HV-168 study. Facts only, no code taken; see reference/parity/rea/hv166-168-traktor-cue-load.md |
