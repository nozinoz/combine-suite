# Traktor Pro 4 effects: algorithms (HV-059)

Source: static analysis of `C:\Program Files\Native Instruments\Traktor Pro 4\Traktor Pro 4.exe` (sha256 004adb3f...7333, image base 0x140000000). Native Instruments, covered by the NI blanket agreement. Done 2026-11-15. Traktor was not run.

Method: a read-only copy of the saved Ghidra 12.1.4 project (from `%APPDATA%\craft-anything\engines\ghidra-cache\004adb3f0cc5112f-f2dfab6faedc84f0`) was decompiled headless with `-readOnly -noanalysis`. Effect classes were found from their MSVC RTTI names (`.?AV...@FX4@NI@@`) and complete-object locators, which give each class's vftable. Constants were read straight from the PE file. Pseudo-code below is written in our own words and structure. It is not decompiler output.

Confidence levels: **high** = read directly from code; **medium** = inferred from the code's shape; **low** = a guess. "Not traced" = not read.

## Findings that apply to every effect

### Parameter index order (high)
This settles the open question in `reference/parity/fx-defaults.md`. Neither reading A nor reading B is right.

Every effect's parameter index is:

| index | meaning |
|---|---|
| 0 | Group-mode amount knob |
| 1 | UI knob 3 (rightmost) |
| 2 | UI knob 2 |
| 3 | UI knob 1 (leftmost) |
| 4 | D/W |

The proof is in the name tables (effect vftable [12]), which return these names in index order:

- Gater: GATER, RATE, SHAPE, NOISE, D/W
- Delay: DELAY, RATE, FEEDB, FILTER, D/W
- Reverb: REVRB, SIZE, LP, HP, D/W

The manual lists the knobs as NOISE/SHAPE/RATE and FILTER/FEEDB/RATE.

The five `DEFAULT_PARAM_FX<id>` floats in `Traktor Settings.tsi` follow the same order. They are exactly what the StaticProperties default functions return, so they are factory defaults:

| Effect | Defaults function | Group | RATE | SHAPE | NOISE | D/W |
|---|---|---|---|---|---|---|
| Gater | 0x140dcb340 | 0 | 0.702 | 0.498 | 0.498 | 0.502 |

Buttons use the same reversal: index 1 = the manual's last button. For example, Gater has 1 STT and 2 MTE.

The coordinator must check this ordering against one effect on screen before changing `FxKind::info().defaults`. The code is unambiguous about index-to-name. It does not say how the skin lays the knobs out left to right.

### Class and vftable layout (high)
- Effect class vftable:
  - [12] short param name by index
  - [13] the same name as a std::string
  - [15] button name by index
  - [16] setParam(idx, value 0..1)
  - [17] setButton(idx, on)
  - [9] value display text
  - [5] process
  - [1] reset
- StaticProperties vftable:
  - [1] default value by index
  - [2] factory/constructor (allocates DSP state, sets sample-rate-dependent coefficients)

### Class names
Each class name maps to an effect id:

| id | Effect | Class |
|---|---|---|
| 1 | Flanger | FlangerLFO |
| 2 | Flanger Pulse | FlangerEG |
| 3 | Flanger Flux | FlangerHand |
| 4-6 | Phaser, Phaser Pulse, Phaser Flux | PhaserLFO / EG / Hand |
| 7-9 | Filter LFO, Filter Pulse, Filter | LadderFilterLFO / EG / Hand<3> |
| 10-12 | Filter:92 LFO, Pulse, Filter:92 | XoneFilterLFO / EG / Hand<3> |
| 13 | Delay | Delay<3> (FXCORE::DelayImpl) |
| 14 | Beatmasher 2 | BeatMasher2 |
| 15 | Reverse Grain | ReverseGrains |
| 16 | Turntable FX | TurntableFX |
| 17 | Gater | Gater |
| 18 | Iceverb | Iceverb |
| 19 | Reverb | Metaverb<3> |
| 28 | Reverb T3 | T3Reverb<3> |
| 29 | Delay T3 | T3Delay<3> |
| 34 | Tape Delay | TapeEcho<3> (an inner class is named FXCORE::TapeEcho::RE201) |
| 35 | Ramp Delay | RampDelay |
| 36 | Auto Bouncer | AutoBouncer |
| 37 | Bouncer | Bouncer |

### Dry/wet
Each effect has its own D/W law, so there is no single cos^2 law.

- sub_140e2e730 (dry = cos^2(x*pi/2), wet = sin^2(x*pi/2)) exists in the FX4Effect base. It is listed in MECHANICS.md.
- Delay, Turntable FX and Bouncer compute their own laws: wet = d(2-d), dry = 1-d^2 or min(2(1-d),1)^2. See each section.
- Unit level: traced since, see "FX unit host" at the end (H3). The unit law is linear (dry 1-w, wet w). In Single mode the unit knob drives the effect's own D/W (idx 4) instead.

### Shared tables
- Pitch table at 0x161dbf640: 2^(i/60 - 20). It is built at start-up by sub_1404de380 (high) and used to convert MIDI-like note values to Hz or ratios.
- Tempo: the process context field used for sync behaves as beats per second (medium). 1/32-note length = 0.125 / bps * sr.

### Third-party code
None was seen in these effects. No calls go into the IPPCODE section (Intel IPP is statically linked at 0x14305a000 for other parts of Traktor). Only CRT maths calls (cosf, tanf, pow) appear. The generated-looking flat state machines match NI's own Reaktor-Core / FXCORE style.

### Porting cost notes (for the bench-off)
- Everything is plain scalar float DSP: one-pole and biquad filters, ladders, Hermite delay lines, LFOs and lookup tables. No FFT, no IPP and no SIMD intrinsics are needed.
- The only Traktor internals involved are three inputs from the host:
  - the tempo (beats per second) and beat position in the process context;
  - the Group/Single flag;
  - the shared pitch table, which is trivial to rebuild.
- Watch-points:
  - Several delays use fixed sample-count buffers (2^18 samples, 300000-sample rings) and fixed sample counts. Examples are the Turntable ramp lengths and the 128-sample smoothing blocks. These do not scale with sample rate, so behaviour differs at 48 kHz versus 44.1 kHz. Copy the counts as they are.
  - Beatmasher, Bouncer and Turntable are flattened Reaktor-Core-style state machines. They are the costliest to port faithfully.
  - Host-side routing is not traced: the group-knob routing and the knob direction for RATE tables, where code value 0 is the longest step. Check one effect on screen before wiring the controls.


# Delay (id 13)

Source: static read of Traktor Pro 4.exe (NI blanket agreement). Date 2026-11-15.
Notation: S = DSP state = effect object + 0x40. Floats/ints at S+offset. "step" = rate step 0..6.
Confidence tags: [H] read directly, [M] inferred from code shape, [L] guess.

### 0. Entry points (vftable NI::FX4::Delay<3>, 0x140d938a0..)
| vft | addr | role |
|---|---|---|
| [1] | 140d942d0 | start/activate: if not started, FUN_140dbbae0(S) = reset state + compute all targets (sets S+0x2c=0, S+0x208=0, S+0x28=ON*FRZ) |
| [2] | 140d95920 | stop: FUN_140dbbc70 -> FUN_140dbbed0 clears both delay lines (memset) and all filter states, sets "first run" flag S+0x20d=1 |
| [3] | 140da09b0 | setSampleRate(float) -> FUN_140dbca30 |
| [4] | 140d965c0 | effect id = 13 |
| [5] | 140d980d0 | process(ctx): FUN_140dbcad0(S, ctx.float@+0x28 = tempo) then FUN_140d98110(S, ctx.ptr0=L, ctx.ptr1=R, ctx.int@+0x10 = frames), in place, non-interleaved stereo |
| [7] | 140da0840 | setGroupMode(bool) -> FUN_140dbc370 |
| [9] | 140d96b40/b70 | value text: idx1 (RATE) -> note-name string via FUN_140dbbcb0; other idx -> round(v*100) clamped 0..100 as "%d" |
| [12]/[13] | 140d96790/97620 | param names: 0 "DELAY"(group knob), 1 "RATE", 2 "FEEDB"(long "FEEDBACK"), 3 "FILTER", 4 "D/W" |
| [14] | 140da27c0 | param kind: 2 for idx 3 (FILTER), else 0 (UI hint, probably filter-style knob) [M] |
| [15] | 140d95bf0 | button names: 0 "On", 1 "SPR", 2 "FRZ", 3 "RST", 4 "ON" |
| [16] | 140d97110 | setParam(idx, v): stores v at this+0x2c0+4*idx, then FUN_140da0a90(idx) |
| [17] | 140d96d20 | setButton(idx, on): stores at this+0x2d4+4*idx, then FUN_140da0a90(idx) |
StaticProperties: [1] 140d95ee0 defaults, [2] 140d94910 factory (object 0x2f0 bytes; buttons initial all 1, params 0 - host overwrites; irrelevant).

FUN_140da0a90 dispatch (called by both setParam and setButton with the same idx; each call re-applies BOTH the param and the button of that idx):
- idx0: group-knob handler FUN_140dbc5b0(p0) + On-button FUN_140dbbfc0(b0)
- idx1: RATE FUN_140dbc9d0(p1) + SPR-button FUN_140dbc360(b1)
- idx2: FEEDB FUN_140dbc6c0(p2) + FRZ-button FUN_140dbc120(b2)
- idx3: FILTER FUN_140dbc770(p3); button 3 (RST) has no DSP handler (re-applies filter only) [H]
- idx4: D/W FUN_140dbc4b0(p4) + ON-button FUN_140dbc210(b4)

### 1. Parameters
Defaults (StaticProperties[1] = 140d95ee0): idx0 0.501961 (=128/255, @143ff2298), idx1 0.49975 (@143ff228c; -> step 3), idx2/3/4 = 0.5. [H]
UI order (brief convention): knob1 FILTER (idx3), knob2 FEEDB (idx2), knob3 RATE (idx1), D/W idx4, Group knob idx0. Matches manual order FILTER/FEEDB/RATE. [H names, M order]

| idx | UI | name | default | law (see below) |
|---|---|---|---|---|
| 1 | knob3 | RATE | 0.49975 | step = floor(6*v+0.5) in 0..6 (7 steps), table 4.1 |
| 2 | knob2 | FEEDB | 0.5 | shaped feedback gain y(x), 4.3 |
| 3 | knob1 | FILTER | 0.5 | LP+HP cutoffs from two piecewise tables, 4.4; also changes feedback gain and input gain |
| 4 | D/W | D/W | 0.5 | dry/wet law 4.2 |
| 0 | group | DELAY | 0.501961 | group mode only, 6 |
Buttons: 0 "On" (group-mode on), 1 "SPR" (stereo spread), 2 "FRZ" (freeze), 3 "RST" (no DSP), 4 "ON" (single-mode on). Section 5.

### 2. State layout (S offsets, for the port)
- +0x00 f RATE knob value; +0x04 f FILTER value; +0x08 f FEEDB value; +0x0c f D/W value; +0x10 f group-knob value
- +0x14 i On(b0) raw; +0x18 i ON flag (the effective on/off, set by b0 in group mode and b4 in single mode); +0x1c i FRZ button; +0x20 i SPR button; +0x24 i spread_active = SPR*ON; +0x28 i freeze_pending = ON*FRZ; +0x2c i freeze_active (1 = frozen)
- +0x30 f sample rate; +0x34 f filter feedback bonus; +0x38 f feedback shape y
- +0x50..0x7c: 12 smoothed values in 3 vec4 (current); +0x80..0xac per-sample deltas; +0xb0..0xdc targets
  - vec1: A input gain (0x50/target 0xb0), B freeze blend (0x54/0xb4), C feedback gain (0x58/0xb8), D L-R offset samples (0x5c/0xbc)
  - vec2: dry (0x60/0xc0), wet (0x64/0xc4), g_LP (0x68/0xc8), g_HP (0x6c/0xcc)
  - vec3: unused, rate step index (0x74/target 0xd4), unused, unused
- +0x100 f tap unit u = samples per 1/32 bar (smoothed), target +0x120, delta +0x110
- +0x158.. filter states: x_prev[4] 0x160, y1_prev[4] 0x170, y2_prev[4] 0x180, out vec 0x190..0x19c; coef a_LP 0x1a0, b_LP 0x1b0, g_LP 0x1c0, a_HP 0x1d0, b_HP 0x1e0, g_HP 0x1f0 (4 lanes each)
- +0x208 i samples since FRZ press (counter), +0x206 counter-enable; +0x214 i write index; +0x218/+0x220 float* delay lines L/R
- +0x238 f tempo; +0x23c f 1/sr; +0x244 2*pi, +0x248 pi, +0x24c pi/2; +0x258 i control block = 128; +0x25c i block counter; +0x260 i mask = 0x3ffff; +0x264 i alloc = 0x40003 floats
- +0xe8/+0x138 i N = ramp length in blocks; +0xec/+0x13c f 1/(N*128)

### 3. Constants
| value | addr | meaning |
|---|---|---|
| 0.5 | 143172040 | rounding / thresholds |
| 1.0 / 2.0 | 143172058 / 14317edc0 | |
| 0.91 | 143183c00 | feedback scale |
| 0.33 | 143ff2a84 | filter->input gain factor |
| 0.225 | 143ff2a80 | filter->feedback bonus slope |
| 0.2 | 14317203c | filter bonus threshold |
| 2.775556 / 1.109556 / 0.443556 | 143ff2a94 / 143ff2a90 / 143ff2a88 | feedback shape polynomial |
| 0.125 | 143184b3c | 1/8 beat (= 1/32 bar) |
| 0.01 | 143172038 | min tempo (beats/s) |
| 0.002 | 143179394 | L/R offset seconds |
| 0.05 | 1431793a0 | ramp time seconds |
| 0.494 | 143ff2a8c | cutoff cap as fraction of sr |
| 5.0, 1381.882 | 143184bd0, 1433141b4 | MIDI note -> pitch-table index: k = 5*note + 1381.882 |
| 6.0 | 143182910 | rate steps |
| 1e-15 | 143ff2260 (double) | ramp snap threshold on delta^2 |
| rate table | 143ff2a10 | 7 entries x 4 floats, 4.1 |
| LP/HP note tables | 143ff29b0 / 143ff2950 | 4.4 |
| pitch table | 161dbf640 (runtime) | built by static init FUN@1404de380: T[0]=2^-20, T[k]=2^(k/60-20) for k=1..2400, stored as {value, T[k+1]-T[k]} pairs. So note m -> f = 2^(m/12 + 23.03136 - 20) = 440*2^((m-69)/12) (MIDI note = m), linear interpolation between 0.2-semitone knots. [H] |

### 4. Knob laws

#### 4.1 RATE (FUN_140dbc9d0 @140dbc9d0) [H]
S+0x00 = v; target step index S+0xd4 = floor(6*v + 0.5) (0..6). Thresholds v = 1/12, 3/12, ... 11/12.
Display (FUN_140dbbcb0, in group mode uses S+0x10 instead of S+0x00): step 0 "4/4", 1 "3/8", 2 "1/4", 3 "3/16", 4 "1/8", 5 "1/16", 6 "1/32".
Rate table @143ff2a10, entry n = [Lmult(n), Lmult(n+1), Rmult(n), Rmult(n+1)], multipliers of u (1/32 bar):
| step n | note (L) | L mult | R mult (spread) | R note |
|---|---|---|---|---|
| 0 | 4/4 | 32 | 32 | 4/4 |
| 1 | 3/8 | 12 | 16 | 2/4 |
| 2 | 1/4 | 8 | 12 | 3/8 |
| 3 | 3/16 | 6 | 8 | 1/4 |
| 4 | 1/8 | 4 | 6 | 3/16 |
| 5 | 1/16 | 2 | 4 | 1/8 |
| 6 | 1/32 | 1 | 1 | 1/32 |
(entry 6 = [1,1,1,1].) Manual's L list (with typos "2/4") and R list (typo "3/8,3/8") match this table.
DIRECTION CONFLICT: manual says RATE Min..Max = 1/32..4/4, code has value 0 = 4/4 (display strings and table agree with each other). Host may invert before setParam (not traced); user-visible behaviour must be confirmed on a running Traktor. [H code, L direction at host level]
Default step 3 = 3/16 (middle).

#### 4.2 D/W (FUN_140dbc4b0 @140dbc4b0) [H]
S+0x0c = p. wet_base = (2-p)*p. dry_base = min(2*(1-p), 1)^2.
- ON=0 (S+0x18==0): dry = 1, wet = wet_base (whatever freeze state)
- ON=1, frozen=0: dry = dry_base, wet = wet_base
- ON=1, frozen=1: dry = 0, wet = 1
Targets S+0xc0 (dry), S+0xc4 (wet), smoothed 50 ms. Not the cos^2 law.
D (L/R offset) target S+0xbc = floor((1-p)*p*sr*0.002 + 0.5) samples when frozen != 1, else 0 (max 0.5 ms at p=0.5; 22 samples at 44.1k).
In group mode FUN_140dbc4b0 is fed min(group, 0.5).

#### 4.3 FEEDB (FUN_140dbc6c0 @140dbc6c0) [H]
x = v (0..1). y = x^2 * (2.775556 - 2.219112*x + 0.443556*x^2) (written in code as x*[(c1 - a*c2)*x - (c2 - a*c3)*x*a], a=|x|). y(1)=1. S+0x08 = v, S+0x38 = y.
Samples: y(0.1)=0.0256, 0.25 -> 0.1405, 0.5 -> 0.4442, 0.75 -> 0.7654, 0.9 -> 0.9215.
Derived targets (FUN_140dbbe50 @140dbbe50, FUN_140dbbe00):
- C feedback gain (S+0xb8) = y*0.91 + S+0x34, or 1.0 if freeze_active*ON == 1. S+0x34 = 0 if FILTER<=0.2 else (FILTER-0.2)*0.225 (max +0.18, so loop gain can be 1.09 at max FEEDB+FILTER; filter loss compensates) [H]
- A input gain (S+0xb0) = 0 if freeze_active==1; else (FILTER*0.33 + 1 - g(y)) * ON, with g(y) = y if y<=0.5, else 0.5*(2y-1)^2. NOTE g jumps from 0.5 to 0 at y=0.5 (FEEDB v ~ 0.5425): input gain steps up ~0.5 there. Looks like an NI quirk; reproduce as is (smoothed by the 50 ms ramp). [H]
Every FEEDB/FILTER/ON/FRZ change recomputes A and C.

#### 4.4 FILTER (FUN_140dbc770 @140dbc770) [H]
p = v. S+0x04 = p. Position f = (p+1)*10 (10..20); i = floor(f); t = f - i.
Two note tables (MIDI note numbers), knots every 0.1 of p (index 10..20 of each table):
- HP table A @143ff2950: idx10..20 = -20, -9, 12.5, 30, 44.5, 51, 55, 59.5, 63.5, 64.5, 65.5 (idx 21 = 0, only read with t=0)
- LP table B @143ff29b0: idx10..20 = 136.5, 134.5, 132.5, 130.5, 128, 124.2, 119.8, 114.3, 111.8, 111.1, 110.8
note = lerp(T[i], T[i+1], t) (linear in note); Hz = 440*2^((note-69)/12) (via pitch table, 5 knots per semitone, linear in Hz between knots); cutoff = min(Hz, 0.494*sr); g = tan(pi*cutoff/sr) (tanf).
S+0xcc <- HP g (table A); S+0xc8 <- LP g (table B). Targets, ramped 50 ms.
| p | HP Hz | LP Hz |
|---|---|---|
| 0.0 | 2.58 | 21714 (capped at 0.494*sr: 21.8k@44.1k, 23.7k@48k) |
| 0.1 | 4.86 | 19345 |
| 0.2 | 16.8 | 17235 |
| 0.3 | 46.3 | 15354 |
| 0.4 | 106.9 | 13290 |
| 0.5 | 155.6 | 10671 |
| 0.6 | 196.0 | 8276 |
| 0.7 | 254.2 | 6023 |
| 0.8 | 320.2 | 5214 |
| 0.9 | 339.3 | 5007 |
| 1.0 | 359.5 | 4921 |
(Manual: "similar to band-pass", open at full left. Max HP 359 Hz, min LP 4.9 kHz: a gentle band-limit, not a narrow band-pass.)
Side effects of FILTER: S+0x34 (feedback bonus, 4.3), input gain term FILTER*0.33 (A), then FUN_140dbbe50 recompute. Default knob 0.5 is NOT open (HP 156 Hz, LP 10.7 kHz).

### 5. Buttons [H unless noted]
- ON (idx4 FUN_140dbc210 @140dbc210; idx0 "On" FUN_140dbbfc0 @140dbbfc0 does the same but only if group mode): S+0x18 = b; recompute A, C; S+0x24 = SPR*ON. If b<1: S+0x28=0 (no pending freeze), counter off, B target 0, C and A recomputed, D/W re-applied (dry=1 path, input gate A=0 so the line stops being fed but the tail keeps circulating). If b>=1: counter on, S+0x28 = ON*FRZ.
- SPR (idx1 FUN_140dbc360): S+0x20 = b; S+0x24 = b*ON. When spread_active == 0 the R-channel taps copy the L taps; when 1 the R taps use the R columns of table 4.1. Switch is instantaneous (no crossfade) [H].
- FRZ (idx2 FUN_140dbc120): press (b>=1): S+0x1c=1, S+0x28 = ON, S+0x206=1 (start counting samples in S+0x208). The freeze only becomes active when S+0x208 exceeds the current L tap-0 delay length (u*mult+D, in samples), i.e. after one full delay period; then: S+0x2c = S+0x28, B target = 1, C target = 1, A target = 0, dry/wet -> frozen row of 4.2, D target = 0 (all 50 ms ramps), counter reset. Release (b<1): S+0x1c=0, S+0x28=0, S+0x2c=0 immediately, B target 0, C, A, D/W, D recomputed to normal. Rate knob keeps working while frozen (manual says so; code: no gating) [H]. Filter stays in the loop (frozen feedback gain 1.0 times the filter), so "endless" freeze needs FILTER = 0 -- but note FILTER=0 still has HP 2.6 Hz / LP at cap, i.e. nearly transparent [H].
- RST (idx3): no DSP handler [H]. UI-level.
- Group "On" and FRZ/SPR/RST in group mode: see 6.

### 6. Group mode
vft[7] setGroupMode(flag) FUN_140dbc370: S+0x211 = flag (ctor default 1). flag==0: only sets a dirty bit, nothing reset (single mode: group knob idx0 handler becomes inert, "On" b0 inert). flag!=0 forces:
- RATE value S+0 = 0.5, rate step target S+0xd4 = 3 (3/16)
- FILTER = 0 via FUN_140dbc770(0) (HP 2.6 Hz, LP at cap: open)
- FRZ off (S+0x1c=0, S+0x28=S+0x2c=0, B=0), SPR off (S+0x20=S+0x24=0)
- D/W re-applied with current S+0x0c; A and C recomputed.
Group knob idx0 (FUN_140dbc5b0 @140dbc5b0, only when S+0x211 != 0): S+0x10 = v. x = max(0, 2v-1); feedback y = same polynomial as 4.3 applied to x; S+0x38 = y; D/W = min(v, 0.5). So lower half: D/W 0->0.5 with feedback 0 (one repeat only); upper half: D/W fixed 0.5, feedback rises to y(1)=1 (C=0.91). [H]
CONFLICT with manual ("knob works like RATE at a medium feedback") and with display code (group-mode display shows a RATE name from v*6). Probable reading: host sends the group value to idx0 AND idx1 (as seen in Gater), so rate follows the knob while idx0 adds the D/W+feedback macro. Host routing is not in these classes: NOT TRACED. [L for combined behaviour]

### 7. DSP structure
#### 7.1 Timing / smoothing
- sr set by vft[3]: N = max(1, (int)(sr*0.05/128 + 0.5)) blocks (17 @44.1k, 19 @48k, 38 @96k); per-sample delta factor 1/(N*128). Block = 128 samples (S+0x258), counter S+0x25c.
- 12 smoothed values + u: every sample cur += delta. At a block boundary: if a target changed (dirty flag S+0xe0) delta = (target-cur)/(N*128) for all 12, counter = N; otherwise counter-- and when 0 cur = target, delta = 0. Deltas with delta^2 < 1e-15 snap to target. So glides are linear, ~50 ms (plus up to 128 samples wait to the next block boundary). First run after stop/start (S+0x20d): all current = target immediately.
- Same scheme for u (S+0x100 <- S+0x120, dirty flag S+0x130, counter S+0x134).

#### 7.2 Tempo sync (FUN_140dbcad0 @140dbcad0) [H code, M unit]
Per process call: u_target = floor(0.125 / max(tempo, 0.01) * sr + 0.5), tempo = ctx float @+0x28. 0.125/tempo*sr = 1/32 bar iff tempo is in beats per second (BPM/60), because 1/32 bar = 1/8 beat. Matches table multipliers (32 = 4/4). Host side of that field not traced. [M]
Tempo change -> u glides linearly over ~50 ms (this alters delay time continuously = pitch bend of the tail). Delay time per tap = u * mult (mult from 4.1, fractional during a rate change).
Process asserts (int3) if S+0x210 == 0 (set by FUN_140dbcad0) - always set.

