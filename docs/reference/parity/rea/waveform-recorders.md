# Traktor Pro 4: waveform, stripe, Mix Recorder and Loop Recorder (S9, S13)

Source: static analysis of `C:\Program Files\Native Instruments\Traktor Pro 4\Traktor Pro 4.exe` (image base 0x140000000), Native Instruments, covered by the NI blanket agreement. Done 2026-11-15. Traktor was not run and nothing under Program Files or in app/ or tools/ was touched. A scratch copy of the saved Ghidra project was decompiled headless, read-only, no analysis. Constants were read from the file bytes. Pseudo-code is my own wording, not decompiler output.

Confidence: **high** = read directly from code; **medium** = inferred from its shape; **low** = guess; **not traced** = not read.

## 1. Loop Recorder overdub decay (answers the looprec.rs note)

"LoopRecorder.OverdubDecay has no constant" was a false negative. The setting is registered in sub_140c04fe0 at 0x140c09e93 (name string 0x14317be20, id 0x1435), and its default is built with `xorps xmm1,xmm1` then a float setter (0x140bfbb80), so the default is **float 0.0**. A zero is never a constant load, which is why it was not found. The sibling `LoopRecorder.Latency` (0x14317be08, id 0x1433) is also float 0.0 (registered at 0x140c09e32).

Read side, 0x1405d48c0 (loads both settings into the LoopRecorder object):

```
latency_field(+0x154)      = setting "LoopRecorder.Latency"       (if present)
overdub_decay_field(+0x18c) = setting "LoopRecorder.OverdubDecay" * 0.01   (0.01f @0x143172038)
```

So the stored setting is a **percentage 0..100** and the object holds a fraction. (high)

Overdub mix, 0x1405d3a40 (render N samples; `+0x15c` is the "overdubbing" flag):

```
k = 1.0 - decay_field                       (1.0f @0x143172058)
for each sample i, both channels:
    stream[i] = stream[i] * k + newInput[i]   // existing loop is scaled by (1 - decay), then the new take is added
```

It is a straight multiply-add with no limiter or soft clip (4-wide SIMD loop plus tail, same maths). New input goes through a temp buffer (`m_pTempBuffer`) first and must equal the requested sample count. Source file string: `Base\Audio\Decks\Loop\LoopRecorder.cpp`. (high)

Consequences for `app/src/looprec.rs` (not edited here):
- `keep = decay/100` in looprec.rs line 256 is **inverted**. The original keeps `1 - decay/100` of the old audio per pass. At 0 % the loop is kept whole; at 100 % an overdub replaces the old audio completely.
- Registered default is 0 % (nothing fades). The prefs-audit note of 10 % came from the screen of the 4.4.1 UI. The preference page object is 0x141b0c8e0; its own default or label was not traced, so the 10 % vs 0 % difference is **unresolved** (medium: code default 0.0, UI shows 10 %). Needs one look at the prefs page on the Yoga, or leave 10 % as the user-visible value and apply the formula above.
- The manual's wording ("how long it takes to fade out") matches a per-pass fade.

Other LoopRecorder facts: preference keys `LoopRecorder.Latency`, `LoopRecorder.OverdubDecay`; mixer source labels `Master PreLoopRec`, `Cue Buffer PreLoopRec`; button names "Loop Recorder Record / Play/Pause / Del / Size / Dry/Wet / Undo/Redo" (0x14316eca8..0x14316ed48, one function 0x14050e070); format class `NI::TRAKTOR::LoopRecorderFormat` (0x143172618, user 0x14054c390). "Overdub Recording" string 0x14316e8c8 (user 0x140500630). Internal buffers are 32-bit float, separate L and R arrays. Latency semantics (units) not traced.

## 2. Mix Recorder

| item | value | address | confidence |
|---|---|---|---|
| `Recording.Splitsize` default | int 2048 (MB; 0x800) | registered 0x140c09d6e (name 0x1431705a8) | high |
| `Recording.Source` default | int -1 (0xffffffff), meaning "not chosen / none" | 0x140c09dd1 (name 0x1431703e8) | high for the value, medium for the meaning |
| `Recording.Prefix` | string setting (default text not read) | 0x140c09d0b (name 0x14316faf8) | high for existence |
| Writer class | `StorageAudioRecorder` (`Base\Audio\Utils\StorageAudioRecorder.cpp`); also `BroadcastStorageAudioRecorder`, `AudioRecorderSink` | flush loop 0x14067e510 | high |
| Internal capture | stereo **32-bit float**, two ring buffers of 0x20000 (131072) frames each | 0x14067e510 (mask 0x1ffff) | high |
| Hand-off to encoder | 4096-frame blocks (0x1000) as `NI::AB::ConstAudioBlock` (2 channels), sample rate field default 44100 (0xac44) overwritten by the device rate | 0x14067e510, encoder entry 0x14067ec00 | high for sizes, medium for rate |
| Source selection UI | `MixRecorderSourceSettings`, `MixRecorderFileSettings` view-models (RTTI 0x161c5c190, 0x161c5c150); labels "Mix Recorder Source" (0x14321db88) and "Mix Recorder File" (0x14321daa8) | not decompiled | not traced |
| File format and bit depth (WAV/AIFF, 16/24) | **not traced**: the encoder behind 0x14067ec00 was not reached in the time window. Strings `Register.Filetype.WAV/AIF` (0x14316f468, 0x14316f480) are the file-type registrations for the browser, not the recorder. MECHANICS.md "WAV, 16-bit" stays estimated | n/a | not traced |
| Gain staging | the AUDIO RECORDER GAIN knob and any fixed trim were **not traced** | n/a | not traced |

Reading: capture is done in float, in 4096-frame chunks, from the chosen source; the format conversion happens inside the encoder after that.

## 3. Waveform data generator (zoomed waveform), `Base\Utils\Waveform\WaveformDataGenerator.cpp`

Functions: push samples and run blocks 0x140c465b0 and 0x140c47040 (two copies, one per template type), flush with zero padding 0x140c46ad0, block loop and pyramid 0x140c45400, draw one column 0x140c44f60, resize 0x140c45e70, filter init 0x140c46ee0 (wrapper 0x140c45d10), filter step 0x140c47470.

### 3.1 Band split (high)

The filter object is set up for the track's sample rate `sr` (not used if `sr <= 44000`, the constant at 0x14321b060, the object stays zero). Four coefficients are stored as ω/sr:

| coef slot | meaning | value |
|---|---|---|
| 0 | low corner | 2π x **150 Hz** / sr (942.478 @0x14321b058) |
| 1 and 3 | middle corner | 2π x **670.82 Hz** / sr (sqrt(450000) @0x14321b064, times 2π @0x1431a6b78). That is the geometric mean of 150 and 3000 |
| 2 | high corner | 2π x **3000 Hz** / sr (18849.556 @0x14321b05c) |

