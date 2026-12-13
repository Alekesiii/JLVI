# JLVI

**English** · [Français](README.fr.md)

JLVI is a free and open-source (GPL-3.0-or-later) Direct3D 12 compatibility layer, written in Rust, that runs a current-generation Xbox Series title built on the Microsoft GDK on a Windows PC. The layer belongs to the larp family: it is a fork of vodka, and it loads the title's code, answers the console system calls it makes, recompiles its shaders to DXIL and drives a D3D12 renderer. Next to the layer sits the JLVI launcher, a small Tauri application that checks the game folder, the layer package, the save copy and the PC before anything starts, and writes a report after every session.

> **This repository contains no game files, code, assets, saves, caches or SDK binaries.**
> You must own the game and provide your own copy of it. JLVI does not ship it, does not download it and never modifies it.
> JLVI is an independent project. It is not affiliated with, endorsed by or connected to the game's developer or publisher, nor with the projects whose code it reuses (they are credited below and keep their own licenses).

## Contents

- [Status](#status)
- [What JLVI adds on top of vodka](#what-jlvi-adds-on-top-of-vodka)
- [Measured results](#measured-results)
- [Requirements](#requirements)
- [Quick start](#quick-start)
- [Building from source](#building-from-source)
- [Tests](#tests)
- [Repository layout](#repository-layout)
- [Credits and licenses](#credits-and-licenses)
- [Reporting issues](#reporting-issues)

## Status

Layer version 0.5.3, launcher version 0.1.0. Both are young: expect rough edges.

| Component | Status | Notes |
|---|---|---|
| Shader recompiler (console shaders to DXIL, HLSL replacements) | Working | Translations are cached on disk. Compute programs that loop share one loop budget per invocation (`LARP_SHADER_LOOP_BUDGET`, on), which stopped a GPU hang at the entry into the world. Hand-written HLSL replacement shaders live in `shaders/replace/` and are compiled with DXC at build time. |
| D3D12 backend (pipelines, root signatures, descriptors, barriers, residency) | Working | Pipelines are rebuilt from a warm pipeline manifest at start; descriptor tables, enhanced barriers, tiled and placed resources, texture streaming under a VRAM budget. JLVI 0.5.3 fixes `access_covers`, which let a precise access cover `COMMON` when barriers were merged. |
| Ray tracing (DXR) | On, kept enabled | The GPU device-loss fix of JLVI 0.5.2: ray-tracing tiles are no longer unmapped while their buffer lives. `LARP_RT_DEFER_UNMAP` now defaults to `never` (`0` restores the old behaviour, `1` defers the unmap instead). |
| AMD-only console instructions on Intel CPUs (SSE4a `insertq`/`extrq`, `monitorx`/`mwaitx`, `clzero`, `clwb`) | Working | Sites are found by walking the executable's code at load and rewritten to native equivalents before the title runs, so they do not raise illegal-instruction exceptions; the site list is cached per executable hash. A site the scan cannot prove safe stays with the exception handler, which emulates it. Switches: `LARP_NATIVE_EAGER`, `LARP_PATCH_INSERTQ`, `LARP_PATCH_WAITS`, `LARP_PATCH_NATIVE`. |
| Hybrid CPU scheduling (P-cores / E-cores) | On | Title threads stay on P-cores; pipeline workers, blob writers and DirectStorage decompression go to E-cores, found by the efficiency class Windows reports (`LARP_CORES_BG`). |
| Upscalers | Available | NVIDIA DLSS (Super Resolution and Ray Reconstruction), AMD FidelityFX FSR, Intel XeSS, or the game's own TAAU. The vendor runtimes are not in this repository: the optional `scripts\get-runtimes.ps1` fetches them from their publishers with pinned SHA-256 digests. |
| Frame generation and pacing | Available | DLSS frame generation through Streamline, FSR frame generation with its own pacer, XeSS frame generation; NVIDIA Reflex. Reflex 2 Frame Warp is experimental and off. |
| Keyboard and mouse | Working | Native bindings (`bindings.ini`, in-game F10 menu), 1:1 mouse look, optional layout handling for AZERTY/QWERTZ (`LARP_KEYBOARD_LAYOUT`), adjustable field of view; gamepads and DualSense effects. |
| Launcher (`lanceur/`) | 0.1.0, usable | Profiles, twelve guards before every launch, a copy of your saves per profile, shader warm-up follow-up, end-of-session reports in real frames per second, read-only PC diagnostics. No network code, never runs as administrator, English interface with a French translation. |
| Experimental or off by default | Off | Mods (`LARP_MODS=1`), Frame Warp, Series S DLAA, the ported vodka pull requests and VRAM strategies, the 17 new switches of 0.5.3 (CPU batches, `LARP_VIEW_AGE`…). Each stays off until a measurement in play justifies it. |

## What JLVI adds on top of vodka

JLVI started from vodka v0.5.5 and has merged vodka v0.6.0, v0.6.1 and v0.6.3. The [changelog](CHANGELOG.md) lists every change with its source commit. In short:

- **Device-loss fixes.** A per-invocation loop budget for looping compute shaders (after larpcity PR #3007), then in 0.5.2 the ray-tracing tile fix described above. The DRED-based diagnostics that located the fault are kept (`LARP_RT_DIAG`, `LARP_D3D12_DRED`).
- **Native console instructions.** Load-time rewriting of SSE4a and other AMD-only instruction sites, safe in-place rewrites (three-step patching with write-buffer flushes), and a `native:` log line that counts every remaining exception by instruction and site.
- **Ports from LarpCity.** Over twenty fixes: heap pass, record lists, upload accounting, scratch chunk sizes, XAsync lifetime, submission splitting rules, safe console logging, and more.
- **Ports from MiniXS.** 32 MiB card heaps on 8 GB cards, D3D12 Tight Alignment for placed textures, a stream budget fitted to output size and ray tracing, field of view, keyboard layout, F12 screenshots, pipeline wait budget fixes.
- **Ports from larp-amd.** Graphics queue waits for sent copies before tile mappings, an asynchronous log writer, faster idle-window release, and the fast-bcpack BCPack decoder (checked bit for bit against our own decoder).
- **Port from Frame Pacing Lab.** A freeze fix (`tint_lookup_exit`) and the FSR frame-generation pacer options (`LARP_PACER_HIRES`, `LARP_PACER_SMOOTH`, `LARP_PACER_PRIORITY`).
- **Safety.** No updater, no telemetry, the title is limited to loopback networking, mods load only on request.

Every port that changes a strategy rather than fixing a bug sits behind its own environment switch, so each can be measured alone.

## Measured results

These are **our own measurements on one laptop**, not the protocol of any ranking site. Your results will differ with your CPU, GPU, drivers, settings and shader cache state.

- Machine: Intel Core i5-12450H, NVIDIA GeForce RTX 4060 Laptop GPU (8 GB), 48 GB RAM.
- Conditions: frame cap at 60, the same benchmark scene, 4 runs per build, alternated. "Real" frames are the frames the game renders; generated frames are not counted (with 2x frame generation the screen shows roughly twice as many).

| Build | In the world (real fps) | Cutscene (real fps) |
|---|---|---|
| larp-based reference build | 30.66 | 26.23 |
| JLVI 0.5.2 | **35.33** | **31.97** |

Every JLVI run was above every reference run. JLVI 0.5.3 adds stability work and switches that are off by default; its own speed series is not finished, so we do not claim a number for it yet (its validation starts, which were not speed runs, ranged from 30.30 to 33.94 real fps in the world).

Stability: before the fix, JLVI 0.5 lost the GPU device in 8 of 16 starts. The validation rule was ten clean starts in a row, rejected at the first loss. JLVI 0.5.2 and JLVI 0.5.3 each passed **10 starts out of 10 without a GPU device loss**, each including a 30-minute session. Peak VRAM during the 0.5.3 validation was about 6,800 MiB, and VRAM stayed flat across the 30-minute session.

We have not yet measured at 1440p-to-4K Quality without frame generation.

## Requirements

- Windows 10 or 11, 64-bit, and a normal (non-administrator) account.
- A CPU with AVX2: release builds target `x86-64-v3`.
- A Direct3D 12 GPU and driver with Shader Model 6.6, Resource Binding Tier 3 and 32-lane waves; DXR for ray tracing. **Tested: NVIDIA GeForce RTX 40 series (laptop).** AMD (RDNA2 and later) and Intel GPUs are not tested by us and are not supported today.
- 8 GB of VRAM recommended.
- The Microsoft Direct3D 12 Agility SDK 1.620.2 beside the layer, fetched by `scripts\get-runtimes.ps1` (it can also fetch DLSS, Streamline, FidelityFX, XeSS and SDL3).
- Free disk space for the shader cache, which is built on your PC: plan for several GB.
- For the launcher window: Microsoft Edge WebView2 (present on Windows 11 and current Windows 10).

## Quick start

1. Download the release archives from [Releases](https://github.com/Alekesiii/JLVI/releases): the layer zip, and the launcher zip or its Windows setup (.exe).
2. Verify them against `SHA256SUMS.txt` in PowerShell: `Get-FileHash -Algorithm SHA256 .\<file>` must print the same hash (case ignored). Do not use a file whose hash differs.
3. Extract the layer to a folder of your own, outside the game folder. Run `scripts\get-runtimes.ps1` there if you want the Agility SDK and the upscaler runtimes.
4. Start the launcher. On first start it surveys your PC (read-only) and proposes a configuration; then point a profile at your own, legally owned game folder and at the layer package.
5. Play a first session: the shader cache is filled while you play, so the first start is long and stutters. The launcher follows this warm-up and remembers when the package is warm.

The launcher never modifies game files, never asks for administrator rights and has no network access. Your real saves are never handed to the game: each profile plays on its own verified copy.

## Building from source

Prerequisites: Rust through rustup (the layer pins 1.98.1 in `rust-toolchain.toml`), Visual Studio Build Tools with the C++ x64 workload and the Windows SDK, and an x64 DirectX Shader Compiler (DXC). DXC is searched in the `DXC` variable, then the Windows Kits, the Vulkan SDK and `PATH`.

The layer, at the repository root:

```powershell
# development build: target\debug\jlvi.exe
cargo build -p larp
# optimized build for x86-64-v3
$env:RUSTFLAGS = '-C target-cpu=x86-64-v3'; cargo build --release -p larp
# release package: dist\jlvi-win64.zip and dist\SHA256SUMS.txt
.\scripts\build-release.ps1
```

`build-release.ps1` refuses a checkout with uncommitted changes, compiles the replacement shaders with DXC and checks that the packaged executable carries the build ID of the current commit.

The launcher, in `lanceur/` (Rust workspace: `jlvi-core`, `jlvi-cli`, `jlvi-ui`):

```powershell
cd lanceur
cargo build --workspace
```

See `lanceur/CONTRIBUTING.md` for the window's web pages and for packaging.

## Tests

- Layer: `cargo test --workspace` runs more than 1,300 Rust tests; `scripts\check-diagnostics.ps1` also compiles the `diagnostics` feature.
- Launcher: `cargo test` in `lanceur/` runs more than 800 Rust tests, and `powershell -NoProfile -ExecutionPolicy Bypass -File outils\tester-tout.ps1` runs the PowerShell acceptance tests, the Rust tests, the security check (no network crate) and the confidentiality check.

## Repository layout

| Path | What it holds |
|---|---|
| `apps/` | The layer executable (`jlvi.exe`, Cargo package `larp`). |
| `crates/` | Loader, console system calls (`larp-hle`), D3D12 backend (`larp-gpu`), shader recompiler (`larp-shader`), formats, game hooks, ultrawide support. |
| `shaders/` | HLSL replacement shaders. |
| `scripts/` | Build, packaging and runtime download scripts. |
| `third-party/` | Bundled third-party code with its own licenses. |
| `lanceur/` | The JLVI launcher (command line `jlvi-launcher.exe` and window `jlvi-lanceur.exe`). |

## Credits and licenses

JLVI is built on the work of many people. Thanks to:

- **vodka** by skuza and contributors, the direct base of the layer ([skuza-oss/vodka](https://github.com/skuza-oss/vodka)).
- **larp** and the **LarpCity** community ([larpcity/larp](https://github.com/larpcity/larp)), and **larp (CNF build)** and its contributors.
- **VIctory** by Marvisak ([Marvisak/VIctory](https://github.com/Marvisak/VIctory)) and **XCL** by ivall ([ivall/xcl](https://github.com/ivall/xcl)).
- **MiniXS** by Androtim ([Androtim/MiniXS](https://github.com/Androtim/MiniXS)), with PEVsufferer's fixes; **Revive** by Szabolcs05; **Boxon** and **DropItLikeItsHot**.
- **larp-amd** by iceboerg00 ([iceboerg00/larp-amd](https://github.com/iceboerg00/larp-amd)) and its pull request authors.
- **Frame Pacing Lab** by Dimi42FR ([Dimi42FR/frame-pacing-lab](https://github.com/Dimi42FR/frame-pacing-lab)).
- **Darner** by TrustNo1 and contributors (bindings, mouse look, HDR10 through Darner/bandaid).
- **Community Enhanced larp**, **iPixzl/larp**, **OceanDrive** by SpaYco, **GIMZZY**, **VIctory-xmem** by lobomfz, **jaxe** by MrEikka, **VI-Ultrawide** by outcome, **Tequila** by recompdev, **larp-weather-fix** by sov87, **SAS CNF LARP LAUNCHER** by SASKOMANDO, **CNF-Mouse-Keyboard** and **NativeKeyboardandMouse**, **fast-bcpack** by SergeAx, and **FFmpeg** (XMA decoder reference).
- Bundled code: AMD D3D12 Memory Allocator (MIT), Opus 1.5.2 (BSD), libdeflate 1.27 (MIT).

JLVI is licensed under **GPL-3.0-or-later** (see [LICENSE](LICENSE)). Each third-party part keeps its own license and notices. Any binary release of JLVI comes with the complete corresponding source of that exact build.

## Reporting issues

Open an issue on [GitHub](https://github.com/Alekesiii/JLVI/issues) with the layer and launcher versions, your CPU, GPU and driver, and what happened. Attach a session log made with the launcher's **Copy a cleaned version** button (Journal page): it replaces your Windows profile folder, user name and PC name. Read the copy before attaching it. Never attach game files, saves or caches.
