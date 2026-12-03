# Combine Pro: choosing one scripting language

Research date: 2026-11-13. First pass: about 13 searches. Second pass (validation by an independent checker, same day): primary sources opened for the main claims. See the final section "Validation pass (2026-11-13)".

Labels used everywhere. "(src)" = a fact read from a primary source (official docs, repository, crates.io, docs.rs). "(measured)" = a number read from a benchmark, with its source named. "(estimate)" = an estimate, not measured. "(unverified)" = not confirmed from a primary source; treat as a lead only. "(judgement)" = an opinion, for example a score.

## Summary (10 lines)

1. Recommendation (holds after validation): use **Luau** (the Lua dialect from Roblox) through the Rust crate **mlua** as the ONE scripting language.
2. Why: built-in sandbox mode, built-in interrupt callback for time budgets, host-set memory cap, optional gradual types, MIT licence, short readable Lua-style syntax. All confirmed from primary sources (src). It is also the fastest of the script engines in the only Rust-embedding benchmark found: 11.82 ms vs 15.47 ms for Lua 5.5 and 36.38 ms for QuickJS (measured, script-bench-rs; the author is the mlua author).
3. Fallback: mlua also builds plain **Lua 5.4** (and 5.5) with the same Rust API, so the choice can be reversed with a Cargo feature. Caveat: the Luau-only calls (`sandbox`, `set_interrupt`) are not there on Lua 5.4. On Lua 5.4 the time budget uses `set_hook` with an instruction count, and the sandbox is built by hand (src, docs.rs).
4. Not chosen: LuaJIT (Lua 5.1 only, JIT is hard to budget and sandbox), JavaScript engines (3x slower on the one benchmark, no built-in sandbox mode, less Lua-like), Python (heavy, unsafe to sandbox), Rhai/Rune/Koto (small communities; Rhai and Koto were the slowest in the benchmark).
5. Second path worth adding LATER, not now: WebAssembly (wasmtime fuel or epochs) for heavy compiled extensions. It was the fastest in the benchmark (2.71 ms).
6. No second path for other tools' scripts in v1: "convert their mapping data" beats "run their language".
7. Best import value for least effort: (a) read Traktor TSI mappings: a community spec and an MIT Python library exist, but the spec only covers Traktor Pro 2.x and no source says it matches Pro 3 or 4 files, so test with a real file first; (b) read VirtualDJ mapper XML (needs the matching controller definition file too) and translate its simple actions; (c) read Mixxx XML mappings. Treat Mixxx JavaScript as a manual-port job.
8. Biggest risks: Luau needs a C++ build step on Windows (MSVC 2017 or later is supported by Luau; confirm on the real toolchain). mlua says it cannot promise absolute safety (large unsafe core). Luau's sandbox is not formally proven. A one-day proof of concept covers the build; the Rust-side checks are in 4.6.
9. Proof of concept must measure: start-up per script, Rust-to-script call cost, 1000 events/s controller load, memory per instance, worst pause, on the low-spec laptop. No published number exists for Luau state start-up or memory per state.
10. Familiarity: Lua is the common choice for small embeddable music scripting (REAPER 5.4, Renoise, Norns, TouchOSC (5.1-based), Reason codecs, grandMA3 (5.4.8)). Max 9 Lua is NOT supported by anything I found. Luau is close to Lua 5.1, so TouchOSC-style scripts port best; Lua 5.3 and 5.4 features may be missing.

**Recommendation in one sentence:** Embed Luau via mlua with the interrupt callback as the time budget, one Luau state per script (sandbox on, memory limit set), and import other tools' mapping data (Traktor TSI, VirtualDJ XML, Mixxx XML) rather than running their languages.

**Decision gate for the owner:** if running unmodified Mixxx JavaScript mappings matters more than speed and built-in sandboxing, QuickJS-NG via rquickjs is the right choice instead. Even then a Mixxx-API shim is needed, and Mixxx scripts are GPLv2 (src, Mixxx README), which affects what can be copied into a non-GPL product.

---

## Part 1. Candidates compared

### 1.1 Main table

Columns: licence | latest release seen | size added | start-up per instance | speed | GC | budget method.

| Candidate | Licence | Latest release seen (src) | Size added | Start-up per instance | Speed | GC | Budget / limit method |
|---|---|---|---|---|---|---|---|
| Lua 5.4 / 5.5 (mlua) | Lua: MIT; mlua: MIT | mlua 0.12.2, 2026-10-03 (src, crates.io); Lua 5.5 added in 0.11.6 (src) | PUC Lua host binary 1.6 MB, RSS 2.3 MB at 1 VM (measured, luavts, Zig host) | 16.1 us p50 (measured, luavts) | Sort Rust objects: 15.47 ms (Lua 5.5) (measured, script-bench-rs) | Incremental (default) or generational, both with tunable parameters (src, Lua manual); mlua `gc_set_mode` | `set_hook` with instruction count (not with Luau); `set_memory_limit` (src, docs.rs) |
| LuaJIT (mlua) | MIT | rolling upstream (unverified) | host binary 368 KB, RSS 2.7 MB (measured, luavts) | 33.0 us p50 (measured, luavts) | Fastest by far when JIT runs: ai_tick 23.6 us vs 375.6 us for PUC Lua 5.4 (measured, luavts) | Lua 5.1 style incremental | Hooks work; JIT interaction unverified; mlua has a `luajit` feature (src) |
| Luau (mlua) | MIT (Luau, Roblox 2019-2026; mlua; luau0-src) (src) | Luau weekly releases: 0.741 (2026-10-02) to 0.746 (2026-11-07) (src, GitHub); mlua 0.12.2 bundles Luau 0.740 (src, changelog) | ~1 MB (estimate). Luau's own page gives only "hot loop and builtins about 16 KB on x64" (src), not the total | not measured by anyone I found (unverified); Lua 5.4's 16.1 us is a lower-bound hint only | Sort Rust objects: 11.82 ms (measured, script-bench-rs); about 15 to 24 percent faster than PUC Lua (measured: 15.47 vs 11.82 ms; ulua table 1.02 vs 1.17, author of a rival implementation) | Incremental only, PID-paced, tunable; no generational mode; no hard pause bound stated (src, luau.org/performance) | `set_interrupt` (Luau only); `set_memory_limit`; `sandbox(true)` (src, docs.rs); optional `luau-jit` feature (src) |
| QuickJS-NG (rquickjs) | MIT (QuickJS-NG: Bellard, Gordon, Noordhuis, Ibarra Corretge; rquickjs MIT) (src) | rquickjs 0.14.0, 2026-09-18 (src); QuickJS-NG v0.18.0, 2026-11-01 (src) | host binary 5.6 MB, RSS 3.1 MB at 1 VM (measured, luavts) | 75.5 us p50 (measured, luavts); 4.7x Lua 5.4 | Sort Rust objects: 36.38 ms, 3.1x Luau (measured, script-bench-rs); ai_tick 681.8 us, 1.8x PUC Lua 5.4 (measured, luavts) | Reference counting plus cycle collector (src, rquickjs `run_gc`); max GC pause 297.6 us, similar to Lua 5.4's 344.2 us (measured, luavts) | `set_interrupt_handler` returning true raises an uncatchable exception; `set_memory_limit` (ignored with a custom allocator); `set_max_stack_size` (src, docs.rs) |
| Boa | MIT or Unlicense (unverified) | boa 0.22.0 (src, script-bench-rs) | ~3 to 5 MB (estimate) | high (estimate) | 79.99 ms, 6.8x Luau (measured, script-bench-rs) | Tracing GC | limits unverified |
| V8 (rusty_v8 / deno_core) | MIT (unverified) | not checked | RSS 20.2 MB at 1 VM, host binary 36.6 MB (measured, luavts) | 604.8 us p50 (measured, luavts) | JIT: ai_tick 15.2 us (measured, luavts) | Generational, concurrent; max pause 2.57 ms (measured, luavts) | termination API (unverified); heavy |
| Hermes | MIT | no Rust binding found (unverified) | n/a | n/a | n/a | n/a | n/a |
| Rhai | MIT or Apache-2.0 | rhai 1.26.1 (src, script-bench-rs) | ~500 KB (estimate) | very fast (estimate) | 112.02 ms, 9.5x Luau, the slowest of nine (measured, script-bench-rs) | No tracing GC | `set_max_operations`, `on_progress` returning a stop token (src, rhai.rs book, first pass) |
| Rune | MIT or Apache-2.0 | 0.13.x seen on a release page (first pass; not in current script-bench-rs) | ~1 MB (estimate) | low | medium (estimate) | Reference counted | unverified |
| Koto | MIT | koto 0.16.1 (src, script-bench-rs) | ~600 KB (estimate) | low | 49.33 ms, 4.2x Luau (measured, script-bench-rs) | Reference counted | unverified |
| Roto (not in first pass) | not checked | roto 0.12.0 (src, script-bench-rs) | n/a | n/a | 12.04 ms (measured, script-bench-rs); not evaluated for readability, sandbox or budget | n/a | not checked |
| Wren | MIT | Rust binding not confirmed (unverified) | ~100 KB (estimate) | very low | fast interpreter (vendor page, unverified) | Tracing, small | no built-in budget (unverified) |
| Python (PyO3 / RustPython) | PSF / MIT | n/a | 5 to 30 MB (estimate) | 10 to 50 ms (estimate) | slow | Ref counting plus cycle GC | No real sandbox (widely known, unverified here); GIL |
| WebAssembly (wasmtime) | Apache-2.0 with LLVM exception | wasmtime 49.0.2 (src, script-bench-rs) | 10+ MB (estimate) | sub-ms to ms (estimate) | 2.71 ms, the fastest of nine; the guest is compiled Rust, so this is not a scripting-language number (measured, script-bench-rs) | none in the VM | Fuel or epoch interruption (first-pass docs.wasmtime.dev; not re-checked) |
| WebAssembly (wasmi) | MIT or Apache-2.0 | wasmi 2.0.0 (src, script-bench-rs) | ~1 MB (estimate) | low | 7.04 ms (measured, script-bench-rs) | none | fuel (unverified for 2.0) |
| Starlark (starlark-rust) | Apache-2.0 | not checked | ~2 MB (estimate) | low | slow-medium | Frozen heaps | designed for hermetic eval (unverified) |
| Gluon / Dyon | MIT or Apache-2.0 | not checked | n/a | n/a | n/a | n/a | n/a |