The step function (my reading, medium on the exact topology): four one-pole stages run on the input, split into a low band (the 150 Hz stage), a mid band (670.8 Hz stage output) and a high band (what is left above the 3000 Hz stage); there are two extra gate terms for sr below 44000. Each band is then rectified and smoothed by an envelope follower with separate attack and release, `c = exp(-1/(sr x T))`, `env = (1-c)|x| + c env` with c = attack when |x| rises above env, release otherwise:

| band | attack | release | output scale |
|---|---|---|---|
| low (slot 1) | 10 ms (0.01 @0x143172038) | 100 ms (0.1 @0x1431793ac) | x 0.6 (@0x143184b48) |
| mid (slot 2) | 5 ms (0.005 @0x1431a6b4c) | 35 ms (0.035 @0x14321b054) | x 1.0 |
| high (slot 3) | 2.5 ms (0.0025 @0x14321b050) | 25 ms (0.025 @0x143183bf8) | x 1.2 (@0x14321ad38) |

The function writes a 4-vector per sample: `(1.0, low*0.6, mid, high*1.2)`. (high)

Compare the manual's rough "low < 200 Hz, mid, high > 2 kHz" in MECHANICS.md: the real corners are 150 Hz and 3 kHz, with a mid corner at 671 Hz.

### 3.2 Per-sample data and resolution (medium)

Input per sample: `s = (L + R) * 0.5 * gain` (0.5 @0x143172040, gain at object +0x78), clamped to [-1, 1] (-1.0 @0x1431720c8, 1.0 @0x143172058). This is a mono sum, not separate channels.

