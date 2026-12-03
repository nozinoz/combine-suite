# Rotary mixer research (Vinyl mode mixer), 30 Nov 2026

Facts only, neutral, no verdicts. Public pages and manuals only; nothing installed. Scout: Tools and Research, for Strategy and DEV2. Sources were read by helper agents and checked against each other; reliability is marked per item. **Physical top-to-bottom order of controls was not confirmed for either mixer** (neither text source states it; the manual diagram and top-panel photos could not be viewed in this session). Photo URLs are listed at the end for a human or an image-capable pass.

## 1. Ecler rotary mixers
**Which are rotary.** Ecler's own site (ecler.com) lists no WARM or NUO page: `/en/products/warm2` and `/warm4` return 404, and the audio product categories show installation mixers, not DJ mixers (read 30 Nov). The WARM2 is documented by Ecler's manual PDF and retailers. The NUO 2.0/3.0/4.0 manuals describe fader-style DJ mixers with CUE GAIN and CUE BLEND (retailer/manual search results, not read in full); I treat NUO as **not a rotary line**, unconfirmed. The task said "WARM2 / NUO rotary"; only WARM2 is established as rotary ("Rotary with Alps Blue Velvet Potentiometers", manual p.22).

**Sources.** WARM2 user manual, Ecler: https://media.ecler.com/1738065272-ecler-warm2-user-manual-en.pdf (PDF text could not be extracted by the fetch tool). Third-party copy read instead, labelled v.20211222, 23 pages, not verified identical: https://www.manualslib.com/manual/2500323/Ecler-Warm2.html (pages 9, 15, 16, 21, 22 read). Retailer: https://www.woodbrass.com/en-gb/2-channel-ecler-warm-2-p373856.html, https://www.musicmatter.co.uk/ecler-dj-warm2.

### WARM2 channel controls (manual numbering, p.9 and p.15-16; NOT confirmed as physical order)
Channels 1 and 2 (main), channel 3 is MIC/LINE:
1. Input selector toggle (PHONO / LINE for main channels; MIC / LINE for channel 3)
2. TRIM (input sensitivity), rotary
3. HIGH, rotary
4. MID, rotary
5. BASS, rotary
6. PFL button
7. PRE/POST toggle (FX send source)
8. FX SEND, rotary
9. Channel volume, rotary potentiometer (the manual does not call it a fader)
10. LED VU meter (shared PFL/MIX meter, 12 segments, -30 to +20 dBV)
Note: the manual's own item numbers are inconsistent between the diagram (p.9) and the text (p.16) for PRE/POST.

### WARM2 EQ (manual p.15-16, p.21)
- Per channel: 3-band **tone controls**, not an isolator: HIGH and BASS +10/-30 dB, MID +10/-25 dB. Spec table lists tone-filter cut frequencies at -6 dB (12 dB/oct): 200 Hz and 6.8 kHz (row mapping unclear in extracted text).
- **Master isolator: yes**, "3-way Isolator on the main output": +12/-70 dB at high and low, +12/-40 dB at mid; crossover -6 dB points 300 Hz and 4 kHz, slope 24 dB/oct (mapping unclear). Retailer pages disagree on how to describe this (Woodbrass "4th-order isolator", Juno "three-band isolator"); the manual wording above is the source of record.
- Kill: the isolator cut range of -70 dB (high/low) and -40 dB (mid) is the closest to kill; no separate kill switch stated.
- Potentiometers: "original Japanese ALPS blue velvet" (manual p.16); anti-bump circuit (p.15).

### WARM2 master, booth, headphones, meters (manual p.9, p.15-16, p.21)
- **HOUSE** (master) level knob; HOUSE outputs XLR balanced and RCA; can be set to +12 dBV by an internal dip-switch.
- **BOOTH** level knob; BOOTH output RCA unbalanced.
- Headphones: **VOLUME** knob (level) and **SOURCE** knob that blends the selected PFL with the main MIX program. The manual uses the words PFL, MIX and SOURCE; it does not use "cue", "split" or "crossfader". Headphone jack 6.3 mm / 3.5 mm stereo.
- Meters: 12-segment LED, shared "MIX and PFL VU-meter"; position on the panel not stated in the text read.
- Other: FX send/return loop, REC output, phono ground, 18 V phantom power (internal jumper), no crossfader mentioned in any page read.
- Spec: 400 × 185 × 100 mm without wooden sides, 3.6 kg, desktop, 90-264 VAC.
- Not stated in the text read: fader curve, headphone dBu value (an unlabelled string "200 mΩ / 200 Ω, THD 1%" appears), knob diameters, panel layout and order.