Sizes marked estimate are NOT measured. The proof of concept (4.6) must replace them. The luavts numbers come from a Zig host on unstated hardware and a game-style workload; they show order of magnitude only.

### 1.2 Benchmarks found

Measured numbers, with who ran them:

**A. script-bench-rs (github.com/khvzak/script-bench-rs)** - author is the author of mlua, so NOT independent of the Lua and Luau candidates. Read from the result image (the README text has no numbers). Machine: Apple M5 Max, macOS, rustc 1.99.0. Versions: mlua 0.12.2 (Lua 5.5 and Luau), rquickjs 0.14.0, rhai 1.26.1, koto 0.16.1, boa 0.22.0, roto 0.12.0, wasmi 2.0.0, wasmtime 49.0.2. One benchmark only: "Sort Rust objects" (sorting a list of Rust-owned objects from script; interop-heavy). Lower is better.

| Engine | Time (ms) | Ratio to Luau |
|---|---|---|
| wasmtime | 2.71 | 0.23x |
| wasmi | 7.04 | 0.60x |
| mlua Luau | 11.82 | 1.00x |
| roto | 12.04 | 1.02x |
| mlua Lua 5.5 | 15.47 | 1.31x |
| rquickjs | 36.38 | 3.08x |
| koto | 49.33 | 4.17x |
| boa | 79.99 | 6.77x |
| rhai | 112.02 | 9.48x |

Limits: one workload; Lua 5.4 is not in this run (5.5 is); Apple silicon, not a low-spec Windows laptop; no start-up or memory columns.

**B. luavts (github.com/trashguy/luavts)** - a hobby benchmark by a third party. It is independent of every candidate's author. Hardware not stated in the README. Luau is NOT included. Zig host.

| Runtime | RSS at 1 VM | VM start-up p50 | Host binary | Host to script call, empty fn | ai_tick p50 (5,000 agents) | GC pause max |
|---|---|---|---|---|---|---|
| PUC Lua 5.4.8 | 2.3 MB | 16.1 us | 1.6 MB | 18 ns | 375.6 us | 344.2 us |
| LuaJIT 2.1 | 2.7 MB | 33.0 us | 368 KB | 10 ns | 23.6 us | 153.6 us |
| QuickJS-NG | 3.1 MB | 75.5 us | 5.6 MB | 12 ns | 681.8 us | 297.6 us |
| V8 | 20.2 MB | 604.8 us | 36.6 MB | 80 ns | 15.2 us | 2.57 ms |

At the highest allocation pressure QuickJS-NG missed a 60 Hz tick budget on 90.8 percent of ticks (1090 of 1200); PUC Lua, LuaJIT and V8 on 0 percent (measured, luavts).

**C. rilua documentation (rilua.readthedocs.io)** - the project is a rival Lua implementation, so not independent. Ryzen 7 8840U, release builds, median of 10 runs. mlua (PUC Lua inside) vs PUC Lua: fib(35) 652 ms vs 670 ms; 1M-iteration loop 7 vs 6 ms; closures 13 vs 14 ms (measured). Meaning: mlua adds no visible cost on pure-script code. Luau: qualitative claims only there.

**D. ulua announcement (Rust users forum; a Luau reimplementation, so not independent).** Apple M2 Max. Geometric-mean ratio, lower is faster: C++ Luau interpreter 1.02, Lua 5.4 1.17, C++ Luau JIT 0.57, LuaJIT JIT 0.16 (measured, one author). So Luau's interpreter is about 15 percent faster than Lua 5.4, and LuaJIT is about 7 times faster than either interpreter.

**E. arXiv 2601.16670 "The Green Side of the Lua"** (academic, independent). The best LuaJIT is about 7 times faster than the best Lua interpreter, and uses about 7 times less energy. Luau is not covered (src, abstract only).

**F. Luau's own page (luau.org/performance)** - vendor claims: noticeably faster than Lua 5.x including 5.4; compiles about 950K lines per second on one core of a Ryzen 5900X. No benchmark names, no method (src). Treat as unverified claims; items A and D back the direction, not the size.

**G. Wren performance page and plb2** - not re-opened in the second pass (unverified).

Gaps: no independent benchmark of Luau start-up, memory per state, or controller-style load (many tiny calls). Closest hint: empty host-to-script call 10 to 18 ns on Lua-class VMs (measured, luavts), so 1000 events per second is far below any limit for Lua-class engines and QuickJS (estimate, but consistent with the data).

### 1.3 Other criteria

