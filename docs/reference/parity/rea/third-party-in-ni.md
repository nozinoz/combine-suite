# Third-party code inside Native Instruments products (read-only inventory)

Date: 2026-11-15. Method: file version resources (PowerShell `VersionInfo`), shipped licence/notice files, and `strings` on binaries (no decompile, nothing run or changed). Folders scanned: `C:\Program Files\Native Instruments\`, `C:\Program Files\Common Files\Native Instruments\`, `C:\Program Files\Common Files\VST3\`, `C:\ProgramData\Native Instruments\`.

Judgement key:
- **NI own** = NI GmbH / NI USA product code, covered by the NI blanket.
- **NI group** = company inside the NI group (iZotope, NI USA Inc.); assumed covered by the NI blanket, contract manager to confirm the group wording.
- **Other: unclear** = another company's code; the NI blanket probably does not reach it. Listed for the contract manager.
- **Open source** = published licence from a project/author (not a company agreement); licence terms apply, noted for completeness. The licence name is from my knowledge of the project, except where a licence file ships.
- **AlphaTheta** = covered by the separate AlphaTheta agreement.

Version info is in the "Version / evidence" column. "VI" = file version resource.

Legend of the evidence: the installed paths are under the folder named in the Product column.

## A. Traktor Pro 4 (`...\Native Instruments\Traktor Pro 4\`, v4.4.1.22)

| # | Component | Company | Version / evidence | Judgement |
|---|---|---|---|---|
| A1 | Traktor Pro 4.exe | Native Instruments GmbH | VI 4.4.1 22, (c) 2025 | NI own |
| A2 | Qt 6.5.3 (static, custom build) | The Qt Company | strings: `qt_prfxpath=...Qt-6.5.3-TP2-msvc2015-x64-static`; `this is not V8, this is V4 in Qt 6.5.3`; many "Copyright (C) 20xx The Qt Company Ltd." headers. Linked statically (no Qt DLLs). | Other: unclear (Qt is LGPL/commercial; which licence NI holds is not visible) |
| A3 | zplane elastique Pro V3 (time-stretch / key-lock) | zplane.development | strings: `CElastiqueProV3Direct`, `CElastiqueEffV3Core`, `CElastiqueProCore`, `ElastiqueProxyImpl`. Static in the exe. No zplane copyright string found. | Other: unclear |
| A4 | Ableton Link | Ableton AG | strings: `ableton::BasicLink`, `ableton::discovery`, "Ableton Link", UI text "sync ... Ableton LINK". Static in the exe. | Other: unclear (Link is GPL-2+ or commercial; not visible which) |
| A5 | libbeatport.dll (Beatport / Beatsource streaming client) | Beatport (no VI at all) | 3.87 MB; strings: libcurl, OpenSSL, zlib 1.2.11 inside; exe strings: `BeatportFileStream`, `bp_oauth`, `bs_oauth`, "Beatsource". Whether Beatport or NI wrote the DLL is not visible. | Other: unclear |
| A6 | iZTraktorTDSP.dll (Ozone Maximizer for Traktor) | iZotope (no VI) | pdb path `C:\build\MPSOZONE-...\iZTraktorTDSP.pdb`; exe strings `iZTraktorTDSP`, `OzoneMaximizer`, namespace `izotope::tdsp`; also contains Boost and JsonCpp | NI group (iZotope) |
| A7 | iZMLSSTDSP.dll (stem separation) | Native Instruments USA, Inc. | VI 1.0.0.176, (c) 2024 NI USA Inc. | NI group (NI USA Inc.) |
| A8 | Demucs v4 / HT-Demucs model inside A7 | Meta AI Research (model authors) | strings in iZMLSSTDSP.dll: `DemucsV4`, `HTDemucsFTModelProcessor`, `demucs/hdemucs.py`, `htdemucs.py` (TorchScript trace file names with a developer path). Weights/architecture are Meta's. | Other: unclear (open-source model; NI/iZotope's own licence for the weights not visible) |
| A9 | onnxruntime.dll (runs the stem model) | Microsoft Corporation | VI "ONNX Runtime", Internal Build, (c) Microsoft | Other: unclear (MIT, permissive) |
| A10 | libpcon_x64.dll (Pioneer/rekordbox library export) | AlphaTheta Corporation | VI libpcon 1.0.6.0, (c) 2009-2020 AlphaTheta; strings "PioneerDJ", exe string `PIONEER/rekordbox/exportLibrary.db` | AlphaTheta (covered by the AlphaTheta agreement) |
| A11 | crashpad_handler.exe | The Crashpad Authors (Google) | strings "Copyright 2018 The Crashpad Authors"; built by NI (`C:\Users\...\NIBuild\repositories\crashpad`). No VI. | Open source (Apache-2.0) |
| A12 | Sentry crash upload endpoint | Functional Software / Sentry | exe contains a `sentry.io` minidump URL and `sentry[release]` fields. A service endpoint rather than shipped code. | Other: unclear (service, not code) |
| A13 | SQLite + SQLCipher (encrypted DB) | Zetetic LLC / SQLite authors | strings: `sqlcipher_export`, `sqlcipherCodecAttach`, SQLite format 3 | Open source (BSD / public domain) |
| A14 | libcurl 7.81.0, OpenSSL 3.0.3, zlib 1.2.13, libpng, libtiff, FreeType, HarfBuzz | various | strings: `CLIENT libcurl 7.81.0-DEV`, `OpenSSL 3.0.3 3 May 2022`, `deflate 1.2.13`, `libpng warning`, `TIFFTileSize`, `QFontEngineFT`, `harfbuzz` | Open source |
| A15 | FFTW 3.3 (single precision) | MIT / Matteo Frigo and Steven Johnson | strings: `fftw-3.3 fftwf_wisdom`, `fftwf_codelet_*`. FFTW is GPL-2+ with a separate commercial licence from MIT. Which one NI uses is not visible. | Other: unclear |
| A16 | TagLib, dr_flac, Xerces-C 3.0, Boost (asio, property_tree, uuid), AnyRPC, Ogg Vorbis encoder, libcurl-style helpers | various | strings: `TagLib::...`, `DrFlacSource`, `xercesc_3_0`, `boost::...`, `AnyRpcBase64`, `OggVorbisEncoderStream` | Open source |
| A17 | MP3 decoder ("Mp3Ssc") | unknown (NI class name; the MPEG Layer-3 licence notice ships with the sibling apps) | strings `(Mp3Ssc) error: Decoder - ...`. The vendor of the decoder core is not visible. | Other: unclear |
| A18 | Steinberg ASIO driver interface | Steinberg Media Technologies | strings: ASIO driver mapping table; "ASIO is a trademark and software of Steinberg" in the sibling licence file | Other: unclear (SDK terms) |
| A19 | MSVC runtime (VCRUNTIME140, MSVCP140) | Microsoft | strings: DLL names, `COMPILER=msvc-1940` | Other: unclear (redistributable terms, no action expected) |
| A20 | ASIO driver installers: Kontrol S2 MK3 / S4 MK3 (v5.2.0.87), Z1 MK2 (v5.70.0, `NativeInstrumentsTRUsbAudio_v5.70.0_2024-09-30.msi`) | Native Instruments | VI company NI, (c) 2009-2024. The "TRUsbAudio" naming suggests a licensed USB-audio stack; I could not confirm the vendor (I only read the installer wrapper). | NI own as packaged; underlying driver vendor unclear |
| A21 | Factory Sounds (13+ mp3 loops, e.g. "Bumpin Flava", "Drum State", "Higher Place", "Lunar Echoes") under `C:\ProgramData\Native Instruments\Traktor Pro 4\Factory Sounds` | various artists | Content, not code. Filenames only. | Other: unclear (content licence, not in scope unless Harvesta ships samples) |

## B. Controller Editor 2.8.2 (`Controller Editor\Controller Editor.exe`)

NI GmbH, VI 2.8.2, (c) 2023 (NI own). It ships `ThirdPartiesSoftwareLicenses.rtf` (version 2021-06-28) which names the following. Anything marked "only listed" is named in the licence file but I did not see it in the exe strings; the file says "only applicable if the respective software is included".

| # | Component | Company / author | Evidence | Judgement |
|---|---|---|---|---|
| B1 | Anti-Grain Geometry | Maxim Shemanarev | licence file | Open source |
| B2 | aria2c | Tatsuhiro Tsujikawa | licence file (GPL-2.0 text) | Open source (GPL, separate executable in NTK) |
| B3 | ASIO | Steinberg | licence file | Other: unclear (see A18) |
| B4 | Boost, tlsf, UTFCpp, libcpuid, nod, yaml-cpp, Equi4 (Metakit), dr_flac, FLAC, Xerces, TagLib, Mutagen, Lua, Little cms, libpng, JPEG (IJG), libogg/libvorbis, FreeType, GPAC, ICU, zlib, OpenSSL | various authors | licence file headings; exe strings confirm zlib 1.2.13, IJG JPEG, OpenSSL (AES-NI / RDRAND) | Open source |
| B5 | Intel Integrated Performance Primitives (IPP) | Intel Corporation | licence file heading only; `GenuineIntel` string | Other: unclear (Intel redistribution terms) |
| B6 | MPEG Layer-3 notice | MPEG LA / Fraunhofer / Technicolor (patent notice) | licence file heading only | Other: unclear (patents largely expired; wording to be checked) |
| B7 | VST (SDK notice) | Steinberg | licence file heading only | Other: unclear (SDK terms) |

## C. NTKDaemon 1.32.0 and Native Instruments common files (`...\NTKDaemon\`, `...\Common Files\Native Instruments\NTK\`, `...\Hardware\`)

NTKDaemon.exe and NIHardwareService.exe: NI GmbH (NI own). Same third-party licence file as B, plus a font.

| # | Component | Company / author | Evidence | Judgement |
|---|---|---|---|---|
| C1 | ni-platform.dll | Native Instruments (no VI) | strings: build path `D:\NIBuild\3rdparty\zeromq-v4.3.5-R2` | NI own |
| C2 | ZeroMQ 4.3.5 (statically in ni-platform.dll) | ZeroMQ project / iMatix | strings | Open source (MPL-2.0) |
| C3 | aria2c.exe (download manager) | Tatsuhiro Tsujikawa | `aria2c-license.txt` (GPL-2.0), "Copyright (C) 2006, 2019 Tatsuhiro Tsujikawa"; embeds zlib 1.2.11, SQLite, expat | Open source (GPL-2.0, run as a separate program) |
| C4 | crashpad_handler.exe | Crashpad Authors (Google) | as A11 | Open source |
| C5 | Sentry client string | Functional Software | `sentry_key`, `sentry_version=7` | Other: unclear (service) |
| C6 | Xerces-C, zlib 1.3.1, minizip 1.01 (Gilles Vollant), nlohmann json, OpenSSL, IJG JPEG | various | strings in NTKDaemon.exe / NIHardwareService.exe | Open source |
| C7 | Roboto CJK SC font | Akatsuki Rui (SIL OFL 1.1) | licence file text | Open source (OFL) |

## D. Native Access 3.26.0.962 (`Native Access\`)

NI (VI "Native Instruments", (c) 2026): Native Access.exe, Uninstall Native Access.exe (NI own). Electron app.

| # | Component | Company / author | Evidence | Judgement |
|---|---|---|---|---|
| D1 | Electron 43.2.0 / Chromium 150.0.7871.129 / V8 | OpenJS / GitHub, Google and Chromium contributors | strings in exe; `LICENSE.electron.txt`; `LICENSES.chromium.html` (about 20 MB, lists all Chromium third-party code) | Open source |
| D2 | ffmpeg.dll (Chromium's media build) | FFmpeg project (LGPL build) via Chromium | file present, no VI; listed in Chromium licence page | Open source |
| D3 | libEGL.dll / libGLESv2.dll (ANGLE), vk_swiftshader.dll, vulkan-1.dll | Google; Khronos / LunarG (Vulkan loader) | VI: ANGLE 2.1.27953 (c) Google; SwiftShader 5.0.0 (c) Google; Vulkan loader 1.4.352.0 | Open source |
| D4 | d3dcompiler_47.dll, dxcompiler.dll, dxil.dll | Microsoft | VI Microsoft Corporation (10.0.26100.7705 / 1.9.2602.0 / 1.8.2502.11) | Other: unclear (redistributable terms) |
| D5 | zeromq node binding + libzmq binaries (14 `addon.node` for Windows, macOS, Linux) | Amin Yahyaabadi, Rolf Timmermans (MIT); libzmq (MPL-2.0) | `zeromq\LICENSE.txt`, `LICENSE_MPL-2.0.txt` | Open source |
| D6 | elevate.exe | Johannes Passing | VI "Elevate" 1.0.0.2894, (c) 2007 | Other: unclear (small free tool; licence file not shipped) |
| D7 | JS dependencies in app.asar (undici, node-fetch, preact, fast-glob, @sentry/browser, pkg and others) | various | package names in app.asar (several hundred pnpm entries) | Open source |
| D8 | NTKDaemon 1.32.0 Setup PC.exe | Native Instruments | VI | NI own |

## E. VST3 folder (`C:\Program Files\Common Files\VST3\`) and VSTPlugins folders

`VSTPlugins 32 bit` and `VSTPlugins 64 bit` under Program Files\Native Instruments are empty.

| # | Component | Company | Version / evidence | Judgement |
|---|---|---|---|---|
| E1 | iZotope Ozone 12 (main plug-in and 20 modules: Bass Control, Clarity, Dynamic EQ, Dynamics, Equalizer, Exciter, Imager, Impact, Low End Focus, Master Rebalance, Match EQ, Maximizer, Spectral Shaper, Stabilizer, Stem EQ, Unlimiter, Vintage Compressor, Vintage EQ, Vintage Limiter, Vintage Tape) | iZotope, Inc. | VI 12.2.0.1951, (c) 2001-2026 iZotope, Inc.; 21 files. Internals not string-scanned. | NI group (iZotope) |
| E2 | Celemony Melodyne VST3 | Celemony Software GmbH | VI "Melodyne" 5.4.2.6, (c) 1999-2024 | Other: unclear |
| E3 | zplane ElastiquePitchV2.vst3 | zplane | VI "ElastiquePitchV2" 2.5.2 (no copyright string) | Other: unclear |

## Counts

Components listed: 46 rows (A 21, B 7, C 7, D 8, E 3). Top-level NI executables (Traktor, Controller Editor, NTKDaemon, NIHardwareService, Native Access) are NI own and are named in the section headers; only A1 and D8 are counted as rows.

| Judgement | Rows |
|---|---|
| NI own | A1, A20 (as packaged), C1, D8 = 4 |
| NI group (iZotope / NI USA) | A6, A7, E1 = 3 |
| AlphaTheta (separate agreement) | A10 = 1 |
| Open source (licence terms only) | A11, A13, A14, A16, B1, B2, B4, C2, C3, C4, C6, C7, D1, D2, D3, D5, D7 = 17 |
| Other company, unclear | A2, A3, A4, A5, A8, A9, A12, A15, A17, A18, A19, A21, B3, B5, B6, B7, C5, D4, D6, E2, E3 = 21 |

## For the contract manager: unclear items

Most important (commercial code or data from companies outside the NI group that sits in or beside Traktor):
1. **zplane (elastique Pro V3)**: time-stretch engine statically linked in Traktor Pro 4.exe, plus the standalone `ElastiquePitchV2.vst3` (v2.5.2). Separate licence from zplane.
2. **Beatport**: `libbeatport.dll` and Beatport/Beatsource streaming login in Traktor. Authorship of the DLL (NI or Beatport) is not visible.
3. **Ableton Link**: Ableton GmbH/AG. Dual licence (GPL-2+ or commercial); NI's route not visible.
4. **The Qt Company**: Qt 6.5.3 static, custom "TP2" build.
5. **Celemony Melodyne VST3 5.4.2.6**: separate product, not part of Traktor; only if Harvesta hosts it.
6. **Meta Demucs / HT-Demucs**: model inside iZMLSSTDSP.dll (stem separation); NI/iZotope's licence for the weights is not visible.
7. **FFTW 3.3**: GPL or MIT commercial licence; which applies to NI is not visible.
8. **Intel IPP, Steinberg ASIO/VST, MPEG Layer-3 (Mp3Ssc decoder, vendor unknown)**: named in the NI licence file; redistribution terms sit with Intel, Steinberg and the MP3 patent holders.
9. **Microsoft** (ONNX Runtime, DirectX compiler DLLs, MSVC runtime): permissive/redistributable, listed for completeness.
10. **USB audio driver stack** for Kontrol S2/S4 MK3 and Z1 MK2 (vendor not confirmed; do not assume).
11. **Sentry** (crash upload service) and **Beatport/Beatsource accounts**: services rather than code.
12. **Factory Sounds** audio loops: artist content licences.

Limits: no decompile; strings only. Internal modules of the 21 Ozone files and the Electron app.asar were not scanned beyond names. Licences named "Open source" come from the shipped licence files where present, otherwise from general knowledge of the projects. Nothing was run, installed, changed or committed.
