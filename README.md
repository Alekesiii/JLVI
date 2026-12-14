<p align="center">
  <img src="assets/banner.png" alt="JLVI: open-source D3D12 layer and launcher" width="100%">
</p>

<p align="center">
  <b>Play your own copy of one Xbox Series title on a Windows PC.</b><br>
  An open-source D3D12 layer validated 10 starts out of 10 on RTX 40, and a launcher that guards your saves.
</p>

<p align="center">
  <a href="https://github.com/Alekesiii/JLVI/releases/latest"><img src="https://img.shields.io/github/v/release/Alekesiii/JLVI?label=version&color=d23a7a" alt="Latest version"></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-GPL--3.0--or--later-5b1a6e" alt="License: GPL-3.0-or-later"></a>
  <img src="https://img.shields.io/badge/platform-Windows%2010%20%7C%2011%20x64-0078D6" alt="Platform: Windows 10 or 11, 64-bit">
  <img src="https://img.shields.io/badge/stability%20gate-10%2F10%20on%20RTX%2040-2ea44f" alt="Stability gate: 10 of 10 on RTX 40">
  <a href="https://discord.gg/W9fQn59dgT"><img src="https://img.shields.io/badge/Discord-join-5865F2?logo=discord&logoColor=white" alt="Discord"></a>
  <a href="https://github.com/Alekesiii/JLVI/releases"><img src="https://img.shields.io/github/downloads/Alekesiii/JLVI/total?label=downloads&color=ff7a4f" alt="Downloads"></a>
</p>

<p align="center">
  <a href="https://github.com/Alekesiii/JLVI/releases/latest"><img src="https://img.shields.io/badge/Download-latest%20release-d23a7a?style=for-the-badge" alt="Download the latest release"></a>
  &nbsp;
  <a href="https://discord.gg/W9fQn59dgT"><img src="https://img.shields.io/badge/Join-Discord-5865F2?style=for-the-badge&logo=discord&logoColor=white" alt="Join the Discord"></a>
  &nbsp;
  <a href="QUICKSTART.md"><img src="https://img.shields.io/badge/Read-quick%20start%20guide-5b1a6e?style=for-the-badge" alt="Read the quick start guide"></a>
</p>

<p align="center"><b>English</b> · <a href="README.fr.md">Français</a></p>

JLVI lets one current-generation Xbox Series title, made with the Microsoft GDK, run on a Windows PC from a copy of that title which you own. Two programs share this repository:

- **the layer** (`jlvi.exe`), written in Rust and licensed GPL-3.0-or-later. It maps the title's executable into memory, answers its console system calls (HLE), recompiles its console shaders to DXIL and draws every frame through Direct3D 12;
- **the launcher** (`lanceur/`), a small Rust and Tauri program that checks the PC, the title folder and the layer package before each start, lets the title play on a copy of your saves, and writes a report when the session ends. Its only network access is the update check described in [The launcher](#the-launcher).

The layer descends from vodka by skuza, a member of the larp family, and JLVI 0.6.1 contains vodka v0.7.1 in full. It is not a renamed copy of it: [What JLVI adds](#what-jlvi-adds) lists, for each part we wrote or brought in, the source file, the switch that controls it, the tests that cover it and what we measured. When a part was written by another project, that project is named on the same line.

> [!IMPORTANT]
> **This repository contains no game files, code, assets, saves, caches or SDK binaries.**
> Use your own lawfully obtained copy of the title. JLVI never ships it, never fetches it and never writes into its folder.
> JLVI is an independent hobby project. It has no tie to the title's developer or publisher, nor to the authors of the projects it builds on, who are credited below and keep their own licenses.

**Contents:** [Quick start](#quick-start) · [Why JLVI](#why-jlvi) · [New in 0.6.1 and launcher 0.3.0](#new-in-061-and-launcher-030) · [The launcher](#the-launcher) · [Status](#status) · [How JLVI compares](#how-jlvi-compares) · [Measured results](#measured-results) · [Requirements](#requirements) · [Troubleshooting and FAQ](#troubleshooting-and-faq) · [What JLVI adds](#what-jlvi-adds) · [Build from source](#build-from-source) · [Tests](#tests) · [Credits](#credits) · [License](#license) · [Community and support](#community-and-support) · [Reporting a problem](#reporting-a-problem)

---

## Quick start

> [!TIP]
> Every command, the PortWatch Lab protocol and where the logs are: [QUICKSTART.md](QUICKSTART.md).

1. **Download and check.** On the [Releases](https://github.com/Alekesiii/JLVI/releases) page, take the `JLVI-<version>-windows-x64.zip` archive and `SHA256SUMS.txt` from the same release, then compare them in PowerShell. Discard any file whose hash differs.

   ```powershell
   Get-FileHash -Algorithm SHA256 .\JLVI-<version>-windows-x64.zip
   ```

2. **Extract to a folder of your own**, for example `C:\JLVI\`: not inside the title folder, not under `Program Files`, not on a network drive. The layer `jlvi.exe` sits at the root of the archive and the launcher in `launcher\`.
3. **Add the prerequisites.** Install the Microsoft Visual C++ 2015-2022 Redistributable (x64), then fetch the third-party runtimes. The script takes each one from its publisher and checks the SHA-256 digest pinned in it.

   ```powershell
   powershell -NoProfile -ExecutionPolicy Bypass -File .\scripts\get-runtimes.ps1 -Components D3D12,DLSS,Streamline,FSR,SDL3
   ```

4. **Open the launcher** (`launcher\jlvi-lanceur.exe`). It surveys the PC read-only, proposes settings, and asks for your title folder and the layer folder. Your saves are copied, checked, and the title plays on that copy. Coming from another launcher? Its import assistant brings your saves over.
5. **Play once to build the shader cache.** The first start takes **30 to 50 minutes** of stutter and a busy CPU while the cache is built on your PC; the launcher notes when the package is warm. Later starts reuse the cache.

---

## Why JLVI

<table>
<tr>
<td width="33%" valign="top">
<b>Stable on RTX 40</b><br><br>
Ray-tracing tiles are no longer unmapped while their buffer lives. 0.5.2, 0.5.3, 0.6.0 and 0.6.1 each made <b>10 clean starts out of 10</b> on an RTX 4060 Laptop GPU, each series with a 30-minute session. A JLVI version is released only after such a series.
</td>
<td width="33%" valign="top">
<b>Native on Intel CPUs</b><br><br>
The AMD-only instructions of the console processor (<code>insertq</code>, <code>extrq</code>, <code>monitorx</code>, <code>mwaitx</code>, <code>clzero</code>, <code>clwb</code>) are rewritten to native code at load, before the title runs its first instruction: <b>33 sites</b> on the current executable.
</td>
<td width="33%" valign="top">
<b>A launcher that checks first</b><br><br>
<b>Twelve guards</b> before any start: never administrator, one session at a time, package files unchanged since they were registered, shaders warm, enough free space. The title always plays on a <b>verified copy of your saves</b>.
</td>
</tr>
<tr>
<td width="33%" valign="top">
<b>PortWatch Lab in one click</b><br><br>
A <b>Lab protocol preset</b> written in one checked write, a read-only <b>pre-flight check</b> of the PC, and a <b>Lab report</b> built from the session log, ready to copy into the Lab form. Nothing is sent anywhere.
</td>
<td width="33%" valign="top">
<b>Bring your saves</b><br><br>
New in launcher 0.3.0: an <b>import assistant</b> copies the saves of another launcher (vodka, LarpCity, larp, MiniXS, larp-amd, VIctory and more) into a JLVI profile. Your original saves are <b>only read</b>.
</td>
<td width="33%" valign="top">
<b>Verified updates</b><br><br>
New in launcher 0.3.0: it checks the <b>releases of this repository</b> on GitHub, at start (a setting you can turn off) and when you click. A new version is downloaded only when you ask, <b>checked against its SHA-256</b>, and installed into a new folder next to the current one.
</td>
</tr>
</table>

Every fix and switch of JLVI is credited to its author and sits behind its own `LARP_*` switch, so each one can be measured alone or turned off.

---

## New in 0.6.1 and launcher 0.3.0

**The layer, 0.6.1**

- **vodka v0.7.1.** The layer now builds on vodka v0.7.1 instead of v0.7.0: particle and texture fixes, safer save reads, audio, water reflection and control fixes, and other stability work. Every JLVI fix and switch of 0.6.0 is kept (26 of 26, see [Proof against vodka v0.7.1](#proof-against-vodka-v071)). The translation changes, so the shader cache is rebuilt once on the first start after upgrading.
- **Ports from larp-amd 4.7 to 4.7.3.** A default for Intel cards, two new switches that are off unless you ask for them (`LARP_RT_KEEP_UPDATE_FLAGS`, `LARP_PROMPT_MOTION`) and a new `highest` value for `LARP_THIN_PRIORITY`. NVIDIA and AMD cards keep their shader and pipeline caches for these ports. See [item 3](#what-jlvi-adds).
- **Intel Arc cards: experimental, not tested.** JLVI 0.6.1 takes larp-amd's Intel default, but we test on NVIDIA only and have no Intel card. Reports from Intel Arc owners are welcome, on [Discord](https://discord.gg/W9fQn59dgT) or in an issue.

**The launcher, 0.3.0**

- **Updates from GitHub.** Everything is in the **Updates** section of the **Settings** page. When the window opens, the launcher asks GitHub for the latest release of this repository; turn **Check for updates at startup** off and it asks only when you click **Check for updates**. A newer release shows an **Update available** badge in the side bar. **Download and verify** fetches the release zip and its `SHA256SUMS.txt` into `%LOCALAPPDATA%\JLVI\mises-a-jour\<version>\`: the zip must match its line of `SHA256SUMS.txt` and, when GitHub gives it, the digest GitHub computes itself, or it is deleted. **Install…** unzips it, after a confirmation, into a new `JLVI-<version>` folder next to the current one, never over an existing folder: the old version, your profiles, save copies and caches are left as they are. **Update profile…** then points a profile at the new package, and **Open the new launcher…** starts the new launcher from its new folder, each after a confirmation. Nothing from the download is run until you ask.
- **Save import assistant.** Coming from another launcher? **Import saves from another launcher…** (on the **Profiles** page, and offered after the first configuration when such saves are found) lists the saves left on this PC by vodka, vodka-rdna, LarpCity, larp, MiniXS, larp-amd, VIctory, Darner and other launchers, or takes a folder you choose, then copies them in three steps into a profile that has no save copy yet, or into a new profile, and checks every file. Your original saves are only read, never changed, and an existing save copy is never overwritten.

The full list, with every author credited, is in `CHANGELOG.md`.

---

## The launcher

Written for JLVI in a Rust workspace (`jlvi-core`, `jlvi-cli`, `jlvi-ui`), with a window (`jlvi-lanceur.exe`) and a command line (`jlvi-launcher.exe`). It keeps several profiles and refuses to start rather than risk your saves or a broken package.

| Feature | What it does |
|---|---|
| **Twelve pre-start guards** | Not administrator, no other session running, a save copy rather than your real saves, package executables and DLLs unchanged since they were registered, shaders warm for the current driver, enough free space, and more. |
| **A copy of your saves per profile** | The title plays on a verified copy under `%LOCALAPPDATA%\JLVI`, never on the original, which JLVI only reads. |
| **Save import assistant** · *new in 0.3.0* | **Import saves from another launcher…** finds the saves of vodka, LarpCity, larp, MiniXS, larp-amd, VIctory and more, or takes a folder you choose, and copies them into a profile with the same checked copy. The originals are only read. |
| **Updates from GitHub** · *new in 0.3.0* | **Settings > Updates**: checks this repository's releases at start (**Check for updates at startup**, on by default) or on **Check for updates**; downloads only on your click; checks the SHA-256 against `SHA256SUMS.txt`; installs into a new folder next to the current one. |
| **PC survey** | Read-only survey of the CPU and AVX2, graphics card and driver, memory, displays and free space, then proposed settings with their reasons. |
| **Warm-up follow-up and session reports** | Notes when the shader cache is warm, and reports each session in real frames per second. |
| **PortWatch Lab protocol preset** | Writes, in one checked write, 4K output rendered at 1440p (DLSS, FSR or XeSS Quality), frame generation off, a 60 fps cap, ray tracing on and Series X quality, then tells whether the profile complies. |
| **Lab report** | Built from the session log, ready to copy into the Lab form. Nothing is sent anywhere. |
| **Pre-flight check** | Read-only check of the Visual C++ runtime, the D3D12 Agility runtime, the 4K display mode, free space and AVX2. |
| **Cleaned log copy** | Removes your Windows profile folder, user name and PC name from a session log before you share it. |
| **Join our Discord** | A button in the window, next to the JLVI logo. |

> [!NOTE]
> **What goes over the network.** The layer `jlvi.exe` has no updater, no telemetry and no network code; the title under it reaches loopback only. The launcher has no telemetry either. Since 0.3.0, its only network access is the update check: it reads the releases of this repository on GitHub and sends nothing about you or your PC. The check at start can be turned off in **Settings > Updates**. Every download is verified against its SHA-256 before use, and nothing is installed without your confirmation. The command line `jlvi-launcher.exe` still has no network code. Up to launcher 0.2.0, the launcher had no network access at all.

A few ideas follow MiniXS-Launcher (portable mode), vodka's launcher (exit diagnostics, render size preview), larpcity #1879 (safe mode) and larp-amd PR #1029 (archive guard), as the launcher's own README credits. How to use it: [QUICKSTART.md](QUICKSTART.md) and `lanceur/docs/lab-testers.md`.

---

## Status

Layer **0.6.1** (vodka v0.7.1 merged into JLVI 0.6.0, plus ports from larp-amd 4.7 to 4.7.3) · launcher **0.3.0** · previous public release: v0.6.0.

| Area | Status | Notes |
|---|---|---|
| Console shader recompiler (to DXIL, HLSL replacement shaders) | Works | Translations are cached on disk. vodka v0.7.1 changes the translation, so the cache is rebuilt once on the first start after upgrading. Compute programs that loop share one loop budget per invocation. Replacement shaders sit in `shaders/replace/` and are compiled with DXC during the build. |
| D3D12 renderer (pipelines, root signatures, descriptor heaps, enhanced barriers, tiled resources) | Works | A warm pipeline manifest rebuilds pipelines at start. Merged barriers use the corrected `access_covers` rule. |
| DXR ray tracing | Works, on | Ray-tracing tiles are no longer unmapped while their buffer lives: this is the device-loss fix of JLVI 0.5.2, kept in 0.6.1. |
| AMD-only CPU instructions on Intel processors | Works | Rewritten to native code at load, before the title runs its first instruction. |
| Hybrid processors (P-cores and E-cores) | On | Background work goes to the E-cores; title threads keep the P-cores. |
| Upscaling and frame generation (DLSS, FSR, XeSS, Reflex) | From vodka | Vendor runtimes are not stored here; the optional `scripts\get-runtimes.ps1` fetches them from their publishers and checks pinned SHA-256 digests. |
| Radeon graphics cards (RDNA 2 and newer) | Experimental | Code from vodka-rdna by VGLALALA, through vodka v0.7.0 and v0.7.1 and through JLVI's own ports of vodka-rdna and larp-amd (see `CHANGELOG.md`). Not tested by JLVI: we test on NVIDIA only and cannot vouch for Radeon yet. |
| Intel Arc graphics cards | Experimental, untested | New in 0.6.1: larp-amd's Intel default is ported (`LARP_NO_LIVE_QUADS=1` on an Intel card, which avoids a known crash of Intel's shader compiler). We have no Intel card and nobody has run JLVI on Intel Arc yet. Reports are welcome. |
| Launcher | 0.3.0, usable | Everything of 0.2.0 (profiles, twelve pre-start guards, a save copy per profile, warm-up follow-up, session reports, read-only PC survey, PortWatch Lab protocol preset, Lab report and pre-flight check), plus updates from GitHub and the save import assistant. |
| Stability gate for 0.6.1 | Passed, 10 of 10 | 10 clean starts in a row on an RTX 4060 Laptop GPU, nine 6-minute sessions and one 30-minute session in the world, after a warm-up that started from an empty shader cache: no GPU device loss, neither at start nor in play; the 58 switches read from the log were in their expected state; peak VRAM 6,787 MiB. A JLVI version is released only after such a series; 0.5.2, 0.5.3 and 0.6.0 each passed 10 of 10 too. |
| Speed of 0.6.1 | 32.7 real fps in the world, 29.4 in cutscenes | Average of the 10 runs of the stability gate on our benchmark (frame cap 60, the benchmark's lighter picture settings). World runs go from 28.7 to 34.8: the first three, right after the shader cache was rebuilt for the new translator, from 28.7 to 30.4, the next seven from 32.7 to 34.8. Not an A/B series, so these figures do not rank 0.6.1 against 0.6.0 or any other build. See [Measured results](#measured-results). |

---

## How JLVI compares

JLVI 0.6.1 next to the five builds at the top of the PortWatch Lab ranking. Each cell rests on the project's own code, documentation or release notes, on PortWatch's public data, or on our own measurement; "not documented" means we found nothing either way. Corrections are welcome in an issue.

| | **JLVI 0.6.1** | vodka v0.7.1 | larp-amd 4.7.3 | LarpCity v1.3.1 | vodka-rdna v1.4.0 | MiniXS v2.2.1 |
|---|---|---|---|---|---|---|
| Based on | vodka v0.7.1 | larp (CNF build) | LarpCity | VIctory, via CNF's larp | vodka 0.6.1 | LarpCity |
| License | GPL-3.0-or-later | GPL-3.0-or-later | GPL-3.0-or-later | GPL-3.0-or-later | GPL-3.0-or-later | GPL-3.0-or-later |
| NVIDIA | **Yes (tested)** | Yes (tested) | Yes | Yes | Not targeted | Yes |
| AMD Radeon | Experimental | Experimental | Yes (main target) | Yes (own build) | Yes (RX 7900 XTX tested) | Yes |
| Intel Arc | Experimental (not tested) | Unverified | Yes | B-series only | not documented | Listed by its launcher |
| PortWatch Lab rank · score¹ | Not ranked (nominated) | 1 · 93.3 | 2 · 91.2 | 3 · 90.5 | 4 · 89.8 | 5 · 88.5 |
| PortWatch Lab fps, RT on² | No reports yet | 26.8 | 24.6 | 23.5 | 27.5 | 24.7 |
| Average fps on our PC, Lab protocol³ | 11.2 | not measured | not measured | not measured | not measured | not measured |
| Fix for RT device loss, validated on RTX 40 | **Yes (10 of 10 starts)**⁴ | not documented⁵ | not documented⁵ | not documented⁵ | not documented⁵ | JLVI's fix since v2.2.0, no validation documented¹⁰ |
| AMD-only CPU instructions rewritten at load (Intel CPUs) | **Yes (33 sites)** | Partial⁶ | Partial⁶ | No⁷ | Partial⁶ | No⁷ |
| Launcher | Yes | Yes | Yes⁸ | Scripts⁸ | Yes | Yes (MiniXS-Launcher) |
| Launcher network access | Updates only, from this repository's GitHub releases¹¹ | Yes | Yes | not documented⁸ | Yes | Yes |
| Launcher self-update | Checks at start (can be turned off); downloads and installs on your click¹¹ | Yes⁹ | On request | Manual | Yes⁹ | Yes⁹ |
| Save copy per profile | **Yes** | No | not documented⁸ | No | No | No |
| Pre-start checks | **Yes (12)** | Yes | Warnings | Yes | Yes | Yes |
| Lab protocol preset, one click | Yes | No | not documented⁸ | not documented⁸ | No | Yes |
| Report to copy for the Lab | Yes | No | not documented⁸ | not documented⁸ | No | Yes |
| Latest release | 0.6.1 (this one) | 2026-12-14 | 2026-12-13 | 2026-12-11 | 2026-12-13 | 2026-12-14 |

<details>
<summary><b>Notes and method</b> (footnotes 1 to 11, sources)</summary>

1. Read from PortWatch's public data as written on 2026-12-14 at 12:22 UTC, and ranked with the site's own rule: builds in testing, each in its better-scoring ray-tracing mode among the modes with at least 25 testers and every part measured. That mode is RT off for vodka, larp-amd, LarpCity and MiniXS, RT on for vodka-rdna. JLVI is nominated in the Lab but has no tester yet, so it has no rank and no Lab figure.
2. The Lab's frame rate with ray tracing on, from testers' reports, as the Lab estimates it for its reference PC (RTX 4070 / Ryzen 7 7700X class, 1440p upscaled to 4K, no frame generation).
3. Our own measurement, one session per build, on one PC: Intel Core i5-12450H, GeForce RTX 4060 Laptop GPU (8 GB), 48 GB of RAM. Lab protocol: 3840x2160 output, 2560x1440 render with DLSS Quality, ray tracing on, no frame generation, Series X quality, frame cap 60, about 5 minutes in the world; the figure is the average of every in-world line of the session log. JLVI 0.6.1: 11.2 fps (from 8.2 to 19.6), at most 7.59 GB of video memory and 12.7 GB of RAM, no crash. JLVI 0.6.0, measured the same way: 11.1 fps (from 6.3 to 14.5); one session each, so this does not rank the two versions. With the same PC, protocol and script we measured three builds outside this top five: kestrel-next 0.20.0, 8.8 fps; thanos-larp 5.6.1, 8.4 fps; clancy-larp 1.8.3, 8.1 fps. The Lab's own figures (row above) are put on its reference PC, so the two rows cannot be compared.
4. Since 0.5.2, JLVI no longer unmaps ray-tracing tiles while their buffer lives (`LARP_RT_DEFER_UNMAP`, default `never`). 0.5.2, 0.5.3, 0.6.0 and 0.6.1 each made 10 starts in a row without a device loss on an RTX 4060 Laptop GPU, each series with a 30-minute session.
5. These builds document other measures against device loss: an NVIDIA driver profile with a larger shader heap (run by the user or applied by the program, with administrator rights) and, in several of them, ray-tracing fixes in the code. We found no fix that they document as validated on RTX 40 with ray tracing on.
6. `clzero` zeroing loops are rewritten when the executable is loaded; the other instructions are handled when they fault (emulated, or patched in place at the first fault).
7. Handled when they fault: emulated by an exception handler, with some sites patched in place at the first fault. LarpCity's main branch patches more of them that way since v1.3.1.
8. LarpCity starts the title through scripts in its release package, and larp-amd's launcher comes in its release package. We did not find their source in the projects' repositories, so for these cells we read the documentation and release notes only. Both layers themselves (`larp.exe`) have no network library.
9. Looks for a new version by itself; installing it takes a click. MiniXS-Launcher can also install without asking, an option that is off by default.
10. Since v2.2.0, MiniXS sets `LARP_RT_DEFER_UNMAP=never` by default; its code and release notes say it is adapted from JLVI. Its notes list it among its RTX 40/50 ray-tracing stability fixes; we found no series of starts documented for it.
11. Since launcher 0.3.0, the window asks the GitHub releases API for the latest release of this repository when it opens (setting **Check for updates at startup**, on by default, in **Settings > Updates**) and when you click **Check for updates**; it sends nothing about you or your PC. Only after your click does it download the release zip and `SHA256SUMS.txt` from that release; the zip must match its line of `SHA256SUMS.txt` and, when GitHub gives it, the digest GitHub computes. After a confirmation it is unzipped into a new folder next to the current one; the old version is left as it is, and the new launcher is opened from its new folder, also after a confirmation. The hash proves the zip is intact and is the one the release lists; it does not prove who published it, and the programs are not code-signed yet. Up to launcher 0.2.0, the launcher had no network access. The command line `jlvi-launcher.exe` has none in 0.3.0, and the layer `jlvi.exe` has none in any version.

Method: PortWatch figures from the site's public `data/community.json` (written at 12:22 UTC and read at 12:37 UTC on 2026-12-14); every other cell from each project's latest release on GitHub (code, README, release notes) and from JLVI's own source, read on 2026-12-13, with the latest releases checked again on 2026-12-14 at 12:37 UTC and the cells of the two new ones (vodka v0.7.1, MiniXS v2.2.1) read again. Repositories: skuza-oss/vodka, iceboerg00/larp-amd, larpcity/larp, VGLALALA/vodka-rdna, Androtim/MiniXS and Androtim/MiniXS-Launcher.

</details>

### Proof against vodka v0.7.1

Anyone can check these numbers with a vodka v0.7.1 checkout next to this source tree.

| Check | vodka v0.7.1 | JLVI 0.6.1 |
|---|---|---|
| Signatures of our 26 fixes and switches (exact strings in `crates/`, `apps/`) | 2 of 26¹ | **26 of 26** |
| Distinct `LARP_*` names in `crates/` and `apps/` | 358 | **484** (126 more) |
| `#[test]` functions in `crates/` and `apps/` | 1,863 | **2,388** |
| Files added under `crates/`, `apps/` and `scripts/` | — | 45 |
| Lines changed in `crates/`, `apps/`, `shaders/`, `scripts/` | — | 180 files, +44,364 / −2,034 |

1. The two found in vodka v0.7.1 are the `access_covers` rule of item 6, which vodka now has too, and the name `LARP_RECORD_PRIORITY`, which vodka v0.7.1 uses with another meaning (JLVI keeps its own).

The full test run (`cargo test`) on the final 0.6.1 commit passed 2,282 tests with 0 failures.

---

## Measured results

> [!NOTE]
> These are our own figures, on one laptop, and no third party has checked them. Your CPU, GPU, driver, settings and shader cache state will change them.

<details>
<summary><b>Show the measured results</b> (A/B series, 0.6.1 benchmark, PortWatch Lab protocol)</summary>

- Machine: Intel Core i5-12450H, NVIDIA GeForce RTX 4060 Laptop GPU (8 GB), 48 GB of RAM.
- Method: frame cap at 60, the same benchmark scene, 4 runs per build, builds alternated. Only frames rendered by the title count ("real" frames); generated frames are left out.

| Build | World (real fps) | Cutscene (real fps) |
|---|---|---|
| larp-based reference build | 30.66 | 26.23 |
| JLVI 0.5.2 | **35.33** | **31.97** |

In that A/B series, every JLVI 0.5.2 run beat every reference run.

**JLVI 0.6.1 on the same benchmark.** The 10 runs of its stability gate, with the frame cap at 60 and the benchmark's lighter picture settings, averaged **32.7 real fps in the world** and **29.4 in cutscenes**. World runs go from 28.7 to 34.8: the first three, right after the shader cache was rebuilt for vodka v0.7.1's translator, from 28.7 to 30.4, and the next seven from 32.7 to 34.8. This is not an A/B series: no reference build was run alternately with it, so these figures do not say whether 0.6.1 is faster or slower than 0.6.0, 0.5.2 or any other build.

**JLVI 0.6.1 with the PortWatch Lab protocol.** On the same PC, with the Lab's test protocol (3840x2160 output, 2560x1440 render with DLSS Quality, ray tracing on, no frame generation, Series X quality, frame cap 60, about 5 minutes in the world), one session of JLVI 0.6.1 averaged **11.2 fps** over every in-world line of its log (from 8.2 to 19.6), with at most 7.59 GB of video memory and 12.7 GB of RAM, and no crash. One session of JLVI 0.6.0, measured the same way, averaged 11.1 fps (from 6.3 to 14.5); one session each is not an A/B series. Three other builds, one session each on the same PC with the same script: kestrel-next 0.20.0, 8.8 fps; thanos-larp 5.6.1, 8.4 fps; clancy-larp 1.8.3, 8.1 fps. The protocol asks much more of the PC than our benchmark: 4K output, ray tracing and Series X quality, which wants about 14.5 GB of video memory, on this 8 GB card.

</details>

---

## Requirements

<details>
<summary><b>Show the requirements</b> (Windows 10 or 11 x64, AVX2, Direct3D 12 with DXR, 8 GB of VRAM recommended)</summary>

| Component | Needed |
|---|---|
| Windows | 64-bit Windows 10 or 11, used from a normal account (no administrator rights needed; JLVI refuses to run as administrator). |
| Processor | A processor with AVX2: release builds target `x86-64-v3`. |
| Graphics card | A Direct3D 12 GPU and driver with Shader Model 6.6, Resource Binding Tier 3 and 32-lane waves, plus DXR for ray tracing. Tested by us: NVIDIA GeForce RTX 40 series (laptop). AMD Radeon: experimental (code from vodka-rdna, not tested by JLVI). Intel Arc: experimental (larp-amd's Intel default, not tested by JLVI). |
| Video memory | 8 GB of VRAM recommended. |
| Visual C++ runtime | The Microsoft Visual C++ 2015-2022 x64 runtime (the "Visual C++ Redistributable", x64): `jlvi.exe` needs `VCRUNTIME140.dll`, `VCRUNTIME140_1.dll` and `MSVCP140.dll`. Get it from Microsoft's own page "Latest supported Visual C++ Redistributable downloads". Without it, `jlvi.exe` stops at once with a "VCRUNTIME140_1.dll was not found" message; the launcher's pre-flight check tells you whether it is installed. |
| Direct3D 12 Agility SDK | Version 1.620.2 beside the layer (`scripts\get-runtimes.ps1` can fetch it). |
| Disk space | About 20 GB free on the system drive: the launcher keeps the shader cache, which is built on your PC while you play, and your save copy in `%LOCALAPPDATA%\JLVI`. It warns below 5 GB. |
| WebView2 | Microsoft Edge WebView2 for the launcher window (already present on Windows 11 and current Windows 10). |
| Internet | To fetch the third-party runtimes and, since launcher 0.3.0, for the update check. The layer itself has no network code. |

</details>

---

## Troubleshooting and FAQ

<details>
<summary><b>Common problems and what to do</b></summary>

| Symptom | What to do |
|---|---|
| `jlvi.exe` stops at once: "VCRUNTIME140_1.dll was not found" | The Microsoft Visual C++ 2015-2022 Redistributable (x64) is missing. Get it from Microsoft's own page "Latest supported Visual C++ Redistributable downloads". The launcher's pre-flight check tells you whether it is present. |
| Windows SmartScreen: "Windows protected your PC" | The programs are not code-signed. Click **More info**, then **Run anyway**, only for files whose hashes you checked (`BUILD.txt` lists the hashes of the three programs). |
| The first start is very long and stutters | Expected: the shader cache is built on your PC, which takes 30 to 50 minutes. Coming from 0.6.0, it is rebuilt once too, because vodka v0.7.1 changes the translation. Later starts reuse the cache. |
| The dry run refuses with "Shaders non prêts" (shaders not ready) | Expected before the first session. `jouer --jouer-quand-meme` (play anyway) passes only that refusal. |
| Series X quality is refused on an 8 GB card | That is the video memory guard: Series X quality asks for about 14.5 GB. Confirm with `--memoire-video-quand-meme` and expect lower frame rates; this is the Lab protocol's choice, not a bug. |
| "Play" is blocked after you added or updated runtimes | A changed file blocks the start until you register the package again: `jlvi-launcher.exe enregistrer-paquet --profil <profile>`. |
| The launcher refuses to start the title | Open PowerShell and the launcher normally, not as administrator: JLVI refuses to run with administrator rights. The dry run (`essai`) lists every check and its reason. |
| Which process to pick in an overlay or a frame-time tool | The game runs inside **`jlvi.exe`**. `jlvi-launcher.exe` and `jlvi-lanceur.exe` are the launcher, not the game. |

</details>

<details>
<summary><b>Frequently asked questions</b></summary>

**Does JLVI include the title?** No. This repository and its releases contain no game files, code, assets, saves, caches or SDK binaries. You need your own copy: the folder that holds its executable. Nothing is ever written into that folder.

**What happens to my saves?** Each profile plays on a checked copy of your saves under `%LOCALAPPDATA%\JLVI`. The folder you point the launcher at is only read.

**Does JLVI go online?** The layer never does. The launcher, since 0.3.0, only reads the releases of this repository on GitHub to tell you about a new version; it sends nothing about you or your PC, and it downloads nothing without your confirmation. Turn **Check for updates at startup** off in **Settings > Updates** and it asks GitHub only when you click **Check for updates**. See [The launcher](#the-launcher).

**Why is the frame rate capped at 60?** 60 is the highest cap the layer offers; the accepted values are 20, 30, 40 and 60. The launcher sets `LARP_FRAME_RATE` in the layer's environment at every launch.

**Does it work on AMD Radeon or Intel Arc?** Both are experimental. Radeon support comes from vodka-rdna; Intel Arc gets larp-amd's Intel default. JLVI is tested on NVIDIA only, and we have no Intel card. Reports are welcome.

**Is JLVI on the PortWatch Lab ranking?** JLVI is nominated in the Lab but has no tester yet, so it has no rank and no Lab figure. The launcher's Lab preset and Lab report are there to make testing easy.

**Where are the logs?** Under `%LOCALAPPDATA%\JLVI\journaux`: one log per session, `jlvi.log` for the launcher's actions, `parties.csv` for measured sessions, and `partage\` for cleaned copies.

</details>

---

## What JLVI adds

Every item says where it comes from. **JLVI** marks work written for this project. **Port** marks code taken from another project's commit or pull request and adapted; its author is credited and the commit is named in the changelog. Changes of strategy sit behind their own `LARP_*` environment switch, so each one can be measured alone or turned off.

<details>
<summary><b>1. Ray-tracing device-loss fix</b> (JLVI)</summary>

JLVI 0.5 lost the GPU device (`DXGI_ERROR_DEVICE_REMOVED`) in about one start out of two. DRED breadcrumbs and our own ray-tracing diagnostics showed the trigger: tiles of a ray-tracing buffer were unmapped while that buffer was still in use. `LARP_RT_DEFER_UNMAP` now defaults to `never`; `0` brings back the old behaviour and `1` defers the unmap instead.

- Code: `crates/larp-gpu/src/sparse.rs` (`DEFER_DEFAULT`), diagnostics in `crates/larp-gpu/src/rtdiag.rs` (`LARP_RT_DIAG`, with `LARP_D3D12_DRED`).
- Tests: `the_deferred_unmapping_follows_the_variable_else_the_default` and the five `rtdiag` tests.
- Result: 10 clean starts out of 10 for 0.5.2, 0.5.3, 0.6.0 and again for 0.6.1, each series with a 30-minute session, on an RTX 4060 Laptop GPU. Peak VRAM in the 0.6.1 series was 6,787 MiB.

</details>

<details>
<summary><b>2. Stability fixes from MiniXS v2.2.0-rc.5</b> (four ports, since 0.6.0)</summary>

MiniXS v2.2.0-rc.5 by Androtim (commit `9b0b839`) gathered four stability fixes. JLVI ports each one onto its own code and credits its author:

- **Ray-tracing builds kept inside their range** (Port of larpcity #6369 by DixonEurAnoos, through MiniXS). When the title asks for an update that cannot be done in place, it becomes a full build, which could write past the range of a compacted structure and overwrite its neighbours (`0x887A0006`, device hung). Each build is checked against the range the title gave its destination; one that would overflow is refused and logged, and its structure is rebuilt at the next call. vodka v0.7.1 brought the same rule, so JLVI 0.6.1 keeps one check, vodka's, with JLVI's limit (the title's range, and the reserved span when there is one) and JLVI's log line. Always on: it is a pure bound. Code: `crates/larp-gpu/src/rt.rs`.
- **Safe views** (Port of larpcity #6324 by ZerefDragnee1l, through MiniXS). What D3D12 leaves undefined becomes defined: a root constant buffer view that the title did not set reads a buffer of zeros, the slot tables of a shader that picks its buffers from the view heap get a full-size buffer of zeros, and vertex and index views are cut to the bytes their host copy holds. Switch `LARP_SAFE_VIEWS` (on; `0` turns it off). Code: `crates/larp-gpu/src/draw.rs` and `shadow.rs`.
- **Guard for geometry chunk moves** (Port from MiniXS). `Host::tiles_move` runs only on graphics-queue submissions, and everything a move holds stays alive until its submission has finished. Switch `LARP_TILES_MOVE_GUARD` (off; it only matters with `LARP_GEOMETRY_CHUNK_HEAPS=1`). Code: `crates/larp-gpu/src/host.rs`.
- **Mouse buttons that stayed held** (Port of MiniXS #671). A lost button-up message no longer leaves aim, fire, throttle or brake held. vodka v0.7.1 added its own release of missed buttons; JLVI 0.6.1 keeps one release path that does both and takes swapped mouse buttons into account. Always on: these paths only ever release a button. Code: `crates/larp-hle/src/modules/gameinput/mnk.rs` and `mouselook.rs`.

</details>

<details>
<summary><b>3. Ports from larp-amd 4.7 to 4.7.3</b> (new in 0.6.1)</summary>

From iceboerg00/larp-amd (GPL-3.0-or-later), release amd-4.7.3 and the notes of 4.7 to 4.7.3. Each commit names its source and author. Each new switch writes its state to the log at start.

- **Intel cards: pixel programs translated without live quads by default** (Port). Intel Arc's shader compiler crashes on pixel programs whose killed lanes go on with their quad (larp-amd issues 619, 346 and 433). On a card whose PCI vendor is Intel, `LARP_NO_LIVE_QUADS` is now `1` unless you set it, and the log says so. It is set where the host device is made, so the translation cache of an NVIDIA or AMD card does not change. Code: `crates/larp-gpu/src/host.rs`. **Not tested by JLVI: we have no Intel card.**
- **Ray-tracing updates keep their build flags on other cards** (Port, `LARP_RT_KEEP_UPDATE_FLAGS`, off). An in-place update keeps the flags of the build it updates on every card but NVIDIA's, as larp-amd does. NVIDIA cards behave as in 0.6.0, switch on or off. Code: `crates/larp-gpu/src/rt.rs`.
- **Button prompts and a mouse at rest** (Port, `LARP_PROMPT_MOTION`, off). With the prompts set to follow the device used last, the mouse counts as used once it has moved 48 counts within 250 ms, so a mouse at rest no longer switches the prompts from a controller to the keyboard (larp-amd issue 1108). Code: `crates/larp-hle/src/mouselook.rs`.
- **Translating threads at the highest priority on request** (Port, `LARP_THIN_PRIORITY=highest`). A third value beside the default (above normal) and `normal`; the default is unchanged. Code: `crates/larp-gpu/src/list/thin.rs`.

</details>

<details>
<summary><b>4. AMD-only CPU instructions handled before the title starts</b> (JLVI, plus two larpcity ports)</summary>

The Xbox Series processor has `insertq`, `extrq`, `monitorx`, `mwaitx`, `clzero` and `clwb`, which Intel processors lack, so each use used to trap into an exception handler. JLVI follows the executable's code from its `.pdata` function table, keeps only the sites it can prove safe, and rewrites them to native code before the first instruction of the title runs. On the current executable that is 33 sites. The site list is cached per executable SHA-256, so later starts skip the scan.

- Load-time pass (JLVI): `crates/larp-loader/src/console_insn/eager/` (`scan.rs`, `list.rs`, `rewrite.rs`), switch `LARP_NATIVE_EAGER`.
- Thunk for the 15-byte `clzero` loop (JLVI): switch `LARP_PATCH_NATIVE`.
- Safe rewriting of code other threads may be running (JLVI): a three-step write separated by `FlushProcessWriteBuffers`, checked against reference models of each instruction written from AMD's manuals in `console_insn/verif.rs`.
- Exception counter (JLVI): a `native:` log line by instruction and by site, `crates/larp-loader/src/native_stats.rs`, switch `LARP_NATIVE_STATS`.
- No rewrite while the title plays, by default (JLVI): switch `LARP_PATCH_AT_RUNTIME`.
- Port: the SSE2 `insertq` thunk from larpcity #5559 and #5616 (`insertq_thunk.rs`, `LARP_PATCH_INSERTQ`) and the in-place `monitorx`/`mwaitx` patch from larpcity #4581 (`wait_patch.rs`, `LARP_PATCH_WAITS`).

</details>

<details>
<summary><b>5. Loop budget for compute shaders</b> (Port of larpcity PR #3007, adapted)</summary>

The first of our two device-loss fixes. Some compute programs of the world lighting can spin without reaching their exit, and nested loop limits multiply. Every counted loop of a compute program now also draws on one budget per invocation (65,536 passes). JLVI added the fixes asked for in that pull request's review, which was never merged upstream, and only the looping programs are translated again. Switch `LARP_SHADER_LOOP_BUDGET` (on). Code: `crates/larp-shader/src/emit/loop_budget.rs` and `emit/bitcode/loop_budget.rs`.

</details>

<details>
<summary><b>6. Barrier merge rule</b> (Port of vodka PR #1320, now in vodka v0.7.1 too)</summary>

When barriers are merged, `access_covers` in `crates/larp-gpu/src/barriers.rs` no longer lets a precise access stand for `COMMON`. Always on. Test: `sync_and_access_covers_are_conservative`.

</details>

<details>
<summary><b>7. Background threads on E-cores</b> (JLVI implementation, after MiniXS #608)</summary>

On hybrid Intel processors, `LARP_CORES_BG` moves pipeline workers, blob writers and DirectStorage decompression to the E-cores, which it finds by the efficiency class Windows reports rather than by processor number. Title threads keep the P-cores. vodka has a similar `LARP_BG_ECORES`; JLVI keeps a single implementation and reads vodka's switch when its own is unset. Code: `crates/larp-hle/src/modules/placement.rs`, with tests such as `e_cores_are_found_by_class_not_by_number` and `background_threads_never_share_the_title_cores`.

</details>

<details>
<summary><b>8. Seventeen measurement switches</b> (JLVI 0.5.3, all off)</summary>

CPU-side experiments, some ours and some adapted from larpcity, MiniXS and vodka pull requests: `LARP_KEEP_SAMPLER_FALLBACKS`, `LARP_WARM_MANIFEST_SCOPED`, `LARP_VIEW_AGE`, `LARP_CPU_A_LAYER`, `LARP_CPU_A_THREADS`, `LARP_LIST7_BORROW`, `LARP_BLOB_BORROW`, `LARP_PASS_NO_ECHO`, `LARP_LATE_MOST`, `LARP_RECORD_PRIORITY`, `LARP_JOIN_WAKE`, `LARP_SEND_GATES`, `LARP_DRAW_MEMOS`, `LARP_UPLOAD_GROWTH_GATE`, `LARP_COPY_ORDER_LOCKFREE`, `LARP_LOOKED_MEMO`, `LARP_TABLEFILL_CACHE`. Each one writes its state to the log at start, so a benchmark run can show what was on. They stay off until a measurement in play shows a gain. Where vodka v0.7.1 uses the same name (`LARP_RECORD_PRIORITY`), JLVI keeps its own meaning and default.

</details>

<details>
<summary><b>9. Work from other projects, credited</b></summary>

| Source | What JLVI took | Switches |
|---|---|---|
| larpcity / LarpCity | More than twenty fixes: heap pass, short record lists, upload accounting, scratch chunk sizes, XAsync lifetime, rules for cutting large submissions, console writes that cannot fail | `LARP_SENDPREP_STRICT`, `LARP_SCRATCH_MIDDLE`, `LARP_UPLOAD_UNRESERVE`, `LARP_TABLE_SIZE_CHECK`, `LARP_RESIDENT_QUERY`, `LARP_SAFECOPY_SMALL` |
| MiniXS (Androtim) | 32 MiB card heaps on 8 GB cards, D3D12 Tight Alignment for placed textures, a stream budget fitted to output size and ray tracing, field of view, keyboard layouts, F12 screenshots | `LARP_TIGHT_ALIGNMENT`, `LARP_AUTO_STREAM_FIT`, `LARP_FOV_*`, `LARP_KEYBOARD_LAYOUT`, `LARP_SCREENSHOT_DIR` |
| larp-amd (iceboerg00) and its contributors | A log writer on its own thread (written anew), the fast-bcpack BCPack decoder checked bit for bit against our own decoder, and in 0.6.1 the ports of item 3 | `LARP_LOG_ASYNC`, `LARP_FAST_BCPACK`, `LARP_NO_LIVE_QUADS`, `LARP_RT_KEEP_UPDATE_FLAGS`, `LARP_PROMPT_MOTION`, `LARP_THIN_PRIORITY` |
| Frame Pacing Lab (Dimi42FR) | A freeze fix and the FSR frame-generation pacer options | `LARP_TINT_EXIT`, `LARP_PACER_HIRES`, `LARP_PACER_SMOOTH`, `LARP_PACER_PRIORITY` |
| Open vodka pull requests (not in v0.7.1) | Video-memory leak fixes (on), tighter texture heaps, a compaction thread, half-size interface targets, relay reuse (off) | `LARP_TEXHEAP_TIGHT`, `LARP_FIXED_CHUNK_HEAPS`, `LARP_COMPACT_THREAD`, `LARP_GEOMETRY_CHUNK_HEAPS`, `LARP_UI_HALF`, `LARP_RELAY_REUSE`, `LARP_DRAIN_ASIDE` |

</details>

<details>
<summary><b>10. Safety choices</b> (JLVI)</summary>

- `jlvi.exe` has no updater, no telemetry and no network code; the title under it reaches loopback only (`crates/larp-hle`, `net.rs`).
- The launcher has no telemetry. Its only network access, since 0.3.0, is the update check: it reads the releases of this repository, downloads nothing without your confirmation and verifies every download against its SHA-256. Up to 0.2.0 it had no network access at all.
- vodka's self-updating launcher and its mirror script are not part of JLVI.
- Mods load only when asked for with `LARP_MODS=1`.
- `scripts\build-release.ps1` refuses a checkout with uncommitted changes and checks that the packaged executable carries the build ID of the commit; every release lists SHA-256 sums.

</details>

<details>
<summary><b>11. The JLVI launcher</b> (JLVI)</summary>

Written for JLVI in a Rust workspace (`jlvi-core`, `jlvi-cli`, `jlvi-ui`); a few ideas follow MiniXS-Launcher (portable mode), vodka's launcher (exit diagnostics, render size preview), larpcity #1879 (safe mode) and larp-amd PR #1029 (archive guard), as its own README credits. It keeps several profiles and runs twelve guards before any start: not administrator, no other session running, a save copy rather than your real saves, package executables and DLLs unchanged since they were registered, shaders warm for the current driver, enough free space, and more. It hands the title a verified copy of your saves, follows shader warm-up, reports each session in real frames per second, surveys the PC read-only and proposes a configuration. More than 900 Rust tests plus PowerShell acceptance tests. Its security check script (`outils\verifier-securite.ps1`) still refuses network libraries, network calls and update plugins in the launcher's own code, with one narrow exception since 0.3.0: the update module (`jlvi-ui\src\mises_a_jour.rs` and the files of `jlvi-ui\src\mises_a_jour\`) may use Windows' own HTTPS client, WinHTTP, and the GitHub releases API of this repository, and nothing else. No network library was added for it.

Since 0.2.0, for PortWatch Lab testers: a **Lab protocol preset** that writes, in one checked write, 4K output rendered at 1440p (DLSS, FSR or XeSS Quality), frame generation off, a 60 fps cap, ray tracing on and Series X quality, then tells whether the profile complies; a **Lab report** built from the session log, ready to copy into the Lab form (nothing is sent anywhere); and a read-only **pre-flight check** of the Visual C++ runtime, the D3D12 Agility runtime, the 4K display mode, free space and AVX2. The window also has a **Join our Discord** button and the JLVI logo.

Since 0.3.0: **updates from GitHub** (checked at start unless you turn it off, downloaded only when you ask, verified against `SHA256SUMS.txt`, installed into a new folder next to the current one) and a **save import assistant** for vodka, LarpCity, larp, MiniXS, larp-amd, VIctory and more, which only reads your original saves.

How to use them: [QUICKSTART.md](QUICKSTART.md) and `lanceur/docs/lab-testers.md`.

</details>

---

## Build from source

<details>
<summary><b>Show how to build the layer and the launcher</b></summary>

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

**Repository layout**

| Path | Content |
|---|---|
| `apps/` | The layer executable (`jlvi.exe`, Cargo package `larp`). |
| `crates/` | Loader, HLE of the Xbox Series GDK system calls (`larp-hle`), D3D12 backend (`larp-gpu`), shader recompiler (`larp-shader`), formats, game hooks. |
| `shaders/` | HLSL replacement shaders. |
| `scripts/` | Build, packaging and runtime scripts. |
| `third-party/` | Bundled third-party code under its own licenses. |
| `lanceur/` | The JLVI launcher. |

</details>

## Tests

<details>
<summary><b>Show how to run the tests</b></summary>

- Layer: `cargo test --workspace` at the root runs more than 2,200 Rust tests; `scripts\check-diagnostics.ps1` also compiles the `diagnostics` feature. On the final 0.6.1 commit: 2,282 tests passed, 0 failures.
- Launcher: `cargo test --workspace` in `lanceur/` runs more than 900 Rust tests, and `outils\tester-tout.ps1` adds the acceptance tests, the privacy check and the security check, whose network rule now allows only the update module's WinHTTP requests to the GitHub releases API.

</details>

---

## Credits

JLVI stands on the work of many people:

- **vodka** by skuza and its contributors, the direct base of the layer ([skuza-oss/vodka](https://github.com/skuza-oss/vodka)), and **vodka-rdna** by VGLALALA, behind vodka's Radeon support.
- **larp** and the **LarpCity** community ([larpcity/larp](https://github.com/larpcity/larp)), and **larp (CNF build)**.
- **VIctory** by Marvisak and **XCL** by ivall.
- **MiniXS** by Androtim ([Androtim/MiniXS](https://github.com/Androtim/MiniXS)) with PEVsufferer's fixes; **Revive** by Szabolcs05; **Boxon**; **DropItLikeItsHot**.
- **larp-amd** by iceboerg00 ([iceboerg00/larp-amd](https://github.com/iceboerg00/larp-amd)) and its pull request authors.
- **Frame Pacing Lab** by Dimi42FR ([Dimi42FR/frame-pacing-lab](https://github.com/Dimi42FR/frame-pacing-lab)).
- **Darner** by TrustNo1 (bindings, mouse look, HDR10 through bandaid), **Community Enhanced larp**, **iPixzl/larp**, **OceanDrive** by SpaYco, **GIMZZY**, **VIctory-xmem** by lobomfz, **jaxe** by MrEikka, **VI-Ultrawide** by outcome, **Tequila** by recompdev, **larp-weather-fix** by sov87, **fast-bcpack** by SergeAx, **Clancy** by ka1qux and **Whiskey** by nerofrizzy (credited through vodka v0.7.1), and **FFmpeg** as the XMA decoder reference.
- Bundled code: AMD D3D12 Memory Allocator (MIT), Opus 1.5.2 (BSD), libdeflate 1.27 (MIT).

## License

JLVI is released under **GPL-3.0-or-later** (see [LICENSE](LICENSE)). Third-party parts keep their own licenses and notices. Each binary release comes with the complete source of that exact build.

---

## Community and support

<p>
  <a href="https://discord.gg/W9fQn59dgT"><img src="https://img.shields.io/badge/Join-Discord-5865F2?style=for-the-badge&logo=discord&logoColor=white" alt="Join the Discord"></a>
</p>

Questions, session reports and news of new releases: join the project's Discord server at [discord.gg/W9fQn59dgT](https://discord.gg/W9fQn59dgT). A problem report with its logs still belongs in a GitHub issue, as described below.

> [!TIP]
> Take JLVI only from the [Releases](https://github.com/Alekesiii/JLVI/releases) page of this repository, and check each archive against `SHA256SUMS.txt` before you open it.

## Reporting a problem

Open an issue on [GitHub](https://github.com/Alekesiii/JLVI/issues) with the layer and launcher versions, your CPU, GPU and driver, and what happened. Attach a session log made with the launcher's **Copy a cleaned version** button on the Journal page, which removes your Windows profile folder, user name and PC name; read it before you attach it. Never attach title files, saves or caches.

---

<p align="center">
  <img src="assets/icon.png" alt="JLVI logo" width="64"><br>
  <sub>JLVI is an independent hobby project, released under GPL-3.0-or-later. · <a href="#top">Back to top</a></sub>
</p>