## 2. Omnitronic TRM-402 (4-channel rotary)
**Sources.** No owner's manual was found. Read: Steinigke product page https://steinigke.de/en/mpn10355930-omnitronic-trm-402-4-channel-rotary-mixer.html (spec sheet); Thomann https://www.thomann.co.uk/omnitronic_trm_402.htm; review bonedo.de (15 May 2018, first ~40k characters verbatim, the rest from a model summary): https://www.bonedo.de/?p=203006. The Steinigke PDF is a 3-page photo sheet, not a manual.

### Layout (review text; order is described, not photographed here)
- **Four stereo channels, two each side of a central master section** (bonedo).
- Channel strip (per channel), in the order the sources list them, **top-to-bottom order not stated**:
  1. Line/Phono input selector push button (yellow LED)
  2. Cue push button, narrow black (green LED)
  3. Two smaller centre-detented EQ pots: bass and treble, ±10 dB
  4. Large ALPS level pot
  Gain: the review says no top gain knob (phono gain is a rear mini-pot); Steinigke and Thomann list a gain control per channel. Unresolved.
- **EQ per channel:** 2-band (bass, treble), ±10 dB; corner frequencies and shelving/peaking not stated.
- **Master isolator:** 3-band, crossovers 300 Hz and 4 kHz, 18 dB/oct Butterworth, up to +9 dB per band; fully cut = kill (all three fully left silences the output, per the review).
- **Master section (centre):** master level pot, booth level pot (separate), switchable mic knob; headphone level pot; a cue/program "seamless mix" pot; Steinigke names a "cue mix split" function (behaviour not described). Four headphone jacks (two large, two small, top and front), not separately adjustable. Mic: one or two XLR mic inputs (sources conflict), ON AIR switch, mic level knob.
- **Meters:** two 12-segment stereo LED ladders, either side of the master and booth knobs in the centre.
- Crossfader: none stated; the review calls it a rotary mixer without faders.
- **Outputs:** master XLR and RCA, booth XLR and RCA, record RCA, max output +22 dBu.

### Proportions and sizes
- Steinigke: 330 W × 247 D × 107 H mm, 4.05 kg. Thomann bullet: 330 × 107 × 247 mm (W × H × D), 4 kg; its attribute list reads Width 247 / Depth 330, conflicting. Bonedo (2018 unit): 33 cm W, 23.5 cm D, 9 cm H, 3.8 kg. Most consistent: **about 330 × 247 × 107 mm**, width to depth 1.34 : 1.
- For comparison, WARM2: 400 × 185 × 100 mm (width to depth 2.16 : 1), i.e. wider and shallower; the TRM-402 is 4 channels in 330 mm; WARM2 is 3 channels in 400 mm.
- Desktop housing, no rack mount (Thomann). Panel angle and overall height above the desk not stated. **Knob diameters for the TRM-402 are not stated**; Steinigke's spares list gives sizes for other Omnitronic models (isolator knob ISO-23D Ø26.5 mm; TRM-202MK3 knobs Ø22.5 mm and Ø33.5 mm), not confirmed for the TRM-402.

## 3. Image URLs (not viewed)
Steinigke top view: https://media.steinigke.de/shop/productdetail/10355930/trm_1.webp ; main https://media.steinigke.de/images/7640p/55/10355930a.webp (gallery …a to …i). Thomann: https://thumbs.static-thomann.de/thumb/padthumb600x600/pics/bdb/_49/493974/15188648_800.jpg. Bonedo surface layout: https://cdn-image.bonedo.de/wp-media-folder-bonedo//var/www/html/web/app/uploads/2018/05/08_Omnitronic_TRM-402--1024x614.jpg and …/57_Omnitronic_TRM-402-1024x614.jpg (URLs from a summary, unchecked).

## 4. Could not settle
- Physical channel-strip order and knob sizes for both mixers.
- The Ecler manual PDF text itself (a third-party copy was used); WARM4 and any other Ecler rotary model, and whether NUO has a rotary version; Ecler's 2026 product guide PDF exceeded the fetch size limit.
- TRM-402 owner's manual, per-channel EQ frequencies, split behaviour, gain placement, mic count.