| Candidate | Rust call and data passing | Error isolation | Hot reload | Tooling | Readability for non-programmers | Windows |
|---|---|---|---|---|---|---|
| Lua 5.4 / LuaJIT / Luau via mlua | Very good: `create_function`, UserData, async via coroutines (src README); `send` feature makes `Lua` Send + Sync (src) | Callback errors become Rust `Result` (`CallbackError` with traceback); Rust panics inside callbacks are wrapped into Lua errors and 0.12.2 fixed state corruption there (src README, changelog); one Lua state per script isolates; an interrupt error unwinds the script | Easy: drop the state, create a new one | Lua: LuaLS (unverified). Luau: `luau-analyze` (src), luau-lsp (MIT, 565 stars, pushed 2026-11-11) (src); community DAP debugger "luau-debugger" is weak (38 stars, no licence listed, last push 2026-04) (src, GitHub) | Good; Luau adds `continue`, compound assignment, optional type hints | Good; Luau builds C++ through the `cc` crate (src); Luau supports MSVC 2017 or later (src); mlua CI runs on Windows (src) |
| QuickJS-NG / rquickjs | Good, typed conversions, Promises to futures | Good (runtime per script; interrupt is an uncatchable exception) (src) | Easy | Best editor support of all (TypeScript, VS Code) | Medium: braces, semicolons, `this`, async | Bindings for GNU and MSVC; the MSVC x86_64 target is marked experimental in rquickjs (src README) |
| Boa / V8 | Good / heavy | Good | Easy | Same as JS | Same | Good; V8 builds are big |
| Rhai | Very easy | Strong | Easy | Weak (unverified) | Good; looks like Rust or JS | Good |
| Rune / Koto | Good | Good | Easy | Weak (unverified) | Medium | Good |
| Python | PyO3 good | Poor sandbox | Hard | Excellent | Good | Needs bundled runtime |
| Wasm | Verbose: ABI, linear memory | Excellent | Easy | Depends on guest language | Poor for non-programmers | Good |
| Starlark | Good | Excellent | Easy | Some | Python-like | Good |

### 1.4 Familiarity among musicians and DJs

From Part 2: JavaScript is used by Mixxx, Bitwig (with Java), Logic Scripter, Cubase (ES5), Max, Open Stage Control, QLC+ 5. Lua is used by REAPER (5.4), Renoise, Norns/monome, TouchOSC (5.1-based), Reason remote codecs, grandMA3 (5.4.8). Python is used by Ableton remote scripts (unofficial) and FL Studio. Rhai, Rune, Koto, Wren, Starlark: no music-tool use found. This counts tools, not users.

---

## Part 2. What audio and music tools use for scripting

Corrected in the validation pass. Counts of public scripts remain unverified.

| Tool | Language | What scripts do | Public volume | Licence of scripts |
|---|---|---|---|---|
| Mixxx | JavaScript run by Qt QJSEngine since 2.4, ES7 without modules (src, Mixxx wiki); `<scriptfiles>` entry with `functionprefix` names the object whose `init` and `shutdown` run (src). Typings: `engine-api.d.ts` plus four more `.d.ts` files, used with a `jsconfig.json` (src, Mixxx news 2024-08-18) | Controller mappings: XML (MIDI-to-control table, LED outputs) plus JS for anything complex (src) | The listing I read (truncated) already shows at least 53 `.midi.xml`, 6 `.hid.xml`, about 43 `.js`; "over 100" is plausible but unconfirmed. Includes an Xone:K2 mapping | Mixxx itself: GPLv2 (src README); GitHub shows no licence id; per-file licence unverified |
| VirtualDJ | VDJscript: its own action language for skins, shortcuts and mappers (src, wiki). Verbs; `&` chains; `?` and `:` branch; parameters typed as text, boolean, time (ms), beat (bt), integer, decimal, percent (src). Brackets group commands into threads (src) | Mapper XML: root `<mapper device version author date priority>`, one `<map value= action=>` per control; the `value` names come from a separate controller definition file (src) | all makers ship mappers (unverified) | Proprietary; sharing via the VirtualDJ addons upload (src: wiki links exist) |
| Traktor | No user scripting (not confirmed from an official page, unverified). Mappings in TSI files: XML with one base64 binary attribute in a TLV structure, reverse engineered by the community for Traktor Pro 2.x (src) | Mappings only | Many on the DJ TechTools maps site (first pass) | Mixed |
| Serato, rekordbox, Engine DJ, djay | Not checked (unverified) | n/a | n/a | n/a |
| Ableton Live | Python MIDI Remote Scripts: unofficial and undocumented by Ableton; community documentation for Live 9 to 12; Live 12.1 moved the embedded Python to 3.11.6, so compiled scripts must be rebuilt (community posts, src). Max for Live: Max `js` object is JavaScript (src, Sound on Sound review of Max 9). Lua in Max 9: no evidence found | Control surface scripts; devices | Hundreds (unverified) | Mixed |
| Bitwig | Two formats, both documented by Bitwig: `.js` (JavaScript) and `.bwextension` (Java) (src, bitwig.com install guide). A forum post says JS is deprecated; no official statement found (unverified) | Controller extensions | Hundreds (unverified) | Bitwig's example extensions repo: MIT (src, GitHub) |
| REAPER | ReaScript: EEL2 (built in), Lua 5.4 (built in; 5.3 up to REAPER 6.x), Python (separate install, enable in preferences) (src, reaper.fm). C++ is not part of ReaScript (the page lists three languages) | Actions, tools, UI | Thousands (unverified) | Mixed |
| Renoise | Lua tools in `.xrnx` packages with a manifest and an ApiVersion (src, Renoise scripting guide; Lua version not confirmed, one page hints 5.1) | Tools, MIDI | Hundreds (unverified) | Mixed |
| Reason | Lua remote codecs plus `.remotemap` files; the full API sits behind a Remote SDK application (src, Reason Studios page; community docs partial) | Remote control maps | Dozens (unverified) | Mixed |
| FL Studio | Python MIDI scripting, `.py` files in the user data folder, no Python install needed (src, official manual) | Controller scripts | Dozens (unverified) | Mixed |
| Logic Pro | Scripter plug-in: JavaScript (src, Apple guide, one line seen) | MIDI processors | Dozens (unverified) | Mixed |
| Cubase | MIDI Remote API: ES5 JavaScript, API v1.3, scripts have driver setup, surface layout, host mapping (src, Steinberg docs). "Sandboxed, MIDI ports only, 50 to 100 functions" is a forum figure (unverified) | Controller mapping | Growing (unverified) | Mixed |
| Max/MSP | JavaScript (`js` object, V8-based engine in Max 9, `node.script` for Node) (src, Sound on Sound review). Lua in Max 9: no evidence | Logic inside patches | Very many | Mixed |
| Pure Data, SuperCollider, TidalCycles, Sonic Pi | Not checked (unverified) | Music generation | Large | Mostly open |
| Norns / monome | Lua scripts, with SuperCollider engines (src, monome docs; docs point to the Lua 5.3 manual) | Apps for the instrument | Hundreds (unverified) | Mostly open |
| TouchOSC | Lua based on Lua 5.1 with back-ported bitwise ops and basic UTF-8; each control script runs in its own Lua context; long-running scripts are terminated in control surface mode; invalid API use default changed from ERROR to WARN (src, Hexler manual via search) | UI logic | Hundreds (unverified) | Mixed |
| Open Stage Control | JavaScript: custom module (Node, no runtime `require`) and widget scripting properties (src, project docs via search) | UI logic | Dozens (unverified) | Mostly open |
| QLC+ | QLC+ 4: its own keyword-style script language. QLC+ 5: JavaScript with an `Engine` object (src, docs and forum; some sources old) | Lighting | Unknown | Mixed |
| grandMA3 | Lua 5.4.8 with standard libraries; plugins in the Plugins Pool, exported as XML; `HelpLua` command dumps all API functions to a text file; MA support does not support plugins or Lua scripts; plugins may need rewriting between software versions (src, MA Lighting manual 2.5/2.4) | Lighting | Unknown | Mixed |
| Teenage Engineering, Elektron | Not checked (unverified) | n/a | n/a | n/a |
| Hammerspoon | Not checked (unverified) | Macros | Large | MIT |