#### 7.3 Delay lines
Two float lines L,R (S+0x218, S+0x220), 262144 samples each (mask 0x3ffff) + 3 guard samples mirrored from the first 3 (so 4-point reads never wrap). Max delay usable: 262143 samples -> 4/4 needs tempo >= ~40.4 BPM @44.1k, 44 @48k, 88 @96k; below that taps alias into wrapped data (no clamp in code). Write idx S+0x214.
Interpolation: Catmull-Rom cubic Hermite, 4 points (buf[i-1], buf[i], buf[i+1], buf[i+2]) with m0=(y1-ym1)/2, m1=(y2-y0)/2: out = y0 + t*m0 + t^2*(3d-2*m0-m1) + t^3*(m0+m1-2d), d=y1-y0. Position p = wr' - delay, wr' = write idx AFTER increment; i = rint(p-0.5) (cvtps2dq, nearest-even), t = p - i in [0,1]. Result at integer delay n = buf[wr'-n] [H, verified in asm @140d98752].

#### 7.4 Per-sample algorithm (FUN_140d98110 @140d98110)
Variables: inL,inR; state s (see 2). Pseudocode:
```
each sample:
  block counter / ramp bookkeeping (7.1)
  advance 12 smoothed values and u by their deltas
  A,B,C,D = vec1; dry,wet,gLP,gHP = vec2; k = max(vec3[1],0)  // rate step index (float)
  n = floor(k); f = k - n
  (m0,m1,m2,m3) = rate_table[n]            // [Lcur, Lnext, Rcur, Rnext]
  if spread_active == 0: m2,m3 = m0,m1
  d0 = u*m0 + D ; d1 = u*m1 + D            // L line
  d2 = u*m2 - D ; d3 = u*m3 - D            // R line   (L/R offset +-D samples, always on)
  if freeze_counter_enabled: counter++ ; if d0 < counter: freeze_active = freeze_pending;
        B_target = freeze_pending; recompute C,A,D/W targets; counter = 0; enable = 0   // freeze latch (5)
  line_L[w] = fbL ; line_R[w] = fbR           // values computed at END of previous sample (lanes 2,3 below)
  if w < 3: mirror into guard slots;  w = (w+1) & mask
  tL0 = hermite(line_L, w-d0); tL1 = hermite(line_L, w-d1)
  tR0 = hermite(line_R, w-d2); tR1 = hermite(line_R, w-d3)
  xL = tL0 + (tL1-tL0)*f ; xR = tR0 + (tR1-tR0)*f      // rate-change crossfade, linear
  // filter: 4 lanes. lane0 = xL, lane1 = xR, lane2 = prev y2 of lane0, lane3 = prev y2 of lane1
  coefficient refresh when gLP/gHP deltas != 0 (or first run): aLP=1/(gLP+1), bLP=gLP-1, aHP=1/(gHP+1), bHP=gHP-1 (all lanes equal)
  for lane in 0..3:
     y1 = aLP*(gLP*(x + x_prev) - bLP*y1_prev)           // bilinear one-pole LP
     y2 = aHP*((y1 - y1_prev) - bHP*y2_prev)             // bilinear one-pole HP
     update x_prev=x, y1_prev=y1, y2_prev=y2
  // lane2/3 input is the OLD y2 of lane0/1 => 2nd pass delayed by 1 sample; net filter = (LP*HP)^2
  mix = B*(1-C) + C
  fbL = mix*y2[2] + A*inL ; fbR = mix*y2[3] + A*inR       // written to the lines next sample
  outL = wet*y2[2] + dry*inL ; outR = wet*y2[3] + dry*inR
```
Filter notes: LP and HP are first-order bilinear (g = tan(pi f/sr)); coefficients are recomputed per sample only while the cutoff is gliding (stored coefs may lag the final snapped g by one delta). Feedback and wet both come from the twice-filtered delayed signal (2 cascaded LP+HP pairs, 12 dB/oct each side, 1 extra sample delay between passes) [H].
Saturation / limiting: none found in this class. Denormals: delta^2 < 1e-15 snap only [H].
Total loop delay = d samples (read at integer d returns the sample written d steps earlier; the 1-sample write latency and cascade latency are absorbed in the position arithmetic as in the pseudocode). Exact loop-delay count of the cascade not further analysed [M].

#### 7.5 Rate-change crossfade [H]
Rate step target S+0xd4 changes -> the smoothed index k=S+0x74 ramps linearly (50 ms ~ N*128 samples) from the old to the new step through all intermediate integer steps; between steps n and n+1 the output is the linear crossfade (1-f)*tap(mult_n) + f*tap(mult_{n+1}) of two interpolated reads. No pitch glide, no clicks; a jump 0->6 sweeps through every step in turn. Linear (not equal-power) crossfade.

#### 7.6 Freeze latch [H]
FRZ press does not freeze at once; it waits samples >= current L tap-0 delay (one delay period), then closes input (A->0), sets loop gain to 1 (C->1, B->1), wet=1, dry=0, offset D->0; all as 50 ms ramps. Rate still changes the read taps while frozen. Release is immediate (state flags) with 50 ms ramps back.

### 8. Open items / Needs decompile
- Host routing of the group knob (idx0 vs idx1) and of tempo (ctx@+0x28 unit, beats/s assumed) and knob direction for RATE (code: 0 = 4/4, manual: min = 1/32). Not in bundle: Traktor FX host/FX4 wrapper callers of vft[5], vft[16], vft[17].
- vft[6] 1404ea000, vft[8]/[18] 1404ecba0, vft[10] FUN 140d96b70 sibling variants: generic, not traced.
- FUN 140da29c0 etc. (param range/step helper) not traced; not needed for DSP.
- Exact boundaries of wrap behaviour at very low tempo (no clamp) and the 0.5-quirk in g(y) were read but not exercised.


# Reverb (id 19)

Source: bundle_reverb.c. DSP state = effect object + 0x40 (called `S` below, byte offsets from S). Date 2026-11-15.
Vftable (Metaverb<3>): [1] activate FUN_140d94420->FUN_140dd6af0, [2] deactivate FUN_140d95a70->FUN_140dd6b90, [3] setSampleRate FUN_140da0a20->FUN_140dd7610, [4] effect id (returns 0x13 = 19) FUN_140d96620, [5] process FUN_140d9c2f0->FUN_140d9d070(S, L*, R*, n), [7] setGroupMode FUN_140da0860->FUN_140dd6fb0, [12] short names FUN_140d96890, [13] long names FUN_140d978f0, [15] button names FUN_140d95cb0, [16] setParam FUN_140d973c0, [17] setButton FUN_140d96fe0. StaticProperties [1] defaults FUN_140d95f50, [2] factory FUN_140d94e70 (allocs 0x300 bytes, runs ctor FUN_140dd66c0).
Process is in place on two separate channel arrays (L pointer, R pointer, frame count), not interleaved. Mono-mix is NOT done; L and R run as two independent chains (see 2).

### 1. Parameters and buttons

Short names (vft[12]): 0 "REVRB", 1 "SIZE", 2 "LP", 3 "HP", 4 "D/W". Long names (vft[13]): "REVERB", "SIZE", "LOWPASS", "HIGHPASS", "D/W".
The manual lists HP, LP, SIZE left to right, so UI knob 1 = idx 3 HP, knob 2 = idx 2 LP, knob 3 = idx 1 SIZE (confirms the index-reversal convention). All params are 0..1.

| idx | UI | name | default (FUN_140d95f50) | setter | law |
|---|---|---|---|---|---|
| 1 | knob 3 | SIZE | 0.501961 (=128/255, DAT_143ff2298) | FUN_140dd7370 | see 2.1 |
| 2 | knob 2 | LP | 0.898039 (=229/255, DAT_143ff22ac) | FUN_140dd7220 | high-shelf cut, see 2.3 |
| 3 | knob 1 | HP | 0.498039 (=127/255, DAT_143ff2288) | FUN_140dd70c0 | low-shelf cut, see 2.3 |
| 4 | D/W | D/W | 0.501961 | FUN_140dd7040 (stores S+0xc, then FUN_140dd6ef0) | see 2.5 |
| 0 | Group amount | group knob | 0 | FUN_140dd7060 | see 4 |

Buttons (vft[15] names; vft[17] handler FUN_140d96fe0):
| idx | name | handler | effect |
|---|---|---|---|
| 0 | ON | FUN_140dd6eb0: S+0x14=v; only if group flag S+0x16a: S+0x18=v, then FUN_140dd6d90 | "effect on" in Group mode |
| 4 | ON | FUN_140dd6ee0: S+0x18=v, FUN_140dd6d90 | "effect on" in Single mode |
| 2 | FRZ | FUN_140dd6ed0: S+0x1c=v, S+0x71=(v!=0), FUN_140dd6d90 | freeze, see 2.6 |
| 3 | RST | no case in setButton: ignored by this class | not traced elsewhere (base class?) |
| 1 | "" | unused | - |
Confidence: names, defaults, handlers high. ON-off semantic (S+0x18==0 means dry only) high.

### 2. DSP structure

#### 2.0 Overview (high confidence on topology, read from FUN_140d9d070)
Per channel (L: lines 0,2,4,6; R: lines 1,3,5,7), no L/R cross-feed inside the tank. Chain:
  x = in*Gin*inScale + fb  ->  HP-shelf  ->  LP-shelf  ->  AP_a -> AP_b -> AP_c -> pure delay D -> fb = g*D_out (back to x).
Wet output is taken from the output of AP_c (the signal that feeds D), not from the delay D. So it is a single-loop "allpass chain inside a decaying feedback loop" with in-loop tone shelves, plus 8 modulated delay lines (4 per channel, 4-point Hermite interpolated, LFO modulated).
The L and R chains differ only by delay-length scale (R is longer, see 2.1).

State layout (offsets from S): 0x00 SIZE, 0x04 LP, 0x08 HP, 0x0c D/W, 0x10 group amount, 0x14 ON(group), 0x18 ON, 0x1c FRZ, 0x20 sample rate (float), 0x24 dry-gain target, 0x30..0x6c filter lane coeffs, 0x70 frozen, 0x71 FRZ held, 0x72 freeze-pending, 0x74/0x78 freeze countdown/length, 0x80..0xbc current smoothed values (16 slots), 0xc0..0xfc per-sample deltas, 0x100..0x13c targets, 0x140..0x150 ramp control, 0x160..0x16a flags (0x16a = group mode), 0x170..0x17c write indices, 0x180..0x18c LFO phases, 0x190..0x19c LFO increments, 0x1a0..0x1cc filter state, 0x1d0 feedback inject, 0x1e0..0x218 eight delay-buffer pointers, 0x220..0x23c delay taps, 0x240..0x24c AP carry, 0x250/0x254 input sample, 0x258/0x25c output, 0x260 = 1/sr, 0x264 = 2*pi, 0x268 = pi, 0x26c = pi/2, 0x270 = block size 128, 0x274 block counter, 0x278 = buffer length 0x4003.

Smoothed slots (cur at 0x80+4k, target at 0x100+4k):
| slot | meaning | target set by |
|---|---|---|
| 0 / 1 | delay base length, L / R, in samples | SIZE (FUN_140dd7370) |
| 2 | LFO depth factor | SIZE |
| 3 | input scale | SIZE |
| 4 | allpass coefficient k | SIZE |
| 5 | LP tone g=tan(pi*fc/sr) | LP (FUN_140dd7220) |
| 6 | LP shelf coefficient (A^2-1) | LP |
| 7 | HP tone g | HP (FUN_140dd70c0) |
| 8 | decay rate a0 (1/(T60*sr)) | SIZE |
| 9 | wet gain | FUN_140dd6ef0 / 6d90 |
| 10 / 11 | dry gain L / R | FUN_140dd6ef0 / 6d90 |
| 12 | HP shelf coefficient (A^2-1) | HP |
| 13 | unused (copied only) | - |
| 14 | input gate A | 6ef0 / 6d90 |
| 15 | input gate B | FUN_140dd7010 / 6d90 |

#### 2.1 SIZE law (FUN_140dd7370; T(j) defined in 2.7)
Let p = SIZE, s = (0.69p + 0.31)*p (DAT_143ff3758 0.69, 3750 0.31), u = p*(2-p).
- Delay base, L: b_L = 0.01495435 * sr * 2^e   (DAT_143ff3744 = 0.01495435), e = 0.5314 + (4/3)*s - 25*(0.2-s)^2 [last term only when s<0.2]. (Exactly: index 1381.8816 - 5*f6, f6 = 30 - 16 s + 300*(0.2-s)^2[s<0.2]; 1381.8816 = DAT_1433141b4.)
- Delay base, R: b_R = b_L * 2^((2u+1)/12)   (R is 6%..19% longer than L; 1 + 2u semitone-like ratio).
- LFO depth factor slot2 = u + 0.3.
- Input scale slot3 = 0.9 - 0.4*s^2.
- Allpass coefficient slot4 = k: for s>=0.2: k = -0.5 - s/24 (-0.04166667 = DAT_143ff3770); for s<0.2: k = 5*(0.2-s)^2 - 0.5 + max(s,1e-4)*(0.41666667*(0.2-s)^2 - 0.04166667). (k = -0.30 at p=0, -0.514 at p=0.5, -0.542 at p=1.)
- Decay rate slot8 a0 = 2^(3.0314 - 8 s)/sr   (index 1381.8816 - 480*s). Equivalent per-line T60 = 2^(8s - 3.0314) seconds: 0.122 s at p=0, 0.76 s at default, 31.3 s at p=1.
- Also stores S+0 = p, sets dirty flags (S+0x140 = 1, S+0x150 = 1, S+0x161 = 1).
Numbers at 48 kHz (b_L in samples / ms): p=0: 519 / 10.8; p=0.25: 1040 / 21.7; p=0.502: 1407 / 29.3; p=0.75: 1841 / 38.4; p=1: 2614 / 54.5. b_R: 550, 1159, 1626, 2174, 3109.
Confidence: high on formulas, medium on the T(j) reading (2.7).

#### 2.2 Delay lines, allpasses, modulation (high)
Eight buffers of 0x4003 floats (mask 0x3fff, so 16384 samples; entries 0x4000..0x4002 mirror 0..2 so a 4-tap read never wraps). Per-channel length multipliers (constants at 0x1619b8f20 / 0x1619b8f30):
| line | buffer | channel | role | length |
|---|---|---|---|---|
| 0 | S+0x1e0 | L | allpass A | b_L * 0.506394 |
| 4 | S+0x200 | L | allpass B | b_L * 0.803851 |
| 2 | S+0x1f0 | L | allpass C | b_L * 1.0 |
| 6 | S+0x210 | L | pure delay D (k=0) | b_L * 1.498307 |
| 1,5,3,7 | 0x1e8, 0x208, 0x1f8, 0x218 | R | same roles | b_R * same multipliers |
Total L loop approx 3.8086*b_L = 41 ms (p=0) .. 207 ms (p=1) plus a few samples of pipeline latency (see pseudo-code).
Maximum delay incl. LFO at 48 kHz: 1.4983*b_R + 2*depth = about 4.7k samples (p=1), buffer holds 16384.
Each allpass is a Gerzon/Schroeder section with the same k for lines 0..5: v = d - k*in; write = k*v + in; out = v (transfer (z^-D - k)/(1 - k z^-D)). Line 6/7 use k = 0 (plain delay: write = v2, out = d6).
Modulation of every line: pos_i = base_i + (1 + sinp(phase_i)) * depth, depth = sr * slot2 * 0.0005 samples (0.15 ms at p=0 .. 0.65 ms at p=1; DAT_1431a05e0 = 0.0005), sinp(a) = 8a - 16a|a| for a in [-0.5,0.5) (parabolic sine, constants 8 and 16 at 0x1619b8ed0/ee0).
LFO: 4 oscillators (S+0x180..0x18c), all with increment 1.5151515/sr cycles/sample (DAT_143ff375c = 1.5151515, set in FUN_140dd7610 to S+0x190..0x19c) = 1.515 Hz, all start at 0; phase kept in [-0.5,0.5) by subtracting 1 when >= 0.5. Line phases = osc_k + offset: A-set lines 0..3 offsets (0, 0.125, 0.5, 0.625), B-set lines 4..7 offsets (0.25, 0.375, 0.75, 0.875) (0x1619b8eb0 / ec0).
Interpolation: i = trunc(pos), frac = pos - i, t = 1 - frac. Read r = (w - i - 2) & 0x3fff, y[-1..2] = buf[r..r+3] (w = write index already incremented, buffer read BEFORE the sample is written). Catmull-Rom/Hermite: c1=(y1-y[-1])/2, m1=(y2-y0)/2, out = ((((c1+m1) - 2(y1-y0))*t + (3(y1-y0) - (c1+m1) - c1))*t + c1)*t + y0. Tap is computed after the write and consumed on the NEXT sample, so effective delay = pos + 1.
Confidence: high.

#### 2.3 In-loop tone filters (HP and LP are SHELVES, not full filters)
Both are `y = x + m * F(x)` with F a bilinear one-pole and m = A^2 - 1 (<= 0), so they cut but never fully remove. Coeff g = tan(pi*fc/sr) (computed `tanf(fc*2pi*(1/sr)*0.5)`, fc = product of two table values).
- One-pole TPT forms, per sample, with g, a = g-1, r = 1/(g+1): lowpass lane (HP stage): t = ((x + xprev)*g - a*tprev)*r; high-pass lane (LP stage): t = ((x - xprev)*1 - a*tprev)*r. (State kept as s = +x or -x, lanes 0,1 = +1, lanes 2,3 = -1 via constants 0x1619b8ef0.) 1e-27 added for denormals.
- HP knob (idx 3, FUN_140dd70c0, p = HP): A_h = T(1200 - 89.69205*p) = 10^(-0.9p) , so shelf depth m_h = A_h - 1 = 10^(-0.9p) - 1 (erratum 15 Nov, DEV4: A_h^2 gives -36 dB and breaks the fit against the 8 Nov captures), i.e. 0 dB at p=0 down to -18 dB at p=1 (linear in dB); fc_hp = T(1581.8816 + 120p) * T(1200 + 89.69205p) = 82.41 * 2^(3.49487 p) Hz: 82 Hz (p=0), 276 Hz (p=0.5), 929 Hz (p=1). Low-shelf cut: x - |m|*LowPass(x). Manual: "fully open when turned left" matches p=0 = no cut. Default p=0.498: -9.0 dB at 275 Hz.
- LP knob (idx 2, FUN_140dd7220, p = LP, q = 1-p): A_l = T(1200 - 59.7947*q*(2-q)) = 10^(-0.3*q(2-q)) (amplitude), shelf m_l = A_l^2-1: 0 dB at p=1 (open right), -12 dB at p=0, depth = 12*q*(2-q) dB. fc_lp = T(1981.8816 - 170 q) * A_l = 2^(13.0313 - 2.8333q - 0.99658*q(2-q)) Hz: 8372 Hz (p=1), 1868 Hz (p=0.5), 589 Hz (p=0). High-shelf cut: x - |m|*HighPass(x). Default p=0.898: -2.3 dB at 5.99 kHz.
- Each setter stores g -> slot 5/7 and m -> slot 6/12 as targets (S+0x114/0x118 LP, 0x11c/0x130 HP), sets S+0x162/0x163 "valid" flags. Coefficient blocks (g-1, 1/(g+1)) are recomputed per sample only while the matching slot deltas are non-zero or S+0x167 (force) is set.
- Order inside loop: x -> HP-shelf (lanes 0,1) -> LP-shelf (lanes 2,3). Because the 4 lanes are one SIMD vector the LP stage reads the HP output of the PREVIOUS sample (1-sample latency). Tone filters sit INSIDE the feedback loop, so they act on every recirculation.
Confidence: topology and formulas high; the table scale (T) medium-high.

#### 2.4 Feedback and decay (high)
Loop gain g_L = 10^(dB/20) with dB = a0 * (-60) * pos6_L where pos6 is the modulated position (samples) of line 6 (R: line 7, separately), i.e. -60 dB per T60 measured on line D only. If dB <= -144 the gain is the floor 6.3096e-8 (DAT_143ff2240 = 10^(-144/20)). Evaluated via the exp table (index = dB*9.965784 + 1200, DAT_143ff22bc, clamp: >=2400 -> table end, <0 -> 0).
fb_L(n+1) = g_L * D6_L(n) is injected at the filter input of the next sample (S+0x1d0 / 0x1d4). Since D is only 1.4983/3.8086 = 39% of the loop, true RT60 = T60_line * 2.54 (derived): ~1.9 s at default SIZE (before shelf losses). No explicit feedback clamp or saturator found.

#### 2.5 D/W and gains (FUN_140dd6ef0, FUN_140dd6d90; high)
dw = S+0xc (param idx 4, or min(0.5, 10*groupAmount) in group mode).
 - if dw < 0.5: wetGain = 1.8*dw, dryTarget(S+0x24) = 1.0
 - if dw >= 0.5: wetGain = 0.9 (DAT_143184b50), dryTarget = 2*(1 - dw)
Slots: slot9 = wetGain; slot10 = slot11 = (ON==0) ? 1.0 : (frozen ? 0 : dryTarget). So dry is fully ON when the effect is switched off, and muted while frozen.
Input gates: slot14 = 1 if (freezePending or (ON and not frozen)) else 0; slot15 = frozen ? 0 : 1.
Output per sample: outL = slot10*G*inL + slot9*v2_L ; outR = slot11*G*inR + slot9*v3_R, with G = 1 - (1-slot15)*slot14. Input into tank: x = (slot15*slot14*G*in + 1e-27) * slot3 + fb. (This differs from Traktor's own wet/dry law sub_140e2e730; here it is a plain linear gain with 0.9 max wet and dry = 2(1-dw) above 0.5.)

#### 2.6 Freeze (FRZ), button idx 2 (FUN_140dd6d90 / 6ef0 / 7010; high on state logic, medium on audible result)
- FRZ pressed while ON: freeze-pending flag S+0x72 = 1 and countdown S+0x74 = S+0x78 = int(0.125*sr) samples (set in FUN_140dd7610). During pending nothing changes (input gate stays open).
- When countdown expires (checked per sample in process): S+0x70 = 1 (frozen), FUN_140dd6ef0 + FUN_140dd7010 re-evaluate targets: input gates slot14, slot15 -> 0 (closed), dry slots 10/11 -> 0. All of these ramp over the 140 ms smoother.
- FRZ released or ON off: S+0x70 = 0 immediately and targets restore.
- Feedback gain is NOT changed by freeze: nothing raises g toward 1. The tail keeps decaying at the SIZE-set RT60 (31 s at SIZE max, so effectively held only at large SIZE). Anything beyond this (e.g. Traktor "sustain") was not found in this class. Medium: assumption that no other code path touches slot8 on freeze.
- Reset (FUN_140dd6c40, called at deactivate FUN_140dd6b90): zero all 8 buffers and all states, S+0x74 = S+0x78.

#### 2.7 Exp table T(j) (inferred, medium-high)
Shared lookup at 0x161dbf640 (pairs value,slope; 2400 entries; runtime-filled .data, builder not traced). Index j float; i = (short)trunc(j); if i >= 0x960 -> DAT_161dc4140 (last entry); if i < 0 -> 0; else v[i] + frac*slope[i] (linear interp).
Inferred T(j) = 2^((j-1200)/60). Evidence: (a) DAT_143ff22bc = 9.965784 = 60*log2(10)/20, so index 1200 + 9.965784*dB gives 10^(dB/20); (b) -144 dB clamp constant = 6.3096e-8 = 10^(-144/20); (c) HP shelf at p=1 comes out as exactly -18.000 dB and LP shelf -12.000 dB; (d) HP fc low end = 82.41 Hz (E2). Table body not read.

#### 2.8 Parameter smoothing (FUN_140d9d070 head; high)
Per sample cur[k] += delta[k]. Every 128 samples (S+0x270) at a block boundary: if the dirty flag S+0x140 is set, new delta[k] = (target[k]-cur[k]) / (N*128) (S+0x14c = 1/(N*128)), with snap-to-target when delta^2 < 1e-15; N = max(1, int(0.14*sr/128 + 0.5)) (S+0x148, set in FUN_140dd7610; 53 blocks at 48 kHz => 140 ms) and the block countdown restarts at N, so a mid-ramp change gets a fresh full 140 ms linear ramp from the current value. When the countdown hits 0, cur = target exactly and deltas = 0. Activation (FUN_140dd6af0) copies all targets to cur at once. Sample-rate change (FUN_140dd7610): sets S+0x20=sr, S+0x260=1/sr, LFO increments, S+0x74/0x78 = int(sr*0.125), re-runs the SIZE/LP/HP setters.

### 3. Pseudo-code (own words)

```
// per sample, state S, in = (inL, inR)
cur += delta ; maybe block-boundary ramp logic (2.8)
g14 = cur[14]; g15 = cur[15]
G   = 1 - (1-g15)*g14
gin = g15*g14*G
// filter coefficients (recompute only when slot 5/6/7/12 are moving)
xL = (gin*inL)*cur[3] + fbL ;  xR = (gin*inR)*cur[3] + fbR
yL = hpshelf_L(xL) ; yR = hpshelf_R(xR)              // m = cur[12], g = cur[7]
zL = lpshelf_L(yL_prev) ; zR = lpshelf_R(yR_prev)    // m = cur[6],  g = cur[5]; reads previous-sample HP output
k  = cur[4]
// advance 4 LFO phases, advance write index w
for each line i: pos_i = mult_i*base_ch + (1 + sinp(osc + off_i)) * (sr*cur[2]*0.0005)
                 d_i = hermite(buf_i, w, pos_i)       // taps from PREVIOUS write; stored in tap[i]
// allpass chain, L (R identical with lines 1,3,5,7 and base_R)
v0  = tap0 - k*zL ;       write0 = k*v0 + zL
w4  = tap4 - k*v0 ;       write4 = k*w4 + v0
v2  = tap2 - k*w4_prev ;  write2 = k*v2 + w4_prev    // w4_prev = previous sample's w4
d6  = tap6 ;              write6 = v2               // pure delay
gL  = pow10( cur[8] * -60 * pos6 / 20 )  (floor 6.31e-8 if dB <= -144)
fbL = gL * d6                                       // used next sample
outL = cur[10]*G*inL + cur[9]*v2
```
Rust notes: keep one-sample pipeline offsets only if bit-exactness matters; they change the loop length by 3-4 samples.

### 4. Group mode (setGroupMode FUN_140dd6fb0, setParam idx 0 FUN_140dd7060)
- Entering Group mode (S+0x16a != 0): LP forced to 0.92 (DAT_1431a11ac), HP forced to 0.2 (DAT_14317203c), FRZ forced off (S+0x1c = 0, S+0x71 = 0, FUN_140dd6d90). Button idx 0 then also drives ON (S+0x18).
- Group amount (idx 0) in Group mode: SIZE = amount (FUN_140dd7370, argument passed in a register the decompiler dropped, medium confidence) and D/W = min(0.5, 10*amount) then FUN_140dd6ef0, i.e. wet fades in over the first 5% of the knob then holds at 0.9 wet / 1.0 dry. In Single mode idx 0 only sets a dirty flag (S+0x165). Matches manual "works like the SIZE knob".
- Forced shelf values (from 2.3): LP 0.92 -> -1.84 dB high-shelf at about 6.4 kHz; HP 0.2 -> -3.6 dB low-shelf at 134 Hz.

### 5. Confidence summary
high: topology (8 lines, allpass k, LFO, Hermite, in-loop shelves, feedback from line 6/7), SIZE/LP/HP/D/W formulas, smoothing, button logic, gain slots.
medium: T(j) identification, group-mode SIZE argument, "no other freeze effect", effective RT60 factor 2.54 (derived), 1-sample pipeline detail.
low/not traced: table builder, RST button, host-side param scaling beyond 0..1, `Metaverb<3>` template parameter meaning, vft[9] display text.

### 7. Needs decompile
- Builder of the exp table at 0x161dbf640 (find writers/xrefs to 0x161dbf640 and 0x161dc4140) to confirm T(j) = 2^((j-1200)/60).
- Any base-class handler of button idx 3 "RST" (FX4Effect / FX4EffectImpl<MetaverbImpl<3>> vftable).
- vft[9] FUN_1404ec700 (display text) if value-readouts matter.


# Filter (id 9) and Filter LFO (id 7)

Static analysis of Traktor Pro 4.exe, bundle `gout/bundle_filter.c`, 2026-11-15. Confidence: H = read directly, M = inferred from code shape, L = guess.
Notation: B = Filter DSP state = effect object + 0x40 (embedded, byte offsets `B+0x..`; `B[n]` = float index n = byte 4n). S = Filter LFO DSP state (heap, 0x10c bytes, pointer at effect+0x40). L = effect+0x50 = shared LFO helper (same code as Flanger, see flanger.md section 0). All addresses are VAs. No Intel IPP / IPPCODE calls, no third-party markers in either effect (all scalar SSE, in-house style).

Shared building blocks (both effects use them):

1. **Bilinear one-pole LP stage** (4 in series = 24 dB/oct "ladder"). Coefficients from cutoff fc (Hz), sr:
   `x = max(fc,0)*pi/sr; g = x + x^3*(x^2*0.1333333 + 0.3333333)` (5th-order tan series, NOT exact tan; 0x140dd1460 consts @143ff2270, @143184b44); `G = g/(1+g)`, `A = (g-1)/(g+1)`.
   Stage: `v = in*G - A*s; y = v + s; s = v` (unity DC gain, state s). H
2. **Feedback law**: u = x - f(k*y4), y4 = output of 4th stage. Soft clipper f(v): linear for |v| <= 0.5; for 0.5 < |v| < 1.5 `f = sign*(|v| - 0.5*(|v|-0.5)^2)`; saturates at +-1 for |v| >= 1.5 (slope 1 at 0.5, 0 at 1.5). The loop is solved EXACTLY (zero delay feedback, closed form), see pseudo-code. H
3. **Resonance gain law**: `k = k0 * (1 - 0.3299*(clamp(fc,5000,12000)-5000)/7000)`, i.e. Filter: `k = (4 - (clamp(fc,5000,12000)-5000)*0.0001885714)*res` (@143ff3500, @143179438=4); Filter LFO: `k = (1 - (clamp(fc,5000,12000)-5000)*4.714281e-5)*(4*res)` (@143ff34b4). Both = 4*res at <=5 kHz falling to 0.67*4*res at 12 kHz. H
4. **Note -> Hz** (Filter only): `fc = 2^((5*note + 1381.88)/60 - 20)` via the shared pitch table 0x161dbf640 (linear interp between 1/5-semitone knots; index>=2400 returns top entry, <0 returns 0). `note` = MIDI-like number (note 69 = 440 Hz; 5*note+1381.88 constant @1433141b4). H
5. Exp2 used by Filter LFO: `fc = 8.17742 * 2^(0.0833292*note)` (poly 2^f = 1+0.693f+0.242f^2+0.056f^3, f in [-.5,.5] via round; consts @143ff291c, @143ff2934, @143ff24c4/24cc/24e0). Essentially 440*2^((note-69)/12)/... = same scale (note 129 -> 14079.3 Hz, @143ff34e0 = cap). H
6. Sqrt in the Filter LFO solver is a 1024-entry table approximation (log2 / exp2 tables 0x1619c50e0, 0x1619c40d0, relative error ~1e-6). Use a plain sqrt. M

---------------------------------------------------------------------------------------------------

### A. FILTER (id 9, class NI::FX4::LadderFilterHand<3> wrapping FXCORE::LadderFilterHandImpl<3>)

Vftable (0x140d93ec0 base): [1] 0x140d943f0 start (B+0x10 := B+0x50, sets run flag B+0x380 byte), [2] 0x140d95a40 stop (clears states via 0x140dd0e30), [3] 0x140da0a10 set sample rate -> 0x140dd1b40, [5] 0x140d9c2d0 process -> 0x140d9c3d0, [7] 0x140da0850 group setter -> 0x140dd0c10, [12] 0x140d967e0 short names, [13] 0x140d97720 long names, [15] 0x140d95c40 button names, [16] 0x140d97380 setParam, [17] 0x140d96fd0 setButton. StaticProperties: [1] 0x140d95f20 defaults, [2] 0x140d94dc0 factory (alloc 0x3c0).
Effect object: float params at +0x390 + 4*idx (0..4), button ints at +0x3a4 + 4*idx. Both setters then call dispatcher 0x140da0b90(idx), which forwards to the DSP setters below.

#### A.1 Parameters (H)

| idx | UI knob | short / long name | default | law |
|---|---|---|---|---|
| 0 | group knob | FILTR / FILTER | 0.0 | group mode only. Value first passed through a piecewise-linear TAPER (below), then stored as the "single-knob" position (0x140dd0de0 -> B+0xa0; used as the LP/HP position when group is on). |
| 3 | knob 1 (leftmost) | HP / HIGHPASS (when BRJ on: LP / LOWPASS; when DJM on: empty) | 0.0 | note = 5 + 125*v (0x140dd0d60 -> B+0x98, B+0xb4 = v, or 1.0 in group). v=0 -> 10.9 Hz, v=1 -> 14.9 kHz, exponential (note/12 octaves). |
| 2 | knob 2 | RES / RESONANCE | 0.498039 (127/255) | res knob r in 0..1 (B+0x94). Group: r = 0.5 forced. Effective resonance R = 0.82*(2-r)*r*narrow (0x140dd1910, @143ff3518 = 0.82), narrow = 1 - 0.066*min(5,|LPnote - (HPnote+5)|) if LPnote <= HPnote+5 else 1; narrow only applied in 2-knob mode (B+0xbc>0). R in 0..0.82 -> k up to 3.28. |
| 1 | knob 3 (rightmost) | LP / LOWPASS (when BRJ on: HP / HIGHPASS; when DJM on: LP-HP / LOWPASS-HIGHPASS) | 1.0 | note = 5 + 125*v (0x140dd0d00 -> B+0x90; B+0xac = v, or the group-knob value in group). In DJM: bipolar position, see A.3. |
| 4 | D/W | D/W / DRY/WET | 1.0 | w = v (B+0x9c; group forces B+0xb8 = 1.0). Effective w_on = ON*w (B+0xd8). Law below. |

Group-knob taper (0x140dd09c0; table built at start-up by 0x1404bea.. static init, std::map of clamped (x,y) pairs): (0,0) (0.125,0.1) (0.25,0.325) (0.375,0.425) (0.5,0.5) (0.625,0.575) (0.75,0.675) (0.875,0.9) (1,1); linear interpolation. Only idx 0 of the Filter uses it. H
Name functions: idx1/idx3 swap LP<->HP labels when BRJ is on (BRJ = band reject: knob 1 is then the lower "LP" cutoff, knob 3 the upper "HP" cutoff). H

#### A.2 Buttons (names vft[15] 0x140d95c40; setter 0x140d96fd0 stores int at effect+0x3a4+4*idx, then 0x140da0b90) H
| idx | name | action |
|---|---|---|
| 0 | "On" | group-mode ON (B+0xa8, via 0x140dd0c00 -> 0x140dd18a0). |
| 1 | "DJM" | DJ mode (B+0xa4, 0x140dd0bd0 -> 0x140dd1280). |
| 2 | "BRJ" (name hidden/"" when DJM on) | band reject (B+0xa5, 0x140dd0be0 -> 0x140dd0ee0). Ignored in DJM and group. |
| 3 | "RST" | no DSP action. |
| 4 | "ON" | single-mode ON (B+0xa6, 0x140dd0bf0 -> 0x140dd18a0). |
Active ON = group ? button0 : button4. ON=0 gives w_on = 0 -> full bypass (reached through the 20 ms ramp). Constructor initial ints are all 1 (M, host sets real state).

#### A.3 Mode logic (0x140dd0c10 group setter, 0x140dd1280, 0x140dd0ee0, 0x140dd19e0) H
- Group on: DJ mode forced, RES r = 0.5, D/W = 1, ON = button 0, BRJ ignored, knob 1 position := 1.0.
- `mode2k` (B+0xbc) = group ? 0 : (DJM off ? 1 : 0). `brj` (B+0xc0) = group ? 0 : BRJ button.
- Ladder 1 type (B+0xdc): mode2k && !brj -> HP(1); mode2k && brj -> LP(0); DJ -> LP(0).
- Ladder 2 type (B+0xe0): mode2k: brj ? HP(1) : LP(0); DJ -> HP(1).
- Both ladders 4-pole (B+0xe8 = B+0xec = 2 constants from ctor 0x140dd0a40 -> table rows LP: y4; HP: u-4*y1+6*y2-4*y3+y4; rows from table 0x1619c3ec0 row = type*3+poles(2)). The "<3>" template argument is the pole-count variant count (2,3,4 poles exist as rows 0..8: LP2,LP3,LP4,HP2,HP3,HP4,BP rows..., only the 4-pole rows 2 and 5 are ever selected). H
- Cutoffs: 2-knob mode: `c1 = min(note_knob1, note_knob3)`, `c2 = note_knob3` where note_knob3 = 5+125*v1(idx 1), note_knob1 = 5+125*v3(idx 3). So the HP (normal) can never exceed the LP. BRJ: ladder 1 = LP at the lower of the two, ladder 2 = HP at knob 3. H
- DJ mode: position p = knob (idx 1, or tapered group knob). Dead zone map (0x140dd0fa0): `q = min(0.5-|p-0.5|, 0.475)/0.95` (so [0,0.5]); if p > 0.5: q = 1 - q. So p in [0.475, 0.525] -> q = 0.5. bip = 2q-1 in [-1,1]. LP note (ladder 1) = 133 + 103*min(bip,0) (133 -> 30); HP note (ladder 2) = 25 + 103*max(bip,0) (25 -> 128). notes -> Hz via pitch table: LP 17.7 kHz .. 46 Hz, HP 34.6 Hz .. 13.3 kHz. H
- Gains: let w = ON*D/W, w' = (2-w)*w (0x140dd19e0). In DJ mode: R = clamp((q-0.5)*100,0,1), L = clamp((0.5-q)*100,0,1) (crossfade width 0.01 of q around centre).
  - 2-knob series (BRJ off): dry = 1-w' = (1-w)^2, w2 = w', w1 = 0, ladder 2 is fed with ladder 1's output (series: HP -> LP = band pass).
  - BRJ: dry = (1-w)^2, w1 = w2 = w', ladder 2 is fed with the INPUT (parallel: LP + HP = band reject).
  - DJ: dry = 1 - (L+R)*w', w1 (LP, ladder 1) = L*w', w2 (HP, ladder 2) = R*w', ladders parallel.
  Note this is NOT an equal-power D/W: dry + wet = 1 linearly in terms of w'. H
- Top-end bypass of an LP ladder: `f = clamp((clamp(fc,14000,15000)-14000)/1000, 0,1)`; LP ladder output = (1-f)*gain*y + f*input; HP ladders have no such fade (type table 0x1619c40a0 = {1,0,0,1}: LP->1, HP->0). Ladder 2 uses its own input for the bypass term. H
- Low-cutoff make-up gain per ladder: `gain = 1 + (2-R)*R*C*(clamp(fc,46,80)-46)/68`, C = 1.84 for LP, 1.0 for HP (0x140dd16c0; @143ff3520=1.84, @143ff3504=1/68, 46 @143ff34d0, 80 @143313f74). So LP boost reaches +0.92*(2-R)R at fc >= 80 Hz. H

#### A.4 Smoothing (0x140dd1b40, process loop 0x140d9c3d0) H/M
Eight values ramp linearly: cutoff1, cutoff2 (Hz), R, blend p3 (1 = ladder 2 fed by input), dry, w2, w1. Block = 128 samples (B+0x88 int); N = round(0.02*sr/128) blocks (7 at 44.1k, 8 at 48k); per-sample step = (target - current)/(N*128). A retarget restarts a full N-block ramp from the current value; after N blocks the values snap to target. Squared step < 1e-15 snaps. While the cutoffs ramp, coefficients (g, G, A, k, makeup) are recomputed every sample; otherwise only on change. M for the state machine, H for the ramp length and law.

#### A.5 Per-sample DSP (0x140d9c3d0), pseudo-code (own words)
```
// two channels processed identically (the SSE code carries 4 lanes, lanes 2-3 are unused padding)
for each frame, for ch in {L,R}:
    x = in[ch]
    // ---- ladder 1 (type1, cutoff c1) ----
    out1, u1 = ladder(x, state1[ch], G1,A1,k1,type1)   // see below
    y1mix = out1.mix * gain1 + (type1==LP ? f1*x : 0)  // gain1=(1-f1)*makeup1 ; f1 = top-end fade of c1
    x2    = lerp(y1mix, x, p3)                          // p3: 0 series, 1 parallel  (uses ramped p3)
    // ---- ladder 2 (type2, cutoff c2) ----
    y2mix = ladder(x2, state2[ch], G2,A2,k2,type2).mix * gain2 + (type2==LP ? f2*x2 : 0)
    out[ch] = dry*x + w1*y1mix + w2*y2mix

fn ladder(x, s[1..4], G, A, k, type):
    G4 = G^4; gam = k*G4
    S  = (((G*s1 + s2)*G + s3)*G + s4) * (1 - A)           // zero-input response of the 4 stages
    t  = k*(G4*x + S)                                      // feedback signal if u were x
    // solve u = x - f(k*(G4*u + S)) exactly:
    if t >= 0:
        if t - 0.5*gam <= 0.5:  u = (x - k*S)/(1+gam)      // linear region
        elif t - gam >= 1.5:    u = x - 1                  // saturated
        else: a = k*S - 0.5; D = 1 - (a-1)*gam; N = a*a - 2a + 2x - 1;  u = N/(sqrt(D*D - N*gam*gam) + D)
    else mirror: if t + 0.5*gam >= -0.5: linear; elif t+gam <= -1.5: u = x + 1;
         else a = k*S + 0.5; D = 1 + (a+1)*gam; N = a*(a+2) - 1 - 2x  (== (kS+0.5)(kS+2.5)-1-2x);  u = -N/(D + sqrt(D*D - N*gam*gam))
    // stages (each: v = in*G - A*s; y = v + s; s = v)
    y0 = u; y1 = stage(y0,s1); y2 = stage(y1,s2); y3 = stage(y2,s3); y4 = stage(y3,s4)
    mix = c0*y0 + c1*y1 + c2*y2 + c3*y3 + c4*y4
          LP: (0,0,0,0,1)   HP: (1,-4,6,-4,1)           // table 0x1619c3ec0 rows 2 and 5
```
(In the negative branch the exact code forms are `fVar36 = -1-(kS+1.5)*gam` etc.; the above is algebraically identical. Verified by deriving the quadratic.) H

#### A.6 Not traced (Filter)
- Value-display functions vft[9]/[10]/[11] (generic 0x140da27e0 / 0x140da2850, not in this effect's code). Constructor initial button/state defaults in B (group=1, ON=1 in the DSP ctor 0x140dd0a40) vs host-supplied real defaults: M.
- Full ramp state machine (B+0x70 states 1..5) described only by effect (M).

---------------------------------------------------------------------------------------------------

### B. FILTER LFO (id 7, class NI::FX4::LadderFilterLFO)

Vftable: [1] 0x140dd1ce0 reset (writes 1.0 into S+0x18/20/28/30/38/40/48 and runs the priming step 0x140dd1d60, sets dirty bits), [3] 0x140dd4350 set sample rate (memset S, S[0] = sr, L prepare 0x140e29120), [5] 0x140dd3200 process, [7] 0x140dd4310 group setter, [8] 0x140dc5f20 LFO reset (shared), [9] 0x140dc4ed0, [10] 0x140dc4ef0 value text, [12] 0x140dd2da0, [13] 0x140dd3100, [15] 0x140dc4e30, [16] 0x140dd2fa0 setParam, [17] 0x140dd2df0 setButton. StaticProperties: [1] 0x140dd1c40 defaults, [2] 0x140dd1bc0 factory (alloc 0xc0 effect, 0x10c DSP; L constructed with rate table 0x1619c60f0, 11 entries).

#### B.1 Parameters (H)
| idx | UI knob | short / long | default | law |
|---|---|---|---|---|
| 0 | group knob | FLT-O / FILTER LFO | 0.0 | same as idx 1: goes to the shared rate setter 0x140e29050 (free-run law in group). |
| 3 | knob 1 | SHAPE / SHAPE | 0.501961 | shape v. Split point T = 0.5 + 0.5*v (T in [0.5,1]); group: v = 0 (T = 0.5). Ramped (bit 4 of dirty flags). |
| 2 | knob 2 | RES / RESONANCE | 0.501961 | r = v; group: r = 0.9 (@143184b50). R = 0.84*(2-r)*r (@143ff3610), k0 = 4*R, make-up term Rm = (2-R)*R. |
| 1 | knob 3 | RATE / RATE | 0.635294 (6.35 -> step 6) | shared LFO rate (0x140e29050, see B.3). |
| 4 | D/RNG | D/RNG / D/RNG | 0.498039 | range knob d = v (linear, no taper); group: d = 0.78 (@14321ad1c). Range in semitones = 92*d*ON. Ramped (bit 2). |

#### B.2 Buttons (names vft[15] 0x140dc4e30: 0 "ON", 1 "FR.R", 2 "UP", 3 "RST", 4 "ON")
| idx | action (0x140dd2df0) |
|---|---|
| 0 | group ON: S+0x2c, S+0x7c = round(on). Active ON = group ? S+0x7c : S+0x80. |
| 1 | FR.R: shared 0x140e28fb0(L, on): free-run flag. Group mode forces free-run (setter [7] calls 0x140e28fb0(L, group)). |
| 2 | UP: S+0x44; U = group ? 0 : round(on) (S+0xd4); sign (S+0xcc) = U ? +1 : -1. Group forces UP off. |
| 3 | RST: no setButton case; LFO phase reset via vft[8] (flags |= 0x20 free-run hard reset / |= 2 re-sync, same as Flanger). |
| 4 | single ON: S+0x34, S+0x80 = round(on). |
Range target `Rt = 92 * ON * d` (92 = 0x5c; S+0x84, S+0xa4). H

#### B.3 LFO, rate and shape (H unless noted)
- Phase p in [0,1) from shared helper L (identical to Flanger: double phase at effect+0x58, inc at +0x60, corr at +0x64, X = 2*host tempo field (beats/s) at +0x84; sync period T_bars = num/den bars, free-run T = 8*r(v)/X).
- RATE table for THIS effect (0x1619c60f0, 11 entries x 0x30 bytes, labels in comments): entries 0..6 in the file image, entries 7..10 filled by the static initialiser at 0x1404bef00: **16, 8, 4, 2, 1, 1/2, 1/4, 3/16, 1/8, 1/16, 1/32 bars** (num/den = 16/1, 8/1, 4/1, 2/1, 1/1, 1/2, 1/4, 3/16, 1/8, 1/16, 1/32). NOTE this differs from the manual list (which has 3/8 and stops at 1/16) and from the Flanger table (entry 6 = 3/8). Sync step = round(10*v) (0x140da1190). Free-run: period T=8*r with r = lerp of these num/den values at pos 10*v (0x140da11f0): 16 bars at v=0 down to 1/32 bar at v=1. Default idx = 6 -> 1/4 bar. (Entries 7..10 for the Flanger table at 0x1619c1940 are almost certainly the same kind of init, 1/4..1/16.)
- Shape (0x140dd33e0): `w = p <= T ? p/T : (1-p)/(1-T)` (1/T and 1/(1-T) clamped at >=1e-6). T=0.5 -> triangle starting at 0 (p=0), peak 1 at p=0.5; T->1 -> saw rising over the whole cycle with an instant fall. Triangle/saw only (no other shapes).
- Slew: `y += (sign*w - y) * c`, c = ln2/max(sr*0.00125,1) (@143314190 = 0.693147, @143ff3604): half-life 1.25 ms, tau 1.8 ms. y initial 1e-18 offset kept to avoid denormals.
- Cutoff in note units: `note = 129 - (U - y) * Rcur` where Rcur = ramped range in semitones (0..92). UP off: note = 129 - w*Rcur (starts at top at phase 0, sweeps down); UP on: note = 129 - (1-w)*Rcur (starts at bottom, sweeps up). Then fc = 8.17742*2^(0.0833292*note) (block 5 above). Top = 14079.3 Hz, bottom at d=1 is note 37 -> about 69.5 Hz. At d = 0 or ON = 0 the cutoff stays at 14079 Hz, where the wet is fully crossfaded to dry, which is the "bypass at full left D/RNG".
- Same LFO for L and R (no spread, no phase offset).

#### B.4 Filter section (per channel, 0x140dd33e0)
- One 4-pole LP ladder per channel, same stage, coefficients (block 1) and exact-solve as the Filter (A.5) but with k from RES: `k = k0*(1 - (clamp(fc,5000,12000)-5000)*4.714281e-5)`, k0 = 4*0.84*(2-r)*r (max 3.36). Per-sample recompute of g, G, A, k (cutoff modulated every sample). tan series uses pi/sr in S+0xdc.
- Output: `out = gain*y4 + fade*x`, `fade = clamp((clamp(fc,12000,14079.3)-12000)*0.000480931, 0,1)` (= 1/2079.3), `gain = ((clamp(fc,46,540)-46)*0.001457489*Rm + 1)*(1-fade)`, Rm = (2-R)*R, R = 0.84*(2-r)*r. (Make-up reaches 1 + 0.72*Rm at fc >= 540 Hz.)
- Parameter smoothing (0x140dd33e0 top, 0x140dd4170, 0x140dd1d60): control updates every blk = round(sr*0.0001020408) samples (about sr/9800; 4 or 5 at 44.1k/48k). Ramp step per block = 100*blk/sr, so every ramp (RES, range, shape) is linear over 10 ms; dirty bits 1 (RES), 2 (range), 4 (shape) clear when the ramp reaches 1.0. Shape ramp also recomputes 1/T, 1/(1-T).

#### B.5 Group mode (setter vft[7], 0x140dd4170)
Forced: free-run LFO (L), RES r = 0.9, d = 0.78, SHAPE 0 (triangle), UP off, ON = button 0. idx 0 drives the RATE (free-run law).

#### B.6 Pseudo-code
```
// per sample, in L/R
p = lfo.phase + lfo.corr
w = (p <= T) ? p*invT : (1-p)*inv1mT
y = y + (sgn*w - y)*c_slew
note = 129 - (U - y)*R_cur            // R_cur: ramped 92*d*ON ; U = UP?1:0 ; sgn = UP?+1:-1
fc  = 8.17742 * 2^(0.0833292*note)
g=tan_series(pi*max(fc,0)/sr); G=g/(1+g); A=(g-1)/(g+1)
kres = k0*(1 - (clamp(fc,5000,12000)-5000)*4.714281e-5)
fade = clamp((clamp(fc,12000,14079.3)-12000)/2079.3,0,1)
mk   = ((clamp(fc,46,540)-46)*0.001457489*Rm + 1)*(1-fade)
for ch: y4 = ladder_LP4(in[ch], state[ch], G, A, kres)   // same solve as A.5
        out[ch] = mk*y4 + fade*in[ch]
advance LFO phase (shared helper)
```

---------------------------------------------------------------------------------------------------

### Confidence summary
- Ladder structure (4 bilinear stages, exact-solve soft-clipped feedback), resonance law, cutoff laws, DJ/BRJ/series/parallel routing, gain laws, LFO shape/rate table, buttons: H.
- Ramp state machine, DSP-ctor defaults vs host defaults, how the host feeds tempo (beats per second, per Flanger notes) in free-run: M.
- Does the Filter apply the 14-15 kHz fade to HP as well: no (H, table {1,0,0,1}).

### Needs decompile / not traced
- 0x1404bea.. start of the taper map init (only constants read from disassembly; H on values).
- Display functions 0x140da27e0 / 0x140da2850 (value text for knobs, generic).
- Host's actual default button states for the Filter (initial constructor ints are 1).


# Flanger (id 1) and Phaser (id 4)

Static analysis of Traktor Pro 4.exe, bundle `gout/bundle_flanger.c`. Date 2026-11-15.
Notation: `S[n]` = float index n in the DSP state (byte offset = 4n); `E+0xNN` = byte offset in the effect object; `L = E+0x50` = shared LFO helper object. Addresses are VAs. Confidence: H = read directly, M = inferred from code shape, L = guess.

### 0. Shared LFO base (both effects) -- same helper code

Effect object fields (E): +0x40 DSP-state pointer; +0x50 LFO helper L; +0x58 double LFO phase (cycles, 0..1); +0x60 float phase increment per sample; +0x64 float phase correction (decays x0.98 + 1e-30 per sample); +0x68 int cycle counter (wraps at +0x6c = 1); +0x70 byte free-run flag; +0x84 float X; +0x90 float X/sr; +0x94 dirty flags.

Block entry (Flanger 0x140dc54d0, Phaser 0x140deb2e0), H:
- X = 2 * (float at host block struct +0x28). Host +0x28 is tempo in beats per second (M: the Delay effect uses 0.125/value seconds; default placeholder 120 in L+0x34 is overwritten each block). Host double at +0x18 = transport position, passed (fractional part) to the sync helper 0x140e29130.
- per sample: phase_used = (float)E.phase + E.corr; run DSP; E.phase += inc; if (E.phase + E.corr >= 1) { E.phase -= 1; cycle counter++ }; E.corr = E.corr*0.98 + 1e-30. A second clock (E+0x50 double, +0x90 step) re-locks sync when flagged. (H structure, M meaning)
- inc (cycles/sample) = X / (sr * T), T = period constant (below). L+0x10 = (X/sr) * (1/T), set in 0x140e29130 tail. H.

Rate setter 0x140e29050 (both effects, params idx 0 AND idx 1 call it with the knob value v in 0..1), H:
- table of 11 entries, 0x30 bytes each: int num, int den, label ptr, std::string. Static image has entries 0..6 = 16/1, 8/1, 4/1, 2/1, 1/1, 1/2, 3/8. Entries 7..10 are zero in the file image (filled at startup by code not in the pool); the manual lists 1/4, 3/16, 1/8, 1/16 (M). Flanger table 0x1619c1940, Phaser table 0x1619c6b30 (identical).
- step index idx = clamp(round(10*v), 0, 10) (0x140da1190: round((N-1)*v)). v = 0 -> 16 bars. Manual says Max = 16 bars; code says normalised value 0 = 16 bars (OPEN: whether the host inverts the knob; Harvesta should follow the code value and let the UI layer map).
- SYNC (free-run flag = 0): period in bars = num/den. Code: den reduced by up to 3 factors of two (while even), num <<= (3 - shifts), so T = num'/den' = 8*num/den. 4 beats per bar: inc*samplesPerBeat = 2/T cycles per beat = den/num cycles per bar. H (T), M (bars interpretation, consistent with the manual).
- FREE-RUN (FR.R, flag = 1): T = 8 * r(v), r(v) = piecewise-linear interpolation of the table values num/den: pos = 10v, i = clamp(floor(pos),0,9), r = lerp(tab[i], tab[i+1], pos-i) (0x140da11f0). r runs 16, 8, 4, 2, 1, 0.5, 0.375, (0.25, 0.1875, 0.125, 0.0625 assumed) at v = 0, .1, ... 1. Period = T/X = 4r/bps seconds: at 120 bpm 32 s (v=0) to 1/32 s (v=1), matching the manual's 30 s .. 1/30 s. NOTE the same X multiplies free-run, so free-run rate follows the host clock value unless the host feeds a constant there (not traced). Default value 0.5 table pos (L+0x58 = 0.5) set in constructor 0x140e28e30. H/M.
- Mode switch 0x140e28fb0(L, flag): sets free-run flag; if on, T = L+0x58 * 8 and re-latches. Called by FR.R button (flag = on != 0) AND by the group-mode setter (flag = group). So group mode forces free-run. H.
- LFO reset (vft[8] = 0x140dc5f20 for both): flags |= 0x20 if free-run (hard reset: phase := 0, corr := 0) else |= 2 (re-align phase to transport position through 0x140e29130 / 0x140e29430). Phase 0 = start of the triangle. H for flags, L for the exact sync phase maths (not traced: the num'/den' phase-error branch in 0x140e29130).
- Display: sync shows the table label string; free-run prints "%.2f" of L+0x48 (= T); FEEDB/SPRD print round(value*100) as "%d" clamped 0..100 (vft[10] 0x140dc4ef0). H.

### 1. FLANGER (class NI::FX4::FlangerLFO, vftable index 0..18 at top of bundle)

#### 1.1 Parameters (vft[12] 0x140dc4e80 short, vft[13] 0x140dc53c0 long, vft[16] 0x140dc50c0 setParam, StaticProperties[1] 0x140dc4040 defaults)

| idx | UI knob | short / long | default | law (code) |
|---|---|---|---|---|
| 0 | group knob | FLANG / FLANGER | 0 | idx 0 and idx 1 both go to the rate setter (0x140e29050). |
| 3 | knob 1 | SPRD / SPREAD | 0.501961 (128/255) | S[20] = v. R-channel LFO phase offset = 0.5 * v^2 cycles (0x140dc50c0: S[0x44] = v*v*0.5). Max 0.5 cycle = half period. Group: v forced 0. H |
| 2 | knob 2 | FEEDB / FEEDBACK | 0.498039 (127/255) | f = v (group: 0.9). g = (2-f)*f * (0.9 + 0.1*d^2), d = D/W value. Written S[0x1a] = (2-f)f, S[0x1d] = g. H |
| 1 | knob 3 | RATE / RATE | 0.372549 (95/255) -> step idx 4 = 1 bar | see section 0 |
| 4 | D/W | D/W / DRY/WET | 0.501961 | d = v (group: 0.8). Does three things, below. H |

D/W (d) consequences (0x140dc50c0 idx 4, prepare 0x140dc4160), all H:
- sweep depth in samples DEPTH = (0.0022 + 0.0033*d^2) * sr  (S[0x35]; 2.2 ms at d=0 to 5.5 ms at d=1; group d=0.8: 4.31 ms). Constants 0.0022 @143ff30a4, 0.0033 @143ff30a8.
- feedback scale (0.9 + 0.1*d^2) (S[0x1c], const @1431793ac = 0.1, @143184b50 = 0.9).
- saturator level c = max(1.25 - 0.584*d^2, 2e-12) (@143ff30bc, @143ff30c4), clip +-2c, soft coefficient 0.25/c.
- mix amount m = min(2*d, 1) * on (S[0x24] = min(2d,1); on = S[0x23]).

Mix law (H, 0x140dc50c0 idx 2/4 and 0x140dc4f10): s = 0.75 - 0.24*((g-0.4)*(5/3))^2 if g > 0.4 else 0.75 (S[0x2b]; consts 0.4 @S[0x1e], 1.6666666 @S[0x1f], 0.24 @143ff30ac, 0.75 @1431793c0).
dry gain = 1 - (1-s)*m^2, wet gain = s*(2-m)*m. Off (on = 0) gives m = 0: dry 1, wet 0, reached by the 50 ms smoother.

#### 1.2 Buttons (vft[15] 0x140dc4e30 names, vft[17] 0x140dc4f10 setButton), H
- idx 0 "ON": S[10] -> S[0x21], used as ON in group mode.
- idx 4 "ON": S[12] -> S[0x22], used as ON in single mode. S[0x23] = group ? S[0x21] : S[0x22].
- idx 1 "FR.R": 0x140e28fb0(L, on != 0).
- idx 2 "UP": S[0x11] -> S[0x33]; S[0x34] = group ? 1 : UP. UP = 1: delay starts at maximum at phase 0 (lowest comb frequency, moving up in frequency); UP = 0: delay minimum at phase 0.
- idx 3 "RST": no case in setButton; the LFO reset arrives through vft[8].

#### 1.3 Group mode (setter vft[7] 0x140dc5e90 -> S[4]=mode, 0x140dc5c30 recompute), H
Forced: free-run LFO on, feedback f = 0.9, D/W d = 0.8 (so m = 1), SPRD = 0, UP = 1; ON = button idx 0. idx 0 knob drives RATE (free-run law). Forced constants: 0.9 @143184b50, 0.8 @1431d3950.

#### 1.4 DSP structure
- Two delay lines (L, R), 4096 floats each (index mask 0xfff), state size 0x8138 bytes (0x140dc3fc0 constructor). Fractional read = 4-point cubic Hermite (Catmull-Rom). Delay clamp 0..4094 samples. H
- LFO: triangle. tri = 2*|phase - 0.5| (1 at phase 0, 0 at 0.5). If UP flag <= 0: tri = 1 - tri. R channel: phase_R = frac(phase + offset) with offset smoothed (0.5*SPRD^2), same tri/UP rule. H
- Delay (samples) d = clamp(tri * DEPTHs + OFFSET, 0, 4094); OFFSET = 2.5e-5*sr (0.025 ms, 1.1 samples at 44.1k; @14331432c) which keeps d >= 1 so the Hermite never reads future garbage; DEPTHs = smoothed DEPTH (above). Range: 0.025 ms .. 2.2 / 5.5 ms (+0.025). Same DEPTH both channels. H
- Feedback gate n = clamp(d, 0, 1.25e-4*sr) / (1.25e-4*sr) (@143ff30a0 = 0.000125): feedback fades to zero for very short delays (0.2 at d = 0.025 ms, 1 at >= 0.125 ms). H
- Feedback law and SIGN: positive (no negation anywhere). w = interpolated delay-line read of the previous sample. write = sat(n * gs * w_prev) + in, gs = smoothed g (above, max 1.0 at f=1,d=1). sat(x): y = clamp(x, -2c, 2c); out = (1 - |y|*0.25/c) * y. Input is added after the saturator (input itself is not saturated). Loop delay is d+1 samples. H
- Output uses the PREVIOUS sample's interpolated wet value (1 sample lag): out = dryGain*in + wetGain*w_prev. H
- Smoothing: depth, spread offset, feedback gain, dry gain and wet gain are each one-pole smoothed once per control block; block length blk = round(sr*0.0001133787) = round(sr/8820) samples (5 at 44.1/48k, 11 at 96k); cur += (target - cur + 1e-18) * c; c = 1 - 0.01^(1/N), N = max(floor(sr/blk)*0.05 - 1, 1) (440 blocks at 44.1k). 99% settle ~ 50 ms, tau ~ 10.8 ms. Numeric check done with the exp2/log tables (log2(0.01) = -6.644 read from table @1619c0930). H
- No tempo-synced delay time; tempo only enters the LFO rate. H

#### 1.5 Pseudo-code (own words)
```
// per control block (blk samples): smooth five targets with coefficient c
// per sample, channels independent (inL/inR -> outL/outR)
phiL = lfo_phase;                       // 0..1 (+corr)
phiR = frac(lfo_phase + offset_smooth); // offset target = 0.5*sprd^2 (0 in group)
for ch in {L,R}:
    t = 2*abs(phi_ch - 0.5);            // triangle
    if !up_flag { t = 1 - t }           // up_flag = UP button, 1 in group
    d = clamp(t*depth_s + 0.025e-3*sr, 0, 4094);
    gate = min(d, 1.25e-4*sr) / (1.25e-4*sr);
    fbv = clamp(gate * fb_s * wet_prev[ch], -2c, 2c);
    fbv = fbv - fbv*abs(fbv) * (0.25/c);
    buf[ch][wr] = fbv + in[ch];
    wet_new = hermite4(buf[ch], wr - d);   // frac delay d
    out[ch] = dry_s*in[ch] + wet_s*wet_prev[ch];
    wet_prev[ch] = wet_new;
wr = (wr+1) & 4095;
// targets: depth=(0.0022+0.0033*d2)*sr ; fb=(2-f)f*(0.9+0.1*d2) ; c=max(1.25-0.584*d2,2e-12)
// m=min(2*dw,1)*on ; s = 0.75-0.24*(((fb-0.4)*5/3)^2 if fb>0.4) ; dry=1-(1-s)m^2 ; wet=s*(2-m)*m   (d2 = dw^2)
```

#### 1.6 Confidence
Parameter laws, depth, feedback, saturator, mix, smoothing, buffer: H. Triangle LFO and UP direction: H. Rate table entries 7..10: M (manual). Host +0x28 units and exact sync phase alignment: M/L. Free-run tempo independence: not resolved.

### 2. PHASER (class NI::FX4::PhaserLFO)

#### 2.1 Parameters (vft[12] 0x140deacb0, vft[13] 0x140deb1e0, setParam vft[16] 0x140deaee0, defaults 0x140de9500)

| idx | UI knob | short | default | law |
|---|---|---|---|---|
| 0 | group knob | "PHFXASR" (literal in code; long name "PHASER") | 0.498039 | rate setter |
| 3 | knob 1 | SPRD | 0.498039 | R-channel LFO phase offset = 0.5*v^2 cycles (group 0), linear-ramped. H |
| 2 | knob 2 | FEEDB | 0.0 (idx 2 falls to 0 in the defaults function) | f = v (group 0.78). k = 0.1 + 0.774*(2-f)*f, range 0.1..0.874 (@143ff3dc4 = 0.774, @1431793ac = 0.1, group @14321ad1c = 0.78). H |
| 1 | knob 3 | RATE | 0.341176 (87/255) -> step idx 3 = 2 bars | section 0 |
| 4 | D/W | D/W | 1.0 | d = v (group 1.0); m = d*on (linear, no min(2d,1)). H |

Level compensation qq (0x140deaee0 idx 2): pos = 10*k, qq = lerp over table T[0..10] @1619c6af8 = {16, 7, 3.3, 2.2, 1.66, 1.22, 1.0, 0.84, 0.71, 0.46, 0.42} (index floor(pos), next index, clamped 10), times S[0x1e] = 1.0. So qq = 7 at k = 0.1, 1.22 at k = 0.5, ~0.52 at k = 0.874. H
Mix: gm = (2-m)*m. wet gain = gm*qq. dry gain = 1 + gm*((k-1)*qq - 1). At m = 1: out = qq*(u - (1-k)*in) = qq*k*(in + F(chain)) where u is the loop signal below, i.e. a conventional "dry + all-pass-chain" sum scaled by qq*k (0.70 at k=0.1, 0.61 at k=0.5, 0.46 at k=0.874). H derivation.
A ramp for (1 - 0.3*k^2) is computed (S[0x81..0x84], E-state +0x204) but nothing reads it (dead). H

#### 2.2 Buttons (0x140dead00; names shared with Flanger vft[15] 0x140dc4e30)
idx 0 "ON" (group ON, S[8]->S[0x20]), idx 4 "ON" (single ON, S[10]), on = group ? S[0x20] : S[0x21]. idx 1 "FR.R" -> 0x140e28fb0. idx 2 "UP": S[0xe8 byte] = (UP == 0 ? 1 : 0) (group: UP = 1). In process, if that flag <= 0 (UP on) tri = 1 - tri. So UP on: frequency starts at the lowest and moves upward (matches manual). idx 3 RST via vft[8] (shared 0x140dc5f20). H

#### 2.3 Group mode (vft[7] 0x140dec7c0 -> 0x140dec500)
Forced: free-run, feedback f = 0.78, D/W = 1.0, SPRD = 0, UP = on (inverted triangle), ON from button idx 0. idx 0 knob drives rate. H

#### 2.4 DSP structure
- State 0x240 bytes: NO delay buffers. Two channels (L chain uses the LFO phase, R chain uses frac(phase + spread offset)), each a cascade of FOUR identical 2nd-order all-pass biquads (8 poles, 4 notches). Coefficients are updated once per control block (blk samples as in Flanger), not per sample, no interpolation. H
- LFO: triangle tri = 2*|phase-0.5|, inverted if UP; shaped u = 0.5*tri^2 + 0.5*tri (0..1). H
- Centre frequency (log sweep): n = LO + u*WIDTH (semitone-like units); f0 = 8.17742 * 2^(n * 0.0833292) Hz (exp2 via 2nd-order polynomial: 0.248 x^2 + 0.708 x + 1 on the fractional part; constants @143ff2934, @143ff291c, @143ff2278, @143ff22a8). LO = 65 + 14*(1 - 1/(1 + max(F28 - 2.3, 0)))^2, WIDTH = 113.3 - LO, F28 = host +0x28 float (beats/s per M above). At F28 <= 2.3: LO = 65, f0 sweeps 349 Hz .. 5.68 kHz (4.0 octaves); at high tempo LO -> 79, 784 Hz .. 5.68 kHz. (0x140deb2e0; constants 113.3 @143ff3eac, 2.3 @143ff3ea4, 14 @143205184, 65 @143ff3ea8.) H, tempo units M.
- f0 clamped to [sr*4.069e-5, sr*0.4705882] (irrelevant in range); w0 = f0 * 2*pi/sr (2*pi/sr stored @S[0x66]). H
- Each biquad all-pass: Q = 0.5 (alpha = sin w0). a = (1 - sin w0)/(1 + sin w0), b = -2*cos w0/(1 + sin w0). H(z) = (a + b z^-1 + z^-2)/(1 + b z^-1 + a z^-2). sin/cos from odd/even Taylor polynomials (5-6 terms, @143ff31f4 etc.). All four sections of a channel share (a, b). H
- Feedback loop (positive sign), zero-delay solved: u = in + k * F(v4), v4 = chain output. F = 1-pole low-pass (bilinear, cutoff min(0.494*sr, 14000 Hz): g = tan(pi*fc/sr)) then a first-order all-pass (p + z^-1)/(1 + p z^-1), p = (1-c)/(1+c), c = sr*1.1338e-5 (0.5 at 44.1k, p = 1/3). u is clipped and softened before entering the chain: y = clamp(u, -16, 16); chain_in = (1 - |y|/32)*y. H
- Output (per channel): out = dryGain*in + wetGain*u (u is the unsaturated loop signal). H
- Smoothing: linear ramps (not one-pole): five ramp channels (spread offset, k, dry gain, wet gain, one dead), position step 20/8820 per control block, reaching the target in ~441 blocks (~50 ms at 44.1 kHz). Triggered by setters (flags 0x1e on FEEDB, 0xc on D/W/ON, 1 on SPRD). H
- No saturation level changes with D/W; no feedback scaling by D/W (differs from Flanger). H

#### 2.5 Pseudo-code
```
// control block (every blk samples), per channel ch with phase phi_ch (L: phase, R: frac(phase+off)):
t = 2*abs(phi_ch - 0.5); if up { t = 1 - t }
u = 0.5*t*t + 0.5*t
n = LO + u*(113.3 - LO)
f0 = clamp(8.17742*exp2(n*0.0833292), sr*4.069e-5, 0.4705882*sr)
w0 = f0*2*PI/sr;  s = sin(w0)
a = (1-s)/(1+s);  b = -2*cos(w0)/(1+s)
g = tan(PI*min(0.494*sr,14000)/sr)
// per sample:
//  ap-chain: 4 x biquad  v_k = a*v_{k-1} + b*v_{k-1}[n-1] + v_{k-1}[n-2] - b*v_k[n-1] - a*v_k[n-2]   (v_0 = sat(u))
//  y_lp = g*(s_lp_new + s_lp_old)   (TPT one-pole, s_new = (v4 - (g-1)*s_old)/(1+g))
//  y2 = y_lp - p*y2_prev ; q = p*y_lp + (1-p*p)*y2_prev     // == (p+z^-1)/(1+p z^-1) applied to y_lp
//  u = in + k*q           (solve algebraically, v4 = a^4*sat(u) + tail)
//  out = dry*in + wet*u
// dry/wet/k are ramped; k = 0.1+0.774*(2-f)*f ; qq per table ; m = dw*on ; gm=(2-m)*m
```
(An implementation with a one-sample delay in the feedback instead of the ZDF solve will differ slightly in resonance peaks.)

#### 2.6 Confidence
Chain topology (4 biquads, coefficients, Q, sweep law and range, feedback sign/law/filter, mix, qq table, ramps): H. The numerical meaning of host +0x28 and the tempo-dependent LO: M. Sync phase alignment and rate-table entries 7..10: as in section 0. The 4-biquad-per-channel count was read from four partial-sum lines and four state pairs (0x108..0x154); H.

### 4. Needs decompile / open items
- Static initialiser that fills rate-table entries 7..10 (Flanger @0x1619c1940+0x150, Phaser @0x1619c6b30+0x150): expected 1/4, 3/16, 1/8, 1/16.
- Host block struct: confirm +0x28 (tempo in beats/s?) and +0x18 (position units) and whether free-run rate is tempo-independent (read where the host builds the struct).
- 0x140e29130 sync branches (flags 2/4/0x20, num'/den' error wrap) only summarised.
- vft[4] 0x1406c41f0 (Flanger) / 0x140746f10 (Phaser) and vft[9] 0x140dc4ed0 (display type) not traced.


# Gater (id 17)

Source: Traktor Pro 4.exe, bundle_gater.c. Static analysis only. Date 2026-11-15. Basis: NI blanket agreement.
Vftable Gater: [1]=reset 140dcb3e0, [3]=prepare(sr) 140dcd0a0, [5]=process 140dcc770, [7]=enable/group-mode 140dccfb0,
[8]=resync-request 140dcd0e0, [10]=value text 140dcbd40, [11]=rate-name string 140dcc3d0, [12]=names 140dcbcf0, [15]=button names 140dcbca0,
[16]=setParam 140dcbfb0, [17]=setButton 140dcbd60. StaticProperties: [1]=defaults 140dcb340, [2]=factory 140dcb290.

Object layout used below. E = effect object (0x140 bytes). D = DSP block (E+0x40 points to it, 0x3fcc bytes of floats/ints).
C = tempo-grid clock/gate scheduler object embedded in E at E+0x50 (so C+k = E+0x50+k). Clock functions live in 140e29xxx.
Per-sample gate level L_gate is C+0x78 = E+0xc8, and D+0x50 is loaded from it before every sample.

### 1. Parameters

| idx | UI | name | default (140dcb340) | law | where |
|---|---|---|---|---|---|
| 0 | Group knob | RATE (group) | 0 | same code path as idx 1 | 140dcbfb0 |
| 1 | knob | RATE | 0.70196 (179/255) | q = clamp(round(4*v), 0, 4) -> table idx (0 Off, 1 1/4, 2 1/8, 3 1/16, 4 1/32). Raw v (unquantised) also drives noise colour (section 2.4) | 140dcbfb0, 140da1190 |
| 2 | knob | SHAPE | 0.49804 (127/255) | piecewise hold/decay law below | 140dcbfb0 |
| 3 | knob | NOISE | 0.49804 | noise level n = v (single) / 0.5 forced (group) | 140dcbfb0 |
| 4 | knob | D/W | 0.50196 (128/255) | wet amount w = v (single) / 1.0 forced (group) | 140dcbfb0 |

Names (140dcbcf0): 0 "GATER", 1 "RATE", 2 "SHAPE", 3 "NOISE", 4 "D/W". Display text (140dcbd40): idx 1 shows the rate-table name ("Off","1/4","1/8","1/16","1/32") from the stored index; every other idx shows round(v*100) clamped 0..100 as "%d". Confidence high.
Constructor (140dcb290) initialises rate index from v=0.5 (idx 2 = 1/8); the host then sends the 0.702 default (idx 3 = 1/16). Medium.

SHAPE law (140dcbfb0, idx 2). Writes C+0x38 = hold (H) and C+0x3c = decay factor (K). High.
```
s = v
if s <= 0.5:        K = 0;                 H = 0.15 + 0.7*s          # 0.15 .. 0.50
elif s <= 0.75:     K = (s - 0.5)*4;       H = 0.5                   # K 0 .. 1
else:               K = 1;                 H = 0.5 - (s-0.75)*1.4    # 0.5 .. 0.15
```
Constants: 0.5 @143172040, 0.75 @1431793c0, 4.0 @143179438, 1.4 @143314358, 0.7 @143184b4c, 0.15 @143ff32d4. (Manual says "1 % hold"; code minimum is 0.15 of the step.)

RATE table (static init at 1404be9a0, entries 0x30 bytes at 1619c1d00: {int num, int den, name string}):
| idx | name | (num, den) arg | reduced (num', den') | step in eighth-note units |
|---|---|---|---|---|
| 0 | Off | (0, 8) | num=0 -> free flag | gate held open |
| 1 | 1/4 | (1, 4) | (2, 1) | 2.0 |
| 2 | 1/8 | (1, 8) | (1, 1) | 1.0 |
| 3 | 1/16 | (1, 16) | (1, 2) | 0.5 |
| 4 | 1/32 | (1, 32) | (1, 4) | 0.25 |
| STT | (3/16) | (3, 16) | (3, 2) | 1.5 |
Reduction (140e29af0): k = number of trailing zero bits of den (max 3 shifts); den' = den >> k; num' = num << (3-k). step = num'/den'. So the unit is an eighth note (= 1/8 bar-note: "1/4" = quarter note). Confidence high.

### 2. DSP structure

#### 2.1 Time base (clock C), per block (140dcc770 -> 140e29bb0)
```
E+0x7c (C+0x2c) = 2 * ctxFloat(ctx+0x28)        # eighths per second, if ctxFloat = beats/sec (medium: unit inferred from inc below)
frac = beatPos - floor(beatPos)                  # ctx[3], master-clock beat position, double
ph   = 2*frac ; if ph > 1: ph -= 1               # position inside the current eighth, [0,1]
inc  = C.eighthsPerSec / sampleRate              # C+0x20, phase advance per sample (140e29bb0 end)
incG = inc / step                                # C+0x24, gate-period fraction advance per sample
```
Gate-period phase g (C+0x18, double, [0,1)) is kept aligned to the master clock each block:
```
err   = g*num' - den'*ph                          # num', den' = current reduced values (C+0x64, C+0x68)
drift = (err - round(err)) / num'
C+0x28 = drift ; g -= drift                       # g is hard-snapped to the grid
```
Per sample (140dcc510): `C+0x28 = C+0x28*0.98 + 1e-30` (0.98 @143ff30b8, 1e-30 @143ff309c) and the scheduler compares `g + C+0x28`. So the snap error decays with factor 0.98/sample instead of jumping (no click). Medium-high.
The unmapped constant compared with |drift| (_DAT_15fed6858) is a guard I could not read; treated as never triggering. Low.

Phase wrap: `phase += inc; if phase >= 1: phase -= 1` and every voice's x offset is shifted by +k1 so x stays continuous (140e29fc0). Gate phase: `g += incG`.

Rate changes (140e29af0 sets pending num'/den', flag 0x10; next block 140e298d0 runs):
 - new ramp fraction r_new = min(0.002 s, 0.5*T_new)/T_new ; probe = ph + step_new*r_new (wrap -1 if >1).
 - if probe < min(0.5, 0.5*step_new) and probe/eighthsPerSec < 0.15 s (0.15 double @1431c8410): apply NOW: copy pending to current, g = frac(ph/step) (via round(x-0.5)), restart/retarget the current voice (state 0 voice: recompute attack from current level via 140e29e50; otherwise swap voice and start a new one 140e29d40).
 - else defer: C+0x50=1, C+0x48 = 1 - step_new*r_new; when ph reaches C+0x48 in 140dcc510, apply (140e29df0, g -= 1, spawn voice).
 So a new rate is adopted at the next eighth-note boundary (minus the pre-ramp) unless the boundary has just passed. Medium (control flow clear, intent inferred).
Full resync (flag 0x08, set by prepare/reset 140dcd0a0/140dcb3e0, calls 140e29610): rebuilds g from ph and voice 0 from scratch; in free ("Off") mode sets gate level 1.0 and voice0 = state 1 forever. Resync request vft[8] (140dcd0e0) just sets flag 0x02 = rate re-apply path above.

#### 2.2 Gate envelope (voices, 140dcc510 + 140e29d40 + 140e29e50)
T = step / eighthsPerSec = step*30/BPM seconds (period of one gate step). Ramp length r = min(0.002, 0.5*T)/T (0.002 s stored as C+0x5c, immediate 0x3b03126f in 140e294b0). H = hold, K = decay factor from SHAPE.
Two voice slots (0x30 bytes at C+0x80, C+0xb0). Each voice has a local time x (fraction of a gate period) = (1/step)*ph + c.
```
new voice (spawned when g + drift >= 1 - r, i.e. r before the next step boundary):
    x starts at -r ; state = ATTACK ; level = x/r + 1      # 0 at x=-r, 1 at x=0
ATTACK: level = slope*x + off ; when level >= 1 -> HOLD, remember x0
HOLD  : level = 1 ; hold end xh = min(H + x0, min(1, 1/step)) - r   # the 1/step clamp never binds for H<=0.5
        (free/Off mode: hold forever, level 1)
DECAY : starts at x >= xh, length D = max(r, r + K*(1 - r - H))
        level = 1 - (x - xh)/D ; level <= 0 -> state IDLE (3), level 0
gate level L_gate = max(level of the two voices); if the newer voice's level >= the older's the older is killed
```
So the gate is fully open from the step boundary (attack ends exactly at x=0) for about H of the step, then falls: K=0 -> 2 ms linear off ramp (hard gate); K=1 -> linear fade lasting until r before the next boundary. Attack/release in K=0 is r (<= 2 ms, <= half a period). Confidence: structure high, exact x-origin conventions medium.
STT (3/16): step = 1.5, same envelope, rate knob ignored (see 3). Off: L_gate = 1 constantly.

#### 2.3 Per-sample audio path (140dcc880, D struct)
Inputs inL (D+0x0c), inR (D+0x58), gate g = D+0x50. Constants: noise LCG `s = s*0x41c64e6d + 0x3039` (int32, D+0x108), white = s*(1/2^31) [4.6567e-10 @143ff32d0], range -1..1. One noise per sample (mono), run through the coloured filter (2.4), result nz.
Ring buffer: 4000 floats at D+0x138, write index D+0x130 (wraps at 4000), delay D+0x134 = round(sr*0.007) (0.007 @1431c8404), i.e. 7 ms. Write nz; nzR = ring[w - 308 @44.1k] (7 ms old). Left uses nz, right uses nzR (decorrelated noise).
```
sigG  = D+0x104   # ramp ch5: 1 normally, 0 when MTE        (target (~mte)&1)
wetG, dryG from e (ramp ch4, see 2.5):
    if mte == 0: wetG = (2-e)*e ; dryG = 1 - wetG          # = (1-e)^2
    else       : wetG = min(1, 2e) ; dryG = min(1, 2(1-e))
outL = wetG * (sigG*inL + nz ) * g + dryG * inL
outR = wetG * (sigG*inR + nzR) * g + dryG * inR
```
Confidence high (direct from 140dcc880 lines; mte variant medium: mte int = D+0x68 = round(button 2)). Note the noise is multiplied by the gate g too, so hiss pulses with the gate (and MTE leaves "noise only" pulsing).

#### 2.4 Noise colour filter (140dcc880 / 140dcb460 / 140dccd00)
c = RATE knob raw value 0..1 (D+0x94 single, D+0x90 group; both written by idx 0 and 1). Control-rate update every N = round(sr*0.0001133787) samples (5 @44.1k; 0.0001133787 @143ff24c0).
```
n    = (c*92 + 36) * 0.0833292                  # 92 @143ff293c, 36 @143ff2938, 0.0833292 @143ff291c  (~octaves, c=0 -> 3.0)
i    = round(n); fr = n - i
fc   = 8.17742 * 2^i * (1 + 0.666667*fr)          # 2^i built by exponent bits ((i+127)<<23); 8.17742 @143ff2934, 0.666667 @143ff2b94
       # c=0 -> 65.4 Hz, c=1 -> ~13.0 kHz
w    = max(fc,0) * pi/sr                          # D+0x110 = pi/sr (pi @1433141a4)
g    = w + w^3/3 + 2*w^5/15                       # tan series (0.333333 @143314180, 0.133333 @143314174)
kd   = g + 0.36 ; a = 1/(g*kd + 1)                # 0.36 @143ff32d8
state s1 (D+0x10c), s2 (D+0x11c), per sample, input x = white:
    t  = s1*kd + s2
    u  = (x - 2t)*a*g + s1
    wsum = u + s1 ; bp = 0.6*wsum                 # 0.6 @143184b48
    v  = g*wsum + s2 ; lp = (v + s2) - bp
    s1 = u + 1e-18 ; s2 = v + 1e-18               # 1e-18 @143ff2628 (denormal guard)
    nz = ((lp*mixA) + bp) * mixB
mixA (ramp ch2) target = (1 - c)^2
mixB (ramp ch3) target = nl^2 * (1.5 - 0.5*c) * (0.25 or 0.4)   # 1.5 @14317c224, -0.5 @1431720c4; 0.4 when MTE on (1431a6b64), else 0.25 (1431793b0)
nl = NOISE knob (single) / 0.5 (group)
```
Cutoff is linearly ramped in Hz (not in note space) from the old to the new value over 5 ms. Filter topology is as the decompile gives it; a TPT state-variable style form with a 0.36 damping term. Confidence: formulas high, interpretation of u/lp/bp as SVF medium.

#### 2.5 Parameter smoothing (D+0x74 mask, 140dcc880)
Five linear ramps, progress p += D+0x78 every N samples, finishing at p >= 1, value = start + p*delta. Step D+0x78 = 200/(sr/N) per update, which gives about 5 ms (220 samples @44.1k; 200 @143183c24).
| bit | ramp | target |
|---|---|---|
| 1 | noise cutoff Hz | 2.4 |
| 2 | mixA | (1-c)^2 |
| 4 | mixB noise gain | nl^2*(1.5-0.5c)*(0.25/0.4) |
| 8 | wet amount e (D+0xec) | on * wet, on = round(button ON), wet = D/W (single) or 1 (group) |
| 16 | sigG | (~mte)&1 |
Reset (140dcb3e0, first call only): sets all progress to 1.0, runs 140dcb460 which snaps every ramp to its target in one go (same formulas), then flags clock resync and gate level 0.
Prepare (140dcd0a0): zeroes 0x3fc8 bytes of D (including ring and states) and stores sr in D+0; clock gets sr (140e29b90).

### 3. Buttons (140dcbd60 setButton, names 140dcbca0)
| idx | name | action |
|---|---|---|
| 0 | ON | group-mode on-switch: D+0x7c; effective on = round(value) when group flag > 0 |
| 1 | STT | on: clock rate = (3,16) (3/16, step 1.5 eighths), E+0x134=1. off: restore table rate E+0x130 (index stored by RATE knob). While STT is on RATE changes are stored but not applied (140dcbfb0 checks E+0x134). |
| 2 | MTE | D+0x18 -> mte = round(v) (0 forced in group). Effects: sigG ramp target (~mte)&1 (signal removed from the gated path), noise gain multiplier 0.25 -> 0.4, wet/dry law switches to the min(1,2e) form. Result: only the (gated) hiss is audible in the wet path. |
| 3 | RST | label only, setButton ignores it |
| 4 | ON | single-mode on-switch: D+0x28/D+0x80 |
High.

### 4. Group mode
Flag G = round(D+0x10), set by vft[7] 140dccfb0(this, byte) -> 140dccd00. When G > 0: on = button idx 0 (not idx 4); MTE forced 0; noise level nl forced 0.5; wet forced 1.0; colour c = D+0x90; RATE comes from idx 0 (same code as idx 1). On entering (byte != 0) 140dccfb0 also resets E+0x88=0.5, STT off, setButton(1,0), (2,0), (4,1), setParam(2,0.5), setParam(3,0.75), setParam(4,1.0). The stored 0.75 NOISE is ignored while G>0 (0.5 used). Leaving group mode re-derives all five ramps from the stored single values. High.

### 5. Pseudo-code (Rust-ish)
```
fn process(block, beat_pos, bps) {
  clock.eighths_per_sec = 2*bps
  ph = 2*frac(beat_pos); if ph > 1 { ph -= 1 }
  clock.align(ph)               // err = g*num - den*ph ; drift ; g -= drift ; handle pending rate (2.1)
  for i in 0..n {
     dsp.gate = clock.level
     (l,r) = dsp.tick(in_l[i], in_r[i])   // 2.3 / 2.4
     clock.advance()                       // phase += inc ; g += incG ; drift *= 0.98 ; voices (2.2)
     out_l[i]=l; out_r[i]=r
  }
}
```

### 6. Confidence summary
| item | level |
|---|---|
| param table, defaults, names, SHAPE law, rate table and reduction | high |
| STT = (3,16) -> 1.5 eighths | high |
| envelope shape (attack r before boundary, hold H, decay D) | medium-high |
| tempo unit (ctx+0x28 = beats/second, phase = within an eighth) | medium |
| rate-change quantising rule (0.15 s, half step) | medium |
| noise filter formulas and constants | high; SVF reading medium |
| noise colour driven by RATE knob (raw value) | high (code), design intent unknown |
| 7 ms right-channel noise delay | high |
| 5 ms smoothing | high |
| drift guard constant _DAT_15fed6858 | low (not mapped) |

### Needs decompile
- ctx structure fields offsets 0x18 (double beat pos), 0x28 (float) are inferred from usage; the host-side producer (not traced) would confirm units of ctx+0x28.
- FUN_140da2850 (default value-text for non-RATE idx via vft[11]); not traced.
- Constant at 0x15fed6858 (outside mapped sections).


# Beatmasher 2 (id 14)

Source: bundle_beatmasher.c. The DSP is a flattened Max/gen~-style state machine. Several "if" ladders are linked lists of
ordered steps (field at DSP+0x40046c), so some sub-paths are only partly traced; see confidence tags.
Notation: `S+0xNN` = byte offset in the 0x4005b8-byte DSP state (alloc FUN_140da7cb0); `S[k]` = float index k (byte 4k).
Sample rate fs = S[0] (set by prepare vft[3] = 0x140dacc60, which also memsets 0x4005b4 bytes).

### 0. Entry points (vft indices)
| vft | addr | role |
|---|---|---|
| [1] | 140da7dc0 | reset/init once: sets 12 "dirty" flags to 1.0, calls init FUN_140da7e80, starts 512-sample fade-in (FUN_140da2840: counters S_obj+0x40/+0x48 = 0x200) |
| [3] | 140dacc60 | prepare(fs): clear state, S[0]=fs |
| [5] | 140da9d60 | process(block) |
| [7] | 140dacc40 | setGroupMode(byte): S+0x10 -> FUN_140dac410 recompute (group flag S+0x80) |
| [9] | 140da97e0/97f0 | display text: idx1 -> LEN label string, idx3 -> GATE as (v-0.5)*200 "%2.0f", else base percent |
| [12]/[13] | 140da9790/9c50 | short names: 0 "BEATM", 1 "LEN", 2 "ROT", 3 "GATE", 4 "D/W"; long: "BEAT MASHER 2","LENGTH","ROTATE","GATE","DRY/WET" |
| [15] | 140da9730 | button names: 0 "ON", 1 "REV", 2 "WRP", 3 "RST", 4 "ON" |
| [16] | 140da99e0 | setParam(idx, float) |
| [17] | 140da9890 | setButton(idx, int) |
| SP[1] | 140da7d20 | defaults; SP[2] 140da7cb0 factory |

### 1. Parameter table (high confidence unless noted)
UI order (brief convention): knob1 = idx3 GATE, knob2 = idx2 ROT, knob3 = idx1 LEN, idx4 D/W, idx0 Group knob. Matches manual order GATE/ROT/LEN.
| idx | name | default (SP[1]) | stored at | law |
|---|---|---|---|---|
| 0 | Group knob (= LEN in Group mode) | 0 (falls through) | S+0x18, S+0x84 | feeds LEN step logic when group flag S+0x80>0 else S+0x88 (single LEN) is used |
| 1 | LEN | 0.490196 (143ff2638) -> step 4 = "1/4" | S+0x20, S+0x88 | step i = round(v*8), 0..8 (clamp at 8). Tables below |
| 2 | ROT | 0.498039 (143ff2288) | S+0x5c, S+0x198 | v8 = v*8 (0 if Group mode). Discrete part r = round(v8)*2 (S+0x19c, units of 1/16 note, 0..16, step 2 = 1/8 note). Continuous part S+0x1e4 = 2*v8 (smoothed at S+0x1e0, tau-coeff ln2/(0.09*fs) per sample = 90 ms) |
| 3 | GATE | 0.501961 (143ff2298) | S+0x4c, S+0x120 | see 3.2; Group mode forces 0.5 |
| 4 | D/W | 1.0 | S+0x54, S+0x150 | glide target S+0x154 = v (forced 1.0 in Group mode); NOT a classic dry/wet, see 3.4 |

#### 1.1 LEN step tables (read from the PE)
- LEN length in 1/32-note units, table 1619b9ce0 (float, indexed by i=0..8): `32,24,16,12,8,6,4,2,1`
- LEN length in 1/16-note ticks, table 1619b9d08 (int): `16,12,8,6,4,3,2,1,1` (S+0x270; S+0x274 = 1/that)
- Labels (display): `4/4, 3/4, 2/4, 3/8, 1/4, 3/16, 2/16, 1/16, 1/32` (ptrs at 1619b9a10).
So the knob is 9 equal steps (v*8 rounded): v<0.0625 -> 4/4 ... v>=0.9375 -> 1/32. Default 0.49 -> i=4 = 1/4 note.
- Loop length in samples L = table1[i] * U, with U = S[0x42] = 0.5*round(fs*0.25/x) = one 1/32 note (x = master clock, see 4). (high)
- Step-position table 1619b9a60 (int, 160 entries = 10 rows x 16; row = i, column = tick counter n&15); value = 1/16-step index inside the loop (0 = loop restart):
  - i0 (4/4): 0..15
  - i1 (3/4): 0..11,0,1,2,3
  - i2 (2/4): 0..7,0..7
  - i3 (3/8): 0..5,0..5,0..3
  - i4 (1/4): 0..3 x4
  - i5 (3/16): 0,1,2,0,1,2,0,1, 0,1,2,0,1,2,0,1
  - i6 (2/16): 0,1 x8
  - i7 (1/16) and i8 (1/32): all 0
  - row 9: all 88 (pad, unused)
  Used only when WRP is on (below). Rows show the loop is truncated and restarted at the bar (or half-bar for 3/16) = "re-syncs on each bar".

### 2. Buttons (setButton 140da9890)
| idx | name | code |
|---|---|---|
| 0 | ON (Group-mode button) | S+0x3c = v -> FUN_140dabdc0: S+0xa4 = round(v); active ON = (group>0 ? S+0xa4 : S+0xa8) |
| 4 | ON (Single-mode button) | S+0x44 = v -> FUN_140dab770: S+0xa8 = round(v); active ON = (group>0 ? S+0xa4 : S+0xa8) |
| 1 | REV | S+0x70=v; S+0x29c = round(v) (forced 0 in Group mode); direction S+0x2a0 = -1 if >0 else +1; step S+0x2a4 = dir * rate (rate = S+0x298 = 1.0 in practice, see 3.3) |
| 2 | WRP | S+0x34=v; S+0x9c = round(v); WRP flag S+0xa0 = group>0 ? 1 : round(v) (also S+0x194, S+0x1c4). So Group mode always warps |
| 3 | RST | no handler: ignored (high) |
ON engage = ON active x S+0xbc, where S+0xbc is 0 for the first 156 ms after reset (counter S+0xb4 counts to S+0xb8 = round(0.156*fs)-1; high) then 1. Matches the manual note "must be started in off mode".

### 3. DSP structure

#### 3.1 Buffers and capture (high for sizes/freeze, medium for timing)
- 4 ring buffers of 2^18 = 262144 floats each (index mask 0x3ffff; ~5.94 s @44.1k):
  - live ring L at S+0x2a8, live ring R at S+0x200428 (written every sample at write index w = S+0x1b8 & 0x3ffff; w then +1)
  - capture copy L at S+0x100428, capture copy R at S+0x300428
- Capture copies are rewritten with the live samples (same index w) every sample while freeze flag S+0x238 < 1; when S+0x238 >= 1 they stop updating = buffer frozen. So the "capture" is a delay-line that stops being overwritten.
- Freeze timing: after ON engage, a sample counter S+0x228 runs; when it reaches S+0x234 = round(16*round(fs/(4x)) + round(0.5*fs)) - 1 = 1 bar (4 beats, 4*fs/x samples) + 0.5 s - 1, S+0x238 := 1 (frozen). On OFF: S+0x238 := 0 (unfrozen, tracks live). (high)
- Before freeze the read heads read the past of the live ring (reads are always behind write head), so playback starts at the instant of ON using audio already in the ring; the "sample one bar" of the manual = the 1 bar + 0.5 s freeze window.
- Grid ticks from the master clock: phase p = frac(S[0x28]) + S[0x25]; S[0x25] = 0.008*x (an 8 ms lead expressed in beats; high). u = floor(8p) in 0..7 (1/32 note ticks), S+0xe8 = floor(u/2) (1/16 tick), S+0xc8 = floor(u/4) (1/8 tick).
  - at every 1/16 tick: write position w is appended to a 32-entry mark array (S+0x1002a8, index S+0x1b4 &0x1f; latest S+0x1bc). A second 32-entry array (S+0x1003a8) snapshots these marks at engage/step events and is indexed by the read-start slot (S+0x1a8). So loop start = a stored ring position that was written on a 1/16 grid tick. (medium)
  - at every 1/8 tick the elapsed-sample counter S+0xcc restarts; S+0xd0/ S+0xd8 compare against S[0x36] = round(min(1/16 note samples = fs*0.25/x, 156 ms)) - 1.
  - If ON is pressed within that window after a tick (S+0xd0 < S+0xd8) the loop start is shifted back by the elapsed count (S+0x1cc = elapsed): start snaps to the previous grid mark plus elapsed offset; otherwise it uses S+0x1c8 (= the window length). Late presses (S+0xec>=1) also reset the tick counters S+0xf0/S+0xf8 to 0 (anchor at press). (medium, exact branch not fully traced)
- Net behaviour (medium): on ON the loop = L samples (table1[i]*U) of past audio ending near the press, grid-aligned to the last 1/16 (<=156 ms / 1/16 note quantised snap); it then loops with period L.

#### 3.2 GATE law (high)
Latched at each loop restart (when step index S+0xfc == 0) from g = S+0x124:
```
v = GATE (0..1), 0.5 forced in Group mode
d = v - 0.5
m = 0.5 - |d|; m = min(m, 0.45)
g = (d <= 0) ? m * 1.11111 : 1 - m * 1.11111     // g in [0,1], 0.5 at centre
a = |2g - 1|
if g <= 0.5 : onsetFrac = 1 - a ;   dryFill = 1   // left: wet chunks + live dry in the gaps
else        : onsetFrac = 1 - (0.525 + 0.35*a)*a ; dryFill = 0   // right: gater, gaps are silent
hi   = max(1 - a, 0.9)                       // clamped
endLevel  B = (hi - 0.9) * 10                // = max(0, 1-10a)
startAdd  A = min(g, 0.1) * 10 * (1 - B)
onset samples O = round(onsetFrac * L)       // L = loop length in samples
counter c runs 0..(L + round(0.01*fs) - 1) within each loop, reset at loop start
X = clamp(max(0, c - O) / round(0.01*fs), 0, 1)     // 10 ms linear ramp
Tgt = (1 - X)*A + B                                  // wet gate target
wetGate = smooth(Tgt)  with coeff k1 = ln2/max(0.0005*fs,1) per sample (~0.5 ms)
fd = (1 - wetGate) * dryFill
```
Interpretation: v=0 -> Tgt=0 everywhere (bypass). v 0..~0.4: wet plays for the first 2g of each loop then 10 ms fade to silence, remainder = live dry (growing chunks). v ~0.405..0.5: gaps only partially duck (B rises 0->1). v=0.5 centre: onset = whole loop, always wet. v>0.55: wet plays until onsetFrac (0.944 at a=0.1 down to 0.125 at a=1) then 10 ms fade-out, silent till loop restart (no dry). Display value = (v-0.5)*200.

#### 3.3 Read heads, rotation, reverse, crossfade (medium)
- Two read taps (position S+0x20c with toggle bit S+0x204=0, and S+0x23c with bit=1), each advancing by S+0x2a4 per sample (dir * rate; rate S+0x298 = min(1, x/max(x,0.001)) = 1 for any real tempo, so no time-stretch, no varispeed: speed is 1.0, -1.0 for REV). Reads from the capture copies with linear interpolation: i0 = floor(pos - 0.5)... pos wrapped by +/-1.0 splits (fraction in [0,1) handled with &0x3ffff index mask).
- At every loop restart the toggle flips and the other tap is loaded with the new start position; weight S+0x268 goes linearly (not equal-power) from old tap to new tap over 1/(0.008*fs) per sample = 8 ms (S[0x95] = 1/(fs*0.008)). Output wet = tapA*(1-w) + tapB*w. This is the loop-boundary declick. (high for 8 ms linear)
- Loop start index inside the mark array = step index from table (WRP on) or (n mod Lticks) (WRP off: S+0xf8 = n+1 - floor((n+1)/Lticks)*Lticks, Lticks = table2[i]), shifted by rotation r = 2*round(8*ROT) 1/16 steps mod 16 (S+0x19c, ((r + step) & 0xf)). So ROT moves the loop start along the stored 1/16 marks in steps of 1/8 note (manual: 1/8 note steps; high). Sign/direction (earlier vs later) and the centre meaning (default v~0.5 gives r=8) not traced; treat default as the neutral setting.
- At LEN = 1/32 (i = 8, S+0x8c >= 8) ROT acts continuously: start offset = round(smoothedRot * 0.999 * round(fs/(4x))) samples (S[0x7e] = 0.999*1/16-note samples; smoothing 90 ms); manual "at minimum length ROT continuously rotates the sample" (medium).
- WRP off: counters free-run from ON press; loops of period L ticks; WRP on: step index from the 160-entry table (bar-anchored) and loop restarts on the bar. Group mode: WRP forced on, REV off, ROT 0, GATE 0.5, D/W 1.
- REV: only the sign of step is traced. Start position for reverse (end of loop vs start) not traced.

#### 3.4 Output mix / engage glide (high)
```
engageTgt  = ON_effective(after 1/32-note delay, see below) ? DW_eff : 0     // S+0x16c = S+0x168 * S+0x154
s          = linear glide from previous s to engageTgt over 10 ms (S+0x170 ramp 0..1, step S[0x5d] = 1/round(0.01*fs))
wetGain    = wetGate * s*(2 - s)                         // S+0x26c = (2-|s|)*s
dryTgt     = fd + (1-fd) * (1 - s*s)                     // S+0x18c = 1 - s^2
dryGain    = smooth(dryTgt) with k2 = ln2/max(0.001*fs,1)   // ~1 ms
out        = tap(L/R) * wetGain + in * dryGain
```
- ON delay: after engage the s target stays 0 for S+0x164 = round(U)-1 samples (one 1/32 note), then becomes 1*DW; OFF drops target to 0 immediately (10 ms glide). D/W changes restart the 10 ms glide (S+0x170=0, S+0x17c=s). (high)
- With D/W<1 and engaged: dry = 1-s^2, wet = s(2-s) (sum is not constant power, e.g. s=0.5 -> 0.75 + 0.75).
- First 512 samples after reset/init: cosine fade between input and DSP output (FUN_140da29c0: c = counter/512; x = (1+cos(pi*c))/2 ... out = (1-x)*in + x*dsp). While counter > 0 the crossfade is applied; counter decrements per sample.

### 4. Master clock alignment (process FUN_140da9d60)
- Host block struct param_2: [0]=L ptr, [1]=R ptr, [2]=frames, [3]=double beat position, [5]=float tempo copied to S[0xb] (S+0x2c). The tempo is clamped to >= 0.01 (S[0x24]).
- All lengths derive as fs*c/x: U (1/32 note) = 0.5*round(fs*0.25/x) -> only consistent with x = beats per second (4/4 = 4*fs/x samples; the S[0x25] = 0.008*x "8 ms lead in beats" also needs beats/s). BUT the per-sample phase advance in process uses x * 0.016666668 (143, DAT 14317c220) / fs, which would make phase 60x too slow if x is beats/s. Unresolved: either the host passes beats/s and the phase advance within a block is effectively frozen (grid ticks only change on block boundaries and are block-quantised) or x is BPM and the lengths are 60x wrong (implausible). Mark: LOW for the 1/60 factor, HIGH that loop lengths use x as beats/s. Needs caller check ("Needs decompile").
- Phase p0 = frac(beatpos) (floor via trick); S[0x28] updated per sample by x/60/fs and wrapped at 1; phase also gets +S[0x25] (0.008*x beats) lead.
- A tempo change retargets U, L and all window sizes at the next block; rate stays 1.0 (no stretch).
- S[0xa4] = x/max(x,0.001) (=1 unless tempo < 0.001), used as rate.

### 5. Group-mode rule
Group flag S+0x80 = round(vft[7] byte). When >0: LEN from idx0; ROT 0 (S+0x19c, 1dc, 1e4 = 0); GATE 0.5; D/W target 1.0; WRP forced 1; REV forced 0; ON from button idx0 instead of idx4. (high)

### 6. Pseudo-code (own words)
```
on setParam/setButton: update raw values, recompute: loopTicks[i], U-units[i], rot steps, gate params (3.2), engage state
per block: x = clamp(host tempo, 0.01); U = 0.5*round(fs*0.25/x); sixteenth = round(fs*0.25/x)
           barSamples = 4*fs/x; freezeAfter = barSamples + 0.5*fs - 1
           phase0 = frac(beatPos); for each sample: phase += x/60/fs (see open item), wrap
per sample:
  write live L,R to rings at w; if !frozen: copy to capture rings
  p = wrap(phase + 0.008*x); u = floor(8p)
  if u changed: 1/16 tick (floor(u/2) changed) -> push w to mark array, advance step counter n (only when engaged)
                1/8 tick (floor(u/4) changed) -> restart elapsed counter
  engage logic: ON && started>156ms -> after U samples set s target; freeze after freezeAfter samples; OFF -> unfreeze, s->0
  step = WRP ? table[i][n&15] : n mod Lticks[i]
  if step == 0: loop restart: latch gate onset O, start new tap at mark[(step + 2*round(8*ROT)) mod 16], swap taps, start 8 ms linear crossfade, reset gate counter
  taps advance +-1 sample
  wet = lerp read of capture rings via taps with 8 ms crossfade
  gate envelope per 3.2; out per 3.4
  while 512-sample startup counter > 0: crossfade in->out with raised cosine
```

### 7. Confidence summary
| item | conf |
|---|---|
| params, defaults, names, labels, LEN tables, button map, group-mode forcing | high |
| buffer size 2^18 x4, freeze after 1 bar + 0.5 s, 156 ms startup lockout | high |
| GATE law and 10 ms ramp, 0.5 ms / 1 ms smoothers, output mix formula | high |
| 8 ms linear read-head crossfade, 8 ms grid lead | high |
| WRP step table semantics (bar anchored) | high (table), medium (anchoring to master bar vs press) |
| ROT discrete 1/8-note steps, continuous mode at 1/32 | medium |
| capture start snapping to grid (late/early press window) | medium-low |
| REV start position, ROT direction/centre meaning, tick counter n origin | not traced |
| 1/60 factor in phase advance vs BPS tempo unit | low (contradiction) |

### 9. Needs decompile
- Caller that fills the process struct (fields [3] beat double and [5] tempo float): to settle beats-per-second vs BPM and the 1/60 phase factor.
- FX4Effect base vft[6]/[8]/[10]/[18] (1404ea000, 1404ecba0, 140da97e0 neighbours) only for completeness.
- A runtime trace (or deeper trace of the step list 0x40046c chain in 140daa010) is needed for: REV start position, ROT sign, exact late/early ON snap branch, tick counter n reset rule.


# Delay T3 (id 29) and Reverb T3 (id 28)

Static analysis of Traktor Pro 4.exe, bundle_t3.c. All addresses are VAs. D = Delay DSP state = effect object + 0x40; R = Reverb DSP state = effect object + 0x40. Offsets below are bytes from D or R. "tab(i)" below means the runtime pow2 table built by the static initialiser at 0x1404de380: slot i (0..2400) holds 2^(i/60 - 20) as float32 plus a delta field; lookup = v[i] + frac*delta (linear). So `P(idx) = 2^((idx-1200)/60)` (i.e. idx is in 1/60 octave steps, idx 1200 = 1.0). The table lives in BSS (0x161dbf640..), filled once at start. Index > 0x960 returns 0x161dc4140 (top entry), index < 0 returns 0.

Handy identities derived from the table (high confidence):
- Hz from MIDI-style note s: f = P(5*s + 1381.882) = 8.1758 * 2^(s/12) Hz (s=12 is 16.35 Hz, s=60 is 261.6 Hz, s=130 is 14.9 kHz). 1381.882 = DAT_1433141b4.
- dB to linear: P(dB*9.965784 + 1200) = 10^(dB/20) (9.965784/60 = log2(10)/20).
- Reverb delay frequencies: P(5*s + 1426.882) = 13.75 * 2^(s/12) Hz; the delay time is 1/that.

Common structure (both effects, confidence high):
- vft[3] prepare(fs) -> Delay 0x140df8a40, Reverb 0x140df96a0. vft[5] process -> Delay 0x140d9dcb0 (calls tempo 0x140df8b50 then 0x140d9dcf0(L*, R*, nframes)), Reverb 0x140d9c330 (calls 0x140d9e820). In-place stereo. nframes at ctx+0x10, tempo float at ctx+0x28 (Delay only).
- Parameter smoothing is block based: control block size 128 samples (D+0x248 / R+0x20 = 0x80). At each block boundary every ramped value gets slope = (target-current)/(N_blocks*128); the slope is added every sample; if slope^2 < 1e-15 (DAT_143ff2260) the value snaps. So these are linear ramps with the time constants listed per effect.
- setParam(idx, v) stores v in the effect object (Delay this+0x2b0+4*idx, Reverb this+0x2c0+4*idx) then calls the per-index DSP handler. setButton(idx, v) likewise (Delay this+0x2c4+4*idx, Reverb this+0x2d4+4*idx).
- vft[7] (Delay 0x140df8340, Reverb 0x140df90b0) = group-mode switch (char arg; non zero = Group mode).
- No Intel IPP, no zplane/iZotope calls. Only tanf, memset, snprintf and plain float maths.

---------------------------------------------------------------------------------------------------
## 1. DELAY T3  (class NI::FX4::T3Delay<3>, FXCORE::T3DelayImpl, short name "T3DELAY", long "DELAY T3")

### 1.1 Parameters (names from vft[12] 0x140d96990; defaults StaticProperties[1] 0x140d95f90)

| idx | UI position (brief order) | name | default | handler (setParam) | notes |
|---|---|---|---|---|---|
| 0 | Group amount | (none) | 0.698039 (178/255, DAT_143ff22a0) | 0x140df8640 | only acts when group flag D+0x211 != 0 |
| 1 | knob 3 (right) | RATE | 0.541176 (138/255, DAT_143ff229c) | 0x140df8990 | 7 steps in synced mode (vft[9] 0x140d96b50 returns 7 for idx 1 when FR.R button == 0) |
| 2 | knob 2 | FEEDB | 0.498039 (127/255, DAT_143ff2288) | 0x140df8710 | |
| 3 | knob 1 (left) | FILTER | 0.498039 | 0x140df8790 | centre = open (manual agrees) |
| 4 | D/W | D/W | 0.501961 (128/255, DAT_143ff2298) | 0x140df85b0 | |

Buttons (names from vft[15] 0x140d95d60): idx0 "On" (Group-mode ON), idx1 "FR.R", idx2 "FRZ", idx3 "RST", idx4 "ON" (Single-mode ON). Button defaults in ctor 0x140d94f60: all button slots start at 1 (0x2c4, 0x2c8, 0x2cc, 0x2d0, 0x2d4 = 1) except nothing else; params start 0 then StaticProperties defaults are applied (not traced how). RST (idx3) has no DSP handler: setButton idx3 only re-applies FILTER (0x140df8790) with its current value; RST is not implemented in the DSP (presumably UI/reset elsewhere; not traced).

#### 1.1.1 RATE (idx 1), handler 0x140df8990 (and idx 0 in Group mode via 0x140df8640, identical maths with x = group amount)
- D+0x00 = x.
- Rate index target: D+0xd0 = floor(x*6 + 0.5) as float (0..6) [DAT_143182910 = 6.0]. This feeds ramp cur[0x70]; so quantised, hard 7 steps, glided over 50 ms. (high)
- Index to note: 0 "4/4", 1 "3/8", 2 "1/4", 3 "3/16", 4 "1/8", 5 "1/16", 6 "1/32" (display strings at 0x143ff24f4.., chosen in 0x140df7d80; manual: Min = 4/4 = longest). (high)
- Delay multiple of one 1/32 note (table 0x143ff42c0, 9 floats): [32, 12, 8, 6, 4, 2, 1, 1, 1]. So delay = mult[i] * T where T = length of a 1/32 note in samples:
  T = floor( 0.125 / tempo * fs + 0.5 ), tempo = float at process ctx+0x28 clamped >= 0.01 (0x140df8b50; DAT_143184b3c = 0.125, DAT_143172038 = 0.01). Because 32*T = 4 beats and 0.125 = 1/8 beat, the input "tempo" must be beats per second (bpm/60) (medium: unit inferred; the field is shared by other effects, check on another effect's draft). T is a ramp target (100 ms ramp, cur[0x150], so tempo changes glide). (high for the formula)
- Free delay target (used when FR.R on): D+0xd4 = D+0x34 = (2*(1-x)^4 + 0.005) * fs samples, i.e. 5 ms (x=1) to 2.005 s (x=0). (high)
- Also sets flags D+0x201 = 1 and re-runs 0x140df7f40 (input gain, see 1.1.3).

#### 1.1.2 FR.R free rate law (button idx1, handler 0x140df8110)
- D+0x20 = v (int, also D+0x24 on reset); target D+0x120 = (float)v. Ramp cur[0x100] ("m", 0..1) glides to it over 1.0 s ([0x138] = int(fs/128+0.5) blocks, scale [0x13c]).
- Delay used by the read taps (per tap pair k, k+1): d = (1-m) * mult[k]*T + m * Dfree, with Dfree = cur[0x74] (ramped target D+0xd4, 50 ms ramp). So FR.R toggling cross-fades the delay time over ~1 s (the pitch-skip the manual mentions comes from this sliding delay). With m == 0 and no rate-index ramp the second tap is skipped.
- With FR.R on the knob law is the continuous (2(1-x)^4+0.005) s curve above. Display when FR.R on (0x140df7d80): text of "%.2f" with (1 - 0.97*x). (high)
- FR.R also feeds the input-gain law (below) through D+0x20.

#### 1.1.3 FEEDB law (idx 2), handler 0x140df8710
- D+0x08 = x. Feedback gain fb = (1.5 - 0.5*|x|) * x  -> D+0x3c (x=0:0, 0.5:0.6875, 1:1.0). (DAT_14317c224 = 1.5, DAT_143172040 = 0.5)
- Feedback gain ramp target D+0xb8 = fb * 0.999981 (DAT_143ff42f0), except 1.0 when the freeze latch is set (D+0x2c * D+0x18 == 1, see FRZ). Ramp 50 ms. (high)
- Input gain target D+0xb0 (function 0x140df7f40, called from RATE/FEEDB/FILTER/ON handlers), confidence medium (read directly but the intent is unclear):
  ```
  r = x_rate; if r > 0.3 { r = 0.4 * (r-0.3)*1.428571*(r-0.3) }   // = 0.5714*(r-0.3)^2
  e = fb;     if fb > 0.5 { e = (FRR*r + 0.1) * (2*fb - 1)^2 }       // FRR = int D+0x20 (0/1)
  A = latched_freeze ? 0 : (0.33*x_filter + (1 - e)) * ON            // D+0x2c, D+0x04, D+0x18
  ```
  A is written to D+0xb0 (cur[0x50] "input gain"), ramp 50 ms. So input level is about 1.0..1.16 and drops slightly at high feedback; 0 when freeze has latched or effect is off.

#### 1.1.4 FILTER law (idx 3), handler 0x140df8790 (DSP+4 = x)
Centre open, left = low-pass closing, right = high-pass closing. Piecewise linear over four quarter-segments with two 5-point tables of note numbers s (floats, 0x143ff42a8/42ac for HP, 0x143ff4290/4294 for LP; table b[k] = a[k+1]):
```
u = x*4; k = floor(u); fr = u - k        (x=1 -> k=4, fr=0)
HP note table  sH = [12, 12, 12, 60, 130]   -> s_hp = lerp(sH[k], sH[k+1], fr)
LP note table  sL = [12, 83, 130, 130, 130] -> s_lp = lerp(sL[k], sL[k+1], fr)
f_hp = 8.1758*2^(s_hp/12)  = P(5*s_hp + 1381.882)   // DAT_143184bd0 = 5, DAT_1433141b4 = 1381.882
f_lp likewise
clamp each to [fs*4.069e-5 (DAT_143314164), fs*0.4705882 (DAT_143314184)]
K_hp = tan(pi * f_hp / fs)  (D+0xcc, tanf, uses pi at D+0x238 and 1/fs at D+0x22c)
K_lp = tan(pi * f_lp / fs)  (D+0xc8)
```
Resulting behaviour: x in [0,0.25]: LP 16.35 Hz -> 988 Hz; [0.25,0.5]: 988 Hz -> 14.9 kHz; [0.5,1.0]: LP wide open (14.9k, clamped to 0.47 fs). HP: 16.35 Hz (open) for x <= 0.5, then 16 Hz -> 262 Hz over [0.5,0.75], 262 Hz -> 14.9 kHz over [0.75,1]. (high). K_lp/K_hp are 50 ms ramp targets (cur[0x68], cur[0x6c]); the filter recomputes its coefficients each sample when either K changed.

#### 1.1.5 D/W law (idx 4), handlers 0x140df85b0 (also restated in 0x140df8000 / 0x140df8140 / 0x140df8240 / 0x140df8340)
x = D/W. Targets D+0xc0 (dry), D+0xc4 (wet), ramp 50 ms:
```
wet = (2 - x) * x                    // = 1 - (1-x)^2
dry = min(1, 2*(1-x))^2
if !ON { dry = 1 }                    // D+0x18 == 0
if ON && latched_freeze { dry = 0; wet = 1 }   // D+0x2c != 0
```
Not the cos^2 law (that one is in 0x140e2e730 elsewhere). x=0.5 gives dry 1, wet 0.75. (high)

### 1.2 Buttons in code
- idx4 "ON" (0x140df8240): D+0x18 = v. If v < 1: clears freeze latch (D+0x28 = 0, D+0x206 = 0, D+0xb4 = 0, D+0xb8 = fb*0.999981) and restates dry/wet. If v >= 1: D+0x206 = 1 (start hold counter) and D+0x28 = ON*FRZ.
- idx0 "On" (0x140df8000): same job for Group mode, acts only if D+0x211 != 0; stores v in D+0x14 and D+0x18.
- idx2 "FRZ" (0x140df8140): v > 0 -> D+0x1c = 1, D+0x28 = D+0x18 (ON), D+0x206 = 1 (start counting samples in D+0x208); v == 0 -> D+0x1c = 0, D+0x28 = 0, D+0xb4 = 0 (freeze blend off), D+0xb8 = fb*0.999981, dry/wet restated, input gain restated.
- idx1 "FR.R": see 1.1.2. idx3 "RST": no DSP code.
- Freeze latch in the process loop: while D+0x206 is set a sample counter D+0x208 runs; when counter > delay length of tap 0 (fVar47, samples) the effect latches: D+0x2c = D+0x28, D+0xb4 = (float)D+0x28 (=1), D+0xb8 -> 1.0, input gain target -> 0, dry -> 0, wet -> 1. So FRZ engages one delay period after the press (buffer is refilled with the current loop), then input closes and feedback becomes exactly 1 (endless; the loop filter stays active, as the manual says). (high)

### 1.3 Group mode (vft[7] 0x140df8340 with non-zero arg; flag D+0x211 = 1; ctor initial value of D+0x211 is 1)
- idx 0 amount drives RATE: x_rate = amount (handler 0x140df8640 copies amount to D+0x00 and does the RATE maths, only when D+0x211 != 0); display uses amount instead of RATE (0x140df7d80).
- Forced on entry: FEEDB x = 0.7 (D+8 = 0x3f333333), fb gain D+0x3c = 0x3f4e147a = 0.806 (= (1.5-0.35)*0.7), feedback target 0.8049846 (DAT_143ff42ec) unless frozen; FILTER x = 0.48 (D+4 = 0x3ef5c28f) giving LP 12.0 kHz (note 126.24, table seg1 83->130 at 0.92) and HP 16.35 Hz; D/W x = 0.5 (dry 1.0, wet 0.75); FRZ off (D+0x1c = 0, D+0x28 = 0); FR.R off (D+0x20 = 0, D+0x120 = 0); freeze latch cleared; flags D+0x202/0x203/0x204 set. Manual: "works like RATE at medium feedback" - consistent (0.7 feedback knob value). (high)
- Group-mode ON comes from button idx0; Single-mode ON from idx4 (idx4 handler has no group check, idx0 handler requires group).

### 1.4 DSP structure (process 0x140d9dcf0, per sample, stereo)

State: two ring buffers of float, length 262144 (mask D+0x250 = 0x3ffff, array size 0x40003, last 3 slots mirror the first 3 for the cubic read), L at D+0x218, R at D+0x220; write index D+0x214. At 44.1 kHz that is 5.94 s (so 4/4 below about 40 BPM wraps/aliases; no clamp seen).

Smoothed values (cur[...] ramp from target [...]): group1 50 ms (cur 0x50..0x7c, target 0xb0..0xdc), group2 1.0 s (FR.R mix m: cur 0x100, target 0x120), group3 100 ms (T: cur 0x150, target 0x170):
- A = cur[0x50] input gain, B = cur[0x54] freeze blend (0/1), C = cur[0x58] feedback gain, dry = cur[0x60], wet = cur[0x64], K_lp = cur[0x68], K_hp = cur[0x6c], idx = cur[0x70] rate index (float, 0..6), Dfree = cur[0x74], m = cur[0x100], T = cur[0x150].

Per sample:
```
// 1. write the value computed on the previous sample (so loop delay = d + 1)
bufL[w] = wrL;  bufR[w] = wrR;  (mirror if w<3);  w = (w+1) & mask
// 2. delay lengths (samples)
k = floor(max(idx,0)); fr = idx - k
dA = mult[k]*T ;  dB = mult[k+1]*T                       // used when m < 1
if m > 0 { dA = lerp(dA, Dfree, m); dB = lerp(dB, Dfree, m) }
if counter(D+0x208) > dA_L { latch freeze ... }          // see 1.2
// 3. read (4-point Catmull-Rom/cubic Hermite, both channels, floor(pos) index, t in [0,1))
tapL = hermite(bufL, w - dA);  tapR = hermite(bufR, w - dA)
if slope of idx ramp != 0 and m < 1e-4:                  // rate change in progress
    tapL += (hermite(bufL, w - dB) - tapL) * fr          // cross-fade neighbouring rates (no glitch)
    tapR += (hermite(bufR, w - dB) - tapR) * fr
// (when no rate ramp and both fractions are exactly 0 the code reads the integer sample directly)
// 4. loop filter, per channel, one-pole bilinear, K from section 1.1.4
yLP = (K_lp*(x + x1) + (1-K_lp)*yLP1) / (1+K_lp)         // x = tap
yHP = ((yLP_prev - yLP_prev2) + (1-K_hp)*yHP1) / (1+K_hp)// HP is fed with the LP output delayed by one sample (state stores -y)
fb = clamp(yHP, -512, 512);  fb = fb * (1 - |fb|/1024)   // soft limiter (DAT 0x1619b8dd0 = 1/1024), only on HP output
// 5. outputs
outL = dry*inL + wet*fbL ;  outR = dry*inR + wet*fbR
// 6. next write value
g = B*(1-C) + C                                           // = C normally, 1.0 when freeze latched
wrL = A*inL + g*fbL ;  wrR = A*inR + g*fbR
```
- No LFO, no modulation, no pre-delay. Interpolation: cubic Hermite with c1=(x2-x0)/2, c3 term from (x3-x1)/2 (standard Catmull-Rom). (high)
- The wet output is the filtered tap (post LP/HP, post limiter), not the raw tap. (high)
- Filter coefficient state: lanes pack 4 filters (LP L, LP R, HP L, HP R) in an SSE vector; reciprocals via rcpps + one Newton step. (high)
- Soft limiter and +-512 clamp only protect the loop (maximum loop output about 256).

### 1.5 Rust-ready summary (Delay)
```
const MULT: [f32;7] = [32.,12.,8.,6.,4.,2.,1.];             // x 1/32 note
fn hz(s)->f32 { 8.1758*2f32.powf(s/12.0) }
fn filter_notes(x)->(f32,f32){ let u=x*4.0; let k=u.floor() as usize; let f=u-k as f32;
   const SH:[f32;6]=[12.,12.,12.,60.,130.,0.]; const SL:[f32;6]=[12.,83.,130.,130.,130.,0.];
   (lerp(SH[k],SH[k+1],f), lerp(SL[k],SL[k+1],f)) }          // careful at x==1: fr=0
fb_gain(x)=(1.5-0.5*x.abs())*x;  wet(x)=(2.-x)*x;  dry(x)=min(1,2*(1-x))^2
free_delay_seconds(x)=2*(1-x).powi(4)+0.005
T = floor(0.125/bps*fs+0.5)
```

### 1.6 Confidence (Delay)
| item | conf |
|---|---|
| param table, defaults, names | high |
| RATE quantiser, note table, multiples of 1/32 note, T formula | high (tempo unit medium) |
| Free rate law (2(1-x)^4+0.005 s), 1 s cross-fade | high |
| FILTER tables and 12 kHz/16 Hz group values | high |
| FEEDB law, fb target 0.999981 | high |
| input gain A formula | medium |
| D/W law | high |
| FRZ latch after one delay period, feedback -> 1 | high |
| loop filter topology (1-pole LP then 1-pole HP, clamp 512, v(1-|v|/1024)) | high |
| Hermite interpolation index convention (floor via round(x-0.5)) | medium |
| RST button | not traced (no DSP handler found) |
| buffer overflow below ~40 BPM | not traced |

---------------------------------------------------------------------------------------------------
## 2. REVERB T3  (class NI::FX4::T3Reverb<3>, FXCORE::T3ReverbImpl, short "T3REVRB", long "REVERB T3")

### 2.1 Parameters (names vft[12] 0x140d969e0, std::string names [13] "REVERB T3","SIZE","LOWPASS","HIGHPASS","D/W"; defaults StaticProperties[1] 0x140d95fe0)

| idx | UI position (brief order) | name | default | handler | notes |
|---|---|---|---|---|---|
| 0 | Group amount | - | 0.0 | 0x140df9440 | acts as SIZE in Group mode (plus wet ramp) |
| 1 | knob 3 (right) | SIZE | 0.498039 | 0x140df93c0 | |
| 2 | knob 2 | LP | 0.541176 | 0x140df93e0 | |
| 3 | knob 1 (left) | HP | 0.498039 | 0x140df9400 | |
| 4 | D/W | D/W | 0.498039 | 0x140df9420 | |

Buttons (vft[15] 0x140d95cb0): idx0 "ON" (Group), idx2 "FRZ", idx3 "RST" (no handler), idx4 "ON" (Single), idx1 unnamed. Handlers: idx0 0x140df9020, idx2 0x140df8fe0, idx4 0x140df9000 (setButton 0x140d97070; only 0, 2, 4 do anything). In Single mode idx0 is ignored; in Group mode idx2 and idx4 are ignored (group flag R+0x262).

Parameter handlers only act when the group flag R+0x262 == 0 (idx 1,2,3,4); idx 0 only when it is 1.

#### 2.1.1 SIZE law (idx 1; Group amount idx 0 uses the identical function 0x140df97e0)
Let x = SIZE (0..1), u = (1-x)*24 (semitones).
Six all-pass delays and two modulated feedback delays are all derived from u as frequencies; delay time = 1/f with
`F(s) = 13.75 * 2^(s/12) Hz = P(5*s + 1426.882)` (DAT_143ff4320 = 1426.882; DAT_143184bd0 = 5; offsets 1.5, 3, 6, 9 are DAT_14317c224, 143172078, 143182910, 143182914):

| role | delay time (s) | R+ target (samples = fs/F) |
|---|---|---|
| AP1 chB (lane0) | 1/F(u+7.5) | 0x220 |
| AP1 chA (lane1) | 1/F(u+10.5) | 0x224 |
| AP2 chB (lane2) | 1/F(u+4.5) | 0x228 |
| AP2 chA (lane3) | 1/F(u+7.5) | 0x22c |
| AP3 chB | 1/F(u+1.5) | 0x230 |
| AP3 chA | 1/F(u+4.5) | 0x234 |
| mod delay a (feeds chA input) base | 1/F(u-1.5) seconds | 0x238 |
| mod delay b (feeds chB input) base | 1/F(u+1.5) seconds | 0x23c |

Sizes: x = 1 (largest): AP delays about 47/40, 56/47, 67/56 ms and mod bases 79.3 ms / 66.7 ms; x = 0 (smallest): mod bases 19.8 ms / 16.7 ms and AP delays 12-15 ms ... (compute from the formula). Targets are ramped over 60 ms (blocks int(0.06*fs/128+0.5), scale R+0x24c); delays are therefore sliding (integer AP read with no interpolation, so a SIZE sweep zippers; mod delays are cubic).
Max delay per line 16382 samples (R+0x64 = 0x467ff800), buffers 16384 frames of 4 floats (R+0x5c = 0x4000, mask 0x3fff).

Decay (per mod line, applied as feedback gain) (high):
```
RT60 = P(x*717.5364 + 1439.179 - ... ) / 1000   // = 2^((717.5364*x + 239.179)/60)/1000 s = 10^(3.6*x - 1.8) s  (15.8 ms ... 63 s)
dB_a = -60 * T_a / RT60 ;  dB_b = -60 * T_b / RT60   (T = line base delay in seconds, i.e. 1/F(u-1.5) and 1/F(u+1.5))
dB = max(dB, -144);   gain = 10^(dB/20) = P(dB*9.965784 + 1200)
```
(DAT_143ff4318 = 717.5364, DAT_143ff4324 = 1439.179, DAT_143ff431c = 999.9999, DAT_143ff432c = -60, DAT_143ff22d0 = -144, DAT_143ff22bc = 9.965784). Targets R+0x190 (gain of line a), R+0x194 (line b); 25 ms ramp. (high) Note the RT60 only accounts for each line's own delay, the AP chain delay is not included.

#### 2.1.2 LP law (idx 2, 0x140df93e0; Group fixed value 0.92 via 0x140df94e0) - first-order SHELF, not a hard low-pass
```
f_lp  = P(350*x + 1681.882) = 8.1758*2^((60+70x)/12) Hz    // 261.6 Hz .. 14.9 kHz   (DAT_143314378=350, DAT_143ff4328=1681.882)
f = clamp(f, fs*4.069e-5, fs*0.4705882)  (R+0x48, R+0x4c)
t = pi*f/fs  (= 0.5 * (2pi/fs) * f, R+0x50 = 6.28319/fs)
K_A = t*(1 + 0.333331 t^2 + 0.133392 t^4 + 0.0533741 t^6 + 0.0245651 t^8 + 0.00290053 t^10 + 0.00951681 t^12)   // polynomial tan(t), constants 0x143ff4310,430c,4304,4300,42f8,42fc
G_A   = 2^(-(1-x)^2 * 119.5894/60) = P(1200 - (1-x)^2*119.5894)    // 1.0 at x=1, 0.251 (-12 dB) at x=0
```
targets R+0x1a0 (K_A) and R+0x1a4 (G_A), 25 ms ramp. (high)

#### 2.1.3 HP law (idx 3, 0x140df9400; Group fixed value 0.2 via 0x140df9260) - first-order low SHELF cut
```
f_hp = P(160*x + 1581.882) = 8.1758*2^((40+32x)/12) Hz   // 82.4 Hz .. 523 Hz  (DAT_143ff24ec=160, 143ff376c=1581.882)
K_B = tanpoly(pi*clamp(f_hp)/fs)
G_B = P(1200 - x^2*239.1788) = 2^(-3.98631*x^2)          // 1.0 at x=0, 0.063 (-24 dB) at x=1
```
targets R+0x1a8 (K_B), R+0x1ac (G_B).

!! Orientation conflict: by the code, LP value 1 = open (G=1) and HP value 0 = open. The manual says LP "fully open when turned to the left" and HP "fully open when turned right", and lists LP first. By the brief's index order the leftmost knob is idx 3 ("HP" in vft[12]) which is open at value 0 = left; idx 2 (middle, "LP") is open at value 1 = right. That matches the manual's open positions per physical knob but not its labels, so either the labels in vft[12] are swapped relative to the UI or the manual mislabels the two knobs; the DSP shapes themselves are as written above. Needs a check against the UI skin/knob order or a run (listed in open items).

#### 2.1.4 D/W law (idx 4, 0x140df9420; same code in 0x140df9040 and 0x140df8f00)
```
dry = min(1, 2*(1-x));  wet = min(1, 2*x)         // linear, both 1.0 at x = 0.5
if frozen_latch (R+0x29) { dry = 0 }
if !ON (R+0x28 == 0) or Group mode { dry = 1 }
```
targets R+0x198 (dry), R+0x19c (wet), 25 ms ramp. (high)

#### 2.1.5 Buttons and freeze
- ON flag R+0x28 (idx4 in Single, idx0 in Group); FRZ flag R+0x2a (idx2, Single only; forced 0 on group switch). Core 0x140df8f00:
  - if !ON or !FRZ: frozen latch R+0x29 = 0 and countdown R+0x2b = 0.
  - else: countdown R+0x2c = R+0x30 = int(0.125*fs) samples, R+0x2b = 1.
  - input gain targets R+0x1b0 = R+0x1b4 = 0.99999 (DAT_143ff4314) if (ON and (not frozen or Group)) or countdown running, else 0.
  - in the process loop the countdown is decremented per sample; at 0: R+0x2b = 0, R+0x29 = 1 (latch), then 0x140df9040 (dry -> 0) and 0x140df9650 (input gain -> 0).
- So FRZ: 125 ms after the press the input closes (25 ms fade) and the dry path is muted; the reverb keeps running with the loop gains set by SIZE (no extra feedback boost found), so the tail still decays with the SIZE RT60. Manual: "closing the input and leaving open the output" - consistent. (high for mechanism, medium that no other freeze effect exists)
- ON = 0: input gain 0, dry = 1 (the wet tail remains, wet gain still follows D/W).
- RST: no DSP handler.

### 2.2 Group mode (vft[7] = 0x140df90b0, arg != 0; flag R+0x262 = 1)
- idx0 amount g (R+0x00): SIZE maths with x = g (0x140df97e0). D/W: R+0x40 = min(0.5, 10*g); dry = 1 always (Group forces dry = 1), wet = min(1, 2*R+0x40) = min(1, 20*g) (full wet by g = 0.1). So the first 10 percent of the knob is a wet fade-in, then it behaves like the SIZE knob. (high)
- Forced on entry: LP x = 0.92 (DAT_1431a11ac) -> 10.9 kHz, shelf gain 0.991 (about -0.08 dB), HP x = 0.2 (DAT_14317203c) -> 119 Hz, gain 0.895 (-0.96 dB); FRZ flag R+0x2a = 0; ON from idx0 button. Leaving Group mode restores the stored single-mode knob values (flags R+0x18/0x1c/0x08..0x14 re-applied). (high)

### 2.3 DSP structure (process 0x140d9e820, per sample, stereo in place; ch A = first buffer, ch B = second)

State (R = effect+0x40): three ring buffers of 16384 frames x 4 floats (R+0x90 AP stage 1, R+0x98 AP stage 2/3, R+0xa0 modulated delay), write index R+0x68 (shared), 4 lane masks R+0x70..0x7c (0x3fff), LFO phase R+0x54, LFO increment R+0x58 = 0.5/fs, filter-state words R+0xd0..0xdc, recent outputs R+0xe0..0xec (A-shelf out chB, chA, B-shelf out chB, chA), AP state R+0xb0..0xcc. Ramped values: gains cur[0x130..0x13c] = {gA, gB, dry, wet} (targets 0x190..0x19c), filter coefs cur[0x140..0x14c] = {K_A, G_A, K_B, G_B} (targets 0x1a0..0x1ac), input gains cur[0x150],cur[0x154] (targets 0x1b0,0x1b4; cur[0x158],cur[0x15c] have never-set targets and stay 0), delays cur[0x1e0..0x1fc] (targets 0x220..0x23c). 25 ms ramps for gains/coefs, 60 ms for delays.

Topology (confirmed lane by lane; four SSE lanes: lane0/2 = channel B chain, lane1/3 = channel A chain):
```
// feedback from the previous sample (cross coupled stereo):
xB = inB*gin0 + fbA          // fbA = R[0x124]  = gB * moddelay_b(...)  (taken from channel A's B-shelf output)
xA = inA*gin1 + fbB          // fbB = R[0x120]  = gA * moddelay_a(...)  (taken from channel B's B-shelf output)
// three series Schroeder all-passes per channel, coefficient 0.8 (DAT 0x1619b8e00), integer delays from 2.1.1:
y1 = 0.8*x + z1;  store x - 0.8*y1              // stage 1  (ring R+0x90, lane0 for B, lane1 for A)
y2 = 0.8*y1 + z2; store y1 - 0.8*y2             // stage 2  (R+0x90 lane2 / lane3)
y3 = 0.8*y2 + z3; store y2 - 0.8*y3             // stage 3  (R+0x98 lane2 / lane3); lanes 0,1 of R+0x98 are written but never read (dead)
// two shelves in series per channel, first-order, coefficients rebuilt when targets change:
A shelf (LP shelf): a = (1-K_A)/(1+K_A); s = y3 + a*s; yA = ((G_A+K_A)*s - (G_A-K_A)*s_old)/(1+K_A)   // DC gain 1, Nyquist gain G_A
B shelf (HP shelf): input is the previous sample's yA; a = (1-K_B)/(1+K_B); s = yA_prev + a*s; yB = ((1+K_B*G_B)*s + (K_B*G_B-1)*s_old)/(1+K_B)  // DC gain G_B, Nyquist gain 1
write yA (ch B, ch A) and yB (ch B, ch A) as one frame into ring R+0xa0
// modulated delay read (two lines, 0.5 Hz parabolic LFO, phases phi and phi+0.333, amplitude +-1 ms):
phi = frac_centered(phi + 0.5/fs)                     // wraps to [-0.5,0.5]
tri(p) = (0.008 - 0.016*|p|) * p                       // seconds, peaks +-1 ms at p = +-0.25
line a: delay = (tri(phi)        + base_a) * fs  from yB(ch B)  -> fbB path * gA
line b: delay = (tri(phi+0.333)  + base_b) * fs  from yB(ch A)  -> fbA path * gB
read = 4-point cubic Hermite (Catmull-Rom), delay clamped to [0, 16382]
// output:
outA = dry*inA + wet*yB(chA);   outB = dry*inB + wet*yB(chB)   // wet is taken directly (not from the delayed line)
```
- Wet output is the B-shelf output (post shelves, undelayed by the mod line); the mod delays only form the recirculation. So the "reverb" is a cross-coupled stereo ring: [AP x3 -> LP shelf -> HP shelf -> modulated delay x gain] per channel feeding the other channel. (high)
- AP coefficient 0.8 for all six; all-pass form y = 0.8*x + z, store x - 0.8*y. (high)
- Lanes 0/1 of buffer R+0xa0 hold the A-shelf outputs; they are written but not read. (high)
- LFO: both lines have their own phase offset 1/3 of a cycle (DAT_143ff227c = 0.333). Depth +-1 ms, 0.5 Hz, parabola approximates a sine. (high)
- No saturation in the reverb path (checked, none), no explicit denormal guard other than the ramp snap.
- Input: gin = 0.99999 while ON and not frozen, ramp 25 ms. The extra input pair (cur 0x158, 0x15c) is always 0.

### 2.4 Confidence (Reverb)
| item | conf |
|---|---|
| names, defaults, handlers per idx | high |
| SIZE law: delay list, RT60 = 10^(3.6x-1.8) s, -60*T/RT60 gain | high (formula read; the numeric examples are computed by me) |
| LP/HP shelf maths, polynomial tan, notes 60..130 and 40..72, gains -12/-24 dB | high |
| knob orientation vs manual (LP open at left) | low, needs UI check |
| D/W law (linear, min(1,2x)) and group wet = min(1,20g) | high |
| freeze (125 ms delay, input and dry closed, tail keeps decaying) | high |
| topology (3 AP + 2 shelves + mod delay, cross-coupled) | high |
| exact all-pass lane delay assignment (table 2.1.1) | medium (offsets read from copy order 0x220..0x23c -> 0x1e0..0x1fc) |
| RST | not traced |
| display text of reverb values (vft[10] 0x140da27e0) | not traced |

### 2.5 Rust-ready summary (Reverb)
```
F(s)=13.75*2f32.powf(s/12.0)          // Hz, delay = 1/F
u=(1.0-size)*24.0
ap_b=[1/F(u+7.5), 1/F(u+4.5), 1/F(u+1.5)];  ap_a=[1/F(u+10.5), 1/F(u+7.5), 1/F(u+4.5)]
base_a=1/F(u-1.5); base_b=1/F(u+1.5)
rt60=10f32.powf(3.6*size-1.8)
g_a=10^(max(-144, -60*base_a/rt60)/20); g_b likewise with base_b
lp: f=8.1758*2^((60+70x)/12); G=2^(-2*(1-x)^2 ... use exact 119.5894/60)
hp: f=8.1758*2^((40+32x)/12); G=2^(-3.98631*x^2)
dry=min(1,2(1-x)); wet=min(1,2x)
```

---------------------------------------------------------------------------------------------------
## 3. Open items / Needs decompile
- Reverb vft[10] 0x140da27e0 (value display), vft[11] 0x140da2850, vft[14] 0x140da27c0: not in the bundle (display and type info only).
- Meaning/unit of the float at process ctx+0x28 (Delay tempo): inferred as beats per second from `0.125/x*fs` = 1/32 note; check the producer of the context.
- Knob orientation of Reverb LP/HP vs manual (see 2.1.3).
- How the host applies StaticProperties defaults and how Group/Single is selected at runtime (vft[7] caller).
- RST button for both effects (no DSP code found; may be a UI-level reset to defaults).
- Delay buffer behaviour when the 4/4 length exceeds 262144 samples (low tempo).


# Tape Delay (id 34) and Ramp Delay (id 35)

Source: static read of Traktor Pro 4.exe (NI blanket agreement). Date 2026-11-15. Traktor and Ghidra were not run.
Notation: S = DSP state. Tape Delay: S = effect object + 0x40 (inline). Ramp Delay: S = heap block pointed to by object+0x40 (0x2002d0 bytes, allocated by the factory). Offsets are bytes. "T(k)" = pitch table 2^(k/60-20) with linear interpolation between integer k (shared fact, see t3.md / delay.md). Confidence tags: [H] read directly, [M] inferred from code shape, [L] guess.
Naming fact only: an RTTI class `NI::FXCORE::TapeEcho::RE201` exists; it is the saturation-table object of Tape Delay (section A5). The wrapper class is `NI::FX4::TapeEcho<3>` over `NI::FXCORE::TapeEchoImpl<3>`.

Both effects are machine-generated "core cell" style code (flat state, 4-wide vectors, linear parameter ramps). Neither effect uses Intel IPP / zplane / iZotope; only CRT calls (logf, pow in the helper).

---------------------------------------------------------------------------------------------------
## PART A. TAPE DELAY (id 34)
---------------------------------------------------------------------------------------------------

### A0. Entry points (vftable ?$TapeEcho@$02@FX4@NI@@, 0x143ff1be8)
| vft | addr | role |
|---|---|---|
| [1] | 140d944b0 | start: if not started, FUN_140dfa570(S): d1 (dry gain current S+0x1b4) := its target S+0x234, S+0x44=1 |
| [2] | 140d95b00 | stop: S+0x44=S+0x45=0, FUN_140dfa5b0(S) = reset (clears all filter states, tape buffer, limiter; section A4.9) |
| [3] | 140da0a50 | setSampleRate(float) -> FUN_140dfb340 (all coefficients, tape buffer allocation) |
| [4] | 140d96660 | effect id = 0x22 = 34 |
| [5] | 140d9c350 | process: FUN_140d9f250(S, ctx[0]=L, ctx[1]=R, ctx[2]=frames), in place, non-interleaved. NO tempo is passed (ctx+0x28 is not read) |
| [7] | 140da08f0 | setGroupMode(bool) -> FUN_140dfaad0 |
| [12]/[13] | 140d96a30 / 140d97dd0 | names: 0 "TPDELAY" (long "TAPE DELAY"), 1 "SPEED", 2 "FBK" (long "FEEDBACK"), 3 "FILT" (long "FILTER"), 4 "D/W" |
| [15] | 140d95db0 | buttons: 0 "ON", 1 "ACCL", 2 "FRZ", 3 "RST", 4 "ON" |
| [16]/[17] | 140d97540 / 140d970c0 | setParam(idx,v) stores at obj+0x500+4*idx; setButton at obj+0x514+4*idx; both then call dispatcher FUN_140da0ea0(obj, idx) |
StaticProperties: [1] defaults 140d96010, [2] factory 140d950e0 (object 0x530 bytes). [9] value text: none (generic). All [H].

Dispatcher FUN_140da0ea0 (each call re-applies both the knob and the button of that idx):
- idx0: button0 -> FUN_140dfa960 (group "ON"), knob0 -> FUN_140dfb0d0 (group knob)
- idx1: button1 ACCL -> FUN_140dfa7d0, knob1 SPEED -> FUN_140dfafe0
- idx2: button2 FRZ -> FUN_140dfa800 -> FUN_140dfadd0, knob2 FBK -> FUN_140dfb000
- idx3: knob3 FILT -> FUN_140dfb060 (button 3 RST: no DSP handler) [H]
- idx4: button4 ON -> FUN_140dfa810, knob4 D/W -> FUN_140dfb0b0

### A1. Parameters and buttons
Defaults (FUN_140d96010): idx0 = 0; idx1 SPEED = 0.498039 (127/255); idx2 FBK = 0.501961 (128/255); idx3 FILT = 0.501961; idx4 D/W = 0.498039. [H]
UI order (brief convention, matches the manual's FILT / FBK / SPEED listing): knob1 (left) = FILT idx3, knob2 = FBK idx2, knob3 = SPEED idx1, D/W idx4, Group knob idx0. [M order]
| idx | UI | name | law (section) |
|---|---|---|---|
| 1 | knob3 | SPEED | tape speed v = 2^(2x-2) (0.25..1.0), delay 1/f, f = 4.1667*4^x Hz; A2.1 |
| 2 | knob2 | FBK | loop gain a2 = x*0.91*18.548 (before saturation); A2.3 |
| 3 | knob1 | FILT | tilt/shelf pair on the OUTPUT bus (not in the loop); A2.4 |
| 4 | D/W | D/W | wet=(2-p)p, dry=min(2(1-p),1)^2; A2.5 |
| 0 | group | TPDELAY | in group mode drives SPEED; A2.8 |
Buttons: 1 ACCL (tape speed acceleration), 2 FRZ, 4 ON (single-mode on/off), 0 ON (group-mode on/off), 3 RST (UI only).

### A2. Knob and button laws

#### A2.1 SPEED (FUN_140dfafe0 -> FUN_140dfb850; helper object "NI::DSP::SyncHelper" at S+0xb8) [H]
Single mode: S+8 = x; S+0x34 = x; S+0x84 = x; helper maps x to a rate f: f = 4.166667 * 2^(2x) Hz = 4.1667 * 4^x (helper mode 2 = exponential; min 4.166667 @143ff4bd0, max 16.66667 @143ff4bd4, factor 2.0 set by FUN_140f327b0(h,2,2.0); mapping function FUN_140f30ec0 case 2: value = min * 2^(2*x') with x' = x (flag h+0x5c = 0)).
Nominal tape speed v_nom = f * 0.06 (0.06 @143ff2b90) = 0.25 * 4^x = 2^(2x-2); if the product is 0 then 1.0. Stored: S+0x418 = v_nom, S+0x330 = S+0x338 = 1/v_nom.
Nominal delay = 60 ms / v_nom = 1/f seconds. Table (sr independent):
| SPEED x | f Hz | v_nom | delay ms |
|---|---|---|---|
| 0 | 4.167 | 0.250 | 240.0 |
| 0.25 | 5.893 | 0.354 | 169.7 |
| 0.498 (default) | 8.311 | 0.499 | 120.3 |
| 0.75 | 11.785 | 0.707 | 84.9 |
| 1 | 16.667 | 1.000 | 60.0 |
The helper also has a "quantised to note values" mode (flag h+0x20 != 0, vt[5]; table of 16 values idx 13..28: 16,12,10.667,8,6,5.333,4,3,2.667,2,1.5,1.333,1,0.75,0.667,0.5 times a base). The constructor calls vt[5](0): free mode; nothing in the class ever enables it. [H]
TEMPO: no tempo input reaches this class (process reads only L, R, frames; no setter on the vftable takes a clock). The manual calls the effect "tempo synced" and says SPEED follows the Master Clock. In this code the delay is a fixed 60..240 ms. Host may rescale the SPEED parameter from the clock before setParam (not traced) [L]. This is the main open conflict for this effect.

#### A2.2 ACCL button (tape inertia) (FUN_140dfa7d0 -> FUN_140dfa6c0) [H code, M interpretation]
S+0x18 = b. Calls FUN_140dfa6c0(S, p) with p = 0.3 if b==0, p = 1.0 if b!=0 (group mode set/reset also calls it, with 0.3 at group-on). It derives two numbers via pitch-table lookups:
- G = T(p*797.2627 + 194.3627) * 1000  [per second] -> S+0x98, and per-sample S+0x2c8 = G/sr
- L = T(p*797.2627 + 801.3687) -> slew limits up = 0.34*L /s (S+0x90, per-sample S+0x2e8), down = -0.18*L /s (S+0x94, S+0x2d8)
| ACCL | p | G (/s) | max rise /s | max fall /s | 95% settle for 1->0.25 (sim) | 0.25->1 |
|---|---|---|---|---|---|---|
| off (b=0) | 0.3 | 0.1427 | 0.05389 | -0.02853 | about 31 s | about 23 s |
| on (b=1) | 1.0 | 90.07 | 34.0 | -18.0 | 0.049 s | 0.036 s |
The actual tape speed S+0x408 (v_cur) follows v_nom each sample: v_cur += clamp((v_nom - v_cur)*G/sr, down/sr, up/sr). So with ACCL off the virtual tape speed (and thus pitch and delay time) glides over tens of seconds; ACCL on makes it nearly immediate (about 40 ms). Matches the manual's "higher acceleration" wording; the off-time looks extreme, confirm on a running Traktor [M].

#### A2.3 FBK (FUN_140dfb000) [H]
S+0x0c = x. If not group mode: S+0x38 = x. If not frozen: S+0xa0 = x*1.4*S+0xa4 with S+0xa4 = 0.65 (ctor, 0x3f266666) = x*0.91; loop-gain target a2 (S+0x208) = S+0xa0 * S+0xa8, with S+0xa8 = K = 256*0.182/c3 = 18.548 (A5). So a2 = 16.879*x at sr-independent scale; it multiplies the low-passed echo before the saturator.
Small-signal loop gain = a2 * (table slope at centre 0.022417) * c3 (2.5119) = 0.9505*x (x=0.5: 0.475). Saturation (A5) lowers it further for large signals, HP/LP in the loop are unity in the passband. While frozen a2 target = 1.0 and the FBK knob is ignored; on unfreeze FUN_140dfaef0 recomputes S+0x208 from S+0xa0. [H code, M behaviour]

#### A2.4 FILT (FUN_140dfb060 -> FUN_140dfa880 + FUN_140dfba50) [H]
S+0x10 = x. If not group: S+0x3c = x; FUN_140dfa880(S, 1-x) and FUN_140dfba50(S, 0.7*x).
FUN_140dfba50(p): k = p*398.6313 + 1000.684; Tb = T(k) (= 0.1 * 100^p ... exactly 2^(k/60-20)); b2 target (S+0x218) = Tb - 1; HF shelf corner coefficient S+0x288 = S+0x28c = min( min(1.5, 2*Tb), (Tb+1)/2 * (2*pi/sr) * 2793.85 ) (2793.85 = T(1886.8816), from pitch-table constant @161dc3130).
FUN_140dfa880(p): same k; Ta = T(k); b3 target (S+0x21c) = Ta - 1; LF corner coefficient S+0x298 = S+0x29c = min( (Ta<1 ? 1.0 : 1.5), (2*pi/sr)/((Ta+1)/2) * 146.833 ) (146.83 = T(1631.8816), @161dc2938).
The output bus uses (see A4 step 7): shelf = m + b2*(m - LP_s288(m)); out_part = shelf + b3*LP_s298(shelf), where m is the echo. In plain words: an HF gain Tb above the first corner and an LF gain Ta below the second corner.
| FILT x | HF gain Tb | corner1 ~Hz @44.1k | LF gain Ta | corner2 ~Hz |
|---|---|---|---|---|
| 0 | 0.100 (-20 dB) | 1404 | 10.0 (+20 dB) | 26.7 |
| 0.25 | 0.224 | 1710 | 3.16 | 70.6 |
| 0.50 (default) | 0.501 | 2097 | 1.00 | 146.8 |
| 0.65 (group value) | 0.813 | 2532 | 0.501 | 195.6 |
| 0.75 | 1.122 | 2964 | 0.316 | 223.1 |
| 1 | 2.512 (+8 dB) | 4906 | 0.100 (-20 dB) | 267.0 |
CONFLICT: the manual says FILT is an internal high-pass, open at full left. The code is a tilt EQ on the wet output only: bass boost/treble cut at 0, flat bass at 0.5, bass cut/treble boost at 1. The filter is NOT in the feedback loop (the loop has its own fixed filters, A4). Manual's "filter remains active in the feedback loop" is also not what the code does. [H code]

#### A2.5 D/W (FUN_140dfb0b0 -> FUN_140dfb210) [H]
S+0x14 = p; if not group: S+0x40 = p; then FUN_140dfb210(S, p): S+0x5c = p; dryq = min(2*(1-p), 1); wet = (2-p)*p.
- ON (S+0x2c != 0), not frozen: d0 (wet gain, target S+0x230) = wet; d1 (dry gain, S+0x234) = dryq^2; a1 (input into wet bus, S+0x204) = dryq^2.
- OFF (S+0x2c == 0): d1 = 1.0, a1 = 0, d0 = wet.
- Frozen (S+0x88): d0 = 0.8, d1 = 0, a1 = 0.
- Group mode: p is forced 0.5 (A2.8).
Smoothed over 20 ms (A4.1).

#### A2.6 ON button (FUN_140dfa810 idx4; group "ON" FUN_140dfa960 idx0) [H]
Single (idx4, only when group mode is off): S+0x20 = b; S+0x2c = (b != 0); S+0x89 = (b == 0); S+0x9c = 3.0 if on else 0; a0 target (input drive, S+0x200) = S+0x9c * K (K = 18.548) = 55.64 when ON, 0 when OFF; then D/W recomputed. OFF therefore stops feeding the tape and sets dry to 1 but the tape keeps circulating (a2 unchanged): the tail rings out through wet (d0 still (2-p)p).
Group "ON" idx0 (only when group mode is on): S+4 = b0; same S+0x89 / S+0x9c / a0 logic but S+0x2c is NOT updated from b0 (host presumably mirrors; not traced). [M]

#### A2.7 FRZ (FUN_140dfa800 -> FUN_140dfadd0(S, b>0)) [H]
S+0x1c = b; S+0x88 = b>0; D/W recomputed (frozen row of A2.5). Frozen: c2 (freeze crossfade, S+0x228) = 1.0 and a2 (S+0x208) = 1.0. Unfrozen: c2 = 0, then FUN_140dfaef0(S,0.5) recomputes K, S+0x9c, a0, a2, c3 from the stored knobs. All 20 ms ramps, immediate (no "wait one delay period" latch in this effect, unlike Delay/Ramp Delay). Works in single and group mode. Effect when c2 = 1: the tape write input becomes the raw head output (bypassing saturation, record filters and loss LPF) at unity: a perfect loop of length = delay; the live input stops being recorded; dry is muted; wet = 0.8 x shelf-filtered echo. FILT (output shelves) stays active, FBK ignored. [H code]

#### A2.8 Group mode (vft[7] FUN_140dfaad0, flag S+0x46) [H]
Group mode ON: S+0x84 := group knob (so the group knob IS the SPEED knob), S+0x38 (FBK) = 0.5, S+0x3c (FILT) = 0.65, S+0x40 (D/W) = 0.5; a2 target = 0.65*0.7*K (= FBK 0.5 value), FUN_140dfa880(0.35) + FUN_140dfba50(0.455) (FILT 0.65), FUN_140dfb210(0.5), ACCL p = 0.3 (slow). The knob handlers FBK/FILT/D-W/ON(idx4)/SPEED(idx1) ignore changes while group mode is on (S+0x46 guards); the group knob handler FUN_140dfb0d0 (S+0 = x; S+0x84 = x; speed recompute) only acts in group mode. FRZ and ACCL buttons still act. Leaving group mode re-applies all stored single-mode knob values. CONFLICT: manual says the group knob "works like the ACCL knob"; code says it works like SPEED, with ACCL slow unless ACCL button is pressed. [H code, L manual]

### A3. State layout (S = obj+0x40; the main ones)
- S+0x00 group knob, +0x04 b0, +0x08 SPEED, +0x0c FBK, +0x10 FILT, +0x14 D/W, +0x18 ACCL btn, +0x1c FRZ btn, +0x20 ON btn, +0x24 block size = 128, +0x28 block counter, +0x2c ON flag, +0x30 sample rate, +0x44 started, +0x46 group flag, +0x88 frozen flag, +0x89 "off" flag
- +0x48 pointer to RE201 table object (A5). +0x50 = 1/sr, +0x54 = 2*pi/sr, +0xb8 SyncHelper
- Smoothed gains (current +0x180..0x1bc, per-sample delta +0x1c0..0x1fc, target +0x200..0x23c) in four groups of 4 floats:
  - A (cur 0x180): a0 input drive into saturator, a1 input into wet bus, a2 loop gain, a3 = 1.0
  - B (cur 0x190): b0 = b1 = head-A gain (1.0), b2 HF shelf amount (Tb-1), b3 LF shelf amount (Ta-1)
  - C (cur 0x1a0): c0 = c1 = head-B gain (0: head B is switched off, S+0x80 = 0), c2 freeze crossfade, c3 saturator output scale (= 2.5119 = T(0.5*318.9051+1120.274))
  - D (cur 0x1b0): d0 wet gain, d1 dry gain, d2 = d3 = 1.0 (output trim)
- Tape: S+0x370 write index, +0x380/0x384 mask = frames-1, +0x430 buffer (frames x 4 floats). Tape position/speed state S+0x400 tL, +0x404 tR(unused), +0x408 v_cur, +0x40c peak envelope (dead); targets S+0x410..41c
- S+0x3b0.. one-pole states (A4), S+0x3e0..3fc nonlinear 4-lane filter states, S+0x420/424 saturator output of previous sample, S+0x474 limiter ceiling, +0x478 release threshold, +0x47c release factor, +0x480 limiter gain, +0x454 hold counter, +0x458 hold length, +0x45c release factor base

### A4. DSP structure and pseudo-code (own words)

#### A4.1 Smoothing [H]
Block size 128 samples (S+0x24). N = max(1, int(sr*0.02/128 + 0.5)) blocks (0.02 @143ff3508 = 20 ms): 7 @44.1k. Per-sample delta factor = 1/(N*128). Setters write targets and set a dirty flag S+0x240; at the next block boundary deltas = (target-current)*factor (deltas with delta^2 < 1e-15 snap to zero). After N blocks current := target. So every gain above ramps linearly in about 20 ms (plus up to 127 samples wait). The 16 values advance every sample.

#### A4.2 Tape buffer [H]
frames F = 2^(1 + floor(log2(sr))) (65536 @44.1k/48k, 131072 @96k = about 1.4 s); each frame holds 4 floats: [0] L, [1] R, [2] tape speed at write time (speed incl. flutter), [3] dust-lane state (not read). Reads use linear interpolation between two frames. A write at index w+1 happens after the reads of the same sample, so a read at integer delay n returns the frame written n+1 steps earlier (total delay = n + frac + 1 samples).

#### A4.3 Delay time (tape position model) [M]
D_samples = tL * (60 ms * sr) (S+0x350 = 0.001*60*sr). tL (S+0x400) relaxes at 0.5 per second (S+0x2c0 = 0.5/sr per sample) toward
  target = 1/v_nom + 33.333 * (1 - v_speedflut / max(v_read, 1e-4))
where v_speedflut = v_cur (+ flutter noise, zero in the shipped state, A6) and v_read = the speed value stored in the frame at the read position (interpolated). 33.333 = 2000/60 (S+0x360). Steady state: tL = 1/v_nom, so delay = 1/f. During a speed change the stored speed differs from the live speed and shifts the delay (first order approximation of d(delay)/dt = 1 - v_now/v_then of a moving tape). Head B (tR, S+0x404) is computed identically but its gain c0/c1 = 0, so it is inaudible. Same 1-pole structure for v_cur (A2.2).

#### A4.4 Per-sample signal flow [H structure, M details]
```
inputs xL, xR
xHP  = x - LP(x, 2*pi*20.60/sr)                      // input DC/rumble high-pass, 1-pole Euler, S+0x270
echo = b0*tape_read_L(D), likewise R (head A only)
// playback loss (tape head bandwidth follows speed)
gl   = min(1, v_cur * S+0x3ec)                        // S+0x3ec = 1-pole (4.59 Hz) smoothed dust-lane constant = 2*pi*6272/sr -> fc ~ 6272*v_cur Hz
echoLP = LP1(echo, gl)                                // Euler one-pole
m    = (1-c2)*echoLP + c2*echo                        // freeze bypasses the loss filter
// FEEDBACK/RECORD PATH
u    = a0*xHP + a2*echoLP                             // note: echoLP (not m)
y    = c3 * Table(u)  (A5)                            // tape saturation, scaled by 2.5119
// y is stored (S+0x420/0x424) and used one sample later:
r    = HP(HP(y, w*196 Hz), w*98 Hz)                   // two 1-pole high-passes: coeff S+0x280 = 2*pi*196/sr, S+0x290 = 2*pi*98/sr
rec  = 2-pole LP(r)  (Euler SVF, g = min(1.0275, w*9397), damping k = 0.92, output = 2nd integrator)
write = (1-c2)*rec + c2*echo                          // tape input
// OUTPUT BUS (wet)
sh   = m + b2*(m - LP(m, S+0x288))                    // HF shelf: gain Tb above corner 1
wet  = a3*(sh + b3*LP(sh, S+0x298)) + a1*xHP          // LF shelf: gain Ta below corner 2; a3 = 1
v    = d0*d2*wet ; then limiter (A4.6)
out  = d1*x + limiter_gain*v
```
Update order: state updates are written back each sample; the saturator output is delayed one sample. Loop delay = tape delay + 1 sample + filter lag. The second 4-lane filter is the vector filter `s1' = s1 + g*(x - s2 - k*s1); s2' = s2 + g*s1'` (lanes 0,1 = audio: no absolute-value term, mask vector 1619b8fb0 = {all ones, all ones, 0, 0}; lanes 2,3 = flutter/dust smoothers, A6).
Pre-write filter summary (loop): HP 196 Hz (1-pole), HP 98 Hz (1-pole), LP about 7 kHz class (2-pole, g=1.0275 is a clamp at sr < 57.5 kHz so the corner moves with sr only above that), playback LP 6.27 kHz*v_cur (1-pole). With v_cur = 0.25 the playback LP is about 1.6 kHz.
Dry/wet: out = d1*in + g_lim * d0 * (echo bus + a1*in_HP); at D/W 0.5: 1 x in + 0.75*(echo bus + 1 x in_HP). [H]

#### A4.5 Levels (consequence of the constants) [M]
Saturator drive when ON: u = 55.64*x (a0) for the input path; small-signal input->tape gain = 55.64*0.022417*2.5119 = 3.13 (+9.9 dB), then the tape holds up to +/-2.2 at full-scale input (curve in A5). The wet bus then scales by d0 and a limiter keeps |wet| below 0.99991. The effect is therefore hot: a -12 dBFS input gives a wet echo near 0.86*d0.

#### A4.6 Output limiter [H]
Wet value v (after d0*d2) is multiplied by gain g (S+0x480). pk = max(|g*vL|, |g*vR|).
- if pk <= 0.69994 (S+0x478 = 0.7*ceiling): g = min(1, g*rel) where rel = S+0x47c;
- else: if pk > 0.99991 (S+0x474 = ceiling, T(1199.992)): g = max(1e-6, g * ceiling/pk) and the wet value is re-scaled; in both of these cases the hold counter S+0x454 := S+0x458 and rel := 1.
- every block (128 samples): if S+0x454 == 0 then rel := 1 + 1/sr (S+0x45c) ; then S+0x454--.
Hold = int(0.1 s * sr/128 + 0.5) blocks (T(1000.684)=0.1 s; FUN_140dfb0e0(S,0)); release = x e^(1 per second) (about +8.7 dB/s). Instant attack (per-sample, no lookahead). Reset: g = 1, rel = 1. [H]

#### A4.7 Reset / start [H]
FUN_140dfa5b0: clears all filter states S+0x3b0..3fc and S+0x420..42c, S+0x400 = S+0x404 = 1/v_nom (S+0x330), S+0x408 = S+0x418 (speed starts at nominal, no glide), refills the touched tape frames with {0,0,v_nom,0}, limiter g = 1. On a cold start S+0x3ec = 0 so the playback LP opens over about 100 ms.

### A5. Tape saturation table (class RE201, table @143ff4330) [H]
256 doubles (monotone non-decreasing, NOT odd-symmetric, range -0.99727 .. 0.98974), a measured/magnetisation-style S-curve. The builder FUN_140f32ab0(obj, 1, 0.581, 1.0, 0, 1) computes the working point t0 = 0.581*256 = 148.736 (index units) and y0 = table(148.736) = 0.000276. Table object fields: +0xc = 149 (int), +0x10 = -0.264 (frac), +0x20 = float pairs {tbl[i]-y0, tbl[i+1]-tbl[i]}. The audio uses:
  u' = clamp(u + (-0.264), -149, +106);  i = trunc(u' + 149);  y = c3 * ((u' - (i-149)) * slope[i] + (tbl[i]-y0))
i.e. y(u) = c3 * (L(148.736 + u) - L(148.736)), L = piecewise-linear table, u in table steps, c3 = 2.5119. Max slope 0.022417 per step at the centre; slope falls to 0.0073 at |u|=50, 0.0009 at u=-100.
Static curve with a0 = 55.64 (x = input amplitude): x=0.001 -> 0.0031; 0.01 -> 0.0313; 0.1 -> 0.312; 0.3 -> 0.909; 0.5 -> 1.422; 1.0 -> 2.201 (negative side: -0.1 -> -0.312, -0.5 -> -1.436, -1.0 -> -2.233). Mild odd-order saturation plus slight asymmetry. Table values (16 per row, index 0..255, 5 decimals):
```
-0.99727 -0.99727 -0.99725 -0.99720 -0.99713 -0.99703 -0.99691 -0.99677 -0.99660 -0.99641 -0.99619 -0.99595 -0.99569 -0.99540 -0.99508 -0.99475
-0.99439 -0.99400 -0.99360 -0.99316 -0.99271 -0.99223 -0.99172 -0.99119 -0.99064 -0.99006 -0.98946 -0.98884 -0.98819 -0.98752 -0.98680 -0.98605
-0.98525 -0.98442 -0.98356 -0.98268 -0.98180 -0.98092 -0.98006 -0.97921 -0.97839 -0.97759 -0.97681 -0.97604 -0.97526 -0.97448 -0.97368 -0.97285
-0.97198 -0.97108 -0.97015 -0.96918 -0.96818 -0.96717 -0.96616 -0.96516 -0.96419 -0.96325 -0.96236 -0.96153 -0.96076 -0.96006 -0.95942 -0.95883
-0.95828 -0.95776 -0.95725 -0.95671 -0.95614 -0.95550 -0.95477 -0.95392 -0.95294 -0.95181 -0.95050 -0.94901 -0.94733 -0.94545 -0.94338 -0.94110
-0.93862 -0.93595 -0.93310 -0.93006 -0.92684 -0.92344 -0.91986 -0.91611 -0.91216 -0.90801 -0.90366 -0.89907 -0.89424 -0.88913 -0.88372 -0.87799
-0.87191 -0.86544 -0.85857 -0.85127 -0.84351 -0.83527 -0.82655 -0.81731 -0.80757 -0.79730 -0.78651 -0.77520 -0.76338 -0.75105 -0.73824 -0.72495
-0.71121 -0.69702 -0.68241 -0.66740 -0.65200 -0.63623 -0.62011 -0.60365 -0.58686 -0.56975 -0.55234 -0.53464 -0.51664 -0.49836 -0.47979 -0.46095
-0.44184 -0.42246 -0.40282 -0.38293 -0.36279 -0.34240 -0.32179 -0.30095 -0.27990 -0.25865 -0.23723 -0.21563 -0.19387 -0.17198 -0.14997 -0.12785
-0.10564 -0.08335 -0.06101 -0.03863 -0.01622  0.00619  0.02861  0.05100  0.07335  0.09566  0.11790  0.14005  0.16211  0.18405  0.20586  0.22753
 0.24902  0.27033  0.29144  0.31233  0.33299  0.35338  0.37351  0.39336  0.41290  0.43214  0.45105  0.46962  0.48785  0.50573  0.52324  0.54040
 0.55718  0.57360  0.58963  0.60529  0.62057  0.63546  0.64997  0.66409  0.67782  0.69116  0.70411  0.71666  0.72881  0.74058  0.75195  0.76293
 0.77353  0.78375  0.79360  0.80308  0.81222  0.82102  0.82950  0.83766  0.84552  0.85309  0.86039  0.86741  0.87418  0.88068  0.88693  0.89292
 0.89866  0.90413  0.90934  0.91428  0.91894  0.92333  0.92744  0.93128  0.93487  0.93820  0.94130  0.94419  0.94688  0.94942  0.95181  0.95409
 0.95628  0.95839  0.96044  0.96243  0.96438  0.96626  0.96808  0.96983  0.97150  0.97309  0.97460  0.97604  0.97741  0.97871  0.97994  0.98109
 0.98217  0.98318  0.98412  0.98498  0.98577  0.98650  0.98714  0.98772  0.98823  0.98866  0.98902  0.98931  0.98952  0.98967  0.98974  0.98974
```
Saturator constants: K = 256*0.182/c3 = 18.548 (0.182 @143ff4bb0), c3 = T(0.5*318.9051 + 1120.274) = 2.5119 (the "drive" knob of the cell is fixed at 0.5, FUN_140dfaef0(S,0.5)). Saturation amount is NOT user controllable. [H]

### A6. Dormant features (wow/flutter, hiss, dropouts) [H that they exist, H that they are off]
The cell contains tape hiss, flutter and random-dropout generators, driven by 3 LFSR bits per sample (new bit = bit31 xor bit6 of the 32-bit register S+0x398, each mapped to +/-0.5). Their depth parameters are set only in the constructor and finally set to zero:
- hiss: FUN_140dfb2c0(S, p): amp = (T(p*378.1018+821.8982) - 0.01267652)*0.04492884; ctor sets 0.15 then 0 -> amp = 3.8e-9 (silent). Added to the recorded path as (1-c2)*n*amp.
- flutter: FUN_140dfbb30(S, p): kF = (T(p*680.1647+519.8353) - 0.0003868121)*1.0003868, lowpass coefficient min(1, 34.6478/kF * 2pi/sr); ctor sets 0.63 then 0 -> kF = 3.8e-9. The filtered noise is added to the speed value stored on tape and used in the delay formula.
- dropouts: FUN_140dfa9c0(S, p): p<=0 holds the dust level constant; ctor sets 0.5 then 0 (off). With p>0 a random square wave (min gap 0.0316*sr samples, geometric intervals) gates the playback LP coefficient to zero.
No setter reaches them afterwards (callers: ctor only). A Rust port can omit them. [H]

### A7. Constants (addresses)
| value | addr | use |
|---|---|---|
| 0.02 | 143ff3508 | smoothing time |
| 4.166667 / 16.66667 | 143ff4bd0 / 143ff4bd4 | SPEED rate range (Hz) |
| 0.06 | 143ff2b90 / 143ff4308 | rate -> tape speed, head spacing 60 ms |
| 0.3 / 1.0 | 143184b40 / 143172058 | ACCL p |
| 797.2627, 194.3627, 801.3687 | 143ff4bfc, 143ff4bdc, 143ff4c00 | ACCL pitch-table indices |
| 1000 | 1431720b0 | ACCL gain scale |
| 0.34 / -0.18 | 143ff418c / 143ff4c1c | slew limits scale |
| 1.4, 0.65, 0.91 | 143314358, ctor, derived | FBK scale |
| 3.0 | 143172078 | ON drive factor |
| 0.182 | 143ff4bb0 | K numerator |
| 398.6313, 1000.684 | 143ff4be8, 143ff4c0c | FILT index law |
| 0.7 | 143184b4c | FILT -> shelf |
| 2000, 60 | 14331437c, 14317c228 | tL correction 2000/60 |
| 0.0316 | 143ff4ba8 | dust gap |
| 20.60, 9397, 4.59, 8.18 Hz | 161dc23e8, 161dc3478, 161dc1fd8, 161dc2168 (table consts at index 1461, 1991, 1331, 1381) | input HP, record LP, dust smoother, peak follower |
| 196 / 98 Hz | S+0x280 / S+0x290 via FUN_140dfb8d0 (p=0.5: T(1656.882), T(1596.882)) | loop high-passes |
| 0.92 / 1.0 | S+0x2b0.. (ctor 0x3f6b851e / 0x3f800000) | filter damping |
| 0.99991 | 161dc1bb8 | limiter ceiling |
| 262142 / 65536 | n/a | buffer sizes (65536 frames of 16 bytes at 44.1k) |

### A8. Confidence summary (Tape Delay)
- High: names, defaults, button/knob routing, SPEED law and range, FBK/FILT/D-W/ON/FRZ/group formulas, limiter, saturation table and curve, filter list, smoothing time, dead/dormant features.
- Medium: exact meaning of the tape-position relaxation (A4.3), ACCL physical interpretation and the very long time with ACCL off, level estimates.
- Low: tempo behaviour (see A2.1), group-knob manual wording.
- Not traced: host-side value display (generic), vft[6]/[8]/[9]/[10]/[11]/[14]/[18] (generic), SyncHelper quantised (note-table) mode internals beyond the 16-entry table, the 40-bit/FUN_140f31590 index finder.

---------------------------------------------------------------------------------------------------
## PART B. RAMP DELAY (id 35)
---------------------------------------------------------------------------------------------------

### B0. Entry points (vftable NI::FX4::RampDelay, 0x143ff3ed8)
| vft | addr | role |
|---|---|---|
| [0] | 140dec910 | dtor (frees S) |
| [1] | 140dec970 | start: sets 12 "staged parameter changed" flags to 1.0 then FUN_140deca20(S) (applies everything once), flag obj+0x48 = 1 |
| [3] | 140df06f0 | setSampleRate(float): memset(S+4, 0, 0x2002cc); S[0] = sr (every coefficient is then rebuilt by the next start) |
| [4] | 140dedfb0 | effect id = 0x23 = 35 |
| [5] | 140dee700 | process: S+0x38 = ctx float @+0x28 (tempo, beats per second); u_target = round(0.125 / max(tempo, 0.01) * sr) -> S+0xd0; per sample: S+0x0c = in[0], S+0x6c = in[1], FUN_140dee7d0(S), out[0] = S+0x68, out[1] = S+0x70 |
| [7] | 140df06d0 | setGroupMode(byte) : S+0x10 = flag; FUN_140defeb0(S) |
| [9] | 140dee010 | steps: 7 for idx1 (RATE) and idx2 (DURATION), else 0 |
| [10] | 140dee030 | value text: idx1 from a runtime string list, idx2 from 7 strings at 1619c6f10 |
| [12]/[13] | 140dedfc0 / 140dee5f0 | names: 0 "RMPDLY" (long "RAMP DELAY"), 1 "RATE", 2 "DURATION", 3 "FILTER", 4 "D/W" |
| [15] | 140dedf50 | buttons: 0 "On", 1 "FB+", 2 "FRZ", 3 "RST", 4 "ON" |
| [16]/[17] | 140dee260 / 140dee0d0 | setParam / setButton (decoded below) |
StaticProperties: [1] defaults 140dec8d0, [2] factory 140dec850 (object 0x70, state 0x2002d0). All [H].

### B1. Parameters
Defaults: idx0 = 0; idx1 RATE = 0.505882 (129/255 -> step 3 = 3/16); idx2 DURATION = 0.690196 (176/255 -> step 4 = 4 bars); idx3 FILTER = 0.501961; idx4 D/W = 0.501961. [H]
UI order: knob1 FILTER idx3, knob2 DURATION idx2, knob3 RATE idx1, D/W idx4, group idx0. Matches the manual's FILTER / DURATION / RATE listing. [M]
Staging (setParam FUN_140dee260): idx0 S+0x40 -> S+0xe0; idx1 S+0x48 -> S+0xe4; idx2 S+0x30 -> S+0xc4; idx3 S+0x58 (then FUN_140df04d0); idx4 S+0x50 -> S+0x110. Buttons (FUN_140dee0d0): idx0 S+0x18 (FUN_140defcb0), idx1 S+0x60 (FB+), idx2 S+0x28 (FUN_140def8e0), idx4 S+0x20 (FUN_140defaa0), idx3 none.

#### B1.1 RATE (idx1) [H]
step = round(round(6*x)) clamped 0..6; mult = table @1619c6d68 = [32, 12, 8, 6, 4, 2, 1] (units of u = 1/32 note = 1/8 beat). Display strings: 4/4, 3/8, 1/4, 3/16, 1/8, 1/16, 1/32. Direction: x=0 -> 4/4, x=1 -> 1/32, exactly the manual's Min..Max (4/4 ... 1/32). Thresholds at x = 1/12, 3/12, ... 11/12.
Group mode: RATE comes from the group knob (idx0 value S+0xe0); the individual RATE knob is ignored (and vice versa in single mode).
On change: S+0xe8 = mult (target); if different from the previous target: ramp restarts: S+0xf0 = current multiplier S+0xec, S+0xf4 = mult - S+0xec, progress S+0xf8 = 0, ramp flag S+0xc0 |= 1.
Delay time D = multiplier_current * u samples; D = u*32 is one bar (u = 0.125/bps*sr samples; bps = tempo field, same unit assumption as Delay).

#### B1.2 DURATION (idx2) [H]
step = round(round(6*x)) clamped 0..6; durmult = table @1619c6d48 = [8, 16, 32, 64, 128, 256, 512] units of u: 1/4 bar, 2/4, 4/4 (1 bar), 2 bars, 4 bars, 8 bars, 16 bars (matches the manual). Stored as S+0xc8. Group mode: fixed x = 0.5 -> step 3 = 64 = 2 bars (manual: "predefined duration of 2 Bars").
Ramp advance: every control block progress += blocklen / (durmult * u) so the glide takes durmult*u samples (tempo-locked, sample-accurate); when progress >= 1 the ramp ends.
Effect of the ramp: the multiplier moves linearly from the old to the new value, so the read pointer speed during a glide is 1 - (mult_new - mult_old)/durmult, independent of tempo and sr. E.g. 4/4 -> 1/32 over durmult 8 gives 1 + 31/8 = 4.9x (pitch up), over 64 gives 1.48x; going the other way (1/32 -> 4/4) gives 1 - 31/durmult: durmult 32 is about 0.03 (nearly frozen), shorter durations give NEGATIVE speed (reversed playback). [H from code, derivation M]

#### B1.3 FILTER (idx3, FUN_140df04d0) [H]
x = S+0x58 (0.48 in group mode). p = 4x; i0 = round(p - 0.5) (clamped 0..4), frac = p - i0, i1 = min(i0+1, 4). Two note tables (MIDI-like numbers, knots at x = 0, .25, .5, .75, 1):
- LP note table @1619c6da0: [12, 83, 130, 130, 130]
- HP note table @1619c6d88: [12, 12, 12, 60, 130]
note = (1-frac)*T[i0] + frac*T[i1]; f = 8.17742 * 2^(note * 0.0833292) (0.0833292 @143ff291c, 8.17742 @143ff2934; the exponential is a cubic polynomial 1 + 0.693 f + 0.242 f^2 + 0.056 f^3 on the fraction times 2^int, error < 0.1%). LP cutoff -> S+0x17c, HP cutoff -> S+0x16c (each ramped linearly over 25 ms, B4.1).
| FILTER x | LP Hz | HP Hz |
|---|---|---|
| 0 | 16.4 | 16.4 |
| 0.125 | 127 | 16.4 |
| 0.25 | 988 | 16.4 |
| 0.375 | 3838 | 16.4 |
| 0.48 (group) | 12003 | 16.4 |
| 0.5 | 14915 | 16.4 |
| 0.625 | 14915 | 65.4 |
| 0.75 | 14915 | 261.6 |
| 0.875 | 14915 | 1975 |
| 1 | 14915 | 14915 |
Bipolar as in the manual (center passes the band, left closes the LP, right closes the HP). At the extremes the pass band collapses to nothing (note 12 = 16.4 Hz both). Cutoffs are clamped to [sr*4.069e-5 (1.79 Hz @44.1k), 0.470588*sr] before use. Filters are 1-pole bilinear: g = tan(pi*f/sr) approximated by t + t^3/3 + 2t^5/15, t = pi*f/sr; c = 1/(1+g). [H]

#### B1.4 D/W (idx4) [H]
p = S+0x50 (0.5 in group mode). wet law wetq = (2 - |p|) p; dryq = min(2(1-p), 1); dry gain base = dryq^2 (S+0x114).
Targets (25 ms ramps):
- dry gain (S+0x1a4): ON and not frozen: dryq^2; ON and frozen: 0 (S+0x10c = 0 multiplies it); OFF: 1.0
- wet gain (S+0x238): wetq; frozen: 1.0
Same shape as Delay's law, not a cos^2 law. [H]

### B2. Buttons
#### B2.1 ON (idx4 FUN_140defaa0, group idx0 FUN_140defcb0) [H]
ON_eff = group mode ? round(b0) (S+0x9c) : round(b4) (S+0xa0) -> S+0xa4. OFF: dry = 1 (B1.4) and the input gain is S+0x134*... = 0 (S+0x134 = ON_eff) so no new input; the delay line keeps feeding back (tail).
#### B2.2 FB+ (idx1, FUN_140dee0d0) [H]
State S+0x60 = b; effective S+0x12c = b in single mode, 0 in group mode (FB+ unavailable in group mode).
- feedback gain target (S+0x130): FB+ ? 0.9449 (@143ff3f90) : 0.52 (@143ff3f88); 1.0 when frozen.
- input gain target (S+0x148): FB+ off: 0.9; FB+ on: 0.7 - 0.2*q^2, q = max(0, rate_x - 0.4)*1.6667 (S+0x13c = 0.4, S+0x140 = 1.6666666 set in FUN_140deca20); rate_x = RATE knob (group: group knob). So FB+ also lowers the input level 0.7 -> 0.5 as RATE goes 0.4 -> 1 to compensate the stronger loop. Both the manual's "feedback to 90 %" and these numbers (0.52 -> 0.9449 loop gain) are consistent in direction.
Both ramp in 25 ms.
#### B2.3 FRZ (idx2, FUN_140def8e0) [H]
S+0xb0 = FRZ_eff = round(b) in single mode (0 in group mode); frozen_request S+0xb4 = FRZ_eff * ON_eff.
- Request set: counter S+0xbc = 0. Each sample the counter increments until it reaches round(D)-1 (one full delay period); only then the freeze latches: S+0xb8 = 1, S+0x124 = 1, S+0x108 = S+0x120 = 0, S+0x10c = 0.
- Latched: input gain target 0 (S+0x134 * S+0x120 * S+0x148), feedback gain target 1.0, wet 1.0, dry 0 (all 25 ms ramps). The band-pass filters stay in the loop (loop is filter + soft clipper only), so low or high FILTER settings decay a frozen loop; FILTER at center gives an endless freeze (manual consistent).
- Release (b=0 or ON off): immediate flag reset, 25 ms ramps back (input gain, feedback gain, wet/dry).
RATE keeps working while frozen (no gating in code), so a frozen loop can still glide.

### B3. Group mode (vft[7] FUN_140defeb0) [H]
S+0x10 = flag; S+0x88 = flag. In group mode the following are forced: D/W 0.5, FILTER 0.48 (LP about 12.0 kHz, HP 16 Hz), DURATION 0.5 (2 bars), FB+ off (feedback 0.52, input 0.9), FRZ off, ON from button 0, RATE from the group knob (round(6*x) mult table B1.1). Leaving group mode re-applies the stored single-mode knob values (it recomputes mult, durmult, filter ramps, D/W, FB+ and FRZ in one shot).

### B4. DSP structure

#### B4.1 Timing, control block, ramps [H]
- sr from S[0]. Control block length Nb = int(sr*0.0001133787 + 0.5) = 5 samples @44.1k (0.0001133787 = 5/44100 @143ff24c0), so the control rate is sr/Nb about 8820 Hz.
- Fast parameter ramps: six linear ramps, each progress += S+0x84 per block with S+0x84 = 40 / (sr/Nb) = 40*Nb/sr, i.e. 25 ms to reach 1. They are: input gain (S+0x1ec), feedback gain (S+0x1fc), HP cutoff (S+0x16c), LP cutoff (S+0x17c), dry gain (S+0x1a4), wet gain (S+0x238). Event flags in S+0x7c bit0..bit5 mark active ramps. The delay-time multiplier ramp is separate (B1.2, duration from DURATION).
- Tempo smoothing: u_target (S+0xd0) updated per process call; per sample u += (u_target - u) * (ln2 / max(1, 0.05*sr)) (0.693147 @143314190): one-pole with 50 ms half-life (S+0xd4). It changes delay length continuously, as with a tempo move on tape.
- Denormal guard: +1e-18 (143ff2628) added to filter/delay values.

#### B4.2 Delay lines [H]
Two independent float lines, 262144 samples each (mask 0x3ffff): L at S+0x298, R at S+0x100298 (note order: L line written with inL, R line with inR). Max delay = clamp(D, 0, 262142) samples: 4/4 needs tempo >= about 40.4 BPM @44.1k (less than that the clamp truncates; no wrap protection). Write index S+0x1e0.
Interpolation: Catmull-Rom 4-point Hermite on y[i-2..i+1] with the same form as in the Delay draft. Position = w - floor(D), frac = D - floor(D) (written as rint(D-0.5)); the write at the current index happens before the read. [H]

#### B4.3 Per-sample algorithm (FUN_140dee7d0) [H structure]
```
per sample (L shown; R identical with its own line and filter state, same coefficients):
  u = smooth(u_target)                                   // 50 ms half-life
  every Nb samples (control block): advance ramps (progress += 1/(Nb... see B1.2) and 25 ms ramps), recompute
        HP/LP coefficients from current cutoff Hz (g = tan approx), freeze latch counter
  D = mult_cur * u    (mult_cur = ramp_start + ramp_delta * progress)       // clamp 0..262142
  line[w] = inL * gin + fb_sat_prev * gfb            // gin = input gain ramp, gfb = feedback gain ramp; fb_sat_prev = soft-clipped filter output of the previous sample
  x   = hermite(line, D)
  hp  = c_hp*(x - x_prev) + a_hp*hp_prev             // 1-pole HP, c = 1/(1+g_hp), a = (1-g_hp)*c
  lp  = c_lp*g_lp*(hp + hp_prev) + a_lp*lp_prev      // 1-pole LP bilinear, c = 1/(1+g_lp), a = (1-g_lp)*c
  s   = clip(lp) = (1 - |z|/1024) * z,  z = clamp(lp, -512, +512)   // mild cubic soft clip, only matters above about 50
  out = wet_gain * s + dry_gain * inL
  fb_sat_prev = s
```
Notes: HP is applied first then LP on every pass of the loop. Both channels use identical settings (dual mono, no cross feedback, no stereo spread).
Feedback gain (when not frozen) 0.52 (FB+ off) or 0.9449 (FB+ on); input gain 0.9 or 0.7-0.2 q^2 (B2.2). Loop gain per pass in the passband = 0.52 or 0.9449 (times filter losses); frozen: 1.0.

#### B4.4 Saturation [H]
Only the safety soft-clip in B4.3: y = (1 - |z|/1024) z with z clamped to +/-512. Negligible below |z| = 1 (error 0.1%). No tape-like waveshaper in Ramp Delay.

#### B4.5 Wow/flutter, other modulation [H]
None. The only time modulation is the delay-time ramp (B1.2) and the 50 ms tempo smoothing.

### B5. Confidence summary (Ramp Delay)
- High: names, defaults, RATE / DURATION / FILTER tables and laws, D/W law, FB+ numbers (0.52 / 0.9449 / 0.9 / 0.7-0.2 q^2), FRZ latch and gains, group-mode forced values, delay lines, interpolation, filter types and coefficient formulas, ramp mechanics (25 ms control ramps, delay ramp progress per block = Nb/(durmult*u)).
- Medium: tempo unit (beats per second assumed from 0.125 = 1/32 note), pitch/reverse consequences of the ramp (derived), exact meaning of a few event flag bits.
- Not traced: runtime string builders for RATE/DURATION value text, vft[6]/[8]/[11]/[14]/[18] (generic), initial-state tail of FUN_140deca20 beyond what it shares with the per-sample function.

### C. Cross-checks vs the manual
- Tape: names match; FILT conflict (tilt on output, not HP in loop); FRZ matches in spirit (input closed, feedback unity) but the loop is raw tape (no filter, 0.8 wet); ACCL matches ("higher acceleration"); tempo sync not visible in the DSP class; group-knob semantics differ (SPEED vs "ACCL").
- Ramp: RATE and DURATION lists match exactly; FILTER bipolar matches; FB+ 90 % plausible (0.9449 loop gain); group = RATE with 2-bar duration matches.

### E. Needs decompile / open items
- Host routing: tempo/Master-Clock handling for Tape Delay SPEED (manual says synced; DSP class has no tempo input), RATE direction at the host, group-knob routing of idx0 vs idx1. Not in these classes.
- Tape Delay: SyncHelper internals for the quantised mode (140f31590, 140f32440 quantised branch, 140f311c0 table) only disassembled, never enabled by this class; value display (vft[9]/[10]).
- Ramp Delay: value-text string builders (runtime), exact semantics of event bits S+0x2002a4.. (linked-list of pending events at S+0x2002a4..0x2002cc, internal scheduler of the generated cell).


# Turntable FX (id 16) and Bouncer (id 37)

Source: bundle_turntable_bouncer.c (Ghidra), constants via pe.py. Static analysis only.
Both effects are machine-generated dataflow code (Reaktor-Core style): float "event latch" fields, ring buffers of 300000 (Turntable) / 131072 (Bouncer) samples per channel, one shared 4-point Hermite interpolator. The "0x9280ec / 0x2003ac = small integer + 0xffffffff" stores in the decompile are a call-trace/coverage stack, not DSP. Ignore them.

Conventions used below: `sr` = sample rate (state float at +0). `T` = host tempo in beats per second (block field param_2[5], stored at DSP+0x38 Turntable / +0x14 Bouncer). Proof: code computes `samples_per_beat = sr / T` (Turntable 0x140dfec10, Bouncer 0x140db78f0/0x140dbb550). Channel 0 = host buffer 0 (state +0xc in), channel 1 = host buffer 1 (+0x58 Turntable, +0x70 Bouncer).

---------------------------------------------------------------------------
### Shared pieces (both effects)

**Hermite interpolator** (inlined many times, e.g. Turntable 0x140e01680 near "0x125348", Bouncer 0x140db7a20). Read position p (float samples), `i = round(p - 0.5)`, `x = p - i`. Samples ym1=b[i-1], y0=b[i], y1=b[i+1], y2=b[i+2] (indices wrapped/clamped to ring). Verified on a ramp (returns x).
```
a = y0 - y1;  b = (y1 - ym1)*0.5;  c = a + b;  d = (y2 - y0)*0.5 + c + a;
out = ((x*d - (d + c))*x + b)*x + y0        // = standard 4-point Hermite / Catmull-Rom
```
Confidence high.

**Dry/wet law** (both, setParam idx 4): `wet_gain = d*(2-d)`, `dry_gain = 1 - d*d` (d = D/W knob, or engage*D/W). Turntable 0x140e011e0 path 0x15c and mix block in 0x140e01680; Bouncer 0x140db7500 idx 4 (`0x33c=(2-d)*d`, `0xe0=d*d`, dry = `d*d*(-1)+1` at 0xf8). Note: this is NOT the cos^2 law. Confidence high.

**Group-mode** flag: setGroup vft[7] (Turntable 0x140e056c0 -> +0x10 then 0x140e04ec0; Bouncer 0x140dbb890 -> +0x1c then 0x140dbad40).

**Param index order** (vft[12]): 0 = effect name, 1,2,3 = knobs, 4 = "D/W". Group knob = idx 0.

---------------------------------------------------------------------------
## TURNTABLE FX (class NI::FX4::TurntableFX)

vftable 0x140dfeb00 area; StaticProperties factory 0x140dfea60 (allocates 0x928190-byte DSP state); defaults 0x140dfeac0; setParam 0x140e011e0; setButton 0x140e01170; process 0x140e01560 (per sample calls 0x140e01680); init 0x140dfec10; reset(sr) 0x140e056e0 (memset, store sr).

#### 1. Parameters (setParam 0x140e011e0)
| idx | UI | short name (vft[12] 0x140e01120) | long name (0x140e01430) | default (0x140dfeac0) | law |
|---|---|---|---|---|---|
| 0 | Group knob | TTFX | TURNTABLE FX | 0.501961 (128/255) | acts as B.SPD in group mode (see 4) |
| 1 | knob 3 (right) | B.SPD | BREAK SPEED | 0.498039 (127/255) | brake / spin-up / rewind speed |
| 2 | knob 2 | R.SPD | ROCKING SPEED | 0.498039 | rocking rate, 7 steps |
| 3 | knob 1 (left) | AMNT | AMOUNT | 0.498039 | rocking depth |
| 4 | D/W | D/W | - | 1.0 | dry/wet law above |

Raw values stored: idx0 -> +0x40 (copy +0x100), idx1 -> +0x48 (copy +0x104), idx2 -> +0x64 (copy +0x2a4), idx3 -> +0x5c (copy +0x278), idx4 -> +0x50 (copy +0x158). Confidence high.

**B.SPD (idx 1; idx 0 in group)** let `x` = idx1 value (non-group) or idx0 value (group). Recomputed by both setParam paths and by 0x140e04ec0:
- `rew_accel a = x*x*0.0003 + 1e-6` (const 0x143ff4e68 = 0.0003, 0x14317938c = 1e-6) stored +0x108; `rew_release = 3*a` stored +0x394.
- `ramp_len N = round((1-x)^2 * 200000 + 5000)` samples (consts 0x143ff4e70 = 200000, 0x143ff34dc = 5000), stored +0x168. Sample-rate independent in code (no sr scaling seen). At x=0.498: N = 55400 samples; x=1: 5000; x=0: 205000.
High.

**R.SPD (idx 2)** `k = clamp(round(v*6), 0, 6)`; ratio = table[k] at 0x1619c92b0 = {0.5, 0.666667, 1.0, 1.333330, 2.0, 2.666670, 4.0}. Stored +0x2a8. Rock frequency `f_rock = ratio * T` Hz (+0x2ac = ratio * tempo field copy at +0xa0). Default 0.498 -> k=3 -> 1.3333. High.

**AMNT (idx 3)** `A = v*8000 + 3000` (0x143ff2d60 = 8000, 0x143ff31f0 = 3000) stored +0x27c. Glide: the live value +0x280 = A_target + remaining*step, remaining counted from 2000 (+0x284, init 2000 at p[0xa1]) with step +0x28c = 0.0005 -> 2000-sample linear glide. Peak read offset when rocking = `A / f_rock` samples (+0x2c8 = A / max(f_rock, 0.001)). Default 0.498 -> A = 6984. High (formula), medium (units reading).

#### 2. DSP structure
Per-sample (0x140e01680), stereo, two ring buffers per channel pair plus further rings; all 300000 floats:
- **R0 (input history)** ring at +0x3c8 (ch0) / +0x125348 (ch1), write index +0x170 (wraps at 299999). Always records input.
- **Brake buffer** ring +0x803048 / +0x5b9148, written at a counter that restarts from 0 each brake press (+0x314), read at `pos` (+0x300).
- **Rewind ring** +0x24a2c8 / +0x36f248 (2000-sample pre-roll: write index = input index - 2000, crossfade 4000 samples, ramp 0.00025).
- **Rock ring** +0x6de0c8 / +0x4941c8 (pre-roll 2000, crossfade 2000 samples, step 0.0005).
Interpolation: Hermite (above) on every read. High.

**Warm-up gate**: counter +0x9c counts samples; threshold +0xa4 = `round(10/T * sr) - 1` (10 beats). Audio effect state `armed` (+0x98) set when counter >= threshold. Matches the manual "start in off mode, then turn on to sample". Medium (role inferred, counter semantics read).
**Bar length** `M = round(4/T * sr)` (+0x16c) = 4 beats.

**Brake (BRK)** speed `s` goes 1 -> 0 linearly:
```
on press : s = 1.0; step = 1.0 / N (N from B.SPD at press); brake_counter = 0; pos = 0
per sample: if s > 0: s -= step   (s then floored at ~0)
            pos += s ; out = hermite(brake_buf, pos)       // reads what was recorded since press
            brake_buf[counter++] = processed input
```
(0x140e01680: `0xb8 = 0xb8 - 0x380`, `0x300 = 0xb8 + 0x308`). The pitch drop is linear in speed; the lag grows quadratically. When s reaches 0 the read position freezes (DC) and the DC blocker (below) silences it. High.
**Spin-up (BRK release)** speed `s` goes from its current value back to 1 linearly with `step = (1 - s)/N'` (N' from B.SPD at release; matches manual: wind-down and spin-up times separately settable). Read pointer is on the input ring R0 with a start offset chosen so the final lag is a whole number of bars:
```
R = round((s/2 + 0.5) * N')             // samples the read pointer advances during the ramp
off = (N' mod M) - (R mod M);  if off > 0: off -= M     // 0x140e04910 / 0x140e04360 / 0x140e01680
read_ptr = write_idx + off ; then each sample read_ptr += s_current (s rising to 1)
```
After the ramp the audio is delayed by an exact multiple of 4 beats (stays on the grid). Then a 200-sample fade (`0xd0 -= 0.005`, `0xd8` = 1->0) removes the effect-engaged state. High for the formulas, medium for the interpretation.

**Rewind (REW)** (state in +0xfc "v", speed in play-speed units, +0x108 accel):
```
press : v = max(current_speed, 0.001) (current_speed = brake s, or 1.0); read_pos(+0x1c0) = write_idx - 3 (+0x1bc)
        rewind gain ramp +0x110 = 1; brake and rock are cancelled
per sample while REW held:  v -= (v*0.0625 + 1) * a            // a = x^2*0.0003 + 1e-6
   -> v passes through 0 and tends to -16 (asymptote where v/16 = -1). Reverse speed saturates at -16x.
read_pos += v ; clamp to [-1.2e6, +1.2e6] range wrap (0x398 / 0x3a0 doubles = +/-1.2e6) then fold into the 300000 ring (+300000 when <= -0.01, clamp 299998)
output gain g = clamp(|v|*10 - 0.1, 0, 1)      // fades the audio around the turn-around, min |v|<0.01 -> 0
extra duck (fast reverse): d = clamp(|v|*0.125,0,1) if v<0; duck = (d>0.2) ? (d-0.2)*1.25*0.4 : 0; wet *= (1 - duck)   // max -4 dB-ish (0.6)
release: v += 3a each sample while v <= 0 (decelerate back to 0), 0x10c = clamp(-0.5*v, ..<=1) fade; when v > 0 returns to normal playback; a 4000-sample crossfade (step 0.00025) joins the rewind ring to live.
```
`a` (and so rewind time to reach 0 / reverse) depends on B.SPD as manual says ("acceleration of the rewind controlled by B.SPD"). x=0.5 gives a=7.6e-5/sample: v reaches -1 after about 26 k samples. High for constants, medium for exact behaviour on release.

**Rocking (RCK)**:
```
on press: phase = 0; counter(+0x240) = 0; rock_start = write index of rock ring (pre-roll -2000)
          rock gain ramp (+0x150) 0 -> 1, step 0.001 (1000 samples) (0x4f=1000, 0x52=0.001)
phase accumulator (double): inc = f_rock / sr  (0x3c0 = ratio*T*(1/sr)); latched into 0x258 at start and each cycle wrap
s = parabolic_sine(phase)  // p in [-0.5,0.5] after subtracting round(phase): s = p*(8 - 16*|p|), max 1 at p = 0.25
read_pos = rock_start + (A / f_rock) * s          // clamped to <= last recorded sample (+0x2d4)
out_rock = hermite(rock_ring, read_pos)
stops recording to the rock ring after 150000 samples (counter 149999 -> latch +0x248)
release: gain ramps 1 -> 0 over 1000 samples, with a 2000-sample ring crossfade (step 0.0005)
```
So the platter oscillates around the point where RCK was pressed, amplitude `A/f_rock` samples (peak speed deviation = 2*pi*A/sr, about 1x at default A). Parabolic-sine constants 0x143219bb8 = 8.0, 0x143183ec8 = 16.0. High (structure), medium (rock-end details).

**Output stage** (end of 0x140e01680), per channel:
```
w   = clamp(rock_gain + engaged,0,1) * D/W(+0x15c; forced 1 in group)     // engaged = brake active (+0xc0) + release fade +0xd8
w_s = smooth: w_s += (w - w_s) * (ln2 / max(sr*0.001, 1))   // coefficient param p[0x59] = 0.693147/(sr*1ms); +0x74 starts at 0.001 floor
wet = (processed - lp5(processed))                             // DC blocker, below
out = wet * (w_s*(2 - w_s)) + in * (1 - w_s*w_s)
```
**DC blocker**: one-pole highpass: `lp += (wet - lp) * c ; wet_out = wet - lp`, `c = min(31.41595/sr, 1)` (const 0x143ff4e6c = 31.41595 -> about 5 Hz). Confidence high.

#### 3. Buttons (setButton 0x140e01170; names vft[15] 0x140e010b0)
| idx | name | stores | handler | effect |
|---|---|---|---|---|
| 0 | ON (group) | +0x18 -> +0x7c | 0x140e04910 | group: acts as BRK |
| 1 | REW | +0x28 -> +0x84 | 0x140e03760 | rewind; forced off in group |
| 2 | RCK | +0x30 -> +0x88 | 0x140e03d30 | rock; forced off in group |
| 3 | RST | not handled in setButton | - | name only (no code seen) |
| 4 | BRK | +0x20 -> +0x80 | 0x140e04360 | brake |
BRK / REW / RCK are mutually exclusive: pressing one clears the other two's state (0x90 brake-on, 0xec rew-on, 0x128 rock-on). Brake-on = `group ? ON : BRK`. High.

#### 4. Group mode (flag +0x10 copied to +0x78, recompute 0x140e04ec0)
- idx 0 value drives B.SPD law (idx 1 is ignored while idx 0 is used, and vice versa).
- D/W forced 1.0 (+0x15c).
- R.SPD forced 1.0 (-> table index 6, 4.0; irrelevant, rocking forced off).
- AMNT forced 0.33 (A = 5640).
- REW and RCK buttons forced 0. Rewind logic skipped (`if (+0x78 <= 0)` blocks).
- ON button behaves as BRK.
Matches manual (ON = BRK, knob = B.SPD). High.

#### 5. Confidence summary
| item | level |
|---|---|
| param table, defaults, B.SPD / R.SPD / AMNT / D/W laws | high |
| ramp length N, rew accel a, REW dynamics (-16 limit, 0.0625), duck constants | high (constants), medium (semantics) |
| brake linear speed ramp, spin-up bar alignment trick | high / medium |
| rocking parabolic sine, A/f_rock excursion, 150000 limit | medium |
| warm-up gate (10 beats) | medium-low |
| tempo field meaning (beats per second) | medium (consistent in 3 places) |
| sample-rate scaling of N and A | low (no scaling seen; may be an artefact of the 44.1k reference design) |
| full state machine of crossfades and ring writes on button overlaps | not traced |

---------------------------------------------------------------------------
## BOUNCER (class NI::FX4::Bouncer)

vftable 0x140db5780 area; factory 0x140db56c0 (state 0x200528 bytes; reset memsets 0x200524, then 0x140da2840 sets a 512-sample fade counter); defaults 0x140db5740; setParam 0x140db7500; setButton 0x140db7440; process 0x140db78f0 (per sample 0x140db7a20); init 0x140db5890; per-block tempo 0x140dbb550; crossfade/bypass wrapper 0x140da29c0.

#### 1. Parameters
| idx | UI | short name (0x140db73f0) | default | law |
|---|---|---|---|---|
| 0 | Group knob | BOUNCER | 0.0 (StaticProps returns 0) | acts as SPEED in group |
| 1 | knob 3 (right) | SPEED | 0.498039 | repeat rate |
| 2 | knob 2 | FILTER | 1.0 | lowpass cutoff |
| 3 | knob 1 (left) | TRANSP (long TRANSPOSE) | 0.501961 | pitch ratio |
| 4 | D/W | D/W | 1.0 | law above |
Raw stores: idx0 -> +0x44, idx1 -> +0x4c, idx2 -> +0x64, idx3 -> +0x5c, idx4 -> +0x34. StaticProperties vft[0] 0x140db5730 returns true for idx 2 only (FILTER flagged, presumably "unipolar"). Defaults high.

**SPEED (idx1; idx0 in group)** (0x140dba780 / 0x140dbaa60, repeated inside 0x140db5890):
```
t = 2v - 1 ;  s = min(1 - |t|, 0.95)               // 0x1431793c4 = 0.95
u = (t <= 0) ? s*1.05263 - 1  :  1 - s*1.05263        // 0x143ff24e4 = 1.05263 ; => |u| = (|t|-0.05)/0.95, dead zone |t| < 0.05
m = 2 (default) or 4 when x2 on ; base = m * T          // 0x13c = m*T Hz
F = (u <= 0) ? base + |u| * (T/2 - base)               // linear from base down to T/2
             : base + u*u * (142 - base)                // quadratic up to 142 Hz (0x143ff24e8 = 142)
inc = clamp(F / sr, -1, 1)                              // 0x150 = 1/sr
```
Meaning: repeat frequency F in Hz. Centre = 2 repeats per beat (4 with x2); full left = 1 repeat per 2 beats; full right = 142 Hz buzz. High (formula), medium (interpretation).

**FILTER (idx 2)** (0x140db7500): in group forced v=1. `m = 92*v + 40` (consts 0x143ff293c = 92, 0x1431720a0 = 40), `n = m*0.0833292` (~ m/12), `fc = 8.17742 * 2^n` computed with polynomial exp2: `2^f ~ ((0.056 f + 0.242) f + 0.693) f + 1` times 2^int bit-trick (0x143ff24c4/24cc/24e0). Range: v=0 -> m=40 -> about 82.4 Hz; v=1 -> m=132 -> about 16.7 kHz (MIDI-note scale, 8.1774 Hz = note 0). Cutoff glides linearly over 7 ms (`0x310 = 1/(0.007*sr)`; `0x318 = old + (new-old)*ramp`). High.

**TRANSP (idx 3)** (0x140db7500): in group forced v = 0.5.
```
t = 2v - 1 ; s = min(1 - |t|, 0.99) ; w = (t <= 0) ? s*1.0101 - 1 : 1 - s*1.0101      // dead zone |t| < 0.01
semis = (w <= 0) ? -36*|w| : 36*w*w                                                     // down: linear to -36; up: quadratic to +36
ratio = clamp(2^(semis/12), 0.125, 12)                                                  // exp2 by same polynomial; clamp consts 0x143184b3c=0.125, 0x143174e74=12
```
Read speed multiplier for the repeat voices (varispeed: pitch and length both change). High (formula).

#### 2. DSP structure
- Capture rings: per channel 2 rings x 131072 floats (0x20000), offsets +0x388/+0x80388 (ch0) and +0x100388/+0x180388 (ch1). Ping-pong: one is recording a beat while the other is played back. Capture length: 1 beat = `sr/T` samples (+0x800e2).
- Control clock: a divider of `round(sr*0.0001133787)` samples (5 at 44.1 kHz; consts 0x143ff24c0) used for beat-position stepping; beat phase from host double (param_2[3] minus floor), `phase8 = floor(phase*8 ...)` = eighth-beat grid, and `floor(i/2)`, `floor(i/4)` for quarter/half-beat triggers.
- **Repeat engine**: phase accumulator `ph += inc` (+0x158). When `ph >= 1` it wraps and a new repeat starts: voice index toggles (+0x160 xor 1), the new voice's read position counter (+0x164 etc.) resets to 0, and its start offset = start of the captured snippet (+0x178 holds the transpose ratio used as read-step). Read position = `counter * ratio` (+0x17c). Voice crossfade is linear over 7 ms (`1/(0.007*sr)`, p[0x83]). Two voices x two rings x 2 channels = 8 Hermite reads per sample. Max voice age `round(sr*10)`. Medium.
- **Filter** (0x140db7a20 end): 2-pole Chamberlin state-variable lowpass, per channel:
```
f  = min(1.9, fc * (2*pi/sr))                       // 0x324 = 2pi/sr, 1.9 = 0x143ff2924
c  = ((f + 2)*(2 - f)*q) / (2*f*q + 2*(2 - f)),  q = 0.6   // 0x32c = 0.6  -> c = 0.6 at f=0, 0.094 at f=1.9
x  = 0.25 * (voice_prev + voice_now)                // input two-tap smoothing (gain 0.5)
band += f * (x - (c*band + low))
low  += f * band
out_wet = (low_new + low_old) * wet_gain            // average of two states
```
Medium (equations read, constants high).
- **Mix**: `out = out_wet * on_gain + in * dry_gain`, where `on_gain = on * d*(2-d)` and `dry_gain = 1 - on*d*d`, both ramped linearly over 7 ms (`0x344 = 1/(0.007*sr)`). `on` = engaged flag.
- 512-sample raised-cosine bypass crossfade in the wrapper (0x140da29c0): `g = (1 + cos(pi * c/512))*0.5`, `out = (1-g)*host_sample + g*dsp_sample`, c counting 512 -> 0; armed by reset (0x140da2840 sets 0x200). High.

#### 3. Buttons (setButton 0x140db7440; names vft[15] 0x140db7390)
| idx | name | stores | handler | effect |
|---|---|---|---|---|
| 0 | ON (group) | +0x24 -> 0xb0 | 0x140dba2a0 | group ON |
| 1 | x2 | +0x54 -> 0x134 | 0x140db9ac0 | m = 4 instead of 2 (centre speed 4T); forced 0 in group |
| 2 | AUT | +0x3c -> 0x104/0x108 (rounded) | inline | "auto resample every 2 beats"; forced 0 in group |
| 3 | RST | not handled | - | name only |
| 4 | ON | +0x2c -> 0xb4 | 0x140db9dc0 | on/off (single mode) |
ON: on = `group ? ON(idx0) : ON(idx4)`; turning on starts a capture at the next beat grid point and arms the repeat engine, turning off ramps the wet gain down in 7 ms. High for mapping, low for the exact start-quantisation (counter +0x98 compared to `+0xa4 = min(round(0.1*sr/5), quarter-beat in control ticks)`).
AUT behaviour (recapture every 2 beats) seen only as step-grid comparisons; not traced in detail.

#### 4. Group mode (flag +0x1c, recompute 0x140dbad40; copy in +0xac)
- idx 0 drives SPEED; idx 1 ignored in group.
- FILTER forced 1.0 (open), TRANSP forced 0.5 (no shift), D/W forced 1.0, x2 forced 0, AUT forced 0, ON = idx 0 button.
Matches manual ("works like the SPEED knob"). High.

#### 5. Confidence summary
| item | level |
|---|---|
| SPEED, FILTER, TRANSP, D/W laws and defaults | high |
| group-mode forced values | high |
| repeat-frequency interpretation (T, 2T/4T centre, 142 Hz) | medium |
| filter topology and q, 7 ms glides | medium |
| capture/ping-pong/voice scheduling and AUT 2-beat logic | low / not traced |
| sample-rate scaling of control divider | medium |

---------------------------------------------------------------------------
### Needs decompile
- Host block layout: what `param_2[3]` (double) and `param_2[5]` (T) are exactly. Confirm via a caller of vft[5] (not in bundle). I assumed beat position (fractional part = beat phase) and beats per second.
- 0x140da2a00 neighbourhood generic wrapper only if the Turntable also uses the 512-sample bypass fade (not seen in Turntable process 0x140e01560).
- Bouncer capture/trigger scheduler: the beat-grid event chain in 0x140db7a20 lines for 0x2003ac states 0x84..0x13c were not fully traced.


# Iceverb (id 18)

Class `NI::FX4::Iceverb`, wraps `NI::FXCORE::Iceverb`, StaticProperties `NI::FX4::Iceverb::StaticProperties`.
Names: [12] short names, vft[4] returns 0x12 (id 18). Source bundle: `gout/bundle_iceverb.c`; a few spots were checked in raw x86 (objdump of the exe bytes), because Ghidra mis-ordered some memory ops and dropped float register arguments (marked "asm-checked").

Confidence tags: H = read directly, M = inferred from code shape, L = guess.

### 0. Object layout (this = effect object, DSP = this+0x40)

| Item | Address | Notes |
|---|---|---|
| vft entries | [1] 0x140e27ff0 activate, [2] 0x140e28020 deactivate, [3] 0x140e28050 prepare(sr), [5] 0x140e28060 process, [7] 0x140e280e0 setGroupMode(bool), [12] 0x140e280f0 names, [13] 0x140e28140 names (std::string), [15] 0x140d95cb0 button names, [16] 0x140e28250 setParam, [17] 0x140e282e0 setButton, [10] 0x140da27e0 value text (round(v*100) clamped 0..100, "%d") | H |
| StaticProperties | [1] 0x140e283e0 defaults, [2] 0x140e28330 factory (allocs 0x210 bytes, calls DSP ctor 0x140e2c2a0) | H |
| Process call | `FUN_140e2c570(DSP, struct{float* ch0; float* ch1; int n})`, in place, stereo, any n | H |

DSP field map (offsets from DSP): +0x00 knob0 (group), +0x04 button0 (group ON), +0x08 SIZE knob, +0x0c COLOR knob, +0x10 ICING knob, +0x14 D/W knob, +0x18 FRZ button, +0x1c ON button (single), +0x20 control block = 128 samples, +0x24 block counter, +0x28 ON flag, +0x29 FROZEN, +0x2a FRZ requested, +0x2b freeze-pending, +0x2c/+0x30 freeze delay counter / reload (= int(sr*0.125)), +0x34 SIZE used, +0x38 COLOR used, +0x3c ICING used, +0x40 D/W used, +0x44 "pitch" = 39+77*COLOR, +0x48 min Hz = sr*4.069e-5, +0x4c max Hz = sr*0.470588, +0x50 = 2*pi/sr, +0x54 wet compensation gain, +0x58 sr, +0x5c ring size 0x4000, +0x60 mask 0x3fff, +0x64 max tap 16382.0f, +0x68 write index, +0x6c..0x7c filter coefs, +0x80..0x9c filter state, +0xa0..0xd0 seven delay buffers (float x 16384 each), +0xd8..0xf0 tap states, +0x100..0x11c current smoothed values, +0x120..0x13c per-sample slopes, +0x140..0x15c targets, +0x160 dirty, +0x161 ramping, +0x164 ramp blocks left, +0x168 ramp blocks total, +0x16c 1/(blocks*128), +0x170 status (unused for audio), +0x180 active, +0x181 prepared, +0x182 GROUP MODE flag.

### 1. Parameters

Index order (per brief): idx3 = knob 1, idx2 = knob 2, idx1 = knob 3, idx4 = D/W, idx0 = group knob. Names from 0x140e280f0: 0 "ICEVB" (long "ICEVERB"), 1 "SIZE", 2 "COLOR", 3 "ICING", 4 "D/W". UI order ICING, COLOR, SIZE matches the manual. (H)

| idx | UI | Name | Default (StaticProps[1]) | Setter | Knob law |
|---|---|---|---|---|---|
| 3 | knob 1 | ICING | 0.498039 (127/255) @0x143ff2288 | 0x140e2d5b0 | see 2.3 |
| 2 | knob 2 | COLOR | 0.752941 (192/255) @0x15fed5e98 | 0x140e2d590 -> 0x140e2d0e0 | see 2.2 |
| 1 | knob 3 | SIZE | 0.498039 @0x143ff2288 | 0x140e2d510 | see 2.1 |
| 4 | D/W | D/W | 0.501961 (128/255) @0x143ff2298 | 0x140e2d5d0 / 0x140e2d1b0 | see 2.4 |
| 0 | group | group knob | 0.501961 @0x143ff2298 | 0x140e2d5f0 | see 4 |

All knob values arrive 0..1 and are used linearly (no extra taper at setParam level). All laws below are H unless noted. Value text (vft[10]) = round(v*100) %.

#### 1.1 SIZE (s = idx1 value) - 0x140e2d510
```
Lms   = 0.1 + 0.9*s                      (units: "ms per tap unit"; target[7] = Lms * sr * 0.001  = samples per unit)   @0x143184b50(0.9) 0x1431793ac(0.1) 0x14317202c(0.001)
Gunit = 12 + 98*s*(2-s)                   (target[6])  @0x143219bd8(98) 0x143174e74(12)
```
Both go through the 25 ms ramp (section 2.7). Resulting tap delays (ms, sr independent):
s=0: 2.7, 0.8, 7.8, 2.7, 1.3, 2.9, G 1.2 ; s=0.498: 14.8, 4.4, 42.8, 14.8, 7.1, 15.9, G 46.8 ; s=1: 27, 8, 78, 27, 13, 29, G 110.

#### 1.2 COLOR (c = idx2 value) - 0x140e2d590 / 0x140e2d0e0
```
pitch  = 39 + 77*c                         (+0x44)   @0x15fed6ad0(39) 0x15fed6ad4(77)
key    = 385*c + 1576.8816                 @0x15fed6ad8(385) 0x15fed6adc(1576.8816)  (= 5*pitch + 1381.8816, @0x1433141b4)
i = int(key); table T at 0x161dbf640, 8 bytes/entry {base,slope}; 2400 entries (i<0 -> 0, i>=2400 -> T[2400]=2^20)
Hz = T[i].base + (key-i) * T[i].slope
T[k].base = 2^(k/60 - 20)                  (built at startup by init fn 0x1404de380: base=2.0 @0x143179410, k*(1/60) @0x1431793d8, minus 20.0 @0x143212070, pow(); slope = base[k+1]-base[k]; T[0]=2^-20)
Hz = clamp(Hz, sr*4.069e-5, sr*0.470588)   (+0x48,+0x4c)
target[3] = Hz * 2*pi/sr                   (omega)
```
=> exponential sweep 77.78 Hz (c=0) .. 6645 Hz (c=1), 6.4167 octaves, 60 steps/octave with linear interpolation. Default c=0.7529 -> ~2214 Hz. (H; table formula read from init code.)

#### 1.3 ICING (k = idx3 value) - 0x140e2d5b0 / 0x140e2d490 (identical logic)
```
target[4] = 0.9 - 0.8*k                    @0x143184b50 0x1431d3950(0.8)     -> filter "alpha scale" = 1/(2Q): Q = 0.556 (k=0) .. 5.0 (k=1)
target[5] (loop feedback) = (frozen or freeze-pending) ? 0.99 @0x143174388
                          : 0.2 + 0.66*k*(2-k)        @0x14317203c(0.2) 0x14321ad14(0.66)     -> 0.2 .. 0.86
then recompute D/W gains (2.4) because wet compensation depends on k^2
```
So ICING controls BOTH the resonance of the pre-filter and the reverb decay (feedback). The filter is outside the loop, as the manual says, but decay is not independent of ICING.

#### 1.4 D/W (d = idx4 value) - 0x140e2d5d0 / 0x140e2d1b0 (same logic, 1b0 is the shared helper)
```
t     = k*k                               (k = ICING used, +0x3c)
extra = t > 0.8 ? (t-0.8)^2 * 16.5 : 0   @0x15fed6ac4(16.5)
base  = 1.333 + extra                     @0x143ff277c(1.333)
if !FROZEN:  g = lerp(G[i], G[i+1], pitch - i) with i = round_nearest(pitch - 0.5);  comp(+0x54) = g * base      (G = float table 0x161a20d30, below)
else keep previous comp
wet = min(1, 2*d) * comp
dry = min(1, 2*(1-d))            if !FROZEN
dry = 0                          if FROZEN
if (!ON or GROUP) dry = 1        (overrides the two lines above)
```
Table G (0x161a20d30, float index = pitch units; values at idx 36..121; static in file): idx36 .4938, 37 .5003, 38 .5071, 39 .5143, 40 .5219, 41 .5299, 42 .5382, 43 .547, 44 .5561, 45 .5657, 46 .5756, 47 .5859, 48 .5967, 49 .6078, 50 .6193, 51 .6313, 52 .6436, 53 .6564, 54 .6696, 55 .6832, 56 .6972, 57 .7116, 58 .7264, 59 .7417, 60 .7573, 61 .7734, 62 .7899, 63 .8069, 64 .8242, 65 .842, 66 .8602, 67 .8789, 68 .8979, 69 .9174, 70 .9374, 71 .9578, 72 .9786, 73 .9998, 74..85 ~.9997 -> .9991, 86..89 .9999, 90..105 1.0, 106 .9868, 107 .9744, 108 .9629, 109 .9521, 110 .9422, 111 .933, 112 .9246, 113 .91, 114 .90, 115 .89, 116 .88, 117 .87, 118 .86, 119 .85, 120 .84, 121 .83. (idx 0..35 start 0.346, +~0.004/step; not needed because pitch>=39.) Purpose: level compensation of the band-pass vs colour (low colour = quieter filter = boosted? no: values <1 at low pitch, so wet is attenuated there). (M for purpose, H for numbers.)
Targets: target[0]=dry, target[1]=wet.

### 2. DSP structure

#### 2.1 Signal flow (per sample, mono-summed input) - asm-checked
```
in   = (ch0 + ch1) * cur[2]                 cur[2] = input gain (0.5099949 when open, 0 when closed)   @0x15fed6abc
x    = bandpass2( in )                      two identical RBJ band-pass biquads in series (2.5), unity peak gain, "+1e-24" denormal guard (@0x15fed6ab0) per stage
reverb network (2.6): 6 allpasses + 1 plain delay with feedback  -> taps u4 and Gtap
ch0_out = cur[1]*u4          + cur[0]*ch0
ch1_out = cur[1]*Gtap*1.2    + cur[0]*ch1     (1.2 @0x14321ad38)
```
(ch0 = first buffer in the process struct, ch1 = second; presumably L and R. Mono wet source, decorrelated by using two different taps.)

#### 2.2 Control rate / smoothing - asm-checked, H
- Control block = 128 samples. Every 128th sample: if dirty flag (+0x160) set: for the 8 smoothed values i=0..7 compute `slope[i] = (target[i]-cur[i]) * 1/(blocks*128)`, `blocks = max(1, int(sr*0.025/128 + 0.5))` (about 25 ms, quantised to 128-sample blocks; 9 blocks = 26 ms at 44.1k); if slope^2 < 1e-15 (@0x143ff2260 double) -> slope=0 and cur=target immediately. If anything is still moving, countdown = blocks. Otherwise (not dirty) countdown-- and at 0 snap cur[0..7]=target[0..7], slopes=0.
- Every sample: `cur[i] += slope[i]` for all 8.
- Smoothed values: cur[0] dry gain, cur[1] wet gain, cur[2] input gain, cur[3] filter omega, cur[4] filter alpha scale, cur[5] loop feedback, cur[6] G-line unit (12..110), cur[7] sample-per-unit L (0.1..1 ms in samples).
- Filter coefficients are recomputed per sample only while ramping AND slope[3] or slope[4] != 0 (so a final tiny step is never re-applied; negligible). Delay times follow cur[6], cur[7] per sample, integer-rounded taps (no interpolation) => SIZE sweeps give zipper/pitch artefacts; manual mentions pitch effects with SIZE in FRZ.

#### 2.3 Band-pass pre-filter (coefficients at +0x6c..0x7c)
```
omega = cur[3]; s = sin(omega) via Taylor to x^11 (consts @0x15fed6ab4 2.7525e-6, 0x143ff223c 2.39e-8, 0x143ff2254 1.98409e-4, 0x143ff225c 8.3333e-3, 0x143ff2274 0.166667)
alpha = s * cur[4]
cos2  = 2cos(omega) by polynomial (0x143ff3cc0..3cd0)
r  = 1/(1+alpha)
b0 = alpha*r ; b2 = -b0 ; a1' = cos2*r ; a2' = (alpha-1)*r
y[n] = b0*x[n] + b2*x[n-2] + a1'*y[n-1] + a2'*y[n-2]
```
Two of these in cascade (y of stage 1 -> x of stage 2), same coefficients. State: stage1 x1/x2,y1/y2 at +0x80..0x94, stage2 at +0x88.. +0x9c. (H.) Q = 1/(2*cur[4]) = 0.556..5; no self-oscillation is created by this section itself (poles stay inside the unit circle); the "self-oscillating" colour comes from Q 5 x 2 stages feeding the reverb.

#### 2.4 Reverb network (all allpass coefficient k=0.5; 7 ring buffers of 16384 floats, index mask 0x3fff, tap clamp 0..16382, tap = round_to_nearest_even(units*cur[7]) read AFTER the write at w)
Allpass section: `a = 0.5*u + s ; buf[w] = u - 0.5*a ; s_next = buf[w - D]` (so each section is (0.5 + z^-D)/(1+0.5 z^-D)); a 1e-24 guard is added at each sum. Chain, with D in "units" (multiply by cur[7] samples; so ms = unit*(0.1+0.9*SIZE)):
```
x0  = filtered input
a0  = 0.5*x0 + s0 ;  bufA[w] = x0 - 0.5*a0 ;  s0 <= bufA[w-27u]
u1  = 0.5*a0 + s1 ;  bufB[w] = a0 - 0.5*u1 ;  s1 <= bufB[w-8u]
b   = u1 + cur[5]*Gtap_prev                         (feedback injected here)
a2  = 0.5*b  + s2 ;  bufC[w] = b  - 0.5*a2 ;  s2 <= bufC[w-78u]
u3  = 0.5*a2 + s3 ;  bufD[w] = a2 - 0.5*u3 ;  s3 <= bufD[w-27u]     (yes 27 again, read from asm)
u4  = 0.5*u3 + s4 ;  bufE[w] = u3 - 0.5*u4 ;  s4 <= bufE[w-13u]
u5  = 0.5*u4 + s5 ;  bufF[w] = u4 - 0.5*u5 ;  s5 <= bufF[w-29u]
bufG[w] = u5 ;       Gtap = bufG[w - cur[6]*cur[7]]      (pure delay 1.2..110 ms)
```
Constants: 27 @0x15fed6ac8, 8 @0x143184be0, 78 @0x143219bcc, 13 @0x15fed6ac0, 29 @0x15fed6acc, 0.5 @0x143172040. Loop = sections C,D,E,F + G + feedback; sections A,B are before the loop. Loop gain cur[5] = 0.2..0.86 normally, 0.99 frozen. No damping filter or modulation inside the loop. Max delay 16382 samples (371 ms at 44.1k; G clipped above ~192 kHz only). (H for structure, M for exact +1 sample latency of each tap.)

#### 2.5 Freeze - asm-checked
- FRZ (button idx2) only in single mode. `FUN_140e2cf70` (state refresher, called on ON/FRZ/mode changes):
  - ON && FRZ: reload counter +0x2c = int(sr*0.125), pending flag +0x2b=1, input gain target stays 0.51 (input open for 125 ms).
  - otherwise: FROZEN=0, pending=0; input target = 0.51 if ON else 0.
  - feedback target (via 0x140e2d490 maths): 0.99 if FROZEN or pending, else 0.2+0.66*k*(2-k).
- Per sample while pending: counter--; at 0 -> FROZEN=1, pending=0, dry target = 0 (single, ON) , wet target = min(1,2d)*comp, input gain target = 0 (single mode; 0.51 in group - unreachable since FRZ is cleared in group). Ramp 25 ms.
- Result: after ~125 ms the input is closed, dry muted (wet-only), loop feedback 0.99 (very long decay, not infinite). SIZE stays live (delay taps keep moving => pitch effects).
- Turning FRZ off: FROZEN=0, input reopens, feedback and dry restored through the 25 ms ramp.
- OFF (ON=0): input gain target 0, dry forced 1, reverb tail keeps ringing and is still added with wet gain.

### 3. Buttons (vft[15] 0x140d95cb0 names, setButton 0x140e282e0)
| idx | name | action |
|---|---|---|
| 0 | "ON" | group-mode ON (-> +0x28 only when GROUP) via 0x140e2d0c0 |
| 1 | "" | none |
| 2 | "FRZ" | single-mode freeze request (+0x2a) via 0x140e2d080 (ignored in group) |
| 3 | "RST" | name only; setButton has no case for 3 (no effect) (H) |
| 4 | "ON" | single-mode ON (+0x28) via 0x140e2d0a0 (ignored in group) |
Manual lists only FRZ for Iceverb; ON is the usual FX unit ON button. vft[14] 0x140da27c0 returns 2 only for index 3 (button type/kind; not traced).

### 4. Group mode (vft[7] 0x140e2d2d0 with flag=1; flag is DSP+0x182)
Forced: SIZE=0.6 (+0x34=0.6f, target[6]=94.32, target[7]=0.00064*sr), ICING=0.96 (via 2d490), FRZ cleared, ON from button idx0. idx0 drives:
- COLOR := group knob value v (0x140e2d0e0 with xmm1=v; asm-checked, Ghidra dropped the argument)
- D/W := min(0.5, 10*v) (v>=0.05 gives dry 1, wet full; v=0 fully dry)
- dry forced 1 (rule in 1.4).
NOTE conflict: the manual says the group knob "works like the SIZE knob"; the code says it works as COLOR (SIZE fixed 0.6) plus a fast wet fade-in over the first 5% of travel. Code evidence is direct (H). Single-mode setters for idx1..4 only store the raw value while GROUP is on.
Leaving group mode (flag=0) reapplies FRZ, ON (idx4), SIZE, COLOR, ICING, D/W from the stored raw values.

### 5. Pseudo-code (Rust-oriented)
```
struct Iceverb { sr, tgt:[f32;8], cur:[f32;8], slope:[f32;8], blocks, blocks_left, dirty, counter(128), bufs:[Vec<f32>;7](16384), w, flt:[st;2], tap_state:[f32;6], gtap_prev, ... }

fn set_size(s):  tgt[6]=12+98*s*(2-s); tgt[7]=(0.1+0.9*s)*sr*0.001; dirty
fn set_color(c): hz=2^((1576.8816+385c)/60-20)  // table interp ~ exact exp; clamp [sr*4.069e-5, 0.470588*sr]
                 tgt[3]=hz*2pi/sr; pitch=39+77c; recompute_dw()
fn set_icing(k): tgt[4]=0.9-0.8k; tgt[5]= if frozen||pending {0.99} else {0.2+0.66k(2-k)}; recompute_dw()
fn recompute_dw(): comp = G(pitch) * (1.333 + extra(k)) (unless frozen);
                 tgt[1]=min(1,2d)*comp; tgt[0]= if frozen {0} else {min(1,2(1-d))}; if !on||group {tgt[0]=1}
fn process(l,r,n): for each sample:
   if ++counter>=128 { counter=0; control_tick() }          // slopes / snaps as in 2.2
   cur += slope (8 values)
   if freeze_pending { if --cnt==0 {frozen=true; pending=false; tgt[0]= (!on||group)?1:0; tgt[1]=min(1,2d)*comp; tgt[2]= (on&&group)?0.51:0; dirty} }
   if ramping && (slope[3]!=0||slope[4]!=0) { recompute bandpass coeffs from cur[3],cur[4] }
   x = (l+r)*cur[2]; y = bp(bp(x));  chain as 2.4 with L=cur[7], G=cur[6]*cur[7]
   l_out = cur[1]*u4 + cur[0]*l;  r_out = cur[1]*1.2*gtap + cur[0]*r
```
Expected defaults at start: all state zero; activate() sets cur[0]=tgt[0] and active flag; deactivate() clears buffers/filter/taps and sets counter=128.

### 6. Code-origin observation
All Iceverb code lies in 0x140e27f00..0x140e2f000 (normal .text, same compiler style as the other FX4 classes: scalar SSE float code, no Intel IPP calls, no calls into IPPCODE 0x14305a000..0x143159000, no zplane/iZotope markers). Only CRT calls: allocator thunk 0x142a0eb50 (new/malloc), memset, pow @0x142a16c42 (used in the table init 0x1404de380, shared with other effects: ~150 other sites reference the same table 0x161dbf640). Its literal constants split in two places: common values (0.5, 1, 2, 0.8, 0.9...) come from the usual pools (0x1431xxxxx, 0x143ff....) but effect-specific constants (27, 13, 29, 39, 77, 385, 1576.88, 0.51, 1e-24, 2.7525e-6, 16.5, 6.4e-4) and the strings "ICEVERB"/"ICING" and the default 0.752941 live at 0x15fed5e88..0x15fed6ae0, near the end of the huge .rdata. That points to a separate translation unit/COMDAT group laid out late by the linker (a later-added effect, same in-house generator and style), not to a third-party library. (M)

### 7. Open items / Needs decompile
- vft[6] 0x1404ea000, [8]/[18] 0x1404ecba0, [9] 0x1404ec700, [14] 0x140da27c0 semantics (generic FX4 base, not traced).
- Whether the FX4 host applies any extra wet/dry or limiter around Iceverb (this unit does its own dry/wet via idx4).
- ch0/ch1 = L/R mapping (assumed ch0 = left).
- Exact +1-sample latency of tap reads (read after write, state used next sample) - M.
- Group-knob vs manual SIZE discrepancy (see 4) needs a listening test on a real Traktor.


# Group mode and dry/wet (partial)

- Each effect's own Group-mode rule (what the index 0 amount knob drives, and which values are forced) is in that effect's section. All of these were read from code (high confidence).
- Each effect's D/W law is in its section. Most compute wet = d(2-d) with a squared dry term rather than the base class cos^2 law (sub_140e2e730).
- Not traced (stopped at the coordinator's scope cut): how the FX unit chains the three effects of a group, and whether the unit applies its own D/W around the chain. The chain code is in FXSlot / MixerDeck (RTTI `bind_t<...FXSlot...eFX4EffectTypeID>`, MixerDeck.cpp sub_140598ac0). Until it is traced, MECHANICS.md keeps its estimate: the chain runs in series 1 > 2 > 3, and the unit D/W uses the dry/wet law. Superseded by "FX unit host" below: the chain is serial and in place, and the unit D/W is linear.

# FX unit host: Group/Single chain, unit D/W, knob direction (2026-11-15 evening pass)

Method as above (read-only copy of the saved Ghidra project, headless, `-readOnly -noanalysis`; RTTI chased in the PE with a script). Host classes found by RTTI: `FXUnit` (ctor `FXUnit(FXUnitTypes::Type)`, `FXUnit::setEffectButton(uint,uint,int)`), `FXSlot` (`FXSlot::processAudio(AudioWavePair&, NI::FX4::ProcessData&)`, a bound `FXSlot::(eFX4EffectTypeID, eFXLoadingStrategy)` loader), `MixerDeck::initEffects`, `MixerDeck::buildAudioMixerRouting`, `PatternPlayerManager::init(.., unordered_map<FXUnitTypes::Type, vector<..>>)`. Strings: "FX Unit Mode Selector" (fn 0x1407f36a0), "FX Unit Routing" (0x1404a61ed), "TwoFxUnits"/"FourFxUnits".

## H1. Where the host code is (high)
| What | Address | Notes |
|---|---|---|
| FXUnit vftable | 0x1431757e0 | RTTI `.?AVFXUnit@@`; ctor 0x140580e40 (`FXUnit(FXUnitTypes::Type)`) |
| FXUnit::process (unit audio callback) | 0x1405afe40 | runs the 3 slots, then the unit dry/wet |
| FXSlot::processAudio | 0x1405b18f0 | one slot: effect swap, mode push, in-place effect process, bypass crossfade |
| Unit mode setter | 0x14059df30 (same code inlined in 0x1405aa2c0..0x1405aa3ad) | writes unit+0x17, each slot+0x10b, calls effect vft[7] |
| Unit D/W setter (by unit id) | 0x1405b4d40 | dry/wet targets + 64-sample ramp |
| Slot-1 D/W forwarder | 0x1405b5030 | pushes a value to the effect's param idx 4 |
| "Unit does its own D/W?" test | 0x1405ba0c0 | see H3 |
| setEffectButton (by unit id / by slot) | 0x1405b4e60 / 0x1405b4f70 | button gating, see H4 |
| Ramp step (4 samples) / ramp skip (n samples) | 0x1405976c0 / 0x140597680 | linear ramp {cur, target, step, count} |
| 32-sample crossfade out / in | 0x1406772e0 / 0x1406770c0 | table object built by 0x1406702d0(obj, 0x20) |
| Unit type getter | 0x140660050 | returns unit+8 (`FXUnitTypes::Type`); type 5 is special-cased (H3) |
| Effect vft[6] = "built-in FX4 effect" | 0x1404ea000 returns 1 | Delay, Reverb, Filter, T3, Tape, Beatmasher, Bouncer and the rest. The macro/pattern effects (FX001.., FX_*, MacroEffect, LFOMacroEffect, TableMacroEffect, FX_Noise_01) use 0x140527040, which returns 0 |

FXUnit layout (from the ctor and process): +0x08 type; +0x14/+0x15 unit on now/before (M); +0x16 previous result of 0x1405ba0c0; +0x17 mode flag; +0x20 pre-mix copy buffer; +0x28 dry copy buffer (stereo buffer objects of 0x30 bytes, default rate 44100); +0x30 32-sample crossfade table; +0x40/+0x50/+0x60 the three FXSlot shared_ptrs; +0x70 dry ramp {cur 0, target, step, count}; +0x80 wet ramp {cur 1.0, target 1.0, step, count}.
FXSlot: +0x40 effect; +0x48+4*i stored knob values (idx 4 at +0x58); +0x5c+4*i stored buttons; +0x108 slot on (previous); +0x109 pending reset; +0x10a slot enabled; +0x10b mode flag; +0x118/+0x120 bypass copy and 32-sample crossfade.

## H2. Chain order and routing (high)
FXUnit::process 0x1405afe40, in our words:
```
fn unit_process(u, buf /* stereo, in place */):
    mode_changed = u.on != u.on_prev || own_dw(u) != u.own_dw_prev      // 0x1405ba0c0
    if mode_changed { copy buf -> u.pre }                                  // for the 32-sample crossfade
    if u.on || u.on_prev {
        copy buf -> u.dry                                                  // dry tap BEFORE slot 1
        forward_slot1_dw(u, if own_dw(u) { 1.0 } else { u.wet.cur })       // 0x1405b5030
    }
    for s in [slot1, slot2, slot3] { s.process_audio(buf) }               // 0x1405b18f0, SERIAL, in place
    if u.on || u.on_prev {
        if !own_dw(u) { u.wet.skip(n); u.dry.skip(n) }                     // unit does not mix
        else {
            buf *= u.wet          (per sample, ramped)
            buf += u.dry * dry_copy (per sample, ramped)
        }
    }
    if mode_changed { 32-sample crossfade from u.pre to buf }              // 0x1406772e0 / 0x1406770c0
```
- Order is slot 1 -> 2 -> 3. Each slot processes the same stereo buffer in place (effect vft[5], buffer pointers passed straight in). There is no gain, limiter or normalisation between slots: one effect's output is the next effect's exact input. [H]
- So each effect's own D/W (in Group mode, what its idx 0 macro sets; see each effect's section) decides how much of the incoming signal passes to the next effect. [H, consequence]
- A slot whose effect is off still calls process when the effect type has an "always process" byte set in a registry (0x1405a5b00 reads byte +0x48 of the entry matched by effect id), so tails ring on. When a slot turns off, 0x14059cda0 calls the effect's deactivate (vft[2]) and, unless always-process, re-runs setSampleRate (a reset). On/off changes and effect swaps crossfade over 32 samples against a copy of the slot input. [H code, M meaning of the +0x48 byte]

## H3. Unit-level dry/wet (high for the law, medium for which mode is which)
Setter 0x1405b4d40(manager, unit_id, _, w). Constants: 1.0 at 0x143172058, 1/64 = 0.015625 at 0x143179398.
```
dry.target = 1 - w;  wet.target = w            // LINEAR. Not equal-power, not cos^2.
if cur == target { snap, count = 0 } else { step = (target - cur) / 64; count = 64 }   // 64-sample linear ramp
```
Who mixes depends on `own_dw(u)` (0x1405ba0c0):
```
own_dw(u) = !( u.flag17 == 0 && slot1.effect.vft6() /* built-in FX4 effect */ && u.type != 5 )
```
- `own_dw == false` (flag17 = 0, built-in effect in slot 1, normal unit type): the unit does NOT mix. Each block, its wet value w goes to slot 1's effect as param idx 4, so that effect's own D/W law applies (0x1405b5030). This only happens when slot 1's mode flag +0x10b is 0. Slots 2 and 3 get nothing. The unit ramps are only advanced. [H]
- `own_dw == true` (flag17 = 1, or a macro/pattern effect in slot 1, or unit type 5): out = w * chain(x) + (1 - w) * x. The dry signal is tapped before slot 1; the mix is linear with 64-sample ramps. Slot 1's D/W is set to 1.0 (when its +0x10b is 0). [H]
- Switching between these two cases triggers the 32-sample crossfade. [H]
- This replaces the MECHANICS.md estimate ("unit D/W uses the cos^2 law"): the unit law is linear 1-w / w. The cos^2 helper sub_140e2e730 is not on this path.

## H4. Mode flag: Single vs Group (medium, one contradiction left)
Setter 0x14059df30(u, g). The same code is inlined in 0x1405aa2c0, where g = (mode value == 0).
```
u.flag17 = g
for s in slots 1..3 { s.flag10b = g; s.effect.setGroupMode(g) /* vft[7] */; s.repush_params() /* 0x1405a29e0 */ }
slot2.enabled10a = !g;  slot3.enabled10a = !g
```
Button gating (0x1405b4e60 / 0x1405b4f70): the button value is always stored in the slot. It reaches the effect (vft[17]) only for idx 0 when flag10b = 1, and only for idx 1..4 when flag10b = 0. On the effect side (earlier sections), flag = 1 makes idx 0 the macro "amount" knob and button 0 the ON, and forces fixed values for the other knobs. That is Group-mode behaviour.

Reading that fits the effect code: g = 1 is Group mode. The effect flags are 1, only ON button 0 is forwarded, and the unit does its own linear D/W around the serial chain. g = 0 is Single mode: the unit D/W knob becomes the single effect's own D/W (param idx 4), and buttons 1..4 are forwarded. [M]

Contradiction: the setter clears `enabled10a` on slots 2 and 3 when g = 1, and processAudio treats `enabled10a` as "slot active" (subject to the always-process override above). Taken at face value, only slot 1 would run in the mode where the effects are told they are in Group mode. There are two possible explanations. Either every normal effect has the always-process byte set, so `enabled10a` only matters for macro effects, or the flag naming above is inverted. Not resolved in the time box. [L on this point]

Extra evidence (0x1405aa290, the mode-change handler, high): it reads a mode value m (0, 1 or 2) and sets g = (m == 0). For m != 0 it also calls 0x1405b3d10(unit, slot, ..., -1, 0) for slots 2 and 3, and selects UI control 0x16a (m = 1) or 0x175 (m = 2). For m == 0 it refreshes controls 0x16a, 0x16b, 0x16c and 0x175. The re-push 0x1405a29e0 sends knobs and buttons 1..4 when flag10b = 0, and only knob 0 and button 0 when flag10b = 1. FXSlot ctor 0x140580c10 starts with +0x108..+0x10b = 0, 0, 1, 0 (enabled, flag 0). So m = 0 is the mode in which effects receive the Group flag. The meaning of 0x1405b3d10 and of m = 2 (perhaps the Pattern Player unit type 5) was not traced.
Check on screen: Group mode, three effects on, D/W at 50 %. Confirm all three are heard.

## H5. Knob direction (not confirmed)
In every host path read, values reach the effect unchanged, with no 1 - v and no scaling. The paths read were the D/W forwarder 0x1405b5030, the button setters, and the slot re-push. So inside the effect, RATE code value 0 = longest step (Delay 4/4), as the Delay section says. Two layers were not read: the knob-to-slot setter for idx 1..3, and the controller/skin mapping layer (`csi::mapping::adapters::FxUnit`, "FX Unit Mode Selector" 0x1407f36a0). An inversion there is not ruled out. [L]
Check on screen: does Delay RATE fully left show "4/4" or "1/32"?

## H6. Port summary
```
struct FxUnit { group: bool, dw: Ramp64 /* wet = w, dry = 1 - w */, slots: [Slot; 3] }
fn process(buf):
    let dry = buf.clone();
    for s in slots { s.process_in_place(buf) }           // serial, no inter-slot gain
    if group { buf = w * buf + (1 - w) * dry }           // linear, 64-sample ramp
    else     { /* slot 1 effect param idx 4 := w; no unit mix */ }
    // 32-sample crossfade on mode change, on/off, effect swap
```
Third-party code: none seen on this path. Only CRT memcpy/memset, boost/std function wrappers and NI's own classes. No IPP calls.
