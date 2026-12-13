<p align="center"><img src="assets/banner.png" alt="JLVI: open-source D3D12 layer and launcher" width="100%"></p>

# JLVI

**English** · [Français](README.fr.md)

JLVI lets one current-generation Xbox Series title, made with the Microsoft GDK, run on a Windows PC from a copy of that title which you own. Two programs share this repository:

- **the layer** (`jlvi.exe`), written in Rust and licensed GPL-3.0-or-later. It maps the title's executable into memory, answers its console system calls (HLE), recompiles its console shaders to DXIL and draws every frame through Direct3D 12;
- **the launcher** (`lanceur/`), a small Rust and Tauri program that checks the PC, the title folder and the layer package before each start, lets the title play on a copy of your saves, and writes a report when the session ends. It contains no network code.

The layer descends from vodka by skuza, a member of the larp family, and JLVI 0.6.0 contains vodka v0.7.0 in full. It is not a renamed copy of it. The section [What JLVI adds](#what-jlvi-adds) lists, for each part we wrote or brought in, the source file, the switch that controls it, the tests that cover it and what we measured. When a part was written by another project, that project is named on the same line.

> **This repository contains no game files, code, assets, saves, caches or SDK binaries.**
> Use your own lawfully obtained copy of the title. JLVI never ships it, never fetches it and never writes into its folder.
> JLVI is an independent hobby project. It has no tie to the title's developer or publisher, nor to the authors of the projects it builds on, who are credited below and keep their own licenses.

## Contents

- [Status](#status)
- [What JLVI adds](#what-jlvi-adds)
- [How JLVI compares](#how-jlvi-compares)
- [Proof against vodka v0.7.0](#proof-against-vodka-v070)
- [Measured results](#measured-results)
- [Requirements](#requirements)
- [First start](#first-start)
- [Build from source](#build-from-source)
- [Tests](#tests)
- [Repository layout](#repository-layout)
- [Credits and licenses](#credits-and-licenses)
- [Community](#community)
- [Reporting a problem](#reporting-a-problem)

## Status

Layer **0.6.0** (vodka v0.7.0 merged into JLVI 0.5.4) · launcher **0.2.0** · previous public release: v0.5.3.

| Area | Status | Notes |
|---|---|---|
| Console shader recompiler (to DXIL, HLSL replacement shaders) | Works | Translations are cached on disk. Compute programs that loop share one loop budget per invocation. Replacement shaders sit in `shaders/replace/` and are compiled with DXC during the build. |
| D3D12 renderer (pipelines, root signatures, descriptor heaps, enhanced barriers, tiled resources) | Works | A warm pipeline manifest rebuilds pipelines at start. Merged barriers use the corrected `access_covers` rule. |
| DXR ray tracing | Works, on | Ray-tracing tiles are no longer unmapped while their buffer lives: this is the device-loss fix of JLVI 0.5.2. |
| AMD-only CPU instructions on Intel processors | Works | Rewritten to native code at load, before the title runs its first instruction. |
| Hybrid processors (P-cores and E-cores) | On | Background work goes to the E-cores; title threads keep the P-cores. |
| Upscaling and frame generation (DLSS, FSR, XeSS, Reflex) | From vodka | Vendor runtimes are not stored here; the optional `scripts\get-runtimes.ps1` fetches them from their publishers and checks pinned SHA-256 digests. |
| Radeon graphics cards (RDNA 2 and newer) | Experimental | Code from vodka-rdna by VGLALALA, through vodka v0.7.0 and through JLVI 0.6.0's own ports of vodka-rdna (see `CHANGELOG.md`). Not tested by JLVI: we test on NVIDIA only and cannot vouch for Radeon yet. Intel graphics cards are not supported. |
| Launcher | 0.2.0, usable | Profiles, twelve pre-start guards, a save copy per profile, warm-up follow-up, session reports, read-only PC survey, PortWatch Lab protocol preset, Lab report and pre-flight check. |
| Stability gate for 0.6.0 | Passed, 10 of 10 | 10 clean starts in a row on an RTX 4060 Laptop GPU, nine 6-minute sessions and one 30-minute session in the world: no GPU device loss, neither at start nor in play; the 55 switches read from the log were in their expected state; peak VRAM 6,892 MiB. A JLVI version is released only after such a series; 0.5.2 and 0.5.3 each passed 10 of 10 too. |
| Speed of 0.6.0 | 33.9 real fps in the world, 30.0 in cutscenes | Average of the 10 runs of the stability gate on our benchmark (frame cap 60, the benchmark's lighter picture settings, the same benchmark as the earlier series); world runs from 32.6 to 34.4. Not an A/B series, so these figures do not rank 0.6.0 against 0.5.2 or any other build: no A/B series has been run for 0.6.0 yet. See [Measured results](#measured-results). |

## What JLVI adds

Every item says where it comes from. **JLVI** marks work written for this project. **Port** marks code taken from another project's commit or pull request and adapted; its author is credited and the commit is named in the changelog. Changes of strategy sit behind their own `LARP_*` environment switch, so each one can be measured alone or turned off.

### 1. Ray-tracing device-loss fix (JLVI)

JLVI 0.5 lost the GPU device (`DXGI_ERROR_DEVICE_REMOVED`) in about one start out of two. DRED breadcrumbs and our own ray-tracing diagnostics showed the trigger: tiles of a ray-tracing buffer were unmapped while that buffer was still in use. `LARP_RT_DEFER_UNMAP` now defaults to `never`; `0` brings back the old behaviour and `1` defers the unmap instead.

- Code: `crates/larp-gpu/src/sparse.rs` (`DEFER_DEFAULT`), diagnostics in `crates/larp-gpu/src/rtdiag.rs` (`LARP_RT_DIAG`, with `LARP_D3D12_DRED`).
- Tests: `the_deferred_unmapping_follows_the_variable_else_the_default` and the five `rtdiag` tests.
- Result: 10 clean starts out of 10 for 0.5.2 and again for 0.5.3, each series with a 30-minute session, on an RTX 4060 Laptop GPU. Peak VRAM in the 0.5.3 series was 6,674 MiB, with no upward drift across the 30 minutes.

### 2. Stability fixes from MiniXS v2.2.0-rc.5 (four ports, new in 0.6.0)

MiniXS v2.2.0-rc.5 by Androtim (commit `9b0b839`) gathered four stability fixes. JLVI ports each one onto its own code and credits its author:

- **Ray-tracing builds kept inside their range** (Port of larpcity #6369 by DixonEurAnoos, through MiniXS). When the title asks for an update that cannot be done in place, it becomes a full build, which could write past the range of a compacted structure and overwrite its neighbours (`0x887A0006`, device hung). Each build is now checked against the range the title gave its destination; one that would overflow is refused and logged, and its structure is rebuilt at the next call. Always on: it is a pure bound. Code: `crates/larp-gpu/src/rt.rs`. Test: `a_build_never_writes_past_the_range_the_title_gave_it`.
- **Safe views** (Port of larpcity #6324 by ZerefDragnee1l, through MiniXS). What D3D12 leaves undefined becomes defined: a root constant buffer view that the title did not set reads a buffer of zeros, the slot tables of a shader that picks its buffers from the view heap get a full-size buffer of zeros, and vertex and index views are cut to the bytes their host copy holds. Switch `LARP_SAFE_VIEWS` (on; `0` turns it off). Code: `crates/larp-gpu/src/draw.rs` and `shadow.rs`, five tests.
- **Guard for geometry chunk moves** (Port from MiniXS). `Host::tiles_move` runs only on graphics-queue submissions, and everything a move holds stays alive until its submission has finished. Switch `LARP_TILES_MOVE_GUARD` (off; it only matters with `LARP_GEOMETRY_CHUNK_HEAPS=1`). Code: `crates/larp-gpu/src/host.rs`.
- **Mouse buttons that stayed held** (Port of MiniXS #671). A lost button-up message no longer leaves aim, fire, throttle or brake held: the input poll lets go of the buttons that Windows reports up, raw-input button-ups release them, and every `WM_*BUTTONUP` releases first. Always on: these paths only ever release a button. Code: `crates/larp-hle/src/modules/gameinput/mnk.rs` and `mouselook.rs`, two tests.

### 3. AMD-only CPU instructions handled before the title starts (JLVI, plus two larpcity ports)

The Xbox Series processor has `insertq`, `extrq`, `monitorx`, `mwaitx`, `clzero` and `clwb`, which Intel processors lack, so each use used to trap into an exception handler. JLVI follows the executable's code from its `.pdata` function table, keeps only the sites it can prove safe, and rewrites them to native code before the first instruction of the title runs. On the current executable that is 33 sites. The site list is cached per executable SHA-256, so later starts skip the scan.

- Load-time pass (JLVI): `crates/larp-loader/src/console_insn/eager/` (`scan.rs`, `list.rs`, `rewrite.rs`), switch `LARP_NATIVE_EAGER`, 23 tests.
- Thunk for the 15-byte `clzero` loop (JLVI): switch `LARP_PATCH_NATIVE`.
- Safe rewriting of code other threads may be running (JLVI): a three-step write separated by `FlushProcessWriteBuffers`, checked against reference models of each instruction written from AMD's manuals in `console_insn/verif.rs` (25 tests).
- Exception counter (JLVI): a `native:` log line by instruction and by site, `crates/larp-loader/src/native_stats.rs`, switch `LARP_NATIVE_STATS`.
- No rewrite while the title plays, by default (JLVI): switch `LARP_PATCH_AT_RUNTIME`.
- Port: the SSE2 `insertq` thunk from larpcity #5559 and #5616 (`insertq_thunk.rs`, `LARP_PATCH_INSERTQ`, 9 tests) and the in-place `monitorx`/`mwaitx` patch from larpcity #4581 (`wait_patch.rs`, `LARP_PATCH_WAITS`, 15 tests).

### 4. Loop budget for compute shaders (Port of larpcity PR #3007, adapted)

The first of our two device-loss fixes. Some compute programs of the world lighting can spin without reaching their exit, and nested loop limits multiply. Every counted loop of a compute program now also draws on one budget per invocation (65,536 passes). JLVI added the fixes asked for in that pull request's review, which was never merged upstream, and only the looping programs are translated again. Switch `LARP_SHADER_LOOP_BUDGET` (on). Code: `crates/larp-shader/src/emit/loop_budget.rs` and `emit/bitcode/loop_budget.rs`, 16 tests.

### 5. Barrier merge rule (Port of vodka PR #1320, which is not in v0.7.0)

When barriers are merged, `access_covers` in `crates/larp-gpu/src/barriers.rs` no longer lets a precise access stand for `COMMON`. Always on. Test: `sync_and_access_covers_are_conservative`.

### 6. Background threads on E-cores (JLVI implementation, after MiniXS #608)

On hybrid Intel processors, `LARP_CORES_BG` moves pipeline workers, blob writers and DirectStorage decompression to the E-cores, which it finds by the efficiency class Windows reports rather than by processor number. Title threads keep the P-cores. vodka 0.6.0 has a similar `LARP_BG_ECORES`; JLVI keeps a single implementation and reads vodka's switch when its own is unset. Code: `crates/larp-hle/src/modules/placement.rs`, with tests such as `e_cores_are_found_by_class_not_by_number` and `background_threads_never_share_the_title_cores`.

### 7. Seventeen measurement switches (JLVI 0.5.3, all off)

CPU-side experiments, some ours and some adapted from larpcity, MiniXS and vodka pull requests: `LARP_KEEP_SAMPLER_FALLBACKS`, `LARP_WARM_MANIFEST_SCOPED`, `LARP_VIEW_AGE`, `LARP_CPU_A_LAYER`, `LARP_CPU_A_THREADS`, `LARP_LIST7_BORROW`, `LARP_BLOB_BORROW`, `LARP_PASS_NO_ECHO`, `LARP_LATE_MOST`, `LARP_RECORD_PRIORITY`, `LARP_JOIN_WAKE`, `LARP_SEND_GATES`, `LARP_DRAW_MEMOS`, `LARP_UPLOAD_GROWTH_GATE`, `LARP_COPY_ORDER_LOCKFREE`, `LARP_LOOKED_MEMO`, `LARP_TABLEFILL_CACHE`. Each one writes its state to the log at start, so a benchmark run can show what was on. They stay off until a measurement in play shows a gain.

### 8. Work from other projects, credited

| Source | What JLVI took | Switches |
|---|---|---|
| larpcity / LarpCity | More than twenty fixes: heap pass, short record lists, upload accounting, scratch chunk sizes, XAsync lifetime, rules for cutting large submissions, console writes that cannot fail | `LARP_SENDPREP_STRICT`, `LARP_SCRATCH_MIDDLE`, `LARP_UPLOAD_UNRESERVE`, `LARP_TABLE_SIZE_CHECK`, `LARP_RESIDENT_QUERY`, `LARP_SAFECOPY_SMALL` |
| MiniXS (Androtim) | 32 MiB card heaps on 8 GB cards, D3D12 Tight Alignment for placed textures, a stream budget fitted to output size and ray tracing, field of view, keyboard layouts, F12 screenshots | `LARP_TIGHT_ALIGNMENT`, `LARP_AUTO_STREAM_FIT`, `LARP_FOV_*`, `LARP_KEYBOARD_LAYOUT`, `LARP_SCREENSHOT_DIR` |
| larp-amd (iceboerg00) and its contributors | A log writer on its own thread (written anew), the fast-bcpack BCPack decoder checked bit for bit against our own decoder | `LARP_LOG_ASYNC`, `LARP_FAST_BCPACK` |
| Frame Pacing Lab (Dimi42FR) | A freeze fix and the FSR frame-generation pacer options | `LARP_TINT_EXIT`, `LARP_PACER_HIRES`, `LARP_PACER_SMOOTH`, `LARP_PACER_PRIORITY` |
| Open vodka pull requests (not in v0.7.0) | Video-memory leak fixes (on), tighter texture heaps, a compaction thread, half-size interface targets, relay reuse (off) | `LARP_TEXHEAP_TIGHT`, `LARP_FIXED_CHUNK_HEAPS`, `LARP_COMPACT_THREAD`, `LARP_GEOMETRY_CHUNK_HEAPS`, `LARP_UI_HALF`, `LARP_RELAY_REUSE`, `LARP_DRAIN_ASIDE` |

### 9. Safety choices (JLVI)

- `jlvi.exe` has no updater, no telemetry and no network code; the title under it reaches loopback only (`crates/larp-hle`, `net.rs`).
- vodka's self-updating launcher and its mirror script are not part of JLVI.
- Mods load only when asked for with `LARP_MODS=1`.
- `scripts\build-release.ps1` refuses a checkout with uncommitted changes and checks that the packaged executable carries the build ID of the commit; every release lists SHA-256 sums.

### 10. The JLVI launcher (JLVI)

Written for JLVI in a Rust workspace (`jlvi-core`, `jlvi-cli`, `jlvi-ui`); a few ideas follow MiniXS-Launcher (portable mode), vodka's launcher (exit diagnostics, render size preview), larpcity #1879 (safe mode) and larp-amd PR #1029 (archive guard), as its own README credits. It keeps several profiles and runs twelve guards before any start: not administrator, no other session running, a save copy rather than your real saves, package executables and DLLs unchanged since they were registered, shaders warm for the current driver, enough free space, and more. It hands the title a verified copy of your saves, follows shader warm-up, reports each session in real frames per second, surveys the PC read-only and proposes a configuration. Its check script refuses any network crate. More than 800 Rust tests plus PowerShell acceptance tests. New in 0.2.0, for PortWatch Lab testers: a **Lab protocol preset** that writes, in one checked write, 4K output rendered at 1440p (DLSS, FSR or XeSS Quality), frame generation off, a 60 fps cap, ray tracing on and Series X quality, then tells whether the profile complies; a **Lab report** built from the session log, ready to copy into the Lab form (nothing is sent anywhere); and a read-only **pre-flight check** of the Visual C++ runtime, the D3D12 Agility runtime, the 4K display mode, free space and AVX2. The window also gains a **Join our Discord** button and the new JLVI logo. How to use them: [QUICKSTART.md](QUICKSTART.md) and `lanceur/docs/lab-testers.md`.

## How JLVI compares

JLVI 0.6.0 next to the five builds at the top of the PortWatch Lab ranking. Each cell rests on the project's own code, documentation or release notes, on PortWatch's public data, or on our own measurement; "not documented" means we found nothing either way. Corrections are welcome in an issue.

| | JLVI 0.6.0 | vodka v0.7.0 | LarpCity v1.3.1 | vodka-rdna v1.4.0 | MiniXS v2.1.2 | larp-amd 4.7.3 |
|---|---|---|---|---|---|---|
| Based on | vodka v0.7.0 | larp (CNF build) | VIctory, via CNF's larp | vodka 0.6.1 | LarpCity | LarpCity |
| License | GPL-3.0-or-later | GPL-3.0-or-later | GPL-3.0-or-later | GPL-3.0-or-later | GPL-3.0-or-later | GPL-3.0-or-later |
| NVIDIA | Yes (tested) | Yes (tested) | Yes | Not targeted | Yes | Yes |
| AMD Radeon | Experimental | Experimental | Yes (own build) | Yes (RX 7900 XTX tested) | Yes | Yes (main target) |
| Intel Arc | Not supported | Unverified | B-series only | not documented | Listed by its launcher | Yes |
| PortWatch Lab rank · score¹ | Not ranked (nominated) | 1 · 93.6 | 2 · 90.4 | 3 · 89.2 | 4 · 88.7 | 5 · 88.2 |
| PortWatch Lab fps, RT on² | No reports yet | 26.9 | 24.0 | 27.4 | 25.3 | 24.5 |
| Average fps on our PC, Lab protocol³ | 11.1 | not measured | not measured | not measured | not measured | not measured |
| Fix for RT device loss, validated on RTX 40 | Yes (10 of 10 starts)⁴ | not documented⁵ | not documented⁵ | not documented⁵ | not documented⁵ | not documented⁵ |
| AMD-only CPU instructions rewritten at load (Intel CPUs) | Yes (33 sites) | Partial⁶ | No⁷ | Partial⁶ | No⁷ | Partial⁶ |
| Launcher | Yes | Yes | Scripts⁸ | Yes | Yes (MiniXS-Launcher) | Yes⁸ |
| Launcher network access | None | Yes | not documented⁸ | Yes | Yes | Yes |
| Launcher self-update | None | Yes⁹ | Manual | Yes⁹ | Yes⁹ | On request |
| Save copy per profile | Yes | No | No | No | No | not documented⁸ |
| Pre-start checks | Yes (12) | Yes | Yes | Yes | Yes | Warnings |
| Lab protocol preset, one click | Yes | No | not documented⁸ | No | Yes | not documented⁸ |
| Report to copy for the Lab | Yes | No | not documented⁸ | No | Yes | not documented⁸ |
| Latest release | 0.6.0 (this one) | 2026-12-12 | 2026-12-11 | 2026-12-13 | 2026-12-11 | 2026-12-13 |

1. Read from PortWatch's public data as written on 2026-12-13 at 22:52 UTC, and ranked with the site's own rule: builds in testing, each in its better-scoring ray-tracing mode among the modes with at least 25 testers and every part measured. That mode is RT off for vodka, LarpCity, MiniXS and larp-amd, RT on for vodka-rdna. JLVI is nominated in the Lab but has no tester yet, so it has no rank and no Lab figure.
2. The Lab's frame rate with ray tracing on, from testers' reports, as the Lab estimates it for its reference PC (RTX 4070 / Ryzen 7 7700X class, 1440p upscaled to 4K, no frame generation).
3. Our own measurement, one session per build, on one PC: Intel Core i5-12450H, GeForce RTX 4060 Laptop GPU (8 GB), 48 GB of RAM. Lab protocol: 3840x2160 output, 2560x1440 render with DLSS Quality, ray tracing on, no frame generation, Series X quality, frame cap 60, about 5 minutes in the world; the figure is the average of every in-world line of the session log. JLVI 0.6.0: 11.1 fps (from 6.3 to 14.5), at most 7.57 GB of video memory and 12.9 GB of RAM, no crash. With the same PC, protocol and script we measured three builds outside this top five: kestrel-next 0.20.0, 8.8 fps; thanos-larp 5.6.1, 8.4 fps; clancy-larp 1.8.3, 8.1 fps. The Lab's own figures (row above) are put on its reference PC, so the two rows cannot be compared.
4. Since 0.5.2, JLVI no longer unmaps ray-tracing tiles while their buffer lives (`LARP_RT_DEFER_UNMAP`, default `never`). 0.5.2, 0.5.3 and 0.6.0 each made 10 starts in a row without a device loss on an RTX 4060 Laptop GPU, each series with a 30-minute session.
5. These builds document other measures against device loss: an NVIDIA driver profile with a larger shader heap (run by the user or applied by the program, with administrator rights) and, in several of them, ray-tracing fixes in the code. We found no fix that they document as validated on RTX 40 with ray tracing on.
6. `clzero` zeroing loops are rewritten when the executable is loaded; the other instructions are handled when they fault (emulated, or patched in place at the first fault).
7. Handled when they fault: emulated by an exception handler, with some sites patched in place at the first fault. LarpCity's main branch patches more of them that way since v1.3.1.
8. LarpCity starts the title through scripts in its release package, and larp-amd's launcher comes in its release package. We did not find their source in the projects' repositories, so for these cells we read the documentation and release notes only. Both layers themselves (`larp.exe`) have no network library.
9. Looks for a new version by itself; installing it takes a click. MiniXS-Launcher can also install without asking, an option that is off by default.

Method: PortWatch figures from the site's public `data/community.json` (written at 22:52 UTC and read at 23:05 UTC on 2026-12-13); every other cell from each project's latest release on GitHub (code, README, release notes) and from JLVI's own source, read on 2026-12-13, with the latest releases checked again at 23:06 UTC. Repositories: skuza-oss/vodka, larpcity/larp, Androtim/MiniXS and Androtim/MiniXS-Launcher, VGLALALA/vodka-rdna, iceboerg00/larp-amd.

## Proof against vodka v0.7.0

Anyone can check these numbers with a vodka v0.7.0 checkout next to this source tree.

| Check | vodka v0.7.0 | JLVI 0.6.0 |
|---|---|---|
| Signatures of our 26 fixes and switches (exact strings in `crates/`, `apps/`) | 0 of 26 | 26 of 26 |
| Distinct `LARP_*` names in `crates/` and `apps/` | 316 | 443 (127 more) |
| `#[test]` functions in `crates/` and `apps/` | 1,350 | 1,874 |
| Files added under `crates/`, `apps/` and `scripts/` | — | 46 |
| Lines changed in `crates/`, `apps/`, `shaders/`, `scripts/` | — | 182 files, +44,764 / −1,995 |

The full test run (`cargo test`) on the final 0.6.0 commit passed 1,827 tests with 0 failures, and the `diagnostics` feature still builds.

## Measured results

These are our own figures, on one laptop, and no third party has checked them. Your CPU, GPU, driver, settings and shader cache state will change them.

- Machine: Intel Core i5-12450H, NVIDIA GeForce RTX 4060 Laptop GPU (8 GB), 48 GB of RAM.
- Method: frame cap at 60, the same benchmark scene, 4 runs per build, builds alternated. Only frames rendered by the title count ("real" frames); generated frames are left out.

| Build | World (real fps) | Cutscene (real fps) |
|---|---|---|
| larp-based reference build | 30.66 | 26.23 |
| JLVI 0.5.2 | **35.33** | **31.97** |

In that A/B series, every JLVI 0.5.2 run beat every reference run.

**JLVI 0.6.0 on the same benchmark.** The 10 runs of its stability gate, with the frame cap at 60 and the benchmark's lighter picture settings, averaged **33.9 real fps in the world** (runs from 32.6 to 34.4) and **30.0 in cutscenes**. This is not an A/B series: no reference build was run alternately with it, so these figures do not say whether 0.6.0 is faster or slower than 0.5.2 or any other build.

**JLVI 0.6.0 with the PortWatch Lab protocol.** On the same PC, with the Lab's test protocol (3840x2160 output, 2560x1440 render with DLSS Quality, ray tracing on, no frame generation, Series X quality, frame cap 60, about 5 minutes in the world), one session of JLVI 0.6.0 averaged **11.1 fps** over every in-world line of its log (from 6.3 to 14.5), with at most 7.57 GB of video memory and 12.9 GB of RAM, and no crash. Three other builds, one session each on the same PC with the same script: kestrel-next 0.20.0, 8.8 fps; thanos-larp 5.6.1, 8.4 fps; clancy-larp 1.8.3, 8.1 fps. The protocol asks much more of the PC than our benchmark: 4K output, ray tracing and Series X quality, which wants about 14.5 GB of video memory, on this 8 GB card.

## Requirements

- 64-bit Windows 10 or 11, used from a normal account (no administrator rights needed).
- A processor with AVX2: release builds target `x86-64-v3`.
- A Direct3D 12 GPU and driver with Shader Model 6.6, Resource Binding Tier 3 and 32-lane waves, plus DXR for ray tracing. Tested by us: NVIDIA GeForce RTX 40 series (laptop). AMD Radeon: experimental (code from vodka-rdna, not tested by JLVI). Intel graphics cards are not supported.
- 8 GB of VRAM recommended.
- The Microsoft Visual C++ 2015-2022 x64 runtime (the "Visual C++ Redistributable", x64): `jlvi.exe` needs `VCRUNTIME140.dll`, `VCRUNTIME140_1.dll` and `MSVCP140.dll`. Get it from Microsoft's own page "Latest supported Visual C++ Redistributable downloads". Without it, `jlvi.exe` stops at once with a "VCRUNTIME140_1.dll was not found" message; the launcher's pre-flight check tells you whether it is installed.
- The Microsoft Direct3D 12 Agility SDK 1.620.2 beside the layer (`scripts\get-runtimes.ps1` can fetch it).
- Several GB of free space for the shader cache, which is built on your PC while you play.
- Microsoft Edge WebView2 for the launcher window (already present on Windows 11 and current Windows 10).

## First start

1. Take the archives from the [Releases](https://github.com/Alekesiii/JLVI/releases) page and compare each with `SHA256SUMS.txt` (`Get-FileHash -Algorithm SHA256 <file>` in PowerShell). Discard any file whose hash differs.
2. Unpack the layer into a folder of its own, outside the title folder, and run `scripts\get-runtimes.ps1` there if you want the Agility SDK and the upscaler runtimes.
3. Open the launcher. It surveys the PC, proposes settings, and asks for your title folder and the layer folder.
4. The first session fills the shader cache, so it starts slowly and stutters. The launcher notes when the package is warm.

## Build from source

You need Rust through rustup (the layer pins 1.98.1 in `rust-toolchain.toml`), Visual Studio Build Tools with the C++ x64 workload and the Windows SDK, and an x64 DirectX Shader Compiler (DXC), found through the `DXC` variable, the Windows Kits, the Vulkan SDK or `PATH`.

```powershell
# layer, debug: target\debug\jlvi.exe
cargo build -p larp
# layer, optimized for x86-64-v3
$env:RUSTFLAGS = '-C target-cpu=x86-64-v3'; cargo build --release -p larp
# release package and SHA256SUMS.txt in dist\
.\scripts\build-release.ps1
# launcher
cd lanceur; cargo build --workspace
```

## Tests

- Layer: `cargo test --workspace` at the root runs more than 1,700 Rust tests; `scripts\check-diagnostics.ps1` also compiles the `diagnostics` feature.
- Launcher: `cargo test --workspace` in `lanceur/` runs more than 800 Rust tests, and `outils\tester-tout.ps1` adds the acceptance, network-free and privacy checks.

## Repository layout

| Path | Content |
|---|---|
| `apps/` | The layer executable (`jlvi.exe`, Cargo package `larp`). |
| `crates/` | Loader, HLE of the Xbox Series GDK system calls (`larp-hle`), D3D12 backend (`larp-gpu`), shader recompiler (`larp-shader`), formats, game hooks. |
| `shaders/` | HLSL replacement shaders. |
| `scripts/` | Build, packaging and runtime scripts. |
| `third-party/` | Bundled third-party code under its own licenses. |
| `lanceur/` | The JLVI launcher. |

## Credits and licenses

JLVI stands on the work of many people:

- **vodka** by skuza and its contributors, the direct base of the layer ([skuza-oss/vodka](https://github.com/skuza-oss/vodka)), and **vodka-rdna** by VGLALALA, behind vodka's Radeon support.
- **larp** and the **LarpCity** community ([larpcity/larp](https://github.com/larpcity/larp)), and **larp (CNF build)**.
- **VIctory** by Marvisak and **XCL** by ivall.
- **MiniXS** by Androtim ([Androtim/MiniXS](https://github.com/Androtim/MiniXS)) with PEVsufferer's fixes; **Revive** by Szabolcs05; **Boxon**; **DropItLikeItsHot**.
- **larp-amd** by iceboerg00 ([iceboerg00/larp-amd](https://github.com/iceboerg00/larp-amd)) and its pull request authors.
- **Frame Pacing Lab** by Dimi42FR ([Dimi42FR/frame-pacing-lab](https://github.com/Dimi42FR/frame-pacing-lab)).
- **Darner** by TrustNo1 (bindings, mouse look, HDR10 through bandaid), **Community Enhanced larp**, **iPixzl/larp**, **OceanDrive** by SpaYco, **GIMZZY**, **VIctory-xmem** by lobomfz, **jaxe** by MrEikka, **VI-Ultrawide** by outcome, **Tequila** by recompdev, **larp-weather-fix** by sov87, **fast-bcpack** by SergeAx, and **FFmpeg** as the XMA decoder reference.
- Bundled code: AMD D3D12 Memory Allocator (MIT), Opus 1.5.2 (BSD), libdeflate 1.27 (MIT).

JLVI is released under **GPL-3.0-or-later** (see [LICENSE](LICENSE)). Third-party parts keep their own licenses and notices. Each binary release comes with the complete source of that exact build.

## Community

Questions, session reports and news of new releases: join the project's Discord server at [discord.gg/W9fQn59dgT](https://discord.gg/W9fQn59dgT). A problem report with its logs still belongs in a GitHub issue, as described below.

## Reporting a problem

Open an issue on [GitHub](https://github.com/Alekesiii/JLVI/issues) with the layer and launcher versions, your CPU, GPU and driver, and what happened. Attach a session log made with the launcher's **Copy a cleaned version** button on the Journal page, which removes your Windows profile folder, user name and PC name; read it before you attach it. Never attach title files, saves or caches.