Reading the table: the DJ market splits in two. Open tools (Mixxx) use JavaScript. Closed tools (VirtualDJ, Traktor) use data formats or their own action language. Lua is the common choice where the app wants small, fast, embeddable scripts (REAPER, Renoise, Norns, TouchOSC, grandMA3, Reason). Lua versions in the wild differ (5.1 to 5.4), so "Lua scripts run on Luau" is only partly true.

---

## Part 3. Importing from other tools

### 3.1 What can be imported

| Source | Format | Importable? | Effort (estimate) | Notes |
|---|---|---|---|---|
| Traktor mappings | TSI: XML wrapper plus base64 binary in TLV (src) | Yes, as data: parse to a neutral "control to function" table | Medium (1 to 2 weeks) | Public spec: community wiki, Pro 2.x only, MIT (src, ivanz/TraktorMappingFileFormat). Python library py-ni-traktor-tsi 0.2.0, 2026-03-02, MIT; reads and writes TSI; its page does not name supported Traktor versions and uses an X1 MK2 as its example (src, PyPI). No public source says the format is unchanged in Traktor Pro 3 or 4; users report old TSI files not working in Pro 4 without cause given (search results). Test with the owner's real Traktor 4.4.1 file before planning. |
| VirtualDJ mappers | XML; each `<map value action>`; actions are VDJscript strings; control names defined in a separate controller definition file (src) | Partly | Medium; simple actions translate 1 to 1; chained and conditional strings (`&`, `?:`) need a small parser | VDJscript is documented on the wiki (src). Official list of VirtualDJ hardware shows "Ni KONTROL X1" (revision not stated) (src); forum posts say the MK1 works only with the factory MIDI template (unofficial). No VirtualDJ mapper for the Xone:DB2 found; a forum thread says the DB4 is mappable but not on the supported list (unofficial). |
| Mixxx mappings | XML plus JS (src) | XML part: yes. JS part: no automatic route | XML: small. JS: a Mixxx-style API shim, large and ongoing (estimate) | XML-only mappings cover basics; most controllers need JS for LEDs, VU meters, SysEx (src, Mixxx wiki). Mixxx has an Xone:K2 mapping; no Xone:DB2 mapping seen in the part of the listing read. |
| Serato, rekordbox | Not checked (unverified) | Unknown | n/a | |
| Bitwig / Cubase JS | Host-specific APIs (src) | No | Not worth it | APIs describe a DAW, not a DJ engine. |
| Ableton Python remote scripts | Python against Live's internals | No | Not worth it | |
| Generic MIDI-learn exports | Varies | Per tool | Small each | Only if a format is public. |

### 3.2 Compatibility layers

- A Mixxx-style API layer: feasible in principle; Mixxx publishes typings for its API (src), which helps scope the shim. Effort unmeasured (estimate). Best as a second phase, only if the owner wants to run existing Mixxx scripts. With Luau the scripts must be ported by hand; only a JavaScript engine runs them as they are.
- A VDJscript translator: feasible and the cheapest "run theirs" path, because it is a small command language (src). Translate to Combine Pro commands at load time, not by embedding an interpreter.
- A TSI reader: feasible with the published spec and the MIT library as a reference; it is a data import, not a language. Version coverage must be tested.

### 3.3 Translate languages, or run theirs, or convert data?

Language-to-language translators are not realistic. The practical choices: convert mapping DATA (best), run their language behind a shim (only Mixxx JS, only if demand is real), or do nothing. A mapping is mostly a table (control, action, parameters, LED rule). That table is the neutral import target; scripts are only for logic that does not fit a table. Check the licence of any script before copying it.

### 3.4 What the Xone:DB2 offers over MIDI (Allen & Heath user guide, read through a third-party mirror; the manufacturer site returned an error)

- A mixer with a 16-channel USB 2.0 sound card at 48 kHz, 24 bit: 8 outputs (4 stereo pairs) from the computer, 8 inputs back (src).
- Nearly all front-panel controls send MIDI when used. The exceptions are the Mic/Line switch, mic gain and headphone level, which are analogue (src).
- The guide lists messages on MIDI channel 16, with CC numbers for EQ, trim, faders and the FX unit, and notes for buttons (src, partial; the table extracted poorly, so a per-control list needs the PDF).
- All illuminated buttons can be lit or cleared by MIDI from the computer (src).
- A "MIDI SHIFT" mode disconnects the FX type, FX select and global encoder controls from the mixer so they only send MIDI (17 independent controls) (src).
- Internal MIDI clock can be enabled, default channel 16 (src).
- Not stated in what I read: which USB endpoint carries the MIDI, and exact latency. Check on the device.

### 3.5 Recommended import order (the owner uses X1 MK1 and Xone:DB2)

1. Neutral mapping table in Combine Pro (control, action, parameters, shift layer, LED rule) that scripts can also read and write.
2. TSI reader, for the X1 MK1 and the owner's existing Traktor work. Gate: prove it on one real Pro 4.4.1 file.
3. VirtualDJ mapper XML with a small VDJscript translator, plus its controller definition files. Do not count on a ready-made DB2 mapper; the DB2 is better mapped natively from its published MIDI list.
4. Mixxx XML, then a hand-ported subset of Mixxx JS.
5. Defer a Mixxx JS compatibility runtime and any other tool.

---

## Part 4. Recommendation

### 4.1 Scoring (1 poor to 5 excellent; judgement, updated with the measured data)

| Criterion | Luau | Lua 5.4 | LuaJIT | QuickJS-NG | Rhai | Wasm | Python |
|---|---|---|---|---|---|---|---|
| Speed and lightness | 4 | 4 | 5 | 3 | 2 | 4 (size 2) | 1 |
| Bounded pauses | 3 | 4 | 3 | 3 | 5 (no GC) | 5 | 2 |
| Sandbox and budget | 5 | 3 | 2 | 4 | 4 | 5 | 1 |
| Easy to embed in Rust | 4 | 5 | 4 | 4 | 5 | 3 | 3 |
| Readability for others | 4 | 4 | 4 | 3 | 4 | 2 | 5 |
| Familiarity in music | 4 | 4 | 4 | 4 | 1 | 1 | 4 |
| Import value | 3 | 3 | 3 | 4 (Mixxx JS) | 1 | 1 | 2 |
| Licence | 5 | 5 | 5 | 5 | 5 | 5 | 4 |

Change from the first pass: Luau "bounded pauses" 4 to 3. Luau has no generational mode and states no hard pause bound; Lua 5.4 has both modes. No pause was measured for Luau.

### 4.2 Choice (holds)

Luau via mlua. Reasons, all re-checked against primary sources:

- Sandbox is a first-class feature: `io` and `package` removed, `os` cut to clock/date/difftime/time, `debug` cut to traceback/info, library tables and globals read-only, bytecode rejected by `loadstring`, `collectgarbage` limited to "count" (src, luau.org/sandbox). mlua exposes it as `Lua::sandbox(true)` (src). With Lua 5.4 you build this yourself.
- The interrupt callback is the time budget: the VM calls it "eventually", at function calls and loop iterations; mlua's `set_interrupt` can return an error that stops the running script, or yield (src). Use a clock check inside it (design, not a quote). Caveat from Luau: one long C function can delay the interrupt, so keep Combine Pro's host functions short.
- A host-side memory limit exists per state (`set_memory_limit`, returns `MemoryError` when exceeded) (src). Luau notes that limits are off by default and harder when the host API is large.
- Speed: fastest scripting engine in the one Rust-embedding benchmark (11.82 ms; 1.31x faster than Lua 5.5, 3.1x faster than QuickJS; measured, author is the mlua author).
- Syntax is readable to non-programmers and close to Lua; gradual types and `luau-analyze` / luau-lsp give errors before a gig (src).
- Licence is MIT for Luau, mlua and luau0-src (src).
- Maintenance: Luau ships weekly (six releases from 2026-10-02 to 2026-11-07), and mlua tracks it (0.12.2 bundles 0.740) (src).
- Reversible: change a Cargo feature to `lua54`. API difference to plan for: `set_interrupt` and `sandbox` are Luau-only, `set_hook` is not available under Luau (src).

Cost to accept: no JIT by default (`luau-jit` is an optional feature; its interaction with the interrupt and sandbox is not verified), Luau lacks `__gc` (src), Luau is Lua 5.1-derived and not byte-for-byte Lua 5.3 or 5.4, a C++ build is needed on Windows, the sandbox is "not formally proven" (src), and mlua itself "does not provide absolute safety" and contains much unsafe code (src README).

### 4.3 Luau vs Lua 5.4 vs JavaScript on the owner's criteria

| Criterion | Luau | Lua 5.4 (mlua) | JavaScript (QuickJS-NG) |
|---|---|---|---|
| Fast | Best of the three (11.82 ms; about 15 to 24 percent faster than Lua) | Good (15.47 ms for 5.5; start-up 16 us) | 3.1x slower than Luau; 1.8x slower than Lua 5.4 on another test; start-up 4.7x Lua, still 75 us |
| Efficient and light | Medium; sizes unmeasured | Lightest (2.3 MB RSS, 1.6 MB host) | RSS 3.1 MB; host binary 5.6 MB; still small |
| Sandbox | Built in | Manual | Manual; interrupt and memory cap exist |
| Time budget | Interrupt callback (precise, cheap) | Instruction-count hook | Interrupt handler |
| GC tail | Incremental only | Incremental or generational | Ref count plus cycle collector; missed a 60 Hz budget on 90.8 percent of ticks under heavy allocation (measured, luavts; a game-style workload) |
| Readable by others | Good | Good | Medium for non-programmers; best editor tools |
| Bring in others' scripts | Data import; no script runs unchanged | Same | Only engine that can run Mixxx JS, after a shim |
| Maintenance | Weekly releases, Roblox | Lua stable; mlua active | QuickJS-NG v0.18.0 (2026-11-01); rquickjs 0.14.0 |

Verdict: Luau wins on the first three of the owner's four criteria. JavaScript wins only on "run Mixxx scripts as they are", and that still needs a shim and a GPL decision. Lua 5.4 is the safe fallback.

### 4.4 Second path

- WebAssembly: add later, only if a real need shows up. Strongest isolation, clean budget (fuel or epochs, first-pass docs), fastest in the benchmark; poor for non-programmers.
- Compatibility runtime for another tool's scripts: not in v1. If done, make it a Mixxx-style API shim over the same runtime, after the data importers.

### 4.5 What I would not choose

- LuaJIT: Lua 5.1 only; frozen; about 7 times faster than the interpreters when JIT runs (measured, luavts, arXiv), but the JIT fights with budgets and sandboxing (unverified).
- V8 / deno_core: 20 MB RSS, 36.6 MB binary, 605 us start-up (measured, luavts).
- Python: large runtime, no safe sandbox, slow start-up.
- Boa, Koto, Rhai: 4x to 9x slower than Luau on the one benchmark (measured).
- Rune, Wren, Gluon, Dyon: small user bases; zero music-tool use found; maintenance unverified.
- Starlark: no loops or recursion by default (first-pass claim, unverified).
- Roto: new to this list, 12.04 ms; not evaluated.
- QuickJS-NG is the runner-up if Mixxx JS import matters more than speed and built-in sandboxing.

### 4.6 Risks

- Luau C++ build on the Windows toolchain (build time, CI, MSVC version).
- Interrupt granularity: long host calls and long builtin calls are not interruptible.
- Memory cap covers Luau allocations only, not Rust objects held by userdata.
- Rust panics: mlua turns panics in callbacks into Lua errors; if the release profile uses `panic = "abort"`, a panic ends the process (my reasoning from how Rust works; verify in the proof of concept).
- Luau sandbox is not formally proven; keep Combine Pro's exposed API small.
- API design matters more than language.
- Mixxx-compatible users still need to learn Luau.
- Debugging support is thin: the only Luau debugger found is a small community project (38 stars, no licence listed, last push 2026-04).

### 4.7 Proof of concept (low-spec Windows laptop, release build)

Measure and record (min, median, p99, max):

1. Start-up: time to create a Luau state, enable sandbox, compile and run a 50-line mapping script, for 1, 10 and 50 scripts.
2. Rust to script call cost: 2 integer args, 1 million times; script to Rust call cost for one command.
3. Controller load: 1000 events per second for 10 minutes with 8 scripts, each handler doing a state read plus one command send; CPU percent and dropped events.
4. Memory: resident memory per instance after load and after 10 minutes (growth check); `used_memory` per state.
5. Worst pause: longest handler and longest GC step; an allocation-heavy script; an infinite loop the interrupt must stop (time to stop).
6. Sandbox check: `io`, `os.execute`, `require`, `loadstring` with bytecode, global writes, `getfenv` and `setfenv` tricks all fail.
7. Error isolation: a script that errors, one that loops forever, one that allocates to the cap, and one that panics a host callback each stop only itself.
8. Repeat 1 to 3 with Lua 5.4 (feature switch) to see what Luau costs or saves.
9. Build: clean Windows build time and tool needs for `luau` vs `lua54` features.
10. Optional: `luau-jit` on and off, with the interrupt still working.

---

## Ideas to bring home

Editors and typing
- Mixxx: ship type declarations for the script API so editors give completion and checking, with a ready-made config file (`jsconfig.json` in Mixxx) (src, Mixxx 2024 news). For Luau: ship a definitions file for luau-lsp and a `.luaurc`, and run `luau-analyze` on save.
- Luau: gradual types and the analyzer give errors before a gig, not during.
- Cubase and Bitwig: both publish a documented object model inside the app. Ship the API reference inside Combine Pro.

Documentation and learning
- REAPER and grandMA3: generate API documentation from the running app so it never goes stale. grandMA3 has a `HelpLua` command that dumps every function to a text file (src). Add a "dump API" command and show it beside the code editor, as grandMA3 does.
- VirtualDJ: ship the in-app action list as the documentation source; give a tiny one-line action language that anyone can type into a button, with the full Luau script as the second step.
- grandMA3: code templates give starting points. Bundle five short example mappings (shift layer, LED feedback, beat-synced action, cue, macro button), each under 40 lines, as templates inside the editor.
- norns: scripts are shared as small repositories and the docs include studies (step-by-step lessons). Write three short lessons.

Structure and sharing
- Mixxx: separate the mapping XML (what is on the device) from the script (what happens). Reason does the same with a codec file (the device) and a remote map (the routing). Keep Combine Pro's device description as data.
- Mixxx: a fixed script lifecycle (`init`, `shutdown`, named by `functionprefix`). Copy this idea: every script exports `init` and `shutdown`.
- Bitwig, Renoise: scripts are packages (a folder or zip, a manifest). Renoise's manifest carries an ApiVersion. Use a package with a manifest listing the required API version and permissions.
- Versioning: stamp every script with an API version and refuse or warn on mismatch. grandMA3 warns that plugins may need rewriting between software versions (src): plan migrations.