The generator rasterises the waveform into a **cell texture**: each column (one block of `samplesPerColumn` samples; the count is in the data object, +0xc) has `rows` cells (the object's height field, +0x10 here and +0x8 in the data header). For each sample, a vertical position is `y = s * (rows/2 - 1 - margin) + (rows-2)/2` (margin = object +4). Cells between the previous sample's y and this one get the sample's 4-vector, weighted horizontally by the sample's sub-column position (linear split across the two neighbouring columns). Each column is then multiplied by `1 / samplesPerColumn` so a cell is an average. A cell therefore holds four floats: coverage/flag, low energy, mid energy, high energy.

Zoom levels are a **pyramid by summation**: 0x140c45400 builds coarser blocks by adding two adjacent finer blocks, float4 by float4 (0x140c45e70 sizes the buffers per level). Overview vs zoomed data therefore share one structure; coarser levels are sums of finer ones (rescale when drawing). Exact level count, column counts and `rows` value are set by the caller and were **not traced**.

### 3.3 Colours on screen (not traced)

Classes `QWaveform`, `QWaveformRenderer`, `QWaveformColors` build triangles with one colour per corner (already in MECHANICS.md). The mapping from the four cell floats to a colour inside the renderer was not reached. What is known: the **stripe** path below uses a full colour pipeline that probably is the same one used per cell. The setting `Wavedisplay.ColorMode` (0x143174f80, read at 0x140570cd0 into the display's model at +0x188) selects among the four colour modes.

## 4. Stripe (overview strip), `0x140c3f590` (medium-high)

Stripe analysis runs once per track over the whole decoded audio:

```
chunk = int(sr / 150)                 // 1/150 s per stripe column; 0.006667 @0x14321acf0
for each sample: m = (L + R) * 0.5, clamped to [-1, 1]
  peak follower: p = |m|; if p <= prev: p = (prev - p) * (1 - 33.333/sr) + p   // 33.333 @0x14321ad50
  run the band filter of section 3.1 on m
  keep the max p in the chunk, and the mean of |band1|, |band2|, |band3| over the chunk
  per-chunk output cell = (peak, lowMean, midMean, highMean)
running maxima for normalisation, updated per chunk:
  Mlow  = max(Mlow,  lowMean  * 1.8832)   (@0x14321ad3c)
  Mmid  = max(Mmid,  midMean  * 2.3474)   (@0x14321ad40)
  Mhigh = max(Mhigh, highMean * 0.5040)   (@0x14321ad08)
norm = reduce(Mlow, Mmid, Mhigh)          // function 0x142a0e400, probably the max; not read
```

Then per column (second pass):

```
height_byte = int(peak * peak * 31.0)              // 31.0 (double) @0x14321ad48; range 0..31
(r, g, b) = (lowMean, midMean, highMean) / norm
(h, s, v) = rgb_to_hsv(r, g, b)                    // 0x141ebc050; hue in 0..1 (1/6 per sextant, 6.0 @0x143182910)
s = max(s, 0.4)                                    // 0x1431a6b64
v = max(v, 0.3)                                    // 0x143184b40
(r, g, b) = hsv_to_rgb(h, s, v) * 2.0              // 0x141ebbef0, 2.0 @0x14317edc0
(R, G, B) = colourMode(r, g, b)                    // see below
each channel clamped to 0.9999 (0x14321ad2c)       // then stored as a byte
```

So the stripe stores, per 1/150 s, one height (0..31) and one colour. Because r,g,b are the low, mid and high band energies, **bass drives red, mids green, highs blue** before the colour mode is applied, with saturation and value floors so quiet sections still show colour. (high for structure, medium for the order of r,g,b = low,mid,high.)

### 4.1 The four colour modes (functions selected by `Wavedisplay.ColorMode`; mode-to-name mapping not traced)

All four first clamp the three inputs to [0, 1] and then (modes 1 to 3) use `u = 1 / (r + 0.01 + g)` (0.01 @0x143172038). Matrix constants are the floats at 0x14321acf4..0x14321ad38: 0.072, 0.156, 0.324, 0.47, 0.492, 0.504, 0.588, 0.624, 0.66, 0.744, 0.78, 0.792, 0.852, 0.924, 1.152, 1.164, 1.2.

| function | what it does (own words) | confidence |
|---|---|---|
| 0x140c3ec30 (via thunk 0x140c3ebd0 table) | passthrough with channel reorder: outputs (B-input, G-input, R-input) clamped to [0,1] | high for the code, low for which named mode it is |
| 0x140c40380 | r' = r u, g' = g u; out0 = 0.924 r' + 1.164 g' + 1.152 b; out1 = 1.2 (0.47 b + g'); out2 = 0.492 g' + 0.324 b | high / low |
| 0x140c40440 | grey: all three outputs = 0.588 r u + 0.852 g u + 0.66 b | high / low |
| 0x140c402a0 | out0 = 0.156 r' + 0.624 b; out1 = 0.492 r' + 0.744 g' + 0.792 b; out2 = 1.2 (r' + g' + 0.78 b) | high / low |

Likely names (a guess from the manual's Ultraviolet, Infrared, X-Ray, Spectrum): the grey function is X-Ray, the passthrough is Spectrum. Both are **low** confidence: the mapping table in 0x140c3f590 uses mode values 0, 1, 2 and "else", and the order of the four tables could not be read from the truncated decompile.

## 5. What this means for HV-064 screen matching

1. Band corners: 150 Hz / 671 Hz / 3 kHz (not 200 Hz / 2 kHz). Envelope times in section 3.1.
2. Colour is not a fixed band weighting in the code: it is per-column normalised band energies, then HSV with floors (s >= 0.4, v >= 0.3), gain 2.0, then a mode matrix. To match the Spectrum look: feed (low, mid, high)/norm to this pipeline.
3. Stripe is 150 columns per second, height = peak squared times 31 (so quiet parts are flattened).
4. The waveform is a mono sum (L+R)/2 drawn as a filled cell texture, not just min/max. Per-cell colour mapping is the one piece not traced; use the stripe pipeline as the model.

## Not traced (open)

Mix Recorder encoder format, bit depth and gain; recorder source enum values; Loop Recorder latency units and the prefs page default (0 vs 10 %); the exact `rows` and level counts of the waveform pyramid; the renderer's cell-to-colour step; which colour-mode function belongs to which mode name; the reduce function 0x142a0e400.

---

# Waveform colour modes and cells (HV-077)

Static read on 2026-11-16 (same exe, same method as above; NI blanket agreement). Pseudo-code is my own wording. This section **corrects** section 4.1 where they differ.

## A. Which colour mode is which (high)

**Setting `Wavedisplay.ColorMode` is an int 0..3: 0 = Ultraviolet, 1 = Infrared, 2 = X-Ray, 3 = Spectrum.**

Evidence:
- Index to label: 0x140c46170 (called from the reader 0x140570cd0, which turns the setting into a display name): 0 -> "Ultraviolet" (0x14321b038), 1 -> "Infrared", 2 -> "X-Ray" (0x14321b044), 3 -> "Spectrum", anything else -> empty.
- The Preferences drop-down is built in 0x140c71960 with the same ids: item id 0 = global string 0x1619b1450 (filled with "Ultraviolet" by init code 0x1404ab71e), id 1 "Infrared", id 2 = 0x1619b1490 (filled with "X-Ray" by 0x1404abba0), id 3 "Spectrum". It is bound to the setting in the prefs page constructor 0x140c601a0 (setting name 0x143174f80, page class `PreferenceDialogPage::WaveDisplayColorMode`). The list order shown to the user is therefore Ultraviolet, Infrared, X-Ray, Spectrum.
- Index to colour function: in the stripe builder 0x140c3f590 the third parameter (mode, read from the same setting; if negative it re-reads `Wavedisplay.ColorMode`, default -1 in the holder) selects a `std::function<tuple<float,float,float>(float,float,float)>` in `selectColorFunction(CDJWaveform::Color)`:

| mode | name | lambda | invoke thunk | function that does the maths |
|---|---|---|---|---|
| 0 | Ultraviolet | lambda_1 (vftable 0x14321ac18) | 0x140c3eba0 | 0x140c40380 |
| 1 | Infrared | lambda_3 (vftable 0x14321ac88) | 0x140c3ec00 | 0x140c402a0 |
| 2 | X-Ray | lambda_2 (vftable 0x14321ac50) | 0x140c3ebd0 | 0x140c40440 (grey) |
| 3 (else) | Spectrum | lambda_4 (vftable 0x14321acc0) | 0x140c3ec30 | itself (channel reorder, no mixing) |

The compare chain in 0x140c3f590 is: mode == 0 -> lambda_1; mode == 1 -> lambda_3; mode == 2 -> lambda_2; else -> lambda_4. (Lambda numbers are in source order, not mode order, hence the swap of 2 and 3.) Cross-check: mode 2 is a pure grey ramp, which fits "X-Ray"; mode 3 passes the HSV colour through, which fits "Spectrum", the default look.

## B. The four colour functions, corrected (high for code, medium for how the output bits are used)

Inputs (r, g, b) are the HSV-adjusted band colours of section 4 (r = low, g = mid, b = high, each already boosted by 2.0). Each input is first clamped to **[0.01, 1.0]** (0.01 @0x143172038, 1.0 @0x143172058; section 4.1 wrongly said 0). Define `u = 1 / (r + 0.01 + g)`, `r' = r*u`, `g' = g*u`. Outputs are listed as (out0, out1, out2) in the order the function writes them. The stripe packs them so that **out2 is the top 3 bits, out1 the middle, out0 the bottom**, so out2 behaves as the red channel and out0 as blue (out = B, G, R order). Constants are the floats at 0x14321acf4.. (0.072 @acf4, 0.156 @acf8, 0.324 @acfc, 0.47 @ad00, 0.492 @ad04, 0.588 @ad0c, 0.624 @ad10, 0.66 @ad14, 0.744 @ad18, 0.78 @ad1c, 0.792 @ad20, 0.852 @ad24, 0.924 @ad28, 1.152 @ad30, 1.164 @ad34, 1.2 @ad38).

```
Ultraviolet (0x140c40380):
  blue_out  = 0.924 r' + 1.164 g' + 1.152 b
  green_out = 1.2 * (0.47 b + g')
  red_out   = 0.072 g' + 0.324 b          // section 4.1 had 0.492 g' here: wrong
Infrared (0x140c402a0):
  blue_out  = 0.156 r' + 0.624 b
  green_out = 0.492 r' + 0.744 g' + 0.792 b
  red_out   = 1.2 * (r' + g' + 0.78 b)
X-Ray (0x140c40440):
  v = 0.588 r' + 0.852 g' + 0.66 b       // note the third term uses b unscaled
  red_out = green_out = blue_out = v
Spectrum (0x140c3ec30):
  blue_out = b, green_out = g, red_out = r   // only the clamp, no mixing
```

Mapping to the pack: the stripe then clamps each output to [0, 0.9999] (0x14321ad2c), multiplies by 8.0 (0x143184be0) and truncates, giving **3 bits per channel**; word = out0 + 8*out1 + 64*out2 (9 bits); stored cell = ((height5 & 0x1f) | (word << 5)) << 2 as a 16-bit value. So the stripe's colour resolution is only 8 levels per channel and the height is 5 bits (0..31). (high)

Confidence: mode to name high (three independent paths agree: label function, prefs list ids, vftable order with grey = X-Ray); formulas high; that out2 is "red" medium (it is inferred from Spectrum, where out2 = the low band r and the pack puts it on top).

## C. Zoomed waveform cell colours (partly traced; same date)

**What a cell stores (high for the generator side, see 3.2):** `WaveformData::Entry` = four floats `(e0, e1, e2, e3)` = (coverage weight, low band x 0.6, mid band, high band x 1.2) for one column and one row of the cell texture, averaged over the samples of the column. Resolution is float32 per component. Rows/columns are set by the caller (not traced).

**Entry-to-colour functions found (device path, high for code):** `createColorFunctionByMode(WaveformColor::Mode)` builds a `std::function<ColorRGBA(const Entry&)>` with four lambdas (vftables 0x14321aed8, 0x14321af10, 0x14321af48, 0x14321af80; invoke bodies 0x140c44a90, 0x140c44ad0, 0x140c44b20, 0x140c44b80). It sits in the DeviceIO (Kontrol hardware display) code, next to `createColorFunctionByColorId(DeviceIO...RGB::Color::Type)` (vftable 0x14321afb8, 17-entry constant table built in 0x140c46340). Output order is (R, G, B, A):

```
lambda_1 (0x140c44a90):  rgba = (e1, e2, e3, e0)          // low, mid, high as plain RGB, coverage as alpha
lambda_2 (0x140c44ad0):  rgba = (0, 1.0, 0.5, e0 + 0.2)  // fixed colour, 0.2 @0x14317203c
lambda_3 (0x140c44b20):  rgba = (0, 1.0, 0.0, e0)         // fixed green
lambda_4 (0x140c44b80):  // 3x3 matrix mode, matrix is captured in the lambda object (+8..+0x30)
    u  = 1 / (e1 + 0.01 + e2);  a = e1*u;  b = e2*u;  c = e3*e3      // note: the high band is squared
    R  = a*M[+0x08] + b*M[+0x18] + c*M[+0x28]
    G  = a*M[+0x0c] + b*M[+0x1c] + c*M[+0x2c]
    B  = a*M[+0x10] + b*M[+0x20] + c*M[+0x30]
    A  = e0
```
The matrix values for lambda_4 come from the caller at run time (not traced); so the number of Mode values and which one is Spectrum/UV/IR/X-Ray on the hardware-screen path is **not traced**. Do not assume it equals `Wavedisplay.ColorMode`. Same normalisation idea as the stripe functions (u = 1/(r + 0.01 + g)), with the third input squared here but not in the stripe.

**Screen QML path (read from the installed qml files, static text):** `Resources64\qml\Screens\S8\Views\Waveform\SingleWaveform.qml` creates `Traktor.Gui.Waveform` with `colorMatrix.low1/low2/mid1/mid2/high1/high2`, six RGBA colours per band pair, taken from `colors.getDefaultWaveformColors()`. The default set (S4MK3 `Views\Colors.qml`, index 0): low1 rgba(24,48,80,180), low2 (24,56,96,190), mid1 (80,160,160,100), mid2 (48,112,112,150), high1 (184,240,232,120), high2 (208,255,248,180); 16 further sets exist for a deck colour id. How the two colours per band are blended (probably by amplitude) is inside the Qt scene-graph shader and was **not traced**. (medium that this is the screen waveform path; it is not the Preferences colour-mode path)

**Not found:** the desktop software's zoomed waveform colour step. `QWaveformRenderer` (vftable 0x14320e278) draws through Qt Quick shaders, and no `Wavedisplay.ColorMode` read exists in it; the preference only reaches the stripe (0x140c3f590, via DeviceIOStripeInfo 0x140a0bf20 and 0x1409504c0) and the prefs page. There is no loudness-brightness constant in the cell colour path beyond: alpha = coverage e0; low x 0.6 and high x 1.2 pre-scaling in the generator (section 3.1); high squared in lambda_4. So for HV-064 the safe model is: zoomed waveform colour = band energies through the stripe pipeline of section 4 (HSV floors, gain 2, mode function of section B); confidence **low** for the zoomed view, **high** for the stripe. A capture of the zoomed waveform in each mode on the Yoga would settle it.

## D. Corrections to sections 4 and 4.1 above

- Mode names and indices: see A. Delete the "likely names ... guess" paragraph in 4.1.
- Input clamp is [0.01, 1.0], not [0, 1].
- Ultraviolet third output is 0.072 g' + 0.324 b (not 0.492 g').
- Outputs are written in (B, G, R) order; stripe colour is 3 bits per channel and height 5 bits.

---

# Stripe pipeline before the matrices (HV-077, part 2)

Static read on 2026-11-16 (same exe; NI blanket agreement). Ghidra project copied to scratchpad, headless, read-only, no analysis; constants read from the file bytes. Pseudo-code is my own wording. Traktor not run, nothing under Program Files, app/ or tools/ changed. This section **corrects** sections 3.1 and 4 where it differs (see E).

## Pipeline in order (builder 0x140c3f590, one pass per track)

| # | step | where | constants | conf |
|---|---|---|---|---|
| 1 | Mono: `m = clamp((L + R) * 0.5, -1, 1)` (no gain, no pre-filter) | 0x140c3f590 | 0.5 @0x143172040, -1 @0x1431720c8, 1 @0x143172058 | high |
| 2 | Chunk = `int(sr * 0.0066667)` samples (150 columns/s, floor; a final partial chunk is dropped; filter and follower state run on across chunks) | 0x140c3f590 | 0.0066667 @0x14321acf0 | high |
| 3 | Per sample, **band filter plus envelope first**: `(1, lo, mid, hi) = step(m)` | 0x140c47470, init 0x140c46ee0 | see notes | high |
| 4 | Peak follower: `p = abs(m); if p <= prev { p = (prev - p) * (1 - 33.333/sr) + p }; prev = p`; chunk peak = max of p | 0x140c3f590 | 33.333 @0x14321ad50 | high |
| 5 | Reduction per chunk: **arithmetic mean of abs(band)**: `loMean = sum(abs lo)/n`, same for mid, hi. Peak uses max, bands use mean. No RMS, no log or dB, no gamma, no smoothing across chunks | 0x140c3f590 | n/a | high |
| 6 | Store per chunk 4 floats `(peak, loMean, midMean, hiMean)` | | | high |
| 7 | Track-wide band maxima, start at -FLT_MAX: `Mlo = max(Mlo, loMean*1.8832)`, `Mmid = max(Mmid, midMean*2.3474)`, `Mhi = max(Mhi, hiMean*0.50403)` (these are 1/0.531, 1/0.426, 1/1.984) | 0x140c3f590 | 0x14321ad3c, 0x14321ad40, 0x14321ad08 | high |
| 8 | `norm = reduce(Mlo, Mmid, Mhi)`; `reduce` 0x142a0e400 is a **float max over a range** (SSE maxps plus scalar tail), called on the 3 floats. So **norm = max(1.8832 maxLo, 2.3474 maxMid, 0.504 maxHi)**, one scalar per track | 0x142a0e400 | n/a | high |
| 9 | Per column: `(r, g, b) = (loMean, midMean, hiMean) / norm`. **The 1.8832 / 2.3474 / 0.504 weights are NOT applied to r, g, b; they only choose norm.** No per-band normalisation, no per-column normalisation | 0x140c3f590 | 1.0 / norm | high |
| 10 | RGB to **HSL** (not HSV) by 0x141ebc050: hue 0..1, `S = delta / sum` or `delta / (2 - sum)` (HSL saturation), `L = (max + min)/2`; hue = 0 and S = 0 when max - min < 0.0001 | 0x141ebc050 | 1e-4 @0x143179390, 1/6 @0x14331433c | high |
| 11 | Floors: **`L = max(L, 0.4)`, `S = max(S, 0.3)`** | 0x140c3f590 | 0.4 @0x1431a6b64, 0.3 @0x143184b40 | high |
| 12 | Back with 0x141ebbef0, which is an **HSV** to RGB (max channel = V, min = V(1 - S), six sextants). It is fed `V = L` (floored) and `S = S_hsl` (floored). So the HSL lightness plays the part of HSV value | 0x141ebbef0 | sextant limits 1/6, 1/3, 0.5, 2/3, 5/6 | high |
| 13 | `rgb *= 2.0` (no clamp here; max channel is about 2 L, up to 2.0) | 0x140c3f590 | 2.0 @0x14317edc0 | high |
| 14 | Colour-mode function (UV / IR / X-Ray / Spectrum); each clamps inputs to [0.01, 1] first (section B above) | 0x140c3eba0.. | | high |
| 15 | Clamp to 0.9999, `* 8`, truncate: 3 bits per channel; height `int(peak^2 * 31)` (5 bits) | 0x140c3f590 | 0.9999, 8.0, 31.0 | high |

## Notes per question

**1. reduce.** `0x142a0e400(begin, end)` is a float max-reduction. It is used once, on the three weighted band maxima (step 8). The per-chunk reduction of band values is the mean of absolute values over exactly one chunk (6.67 ms, non-overlapping) at step 5.

**2. Normalisation and order of operations.** Band envelopes, chunk mean, track-wide max of (mean x weight) per band, scalar max of the three, divide, HSL floors and HSV rebuild, x2, matrix (with its own `1/(r+0.01+g)` division and [0.01,1] clamp), x8 truncate. There is no dB or log, no gamma, no smoothing between columns, and no per-band gain other than the three weights in norm and the two fixed gains in the filter (low x0.6, high x1.2, see 3.1). One global scalar, so r:g:b keep the raw mean ratios; only overall level is track-normalised, set by whichever weighted band peaks highest (usually low or mid; the high weight 0.504 means high rarely sets norm).

**3. Envelopes before or after the reduction.** **Before.** Attack/release followers run per sample inside 0x140c47470 (coefficients from init 0x140c46ee0: `c = expf(-1/(sr*T))`, slots +0x13..+0x18 = low attack 0.01 s, low release 0.1 s, mid 0.005 / 0.035, high 0.0025 / 0.025). The release coefficient is used when `abs(x) <= env`, else attack; `env = (1 - c) abs(x) + c env`. The chunk mean is taken over the already enveloped values, so a gated bass (kick, 100 ms release) has a much higher mean than a raw-abs mean would give. (high)

**4. Differences per colour mode before the matrix.** **None.** Steps 1 to 13 are identical for all four modes. `ColorMode` only picks the lambda at step 14. The modes differ in the matrix, and in the shared `u = 1/(r+0.01+g)` division (UV, IR, X-Ray), which Spectrum lacks. (high)

## E. Corrections and details worth knowing

- **HSL forward, floors L >= 0.4 and S >= 0.3.** Section 4 above said "s >= 0.4, v >= 0.3" and HSV. The decompile writes saturation to the 5th and lightness to the 6th argument; the 0.4 floor is on lightness, the 0.3 floor on saturation. The rebuild uses HSV maths with V = L. Example r=0.5, g=0.1, b=0.02: L = 0.26 -> 0.4, S_hsl = 0.92, rebuilt max 0.4 (x2 = 0.8), min 0.4 x 0.08. A model that uses HSV value (= max, 0.5 -> 1.0 after x2) is brighter on the dominant band. (high on the code, medium on the 5th/6th argument order)
- **Section 3.1 init guard:** 0x140c46ee0 initialises for any `sr > 0`. The 44000 test (0x14321b060) is inside the step: when `sr < 44000` the high band comes from an extra stage scaled by `sr * 2.2676e-5` (= sr/44100, @0x14321b04c). For `sr >= 44000` (44.1, 48, 96 kHz) the high band is the plain residual of the 3 kHz stage (high-pass), no sample-rate scaling. (high for the guard, medium for the topology)
- **Filter topology (medium):** four state-variable stages, damping constant 2.0 (init values at 0x14321b460), coefficients 2 pi f/sr for 150, 670.8, 3000, 670.8 Hz. low = abs of the 150 Hz stage's low-pass state (+0xc); mid = abs of the 670.8 Hz stage output (+0xb, re-seeded each sample from the second stage's band state +9); high = abs of the 3 kHz stage's high-pass residual. Damping 2.0 means Q 0.5: broad overlapping bands, not brick-wall. The mid band is a very wide band-pass around 671 Hz.
- Peak height uses a 30 ms decaying follower, max per chunk, then squared; unrelated to colour.
- Stripe pixel decode (3-bit value to displayed level) is in the renderer and was not traced; stored as truncated `int(x*8)`.

## What likely explains the per-mode mismatch (reasoned, not measured)

1. **Spectrum, less mid and more high:** the real chain puts no per-band weights on r, g, b and uses the 0.504-weighted norm. A model that applies per-band gains to the colour values, or normalises each band to its own max, inflates mid and deflates high. Real mid is the enveloped, very broad 671 Hz band (release 35 ms); real high is the enveloped 3 kHz high-pass (release 25 ms). A raw |x| mean for high would read too small.
2. **UV, IR, X-Ray, 2 to 3 times more low:** these matrices divide by `r + 0.01 + g`, so any error in the r:g ratio is amplified. The real low band is the enveloped (10 ms attack, 100 ms release) 150 Hz low-pass x 0.6 with heavy overlap into mid. A sharper or un-enveloped low band under-reads low relative to mid. The HSL-lightness rebuild (V = L, floors L 0.4 / S 0.3) also changes r:g before the matrix. Spectrum passes r, g, b straight through, so it shows the same upstream error differently.
3. Check first: (a) bands as damping-2.0 state-variable stages with attack/release envelopes before the 6.67 ms mean; (b) one scalar norm = max(1.8832 maxLo, 2.3474 maxMid, 0.504 maxHi); (c) HSL forward, floors L >= 0.4 and S >= 0.3, HSV back with V = L, then x2.

---

# Band-split topology, exact (HV-077, part 3)

Static read on 2026-11-16 (same exe; NI blanket agreement). Assembly of `0x140c47470` (step, 0x190 bytes) and `0x140c46ee0` (init) read line by line; call site in `0x140c3f590` (loop at 0x140c3f890) read too. Ghidra project copy in scratchpad, headless, `-noanalysis -readOnly`. Traktor not run; nothing under Program Files, app/ or tools/ touched. Pseudo-code is my own wording. **This replaces the topology bullet in E ("four state-variable stages ... re-seeded each sample") and the "medium" topology note in 3.1.** Confidence on everything below: **high** (the step is 60 straight-line SSE instructions; the only branches are the sr gate and the three attack/release selects).

## Object layout (byte offsets from RCX; dword index = offset/4, so "+0xb" = byte 0x2c, "+9" = byte 0x24)

| off | dword | content |
|---|---|---|
| 0x00..0x0f | 0..3 | f vector `[2pi*150/sr, 2pi*670.82/sr, 2pi*3000/sr, 2pi*670.82/sr]` (lanes 0..3). Built in init 0x140c46f12..0x140c46f62 (SQRTSS 450000, x 2pi, / sr; two UNPCKLPS, MOVLHPS) |
| 0x10..0x1f | 4..7 | damping vector, all four lanes **2.0** (copied from 0x14321b460, four x 0x40000000) |
| 0x20..0x2f | 8..0xb | **band (bp) state**, lanes 0..3 at 0x20, 0x24, 0x28, 0x2c |
| 0x30..0x3f | 0xc..0xf | **low-pass (lp) state**, lanes 0..3 at 0x30, 0x34, 0x38, 0x3c |
| 0x40, 0x44 | | two one-pole states of the sr < 44000 high path |
| 0x48 | | sr (float) |
| 0x4c / 0x50 | | low attack / release coefficient (0.01 s / 0.1 s) |
| 0x54 / 0x58 | | mid attack / release (0.005 s / 0.035 s) |
| 0x5c / 0x60 | | high attack / release (0.0025 s / 0.025 s) |
| 0x64, 0x68, 0x6c | | envelope states low, mid, high |

Init zeroes 0x20..0x3f, 0x40..0x47, 0x64..0x6f. Each coefficient is `expf(-1/(sr*T))` (CALL 0x142a16c60 with -1.0 from 0x1431720c8). MXCSR is set to 0x9f80 (flush-to-zero and denormals-are-zero) in both functions.

## The answers

1. **Read at +0xb (byte 0x2c)** is lane 3 of the **band-pass state vector**, read at 0x140c47561 (`MOVSS XMM4,[RCX+0x2c]; ANDPS XMM4,XMM5`, i.e. abs) **after** the vector update at 0x140c474b5 has stored the new band state. It is `bp3_new`, the integrator output. It is not a high-pass, low-pass or input value.
2. **The re-seed from +9** (byte 0x24 = lane 1 band state) is the last statement before the outputs (0x140c475c1: `MOV EAX,[RCX+0x24]; MOV [RCX+0x2c],EAX`), i.e. **after** the mid abs was read. Lane 3 starts the next sample with `bp3_old = bp1_new`. Lanes 1 and 3 have the same f (670.82 Hz), the same damping 2.0, the same input x and zero initial state, and run in the same SIMD instructions, so **lane 3 is bit-identical to lane 1 at every sample and the re-seed copies a value that is already equal**. (Proof: `d = lp1 - lp3` obeys `d_new = (1 - f^2) d_old` and starts at 0. I also ran the update in a script: max difference 0.) The 670.8 Hz stage is **not** fed from another stage's output. All four lanes see the same raw input x; nothing is cascaded. **The mid band is `abs(bp_new)` of the 670.82 Hz state-variable filter.** Which of lane 1 or lane 3 does not matter.
3. **No f, q or damping scaling on any band output.** low = `abs(lp0_new)`, mid = `abs(bp3_new)`, high = hp of lane 2 (pre-update value). The only gains after the envelopes are low x 0.6 and high x 1.2 (0x140c475d3, 0x140c475f0); mid is copied unscaled (0x140c475e1 `MOV EAX,[RCX+0x68]`). The f is inside the integrator (`bp += f*hp`); the band output's peak gain at 670 Hz is `1/damping = 0.5`, and nothing multiplies by f again. Low and mid use the state **after** the update, high uses `hp` computed from the **old** states.
4. Full pseudo-code follows.

## Per-sample update, exact (float32; step(x) once per sample, x = clamped mono sample)

```
// f[0]=942.47784/sr   f[1]=f[3]=sqrtf(450000)*6.2831855/sr (=4214.9/sr)   f[2]=18849.557/sr
// q = 2.0 on all lanes; FTZ/DAZ on
// state: bp[4], lp[4], s40, s44, envL, envM, envH all zero at init
step(x):
  for k in 0..3: hp[k] = x - (q*bp[k] + lp[k])      // old bp, old lp        (0x140c47485..a1)
  for k in 0..3: bp[k] = hp[k]*f[k] + bp[k]         // new bp, stored +0x20  (0x140c474ae..b5)
  for k in 0..3: lp[k] = bp[k]*f[k] + lp[k]         // uses NEW bp, +0x30    (0x140c474b9..c0)
  if sr < 44000:                                     // COMISS 44000, sr; JBE
      t     = x - s40
      hiIn  = (sr * 2.2675737e-5) * (t - s44)        // old s40, old s44
      s40   = t*f[2] + s40
      s44   = (t - s44)*f[2] + s44
  else:
      hiIn  = hp[2]                                  // 3000 Hz lane, old states (0x140c4750b)
  a_lo = abs(lp[0]);  a_mid = abs(bp[3]);  a_hi = abs(hiIn)
  c = (a_lo  > envL) ? aL : rL;   envL = envL*c + (1-c)*a_lo
  c = (a_mid > envM) ? aM : rM;   envM = envM*c + (1-c)*a_mid
  c = (a_hi  > envH) ? aH : rH;   envH = envH*c + (1-c)*a_hi
  bp[3] = bp[1]                                      // re-seed, no numerical effect
  return (1.0, 0.6*envL, envM, 1.2*envH)

aL=expf(-1/(sr*0.01))   rL=expf(-1/(sr*0.1))
aM=expf(-1/(sr*0.005))  rM=expf(-1/(sr*0.035))
aH=expf(-1/(sr*0.0025)) rH=expf(-1/(sr*0.025))
```

At sr = 48000: f = [0.019635, 0.087810, 0.392699, 0.087810].

## Assembly lines that settle each point

| point | address | instruction | meaning |
|---|---|---|---|
| f lanes | 0x140c46f4c..f62 | `UNPCKLPS XMM2,XMM0`, `UNPCKLPS XMM3,XMM0`, `MOVLHPS XMM2,XMM3`, `MOVUPS [RCX],XMM2` | lanes (150, 670.8, 3000, 670.8) Hz |
| damping | 0x140c46f52, f65 | `MOVDQA XMM0,[0x14321b460]`, `MOVUPS [RCX+0x10],XMM0` | q = 2.0 in all lanes |
| hp | 0x140c47485..a1 | `MOVUPS XMM0,[RCX+0x20]; MULPS XMM0,[RCX+0x10]; ADDPS XMM0,[RCX+0x30]; SUBPS XMM1,XMM0` (XMM1 = x broadcast by SHUFPS) | `hp = x - (q*bp + lp)`, old states, copy saved at [RSP+0x10] |
| bp update | 0x140c474ae..b5 | `MULPS XMM1,[RCX]; ADDPS XMM1,[RCX+0x20]; MOVUPS [RCX+0x20],XMM1` | `bp += f*hp` |
| lp update | 0x140c474b9..c0 | `MULPS XMM1,[RCX]; ADDPS XMM1,[RCX+0x30]; MOVUPS [RCX+0x30],XMM1` | `lp += f*bp_new` |
| sr gate | 0x140c474a1, c4, c8 | `MOVSS XMM0,[0x14321b060]; COMISS XMM0,[RCX+0x48]; JBE 0x140c4750b` | 44000 <= sr takes the plain path |
| high, sr >= 44000 | 0x140c4750b | `MOVSS XMM3,[RSP+0x18]` | hp lane 2 (0x10 + 2*4), pre-update |
| high, sr < 44000 | 0x140c474ca..509 | `SUBSS XMM2,[RCX+0x40]; MULSS XMM3,[0x14321b04c]; ... MULSS XMM3,XMM2` | as in the pseudo-code |
| low in | 0x140c47511, 23 | `MOVSS XMM4,[RCX+0x30]; ANDPS XMM4,XMM5` | abs(lp lane 0) |
| mid in | 0x140c47561, 66 | `MOVSS XMM4,[RCX+0x2c]; ANDPS XMM4,XMM5` | abs(bp lane 3), new state |
| re-seed | 0x140c475c1, c4 | `MOV EAX,[RCX+0x24]; MOV [RCX+0x2c],EAX` | after the mid read |
| mid out | 0x140c475e1, e4 | `MOV EAX,[RCX+0x68]; MOV [R8+8],EAX` | unscaled |
| low / high out | 0x140c475d3, 0x140c475f0 | `MULSS XMM0,[0x143184b48]` (0.6) / `MULSS XMM0,[0x14321ad38]` (1.2) | |
| call site | 0x140c3f8c3..d3 | `LEA R8,[RBP-8]; LEA RCX,[RBP+0xd0]; CALL 0x140c47470` | per sample; outputs at RBP-4 (lo), RBP (mid), RBP+4 (hi), abs-added into the chunk sums at 0x140c3f8dd..0b |

## What this means for the 10x mid gap

- The NI code contains **no f scaling** on mid. If Harvesta's mid is about 1/f too large or small, the cause is on the Harvesta side. Implement exactly: one Chamberlin SVF per band, **same raw input for all**, `hp = x - 2*bp - lp`, `bp += f*hp`, `lp += f*bp`; mid = abs(bp) after update, low = abs(lp) after update, high = abs(hp) before update (sr >= 44000). No cascade, no feeding of one stage's output into another.
- Sanity numbers from my script (white noise, 0.1 rms, 48 kHz, before envelopes): mean abs low 0.0055, mid 0.0124, high 0.111. So with this topology the raw mid is only about 2x low and about 1/9 of high on white noise, which is the expected shape of a heavily damped (Q 0.5) band centred at 671 Hz.
- Likely Harvesta-side slips to check (not measured): a band output written as `f*hp` or `f*bp` instead of the bp state itself (would be 11.4x too small at 48 kHz); a mid taken from the 150 Hz or 3 kHz filter's other output; a cascade (mid fed from the low or high residual) instead of parallel filters; an integrator step `bp += hp` with f applied to the output instead of inside the loop (a different filter); or a normalised biquad band-pass (unity peak) in place of the integrator state (peak 0.5, no f).
- The caller loop and post-loop code (0x140c3f890..0x3f9ff) were re-read: chunk means use only abs of the three enveloped values; the 1.8832 / 2.3474 / 0.504 weights only feed the track-wide max (as in part 2). No f scaling there either.

## Loop Recorder behaviour (HV-079)

Source: static analysis of `Traktor Pro 4.exe` 4.4.1 (image base 0x140000000), Native Instruments, covered by the NI blanket agreement. Done 2026-11-16 on a scratch copy of the saved Ghidra project, headless, read-only. Traktor was not run; nothing under Program Files, app/ or tools/ was touched. Pseudo-code is my own wording. Class `LoopRecorder` (`Base\Audio\Decks\Loop\LoopRecorder.cpp`); it plays the loop through an inner `LoopPlayer` deck object (a real deck with its own tempo object). Confidence: high = read from code; medium = inferred; low = guess; not traced = not read.

### Short answers to the six questions

1. **Start quantisation (high).** The first Record press is quantised to the **nearest beat** of the Master Clock (not bar, not immediate). Every audio block the engine copies the Master Clock's *Phase* (value id 0x3f, range -0.5..+0.5 beat) and *Master Tempo* (id 0x40) into the recorder (0x140598ec0 -> 0x1405d5960, fields +0x1b4, +0x1b0). At the press (0x1405d57a0) phase x 60/bpm x sr frames become either a **back-date** (phase >= 0: the recording starts that many frames in the past, read out of a pre-loop ring buffer) or a **wait** (phase < 0: that many input frames are skipped). So the loop always starts on a beat, even when the press is up to half a beat early or late. Overdub is **not** quantised: it starts at once at the loop deck's current position.
2. **Overdub (high).** Off by default. The first pass ends by itself and the loop plays. A Record press on a loop starts overdub at the playhead and it **does not end by itself**: it wraps round the loop again and again (state 4) until Record is pressed again, Play/Pause is pressed, or Undo or Del is used. Traktor's overdub is therefore also open-ended; only the first pass is a single pass.
3. **External mixing (medium).** Source Ext is the external mixer return (source index 2); only Ext gets the latency offset. Main and Cue are taken from two buffers named "Master PreLoopRec" and "Cue Buffer PreLoopRec", the mix **before** the loop is added, so Main and Cue never feed the loop back. There is no ducking or feedback-removal code in LoopRecorder.cpp for Ext or Aux; whether the loop reaches the mixer's return is wiring outside the recorder (not traced).
4. **Tempo (medium).** The loop length is fixed in frames from the Master Tempo **at the press**. The loop deck's tempo is set to that tempo (0x1405d3740) and the recorder reads that deck's position and tempo for progress (0x1405d3e70: progress = deck position x deck tempo / 60 / size), so playback is run by the deck engine, not by a raw frame counter. Whether the deck is sync-locked to the Master Clock after recording (stretch, not resample) is not proven: the sync flag write (deck event 0x53, value 2, in 0x1405d4ad0) was not named. "Follows master tempo by deck sync" is likely, not certain.
5. **Latency (high).** Setting `LoopRecorder.Latency` is in **milliseconds** (x 0.001 x sr, 0x1405d57a0). It applies only when the source index is 2 (Ext). It is added to the skip counter (+0x19c) **after** the playback-start countdown (+0x1a4) has been computed, so the loop starts **playing on the beat** while the last `latency` frames are still being recorded. Net alignment equals Harvesta's `skip`/`lead`; only the moment playback begins differs.
6. **Early stop (high).** There is no early stop. Record pressed again during the first pass (value 0) calls 0x1405d5520, which cancels and resets to empty (0x1405d38e0): the partial take is discarded. The loop is never shortened and never rounded.

### State machine (offsets are LoopRecorder fields)

State field +0x160: 0 empty, 1 loop stopped, 2 loop playing, 3 first pass recording, 4 overdub. Other fields: +0x16a playing flag, +0x168 "loop ready" flag, +0x169 "play wanted", +0x174 loop frames, +0x16c beats in use, +0x170 beats chosen (SIZE), +0x164 undo state (0 none, 1 undo ready, 2 redo ready), +0x158 source (0..3), +0x15c overdub flag, +0x18c decay fraction, +0x194 frames recorded this pass, +0x190 frames to record (loop + 0x40), +0x198 back-date frames, +0x19c skip frames, +0x1a0 read lag, +0x1a4 frames until playback starts.

| State | Event | Action | Next state |
|---|---|---|---|
| 0 | Record on (0x1405d51f0, value != 0) | frames = 60 / master bpm x chosen beats x sr, taken at this instant (0 frames aborts); loop deck tempo = master bpm; play wanted = 1; overdub flag = 0 | 3 |
| 3 | start (0x1405d57a0) | phase >= 0: back-date frames; phase < 0: wait frames; Ext adds latency to the wait; countdown to playback = wait - backdate + loop frames | 3 |
| 3 | each block (0x1405d4c80 -> 0x1405d3a40) | copy the input into the loop buffer (no mix) | 3 |
| 3 | countdown reaches 0 | loop ready; playback starts if play is wanted (0x1405d4ad0); the 0x40-frame tail is recorded after playback has started | 2 (1 if Play was switched off meanwhile) |
| 3 | Record off (value 0) | cancel, discard, reset | 0 |
| 3 | Play/Pause off | clears "play wanted": loop is kept but does not start by itself | 3 |
| 1 or 2 | Record on | undo copy = whole loop (+0x164 = 1, redo lost); playback starts if stopped; overdub starts at the deck's current position, no quantise; Ext adds latency skip | 4 |
| 4 | each block | new = old x (1 - decay) + input, per sample, in place (0x1405d3a40); at the loop end it wraps and keeps going | 4 |
| 4 | Record off, Play/Pause off, Undo/Redo, Del | overdub stops; the loop keeps what was written | 2 or 1 |
| 1 / 2 | Play/Pause (0x1405d5190) | toggles playback (0x1405d4ad0 resets the position counter +0x1ac to 0 and sends the deck its start events) | 2 / 1 |
| any, +0x164 != 0 | Undo/Redo (0x1405d56f0) | stops overdub, **swaps** the loop buffer with the backup, +0x164 toggles 1 <-> 2; one level; unavailable until the first overdub | same |
| any | Del (0x1405d38e0) | stops overdub, loop frames = 0, undo cleared, playback stopped | 0 |
| any | SIZE (0x1405d5110) | sets the next size only: 4, 8, 16 or 32 (table 0x1619994c0..cc, default 4); an existing loop keeps its length | same |
| any | Source (0x1405d54e0) | 0..3; 2 = Ext | same |

Other rules:
- Record is refused (with a message) when a loaded deck holds a streaming-service track (0x1405aacf0, strings IDS_STREAMING_RECORD_RESTRICTION_*).
- Dry/Wet: value clamped 0..1 and stored as 2x^2 (0x1405d5140, 0x1405d4ad0; 1.0 @0x143172058). The mixer code that consumes that gain was not found, so Harvesta's law (dry = min(1,2(1-x)), wet = min(1,2x)) is neither confirmed nor refuted (low).
- Overdub decay: `LoopRecorder.OverdubDecay` percent x 0.01 applied every pass as in section 1. Code default 0.
- Buffers: 32-bit float, separate L and R, temp buffer capacity 0x100000 frames (assert in 0x1405d3a40). Maximum loop length not read (not traced).
- Quirk: each pass records loop frames + 0x40 (64) and overdub restarts at 0 after that, which may slip about 1.5 ms per wrap. Unresolved (low). Do not copy.

### Harvesta differs (app/src/looprec.rs)

1. `record_button`, `State::Empty`: starts at once. Traktor starts on the **nearest master beat** (back-dated by up to half a beat from a pre-loop buffer, or waits). Needs the master phase (-0.5..+0.5 beat) passed in with the bpm, and either a history ring of the input (back-date) or a wait counter (like `skip`). This is the "doesn't line up with sync" cause.
2. `record_button`, `State::Recording`: stops early and keeps a loop of any length. Traktor **cancels and empties** (never a short loop, never rounded).
3. `record_button`, `State::Ready`: toggles overdub, starts it at the playhead unquantised, and also starts playback if stopped: matches. Overdub that never ends by itself also matches Traktor. Ending overdub on Play/Pause (`play_button`) matches.
4. `tick`, `State::Recording`: matches (auto-stop at SIZE beats, then play). Ext: Traktor starts playing on the beat while the latency frames are still being recorded; Harvesta waits then plays from offset `lead`: same alignment.
5. `frames_for` is used only at the press and `len`/`pos` stay in frames, so a master tempo change makes the loop slide. Traktor runs the loop through a deck whose tempo is set to the master tempo at record time (follow-master: medium).
6. `play_button`: continues from `pos`; Traktor resets its position counter on play start (restart from the loop start, medium).
7. `play_button`: no "disarm first-pass autoplay" (Pause during the first pass keeps the loop but it does not start).
8. `undo_redo`, `delete`: match (one-level swap, Undo also ends overdub, Del clears undo; `has_undo` set when overdub starts).
9. `tick`, overdub: line 256 `keep = decay / 100` is inverted against 0x1405d3a40 (keep = 1 - decay/100). The spec says HV-110 fixed this; confirm the working-tree looprec.rs has the fix.
10. Dry/Wet law and Ext/Aux feedback are untested against Traktor (see above).

Not traced: the sync flag on the loop deck, the dry/wet consumer, the maximum loop length, the UI mapping from the Record button to value 1 or 0 (assumed 1 when idle or playing, 0 while recording or overdubbing), and the sign convention of the Master Clock phase (assumed positive = after the beat, from its use as a back-date).