Safety
- Cubase: deliberately small API. A small API is easier to document, keep stable and sandbox.
- TouchOSC: long-running scripts are terminated, and each control's script has its own Lua context (src). That is the model the owner wants: one state per script and a time budget. TouchOSC also made invalid API use a warning by default instead of an error; consider a "warn, don't stop" level for small mistakes during a live set.
- Per-script permission list (state read, command send, MIDI out; none for file or network); a visible log with the script name; auto-disable a script after N budget overruns.

Testing and debugging
- Provide a "dry run" mode with a fake engine and a recorded MIDI file, so authors test without hardware (needed because the DB2 sends its CC and note list only when touched).
- Open Stage Control added backtraces for errors in custom module functions (src, changelog). Always show the traceback: mlua's `CallbackError` carries one, and Luau has `debug.traceback` (src).
- Show memory per script: mlua has `used_memory`, and since 0.11.5 memory categories and heap dumps for Luau profiling (src, changelog).
- Debugger: no solid Luau debugger exists; plan for log-first debugging and an in-app script console, and treat any breakpoint debugger as a later extra.

Reload and state
- Hot reload with state hand-over: re-run `init` in a fresh state; keep user settings in host-owned storage, not inside the script. grandMA3 needs an explicit reload command after external edits (src): add a file watcher that does it.

---

## Still unverified after the validation pass

- Luau: state start-up time, memory per state, total size added, worst GC pause. No published number found. Proof of concept needed.
- Luau JIT (`luau-jit`) with the interrupt and sandbox.
- Whether the owner's Traktor 4.4.1 TSI files parse with the 2.x spec or with py-ni-traktor-tsi.
- Whether a VirtualDJ mapper exists for the Xone:DB2 (none found), and the exact revision of the "Ni KONTROL X1" entry.
- Xone:DB2 full per-control CC/note table and which USB endpoint carries its MIDI (read through a third-party mirror, table extraction poor; the manufacturer site refused the request).
- Mixxx: true count of bundled mappings; per-file licence; GPL version (GPLv2 per README; "or later" not seen).
- Traktor "no scripting" from an official Native Instruments page; Serato, rekordbox, Engine DJ, djay; Pd, SuperCollider, Tidal, Sonic Pi; Teenage Engineering, Elektron; Hammerspoon; Max Lua support; Cubase sandbox and API size; Renoise Lua version; all counts and licences of public scripts.
- Speed, size and start-up for Boa, Rune, Wren, Starlark, Gluon, Dyon, Python (estimates); Hermes Rust binding; wasmi fuel in 2.0; wasmtime fuel and epoch overhead (first-pass figure, not re-checked); Wren vendor numbers; plb2.
- Whether Bitwig deprecated JavaScript (one forum post only).
- Windows MSVC x86_64 build of rquickjs ("experimental" in its README) if JS were chosen.

## Validation pass (2026-11-13)

Checker: independent second pass. Rule: nothing counted as confirmed without a primary source (official docs, repository, crates.io, docs.rs, official pages). Where the first pass said "(unverified)" and the source now confirms it, the verdict is "confirmed". "Wrong" means the claim is contradicted or unsupported by what the sources say.

| # | Claim (original wording kept) | Verdict | Source URL | Note |
|---|---|---|---|---|
| 1 | "mlua 0.12.2, 2026-10 (src)", MIT | confirmed | https://crates.io/api/v1/crates/mlua | 0.12.2 released 2026-10-03 (changelog); 8.8M downloads, 2.8M recent |
| 2 | mlua supports Lua 5.1 to 5.5, LuaJIT, Luau | confirmed | https://raw.githubusercontent.com/mlua-rs/mlua/main/README.md | Lua 5.5 added in 0.11.6 (2026-01-27); pick exactly one version feature |
| 3 | "Luau compiles C++ via `cc`, needs MSVC (estimate of effort)" | confirmed | https://raw.githubusercontent.com/mlua-rs/luau-src-rs/main/Cargo.toml | `luau` feature = auto vendored; luau0-src depends on `cc` 1.2; Luau supports MSVC 2017+ (luau README); mlua CI on Windows. No MSVC steps in mlua README: prove on the real toolchain |
| 4 | mlua exposes Luau sandbox mode | confirmed | https://docs.rs/mlua/latest/mlua/struct.Lua.html | `Lua::sandbox(bool)`, Luau only; globals read-only, writes go to a local environment |
| 5 | "Whether mlua 0.12.x exposes ... the Luau interrupt as I describe" | confirmed | https://docs.rs/mlua/latest/mlua/struct.Lua.html | `set_interrupt` (Luau only) returns `Result<VmState>`; an error stops the script; `remove_interrupt` exists. `set_hook` is NOT available with Luau |
| 6 | "Whether mlua 0.12.x exposes `set_memory_limit`" (also "memory limit in mlua (unverified for 0.12)" for Lua 5.4) | confirmed | https://docs.rs/mlua/latest/mlua/struct.Lua.html | `set_memory_limit(usize)`, `used_memory()`, not feature-gated, `MemoryError` on overflow; does not work in module mode |
| 7 | "one state per script isolates (src design)" | confirmed | https://luau.org/sandbox | Luau recommends separate VMs for isolation; each mlua `Lua` has its own limit and interrupt |
| 8 | Errors and panics across the boundary (listed as a gap) | confirmed | https://raw.githubusercontent.com/mlua-rs/mlua/main/CHANGELOG.md | Panics in callbacks become Lua errors; callback errors give `CallbackError` with traceback; 0.12.2 fixed state corruption on panic; README: "does not provide absolute safety" |
| 9 | "async (src README)" | confirmed | https://raw.githubusercontent.com/mlua-rs/mlua/main/README.md | `async` feature works with Luau through coroutines; any executor |
| 10 | Send/Sync threading rules (listed as a gap) | confirmed | https://docs.rs/mlua/latest/mlua/struct.Lua.html | `send` feature makes `Lua` Send + Sync and adds Send to `Function`, Send + Sync to `UserData` |
| 11 | "MIT (Luau and mlua)" | confirmed | https://raw.githubusercontent.com/luau-lang/luau/master/LICENSE.txt | Roblox 2019-2026, Lua.org 1994-2019; luau0-src also MIT |
| 12 | "unsafe libraries removed, globals read-only, bytecode loading disabled" | confirmed | https://luau.org/sandbox | Also `os` reduced to four functions; `collectgarbage` "count" only; docs still advise signing bytecode; sandbox not formally proven |
| 13 | "Interrupt callback checked at calls and loop back-edges"; "one long C function can delay it" | confirmed | https://luau.org/sandbox | Wording: "eventually" at calls or loop iterations |
| 14 | "memory cap by host allocator (src)" | confirmed | https://luau.org/sandbox | Off by default; harder with a large host API |
| 15 | "no `__gc` by design (src)" | confirmed | https://luau.org/sandbox | Host-side tag destructors instead |
| 16 | Luau GC "Incremental, tunable" and "Bounded pauses 4" | corrected | https://luau.org/performance | Incremental only (no generational), PID pacing, paged sweeper; no hard pause bound stated; mlua `gc_set_mode`. Score lowered to 3; no pause measured |
| 17 | "no JIT in mlua build" | corrected | https://docs.rs/mlua/latest/mlua/struct.Lua.html | `luau-jit` feature exists; `set_jit_options` added in 0.12.0; off by default. Its interplay with interrupt and sandbox is unverified |
| 18 | "faster than PUC Lua in Luau's own claims (unverified)" | corrected | https://github.com/khvzak/script-bench-rs | Now measured: Luau 11.82 ms vs Lua 5.5 15.47 ms (author = mlua author); ulua table Luau 1.02 vs Lua 5.4 1.17 (rival implementer). Not independent; direction agrees with Luau's claim |
| 19 | "Luau ~1 MB estimate" size | still unverified | https://luau.org/performance | Page gives about 16 KB for hot loop and builtins only. No total |
| 20 | "Luau start-up well under 1 ms estimate" | still unverified | https://github.com/trashguy/luavts | Luau not in luavts. Lua 5.4 16.1 us is only a hint |
| 21 | "Optional type annotations and a static analyzer ... (unverified in detail)" | confirmed | https://raw.githubusercontent.com/luau-lang/luau/master/README.md | Gradual types with nocheck, nonstrict, strict modes; `luau-analyze` configured by `--!` comments or `.luaurc`; luau-lsp MIT, pushed 2026-11-11, `luau-lsp analyze` for CI |
| 22 | "luau-lsp and built-in analyzer ... (unverified)" | confirmed | https://api.github.com/repos/JohnnyMorganz/luau-lsp | 565 stars; VS Code and OpenVSX |
| 23 | "Roblox's continued maintenance; release cadence" (the task asked; first pass silent) | confirmed | https://api.github.com/repos/luau-lang/luau/releases?per_page=6 | Weekly: 0.741 (2026-10-02) to 0.746 (2026-11-07) |
| 24 | Lua 5.4 fallback: "Incremental or generational; pauses small but not hard-bounded" | confirmed | https://www.lua.org/manual/5.4/manual.html | Incremental default (pause 200, stepmul 100, stepsize 13); generational with minor and major multipliers; the page does not call generational experimental |
| 25 | Lua 5.4 hook: "`set_hook` with instruction count" | confirmed | https://docs.rs/mlua/latest/mlua/struct.Lua.html | Hook errors propagate and "can enforce instruction limits"; not available under Luau |
| 26 | "rquickjs 0.12.0 core switched to quickjs-ng at 0.11"; "script-bench-rs lists rquickjs 0.14.0" | confirmed | https://crates.io/api/v1/crates/rquickjs | 0.14.0 on 2026-09-18, MIT; README says it binds QuickJS-NG |
| 27 | QuickJS-NG licence "MIT" | confirmed | https://raw.githubusercontent.com/quickjs-ng/quickjs/master/LICENSE | Bellard, Gordon, Noordhuis, Ibarra Corretge. Latest v0.18.0 (2026-11-01) |
| 28 | "`set_interrupt_handler`, `set_memory_limit`, `set_max_stack_size` (src)" | confirmed | https://docs.rs/rquickjs/latest/rquickjs/struct.Runtime.html | Handler returns true to raise an uncatchable exception; memory limit ignored with custom allocator; default stack 256 KB |
| 29 | "QuickJS GC: Reference counting plus cycle collector; pauses unbounded in theory" | corrected | https://github.com/trashguy/luavts | Mechanism confirmed (`run_gc` mainly collects cycles). Max pause measured 297.6 us, similar to Lua 5.4 (344.2 us). But under heavy allocation it missed a 60 Hz tick on 90.8 percent of ticks |
| 30 | "one source shows QuickJS-NG ~5.6 MB vs LuaJIT ~368 KB per instance (src: luavts, single non-independent benchmark)" | wrong | https://github.com/trashguy/luavts | Those are HOST BINARY sizes, not per instance. Per instance (RSS at 1 VM): Lua 2.3 MB, LuaJIT 2.7 MB, QuickJS 3.1 MB. Also luavts is independent of the engines' authors |
| 31 | QuickJS "start-up ~0.3 to 1 ms estimate" and "~1 to 1.5 MB" | corrected | https://github.com/trashguy/luavts | Measured 75.5 us start-up (4.7x Lua); size 1.6 MB for Lua host vs 5.6 MB for QuickJS host |
| 32 | QuickJS "slower than Lua class (estimate)" | corrected | https://github.com/khvzak/script-bench-rs | Measured: 3.08x slower than Luau (sort test), 1.8x slower than Lua 5.4 (ai_tick p50, luavts) |
| 33 | rquickjs Windows build "Good" | corrected | https://raw.githubusercontent.com/DelSkayn/rquickjs/master/README.md | Bindings for GNU and MSVC; MSVC x86_64 listed as experimental |
| 34 | script-bench-rs: "mlua (Lua 5.4 and Luau) ... timing values were in an image I could not read" | corrected | https://github.com/khvzak/script-bench-rs | Current README: mlua with Lua 5.5 and Luau, no Rune, roto added; Apple M5 Max; only one benchmark; numbers read from the PNG (see 1.2 A). Author is the mlua author: not independent |
| 35 | luavts "Hobby benchmark; not independent" | corrected | https://github.com/trashguy/luavts | Independent of all candidate authors; Zig host; hardware unstated; Luau absent |
| 36 | "No independent benchmark of controller-style workloads exists in what I found" | confirmed | https://github.com/trashguy/luavts | Still true. Nearest: host-to-script empty call 10 to 18 ns (Lua-class), 12 ns QuickJS, 80 ns V8 |
| 37 | Wren page: "LuaJIT far ahead (vendor)"; plb2 "general language speed" | still unverified | https://wren.io/performance.html | Not re-opened in the second pass |
| 38 | Version list: boa 0.22.0, koto 0.16.1, rhai 1.26.1, wasmi 2.0.0, wasmtime 49.0.2 | confirmed | https://github.com/khvzak/script-bench-rs | Versions as listed in the current README. Rune 0.13, Gluon, Dyon, V8, starlark-rust: still unverified |
| 39 | "Rhai ... slow (AST walker, estimate)" | corrected | https://github.com/khvzak/script-bench-rs | Measured: slowest of nine, 112.02 ms, 9.5x Luau |
| 40 | Wasmtime fuel and epoch overhead (~10%), wasmi fuel in 2.0 | still unverified | https://docs.wasmtime.dev/examples-interrupting-wasm.html | First-pass page not re-checked |
| 41 | Summary: "JavaScript engines (bigger, slower start, GC pauses harder to bound)" | corrected | https://github.com/trashguy/luavts | Bigger binary and 4.7x slower start, but both tiny in absolute terms (3.1 MB RSS, 75 us); max pause similar to Lua; the real gaps are speed (1.8x to 3.1x) and no built-in sandbox mode |
| 42 | Mixxx: "JavaScript run by QJSEngine since 2.4, ES7 without modules"; `functionprefix`, `init`, `shutdown` | confirmed | https://github.com/mixxxdj/mixxx/wiki/Midi-Scripting | Page now lives on the GitHub wiki |
| 43 | Mixxx: "`engine-api.d.ts` for editors (src, 2024 news)" | confirmed | https://mixxx.org/news/2024-08-18-controller-api-declartions/ | Five `.d.ts` files; `jsconfig.json` setup |
| 44 | Mixxx: "Over 100 bundled mappings (unverified)" | still unverified | https://api.github.com/repos/mixxxdj/mixxx/contents/res/controllers?per_page=300 | Listing truncated; at least 53 `.midi.xml`, 6 `.hid.xml`, about 43 `.js` seen |
| 45 | Mixxx licence "GPL-2.0+ (unverified per file)" | corrected | https://raw.githubusercontent.com/mixxxdj/mixxx/main/README.md | README says GPLv2; GitHub API shows no licence id; "or later" not confirmed |
| 46 | VirtualDJ: VDJscript syntax (`&`, `?` `:`, parameter types) | confirmed | https://www.virtualdj.com/wiki/VDJscript.html | Also `&&`, brackets for threads, `while_pressed` |
| 47 | VirtualDJ: "Mapping XML where each control names a VDJscript action" | corrected | https://www.virtualdj.com/wiki/ControllerMappingFile_v8.html | Right shape (`<map value action>`), but `value` names come from a separate controller definition file, so import needs that file too |
| 48 | VirtualDJ: "a full verb list is only in the app" | still unverified | https://www.virtualdj.com/wiki/VDJscript.html | Not checked |
| 49 | Traktor: "No scripting" | still unverified | https://github.com/ivanz/TraktorMappingFileFormat | No official Native Instruments page was opened |
| 50 | Traktor: TSI "XML with one base64 binary attribute, TLV structure ... written for Traktor Pro 2.x" | confirmed | https://pypi.org/pypi/py-ni-traktor-tsi/json | Community wiki is Pro 2.x only (MIT); PyPI library 0.2.0, 2026-03-02, MIT, requires Python 3.10+ |
| 51 | Summary: TSI spec "matches the owner's X1 MK1 today" | wrong | https://github.com/ivanz/TraktorMappingFileFormat/wiki | Spec covers Pro 2.x only; no source covers Pro 3 or 4; the library page lists no versions. The report itself says elsewhere it "must be tested" |
| 52 | Part 3: "behaviour with the owner's Traktor 4.4.1 files must be tested (unverified)" | still unverified | https://raw.githubusercontent.com/troshab/py-ni-traktor-tsi/main/README.md | No Pro 3 or 4 statement anywhere; library README names an X1 MK2 example only |
| 53 | "Xone:DB2 mapper if one exists (unverified)" | still unverified | https://virtualdj.com/forums/256719/General_Discussion/Xone_DB4.html | No official VirtualDJ DB2 mapper found; forum: DB4 mappable but not on the supported list |
| 54 | "Mixxx XML (src)" structure and "XML part: yes" | confirmed | https://github.com/mixxxdj/mixxx/wiki/Midi-Controller-Mapping-File-Format | `MixxxControllerPreset`, info, controller, controls, outputs; XML covers basics only |
| 55 | Ableton: "Python MIDI remote scripts (unofficial, decompiled)" | confirmed | https://forum.ableton.com/viewtopic.php?p=1837228 | Community documentation; 12.1 moved to Python 3.11.6 (community posts). No official Ableton page found |
| 56 | "Lua in Max 9 (unverified)" (Ableton row, Max row, Summary 10) | still unverified | https://cycling74.com/products/max-9 | No evidence of Max 9 Lua; Max 9 notes point to the V8 JavaScript engine. Treat as not true. A `lua` Jitter object appears in Max 8-era forum posts only |
| 57 | "Bitwig: JavaScript controller API (src, forum quotes)" | corrected | https://bitwig.com/en/community/control_scripts/installation_guide | Bitwig documents both `.js` (JavaScript) and `.bwextension` (Java). "JS deprecated" is a 2022 forum post only |
| 58 | REAPER: "ReaScript: Lua, EEL2, Python, C++ (src)" | corrected | https://www.reaper.fm/sdk/reascript/reascript.php | Three languages: EEL2 and Lua 5.4 built in (5.3 up to REAPER 6.x), Python installed separately. C++ is not listed |
| 59 | Renoise: "Lua via XRNX tool packages (src)" | confirmed | https://renoise.github.io/xrnx/ | Lua scripting guide; manifest and ApiVersion topics; Lua version not stated (one hint: 5.1) |
| 60 | Reason: "Lua remote codecs (unverified)" | confirmed | https://www.reasonstudios.com/blog/control-remote | Remote codecs are made in Lua; full API needs a Remote SDK application |
| 61 | FL Studio: "Python MIDI scripting (unverified)" | confirmed | https://www.image-line.com/fl-studio-learning/fl-studio-online-manual/html/midi_scripting.htm | `.py` files under user data; no Python install needed |
| 62 | Logic: "Scripter plug-in: JavaScript (unverified)" | confirmed | https://support.apple.com/guide/logicpro/use-the-scripter-lgcp5e8d3ce9/mac | Apple page states JavaScript (only that line was readable) |
| 63 | Cubase: "JavaScript, sandboxed ES5, MIDI ports only, about 50 to 100 functions" | corrected | https://steinbergmedia.github.io/midiremote_api_doc/ | Official docs: ES5 JavaScript, API v1.3, Cubase and Nuendo. Sandbox and function count are not on the overview page: forum figure stays unverified |
| 64 | Max/MSP: "JavaScript objects (unverified)" | confirmed | https://www.soundonsound.com/reviews/cycling-74-max-9 | `js` object and `node.script` (review of Max 9, secondary) |
| 65 | Pd, SuperCollider, Tidal, Sonic Pi; Serato; rekordbox; Engine DJ; djay; Teenage Engineering; Elektron; Hammerspoon | still unverified | n/a | Not checked in either pass |
| 66 | Norns / monome: "Lua (unverified)" | confirmed | https://monome.org/docs/norns/reference/ | Lua scripts plus SuperCollider engines |
| 67 | TouchOSC: "Lua (unverified)" | corrected | https://hexler.net/touchosc/manual/script | Lua 5.1-based with bitwise ops back-ported from 5.2 and UTF-8 from 5.3; long-running scripts terminated in control surface mode |
| 68 | Open Stage Control: "JavaScript (unverified)" | confirmed | https://openstagecontrol.ammd.net/docs/custom-module/custom-module/ | Custom module (JavaScript, Node, no runtime `require`) and widget scripting |
| 69 | "QLC+ uses a script engine, grandMA uses Lua (unverified)" | corrected | https://help.malighting.com/grandMA3/2.5/HTML/plugins.html | grandMA3: Lua 5.4.8 confirmed. QLC+ 4: own keyword script; QLC+ 5: JavaScript (docs and forum, partly old) |
| 70 | Xone:DB2 "is a mixer with a USB sound card; say what of it is MIDI-mappable" (task item) | confirmed | https://manualzilla.com/doc/7185792/allen-and-heath-xone-db2?page=30 | Allen & Heath guide (mirror; maker's site refused): nearly all controls send MIDI on channel 16; buttons can be lit by MIDI; MIDI SHIFT mode; 16-ch USB 2.0 audio. Exceptions: mic/line, mic gain, headphone level |
| 71 | VirtualDJ mapping for the Traktor Kontrol X1 MK1 (task item) | still unverified | https://www.virtualdj.com/products/hardware.html?model=traktorx1 | Official list names "Ni KONTROL X1" without a revision; forum says MK1 works with the factory MIDI template |

Counts (71 rows): 39 confirmed, 18 corrected, 2 wrong (rows 30 and 51), 12 still unverified. Row 65 groups many untouched tools into one row.

### Facts added by the validation pass (not claims from the first pass)

- script-bench-rs numbers read from its image (1.2 A); luavts, rilua, ulua and arXiv data (1.2 B to E).
- Luau weekly releases and mlua version tracking.
- `luau-jit` option; `set_hook` not available under Luau.
- Roto (12.04 ms) appeared in the current benchmark.
- Community Luau debugger: 38 stars, no licence listed, last push 2026-04 (src, GitHub API).
- Xone:DB2 MIDI facts (3.4).
- Mixxx has an Xone:K2 mapping; none for the DB2 seen.

### Verdict on the recommendation

The recommendation holds: Luau through mlua, one state per script, interrupt as the time budget, sandbox on, memory limit set, import data not languages. The evidence that backs it is primary-source for the sandbox, interrupt, memory limit, licence and maintenance, and author-run (not independent) for speed. The one real condition is the proof of concept: a clean Windows build, and the missing Luau start-up, memory and pause numbers.
