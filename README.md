<p align="center">
  <img src="assets/banner.png" alt="JLVI: open-source D3D12 layer and launcher, for Windows and Linux, on NVIDIA, AMD and Intel graphics" width="100%">
</p>

<p align="center">
  <b>Play your own copy of one Xbox Series title on a PC.</b><br>
  An open-source D3D12 layer and a launcher that guards your saves, for Windows and Linux, on NVIDIA, AMD and Intel graphics.
</p>

<p align="center">
  <a href="https://github.com/Alekesiii/JLVI/releases/tag/launcher-v0.4.3"><img src="https://img.shields.io/github/v/release/Alekesiii/JLVI?label=version&color=d23a7a" alt="Latest version"></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-GPL--3.0--or--later-5b1a6e" alt="License: GPL-3.0-or-later"></a>
  <img src="https://img.shields.io/badge/platform-Windows%2010%20%7C%2011%20%C2%B7%20Linux-0078D6" alt="Platform: Windows 10 or 11, and Linux">
  <img src="https://img.shields.io/badge/graphics-NVIDIA%20%C2%B7%20AMD%20%C2%B7%20Intel-ff7a4f" alt="Graphics: NVIDIA, AMD and Intel">
  <a href="https://discord.gg/W9fQn59dgT"><img src="https://img.shields.io/badge/Discord-join-5865F2?logo=discord&logoColor=white" alt="Discord"></a>
  <a href="https://github.com/Alekesiii/JLVI/releases"><img src="https://img.shields.io/github/downloads/Alekesiii/JLVI/total?label=downloads&color=d23a7a" alt="Downloads"></a>
</p>

<p align="center">
  <a href="https://github.com/Alekesiii/JLVI/releases/tag/launcher-v0.4.3"><img src="https://img.shields.io/badge/Download-latest%20release-d23a7a?style=for-the-badge" alt="Download the latest release"></a>
  &nbsp;
  <a href="https://discord.gg/W9fQn59dgT"><img src="https://img.shields.io/badge/Join-Discord-5865F2?style=for-the-badge&logo=discord&logoColor=white" alt="Join the Discord"></a>
  &nbsp;
  <a href="QUICKSTART.md"><img src="https://img.shields.io/badge/Read-quick%20start%20guide-5b1a6e?style=for-the-badge" alt="Read the quick start guide"></a>
</p>

<p align="center"><b>English</b> · <a href="README.fr.md">Français</a></p>

### [Windows · Download JLVI 0.6.3 with launcher 0.4.3](https://github.com/Alekesiii/JLVI/releases/download/launcher-v0.4.3/JLVI-0.6.3-launcher-0.4.3-windows-x64.zip)

1. Extract the full ZIP to a new folder on any drive and open `launcher\jlvi-lanceur.exe`. On first launch, review and save the proposed configuration.
2. Click **Set up JLVI**. To fix an existing profile, open **Profiles**, select it and click **Connect this profile to JLVI**. This changes paths and engine references. Create a separate profile to keep old settings separate.
3. Check the detected folder containing `jlvi.exe`, then choose the game and saves folders. If you have no saves, create a separate empty folder. Confirm, review and register the package, import a copy of your saves and run a dry run.
4. For a local build, select your own complete package folder. The launcher calculates its hash. Published hashes verify official downloads.

**First session or recovery** — Close Vodka, extract the complete ZIP into a new folder and open the launcher from there. In **Profiles**, select the existing profile, choose **Connect this profile to JLVI** and point it to the new package. Review the files and click **Register the package…**. If the save copy is missing, retry importing into that profile. Interrupted copies are preserved under numbered names such as `JLVI.partiel-1`. Resolve any other refusals first, then choose **Play anyway…** for initial shader compilation.

The Windows ZIP includes Microsoft D3D12Core.dll (Agility SDK 1.620.2). Use and redistribution of this component require agreement to the Microsoft terms in D3D12/LICENSE.txt.

**Save import** — Select the save source, then the JLVI and game folders. Review both paths before copying. No specific drive is required.

**Windows notice** — Antivirus engines flagged the 0.4.0 launcher and setup program. Avoid both files pending review. Version 0.4.3 is unsigned. SHA-256 checksums verify download integrity and do not guarantee safety.

JLVI lets one current-generation Xbox Series title, made with the Microsoft GDK, run on a PC from a copy of that title which you own. Two programs share this repository:

- **the layer** (`jlvi.exe`), written in Rust and licensed GPL-3.0-or-later. It maps the title's executable into memory, answers its console system calls (HLE), recompiles its console shaders to DXIL and draws every frame through Direct3D 12. It runs on Windows, and on Linux through Proton or Wine;
- **the launcher** (`lanceur/`), a small Rust and Tauri program for Windows and Linux that checks the PC, the title folder and the layer package before each start, lets the title play on a copy of your saves, suggests a graphics quality for your hardware, manages mods and prepares a problem report. Its only network access is the update check described in [The launcher](#the-launcher).

The layer descends from vodka by skuza, a member of the larp family, and JLVI 0.6.3 contains vodka v0.7.5 in full. It is not a renamed copy of it: [What JLVI adds](#what-jlvi-adds) lists, for each part we wrote or brought in, the source file, the switch that controls it and the tests that cover it. When a part was written by another project, that project is named on the same line.

> [!IMPORTANT]
> **This repository contains no game files, code, assets, saves, caches or SDK binaries.**
> Use your own lawfully obtained copy of the title. JLVI never ships it, never fetches it and never writes into its folder.
> JLVI is an independent hobby project. It has no tie to the title's developer or publisher, nor to the authors of the projects it builds on, who are credited below and keep their own licenses.

**Contents:** [Quick start](#quick-start) · [Compatibility](#compatibility) · [Why JLVI](#why-jlvi) · [New in 0.6.3 and launcher 0.4.0](#new-in-063-and-launcher-040) · [The launcher](#the-launcher) · [Status](#status) · [How JLVI compares](#how-jlvi-compares) · [Example benchmark](#example-benchmark) · [Troubleshooting and FAQ](#troubleshooting-and-faq) · [What JLVI adds](#what-jlvi-adds) · [Build from source](#build-from-source) · [Credits](#credits) · [License](#license) · [Community and support](#community-and-support)

---

## Quick start

> [!TIP]
> Every command, the PortWatch Lab protocol and where the logs are: [QUICKSTART.md](QUICKSTART.md).

### Windows

1. **Download and check.** On the [Releases](https://github.com/Alekesiii/JLVI/releases) page, take `JLVI-0.6.3-launcher-0.4.3-windows-x64.zip` and `SHA256SUMS.txt` from the same release, then compare them in PowerShell. Discard any file whose hash differs.

   ```powershell
   Get-FileHash -Algorithm SHA256 .\JLVI-0.6.3-launcher-0.4.3-windows-x64.zip
   ```

2. **Extract to a folder of your own**, for example `C:\JLVI\`: not inside the title folder, not under `Program Files`, not on a network drive. The layer `jlvi.exe` sits at the root of the archive and the launcher in `launcher\`.
3. **Add the prerequisites.** Get the Microsoft Visual C++ 2015-2022 Redistributable (x64), then fetch the third-party runtimes. The script takes each one from its publisher and checks the SHA-256 digest pinned in it.

   ```powershell
   powershell -NoProfile -ExecutionPolicy Bypass -File .\scripts\get-runtimes.ps1 -Components DLSS,Streamline,FSR,SDL3
   ```

4. **Open the launcher** (`launcher\jlvi-lanceur.exe`). It surveys the PC read-only, proposes settings and a graphics quality for your hardware, and asks for your title folder and the layer folder. Your saves are copied, checked, and the title plays on that copy. Coming from another launcher? Its import assistant brings your saves over.
5. **Play once to build the shader cache.** The first start takes **30 to 50 minutes** of stutter and a busy CPU while the cache is built on your PC; the launcher notes when the package is warm. Later starts reuse the cache.

### Linux

1. **Download and check** `JLVI-<version>-linux-x86_64.tar.gz` and `SHA256SUMS.txt` from the same release:

   ```sh
   sha256sum -c --ignore-missing SHA256SUMS.txt
   ```

2. **Extract it to a folder of your own** (`tar xzf JLVI-<version>-linux-x86_64.tar.gz`), outside the title folder. The archive holds the same `jlvi.exe` as the Windows zip, the replacement shaders and the `linux/` scripts.
3. **Choose how to run it:** Proton through [umu-launcher](https://github.com/Open-Wine-Components/umu-launcher) (a recent GE-Proton or Proton Experimental), or Wine with a 64-bit prefix that holds vkd3d-proton and DXVK. The steps, the check of your setup and the shader compiler that the layer needs (fetched from Microsoft and checked by its SHA-256 on your PC, never shipped by JLVI) are in `linux/README.md` inside the archive.
4. **Open the native Linux launcher** from the extracted folder with `./launcher/jlvi-lanceur` (GTK 3, WebKitGTK 4.1, glibc 2.35+). For the CLI use `./launcher/jlvi-launcher --help`. Read `LINUX.md` before starting. Linux support is experimental. Gameplay has not been validated on Linux. Back up your saves first.
5. **Play once to build the shader cache**, as on Windows.

---

## Compatibility

JLVI is compatible with:

| | |
|---|---|
| **Systems** | Windows 10 and 11, 64-bit · Linux x86_64 (through Proton with umu-launcher, or Wine with vkd3d-proton) |
| **NVIDIA** | GeForce RTX 20, 30, 40 and 50 series |
| **AMD** | Radeon RX 6000 series and newer (RDNA 2, RDNA 3, RDNA 4) |
| **Intel** | Arc graphics cards, and Intel integrated graphics |

There is no list of allowed cards in the layer: it takes the most capable graphics card of the PC that has the Direct3D 12 features below, and keeps an integrated GPU only when no dedicated card has them. Each vendor gets its own settings where it needs them: DLSS, Reflex and Streamline on NVIDIA, the vodka-rdna workarounds and FSR fixes on AMD, a shader compiler workaround and the XeSS extras on Intel.

If something does not work on your PC, tell us on the [Discord server](https://discord.gg/W9fQn59dgT) with your CPU, graphics card and driver version, so that it can be fixed.

### Minimum requirements

| Component | Needed |
|---|---|
| System | 64-bit Windows 10 or 11, used from a normal account (JLVI refuses to run as administrator), or a 64-bit x86 Linux with Proton or Wine. |
| Processor | A processor with AVX2: release builds target `x86-64-v3`. |
| Graphics | Direct3D 12 at feature level 12_0 with Shader Model 6.6, enhanced barriers and mesh shaders, on a current driver. Ray tracing uses DXR 1.1; without it, the layer turns ray tracing off. On Linux, these features come from vkd3d-proton and your Vulkan driver. |
| Video memory | 8 GB recommended. The launcher's **Machine** page suggests a quality from your video memory and RAM: Low below 8 GB, Medium from 8 GB, High from 12 GB, Ultra from 16 GB (with 32 GB of RAM). |
| Memory | 16 GB of RAM recommended, more with integrated graphics, which take their video memory from it. |
| Visual C++ runtime (Windows) | The Microsoft Visual C++ 2015-2022 x64 runtime: `jlvi.exe` needs `VCRUNTIME140.dll`, `VCRUNTIME140_1.dll` and `MSVCP140.dll`. The launcher's pre-flight check tells you whether it is present. |
| Direct3D 12 Agility SDK (Windows) | Version 1.620.2 beside the layer (`scripts\get-runtimes.ps1` can fetch it). |
| Disk space | About 20 GB free for the shader cache, which is built on your PC while you play, and your save copy. |
| WebView2 (Windows launcher) | Microsoft Edge WebView2, already present on Windows 11 and current Windows 10. |

> [!NOTE]
> **Integrated graphics.** An integrated GPU shares the PC's memory and is much slower than a dedicated card: expect low frame rates, even at the Low quality the launcher suggests, and a longer first start. Integrated graphics without mesh shaders (older Intel UHD and Iris Xe graphics, for example) cannot draw the parts of the picture that need them. The Intel Arc graphics of Core Ultra processors have mesh shaders and DXR 1.1.

---

## Why JLVI

<table>
<tr>
<td width="33%" valign="top">
<b>Every GPU vendor, two systems</b><br><br>
NVIDIA GeForce RTX 20 to 50, AMD Radeon, Intel Arc and Intel integrated graphics, on <b>Windows</b> and on <b>Linux</b> (Proton or Wine). The same <code>jlvi.exe</code> runs on both.
</td>
<td width="33%" valign="top">
<b>Released only after 10 clean starts</b><br><br>
Ray-tracing tiles are no longer unmapped while their buffer lives. JLVI 0.5.2, 0.5.3, 0.6.0, 0.6.1 and 0.6.3 each made <b>10 clean starts out of 10</b> in a row before they were published.
</td>
<td width="33%" valign="top">
<b>Native code on every CPU</b><br><br>
The AMD-only instructions of the console processor (<code>insertq</code>, <code>extrq</code>, <code>monitorx</code>, <code>mwaitx</code>, <code>clzero</code>, <code>clwb</code>) are rewritten to native code at load, before the title runs its first instruction, so Intel processors do not trap on them.
</td>
</tr>
<tr>
<td width="33%" valign="top">
<b>A launcher that checks first</b><br><br>
<b>Twelve guards</b> before any start: never administrator, one session at a time, package files unchanged since they were registered, shaders warm, enough free space. The title always plays on a <b>verified copy of your saves</b>.
</td>
<td width="33%" valign="top">
<b>Quality for your hardware</b><br><br>
New in launcher 0.4.0: the <b>Machine</b> page suggests Low, Medium, High or Ultra from your video memory and RAM, explains why, and applies it to a profile only when you click.
</td>
<td width="33%" valign="top">
<b>Mods, diagnostics, reports</b><br><br>
New in launcher 0.4.0: a <b>Mods</b> page that turns each file on one by one, a <b>diagnostic mode</b> with crash logs and memory dumps, and <b>Prepare a report</b>, a zip of sanitized logs that you attach yourself.
</td>
</tr>
<tr>
<td width="33%" valign="top">
<b>PortWatch Lab in one click</b><br><br>
A <b>Lab protocol preset</b> written in one checked write, a read-only <b>pre-flight check</b> of the PC, and a <b>Lab report</b> built from the session log, ready to copy into the Lab form. Nothing is sent anywhere.
</td>
<td width="33%" valign="top">
<b>Bring your saves</b><br><br>
An <b>import assistant</b> copies the saves of another launcher (vodka, LarpCity, larp, MiniXS, larp-amd, VIctory and more) into a JLVI profile. Your original saves are <b>only read</b>.
</td>
<td width="33%" valign="top">
<b>Verified updates</b><br><br>
The launcher checks the <b>releases of this repository</b> on GitHub. A new version is downloaded only when you ask, <b>checked against its SHA-256</b>, and unpacked into a new folder next to the current one.
</td>
</tr>
</table>

Every fix and switch of JLVI is credited to its author and sits behind its own `LARP_*` switch, so each one can be measured alone or turned off.

---

## New in 0.6.3 and launcher 0.4.0

**The layer, 0.6.3**

- **vodka v0.7.5.** The layer now builds on vodka v0.7.5 (with v0.7.4): falling rain is back where it was missing, CPU, command recording, streaming, ray-tracing and audio work (no more crackling on 8-core/16-thread processors), hardening adapted from Beer-by-Foxhound, and a 25% DLSS 5 model resolution. Every JLVI fix is kept: the signature check finds 26 of 26.
- **Optional, off by default.** **Rain Fix** (`LARP_RAIN_FIX=1`, or live in F10) keeps rain falling with wet weather presets outside missions. **Reflex 2 Frame Warp** (in F10, with a reach setting) needs NVIDIA's `nvngx_latewarp.dll`, which JLVI does not ship; `scripts\get-runtimes.ps1 -Components DLSSLATEWARP` fetches NVIDIA's signed copy only when you ask for it.
- **From vodka-rdna v1.4.1-pre.1 and pre.2.** Long-run card memory figures, XeSS extras on Intel Arc (responsive mask, Ultra Quality Plus, sharpening), a **diagnostic mode** (`LARP_DIAGNOSTIC`, off) that writes a detailed log, a crash report and a memory dump, **script hooks** (`LARP_SCRIPT_HOOKS`, empty unless the launcher's Mods page fills it) and FSR fixes on AMD.
- **Your shader cache is kept** when you come from 0.6.2: neither the translator nor its cache key changes. Coming from 0.6.1 or earlier, it is rebuilt once on the first start.
- **Linux.** A `linux-x86_64` archive now comes with each release: the same `jlvi.exe`, run through Proton (umu-launcher) or Wine.

**The launcher, 0.4.0** (features taken from vodka-rdna's launcher, adapted to JLVI's rules: nothing is written without a click, nothing needs administrator rights, nothing is downloaded)

- **Graphics quality for your hardware** on the **Machine** page: Low, Medium, High or Ultra from the video memory and RAM read on this PC, with the reason. A quality above your PC is applied only with an explicit **Force** box and its warning.
- **Mods page:** lists the `.dll` and `.asi` files of the profile's mods folder, one subfolder per mod, each turned on one by one after a clear warning. Mod support is on with zero mods: nothing loads until you turn a file on.
- **Diagnostic mode** (Diagnostics page, or Settings): the layer writes its detailed log, crash log and memory dumps to `journaux\diagnostic\<profile>`. The Play page shows "Diagnostic mode active" during the session.
- **Prepare a report** (Diagnostics page): a zip of the sanitized logs (no personal path, user name, PC name or email address), the session summaries and a non-personal hardware summary, saved in the folder you choose. Nothing is sent, and memory dumps are left out.
- **PC checks** (read-only): the type of the cache drive and whether the cache folder is excluded from Microsoft Defender's scanning, with the steps to do it yourself.
- **Diagnostic presets** for custom environment variables (`LARP_LOG`, `LARP_D3D12_DRED`, `LARP_D3D12_DEBUG`) and **key schemes** ("Classic" and "Standard") on the Controls page.

The full list, with every author credited, is in `CHANGELOG.md`.

---

## The launcher

Written for JLVI in a Rust workspace (`jlvi-core`, `jlvi-cli`, `jlvi-ui`), with a window (`jlvi-lanceur.exe`) and a command line (`jlvi-launcher.exe`). It keeps several profiles and refuses to start rather than risk your saves or a broken package. The screenshots below use a sample setup.

<table>
<tr>
<td width="50%" valign="top"><img src="docs/screenshots/launcher-play.png" alt="Play page: the twelve checks passed for a profile"><br><sub><b>Play:</b> twelve checks before every start.</sub></td>
<td width="50%" valign="top"><img src="docs/screenshots/launcher-machine-quality.png" alt="Machine page: graphics quality suggested from video memory and RAM"><br><sub><b>Machine:</b> the quality suggested for your hardware.</sub></td>
</tr>
<tr>
<td width="50%" valign="top"><img src="docs/screenshots/launcher-mods.png" alt="Mods page: files of the profile's mods folder, each turned on one by one"><br><sub><b>Mods:</b> each file turned on one by one, after a warning.</sub></td>
<td width="50%" valign="top"><img src="docs/screenshots/launcher-settings.png" alt="Settings page: each setting with its allowed values and default"><br><sub><b>Settings:</b> each change checked before it is written.</sub></td>
</tr>
<tr>
<td width="50%" valign="top"><img src="docs/screenshots/launcher-diagnostics.png" alt="Diagnostics page: diagnostic mode and read-only shader cache checks"><br><sub><b>Diagnostics:</b> diagnostic mode and read-only PC checks.</sub></td>
<td width="50%" valign="top"><img src="docs/screenshots/launcher-report.png" alt="Diagnostics page: Prepare a report, a zip of sanitized logs"><br><sub><b>Prepare a report:</b> sanitized logs in a zip, nothing sent.</sub></td>
</tr>
</table>

| Feature | What it does |
|---|---|
| **Twelve pre-start guards** | Not administrator, no other session running, a save copy rather than your real saves, package executables and DLLs unchanged since they were registered, shaders warm for the current driver, enough free space, and more. |
| **A copy of your saves per profile** | The title plays on a verified copy under `%LOCALAPPDATA%\JLVI`, never on the original, which JLVI only reads. |
| **Graphics quality for your hardware** · *new in 0.4.0* | Low, Medium, High or Ultra from your video memory and RAM. Only the resolution, render scale and texture detail of the chosen profile change; frame generation, upscaling and the 60 fps limit stay the profile's. |
| **Mods** · *new in 0.4.0* | The profile's mods folder (`<root>\mods\<profile>`), each `.dll` or `.asi` turned on one by one. The list goes to the layer through `LARP_SCRIPT_HOOKS`. |
| **Diagnostic mode and Prepare a report** · *new in 0.4.0* | Detailed log, crash log and memory dumps per profile; a zip of sanitized logs and summaries, saved where you choose. |
| **Save import assistant** | Finds the saves of vodka, LarpCity, larp, MiniXS, larp-amd, VIctory and more, or takes a folder you choose, and copies them into a profile. The originals are only read. |
| **Updates from GitHub** | **Settings > Updates**: checks this repository's releases at start (can be turned off) or on **Check for updates**; downloads only on your click; checks the SHA-256 against `SHA256SUMS.txt`; unpacks into a new folder next to the current one. |
| **PC survey** | Read-only survey of the CPU and AVX2, graphics cards and driver, memory, displays and free space, then proposed settings with their reasons. |
| **PortWatch Lab protocol preset and Lab report** | One checked write for the Lab's protocol, and a report built from the session log, ready to copy into the Lab form. |
| **Cleaned log copy** | Removes your Windows profile folder, user name and PC name from a session log before you share it. |

> [!NOTE]
> **What goes over the network.** The layer `jlvi.exe` has no updater, no telemetry and no network code; the title under it reaches loopback only. The launcher has no telemetry either. Its only network access is the update check: it reads the releases of this repository on GitHub and sends nothing about you or your PC. The check at start can be turned off in **Settings > Updates**. Every download is verified against its SHA-256 before use, and nothing is unpacked without your confirmation. The command line `jlvi-launcher.exe` has no network code.

A few ideas follow MiniXS-Launcher (portable mode), vodka's launcher (exit diagnostics, render size preview), vodka-rdna's launcher (hardware-gated presets, diagnostic mode, report zip, mods manager, PC checks), larpcity #1879 (safe mode) and larp-amd PR #1029 (archive guard), as the launcher's own README credits. How to use it: [QUICKSTART.md](QUICKSTART.md) and `lanceur/docs/lab-testers.md`.

---

## Status

Layer **0.6.3** (vodka v0.7.5 merged into JLVI 0.6.2, plus ports from vodka-rdna v1.4.1-pre.1 and pre.2) · launcher **0.4.0** · Windows zip and Linux archive.

| Area | Status | Notes |
|---|---|---|
| Console shader recompiler (to DXIL, HLSL replacement shaders) | Works | Translations are cached on disk. 0.6.3 keeps 0.6.2's translator and cache key. Replacement shaders sit in `shaders/replace/` and are compiled with DXC during the build. |
| D3D12 renderer (pipelines, root signatures, descriptor heaps, enhanced barriers, tiled resources) | Works | A warm pipeline manifest rebuilds pipelines at start. |
| DXR ray tracing | Works, on | Needs DXR 1.1. Ray-tracing tiles are never unmapped while their buffer lives (`LARP_RT_DEFER_UNMAP`, default `never`). |
| AMD-only CPU instructions on Intel processors | Works | Rewritten to native code at load, before the title runs its first instruction. |
| Hybrid processors (P-cores and E-cores) | On | Background work goes to the E-cores; title threads keep the P-cores. |
| Upscaling and frame generation (DLSS, FSR, XeSS, Reflex) | From vodka | Vendor runtimes are not stored here; the optional `scripts\get-runtimes.ps1` fetches them from their publishers and checks pinned SHA-256 digests. |
| Linux | Experimental · Proton or Wine | The same `jlvi.exe`, in the `linux-x86_64` archive, with its `linux/` scripts. The layer finds Wine by itself and adapts to it. The native Linux launcher is experimental. See `LINUX.md` in the archive. |
| Launcher | 0.4.0 | Profiles, twelve pre-start guards, a save copy per profile, warm-up follow-up, session reports, PC survey, quality for your hardware, mods, diagnostic mode, report zip, Lab preset and report, save import, updates from GitHub. |
| Stability gate for 0.6.3 | Passed, 10 of 10 | 10 clean starts in a row, with no GPU device loss. A JLVI version is released only after such a series; 0.5.2, 0.5.3, 0.6.0 and 0.6.1 each passed 10 of 10 too. |

---

## How JLVI compares

JLVI 0.6.3 next to the five builds at the top of the PortWatch Lab ranking. The other projects' cells were read on 2026-12-14 from their own code, documentation and release notes and from PortWatch's public data, and may have changed since; "not documented" means we found nothing either way. Corrections are welcome in an issue.

| | **JLVI 0.6.3** | vodka v0.7.1 | larp-amd 4.7.3 | LarpCity v1.3.1 | vodka-rdna v1.4.0 | MiniXS v2.2.1 |
|---|---|---|---|---|---|---|
| Based on | vodka v0.7.5 | larp (CNF build) | LarpCity | VIctory, via CNF's larp | vodka 0.6.1 | LarpCity |
| License | GPL-3.0-or-later | GPL-3.0-or-later | GPL-3.0-or-later | GPL-3.0-or-later | GPL-3.0-or-later | GPL-3.0-or-later |
| NVIDIA | **Yes** | Yes (tested) | Yes | Yes | Not targeted | Yes |
| AMD Radeon | **Yes** | Experimental | Yes (main target) | Yes (own build) | Yes (RX 7900 XTX tested) | Yes |
| Intel Arc | **Yes** | Unverified | Yes | B-series only | not documented | Listed by its launcher |
| PortWatch Lab rank · score¹ | Not ranked (nominated) | 1 · 93.3 | 2 · 91.2 | 3 · 90.5 | 4 · 89.8 | 5 · 88.5 |
| PortWatch Lab fps, RT on² | No reports yet | 26.8 | 24.6 | 23.5 | 27.5 | 24.7 |
| Fix for RT device loss, validated by a series of starts | **Yes (10 of 10 starts)**³ | not documented⁴ | not documented⁴ | not documented⁴ | not documented⁴ | JLVI's fix since v2.2.0, no validation documented⁸ |
| AMD-only CPU instructions rewritten at load (Intel CPUs) | **Yes** | Partial⁵ | Partial⁵ | No⁶ | Partial⁵ | No⁶ |
| Launcher | Yes | Yes | Yes⁷ | Scripts⁷ | Yes | Yes (MiniXS-Launcher) |
| Launcher network access | Updates only, from this repository's GitHub releases | Yes | Yes | not documented⁷ | Yes | Yes |
| Save copy per profile | **Yes** | No | not documented⁷ | No | No | No |
| Pre-start checks | **Yes (12)** | Yes | Warnings | Yes | Yes | Yes |
| Lab protocol preset and Lab report | Yes | No | not documented⁷ | not documented⁷ | No | Yes |

<details>
<summary><b>Notes and method</b> (footnotes 1 to 8, sources)</summary>

1. Read from PortWatch's public data as written on 2026-12-14 at 12:22 UTC, and ranked with the site's own rule: builds in testing, each in its better-scoring ray-tracing mode among the modes with at least 25 testers and every part measured. JLVI is nominated in the Lab but has no tester yet, so it has no rank and no Lab figure.
2. The Lab's frame rate with ray tracing on, from testers' reports, as the Lab estimates it for its reference PC (RTX 4070 / Ryzen 7 7700X class, 1440p upscaled to 4K, no frame generation).
3. Since 0.5.2, JLVI no longer unmaps ray-tracing tiles while their buffer lives (`LARP_RT_DEFER_UNMAP`, default `never`). JLVI 0.5.2, 0.5.3, 0.6.0, 0.6.1 and 0.6.3 each made 10 starts in a row without a device loss before they were published.
4. These builds document other measures against device loss: an NVIDIA driver profile with a larger shader heap and, in several of them, ray-tracing fixes in the code. We found no fix that they document as validated by a series of starts with ray tracing on.
5. `clzero` zeroing loops are rewritten when the executable is loaded; the other instructions are handled when they fault (emulated, or patched in place at the first fault).
6. Handled when they fault: emulated by an exception handler, with some sites patched in place at the first fault.
7. LarpCity starts the title through scripts in its release package, and larp-amd's launcher comes in its release package. We did not find their source in the projects' repositories, so for these cells we read the documentation and release notes only.
8. Since v2.2.0, MiniXS sets `LARP_RT_DEFER_UNMAP=never` by default; its code and release notes say it is adapted from JLVI. We found no series of starts documented for it.

Method: PortWatch figures from the site's public `data/community.json` (written at 12:22 UTC and read at 12:37 UTC on 2026-12-14); every other cell of the five other builds from each project's latest release on GitHub at that date. Repositories: skuza-oss/vodka, iceboerg00/larp-amd, larpcity/larp, VGLALALA/vodka-rdna, Androtim/MiniXS and Androtim/MiniXS-Launcher.

</details>

---

## Example benchmark

> [!NOTE]
> These are our own figures, on one laptop, and no third party has checked them. Your CPU, GPU, driver, settings and shader cache state will change them.

- **Machine:** Intel Core i5-12450H, NVIDIA GeForce RTX 4060 Laptop GPU (8 GB), Windows 11.
- **JLVI 0.6.3 on our benchmark scene**, frame cap 60: about **39.0 real frames per second in the world** and **38.2 in cutscenes**, with the graphics card busy about 98% of the time. Only frames rendered by the title count ("real" frames); generated frames are left out.
- **Stability gate:** 10 clean starts out of 10, with no GPU device loss.

These figures describe one PC. They are not an A/B series, so they do not rank 0.6.3 against other versions or builds.

<details>
<summary><b>Earlier measurements</b> (A/B series of 0.5.2, PortWatch Lab protocol with 0.6.1)</summary>

- **A/B series, JLVI 0.5.2 against a larp-based reference build**, same PC, frame cap 60, same scene, 4 runs per build, builds alternated: world 35.33 against 30.66 real fps, cutscenes 31.97 against 26.23. Every JLVI 0.5.2 run beat every reference run.
- **PortWatch Lab protocol with JLVI 0.6.1** (3840x2160 output, 2560x1440 render with DLSS Quality, ray tracing on, no frame generation, Series X quality, frame cap 60, about 5 minutes in the world, one session): 11.2 fps on average (8.2 to 19.6), at most 7.59 GB of video memory, no crash. The protocol asks for about 14.5 GB of video memory, much more than this 8 GB card has.

</details>

---

## Troubleshooting and FAQ

<details>
<summary><b>Common problems and what to do</b></summary>

| Symptom | What to do |
|---|---|
| `jlvi.exe` stops at once: "VCRUNTIME140_1.dll was not found" | The Microsoft Visual C++ 2015-2022 Redistributable (x64) is missing. Get it from Microsoft's page "Latest supported Visual C++ Redistributable downloads". The launcher's pre-flight check tells you whether it is present. |
| The log says "host device requires Shader Model 6.6" or "no D3D12 enhanced barriers" | The graphics driver is too old, or the card lacks these Direct3D 12 features. Update the driver from your card's vendor. On Linux, update Proton (or vkd3d-proton) and your Vulkan driver. |
| Windows SmartScreen: "Windows protected your PC" | The programs are not code-signed. Click **More info**, then **Run anyway**, only for files whose hashes you checked. |
| The first start is very long and stutters | Expected: the shader cache is built on your PC, which takes 30 to 50 minutes. Later starts reuse the cache. |
| The dry run refuses with "Shaders non prêts" (shaders not ready) | Expected before the first session. `jouer --jouer-quand-meme` (play anyway) passes only that refusal. |
| Series X quality is refused on an 8 GB card | That is the video memory guard: Series X quality asks for about 14.5 GB. Confirm with `--memoire-video-quand-meme` and expect lower frame rates. |
| "Play" is blocked after you added or updated runtimes | A changed file blocks the start until you register the package again: `jlvi-launcher.exe enregistrer-paquet --profil <profile>`. |
| The launcher refuses to start the title | Open the launcher normally, not as administrator. The dry run (`essai`) lists every check and its reason. |
| Which process to pick in an overlay or a frame-time tool | The game runs inside **`jlvi.exe`**. `jlvi-launcher.exe` and `jlvi-lanceur.exe` are the launcher, not the game. |

</details>

<details>
<summary><b>Frequently asked questions</b></summary>

**Does JLVI include the title?** No. This repository and its releases contain no game files, code, assets, saves, caches or SDK binaries. You need your own copy. Nothing is ever written into its folder.

**Which graphics cards does it work with?** NVIDIA GeForce RTX 20, 30, 40 and 50, AMD Radeon RX 6000 and newer, Intel Arc and Intel integrated graphics, as long as the card and its driver have the features listed in [Compatibility](#compatibility). If yours does not work, tell us on Discord so that it can be fixed.

**Does it work on Linux?** Yes, through Proton (umu-launcher) or Wine, from the `linux-x86_64` archive of each release. The native Linux launcher is experimental. See `LINUX.md` in the archive.

**What happens to my saves?** Each profile plays on a checked copy of your saves. The folder you point the launcher at is only read.

**Does JLVI go online?** The layer never does. The launcher only reads the releases of this repository on GitHub to tell you about a new version; it sends nothing about you or your PC, and it downloads nothing without your confirmation.

**Are mods supported?** Yes, from the launcher's Mods page: you put each mod in its own subfolder yourself, and turn its files on one by one. A mod is third-party code: use only files whose origin you know, and never online.

**Why is the frame rate capped at 60?** 60 is the highest cap the layer offers; the accepted values are 20, 30, 40 and 60.

**Where are the logs?** Under `%LOCALAPPDATA%\JLVI\journaux` on Windows: one log per session, `jlvi.log` for the launcher's actions, `parties.csv` for measured sessions, and `partage\` for cleaned copies.

</details>

---

## What JLVI adds

Every item says where it comes from. **JLVI** marks work written for this project. **Port** marks code taken from another project's commit or pull request and adapted; its author is credited and the commit is named in the changelog. Changes of strategy sit behind their own `LARP_*` environment switch, so each one can be measured alone or turned off.

<details>
<summary><b>1. Ray-tracing device-loss fix</b> (JLVI)</summary>

JLVI 0.5 lost the GPU device (`DXGI_ERROR_DEVICE_REMOVED`) in about one start out of two. DRED breadcrumbs and our own ray-tracing diagnostics showed the trigger: tiles of a ray-tracing buffer were unmapped while that buffer was still in use. `LARP_RT_DEFER_UNMAP` now defaults to `never`; `0` brings back the old behaviour and `1` defers the unmap instead.

- Code: `crates/larp-gpu/src/sparse.rs` (`DEFER_DEFAULT`), diagnostics in `crates/larp-gpu/src/rtdiag.rs` (`LARP_RT_DIAG`, with `LARP_D3D12_DRED`).
- Tests: `the_deferred_unmapping_follows_the_variable_else_the_default` and the five `rtdiag` tests.
- Result: 10 clean starts out of 10 for 0.5.2, 0.5.3, 0.6.0, 0.6.1 and 0.6.3.

</details>

<details>
<summary><b>2. Ports from vodka-rdna v1.4.1-pre.1 and pre.2</b> (new in 0.6.3)</summary>

From VGLALALA/vodka-rdna (GPL-3.0-or-later), commits `9cd83d0` and `20b03d5`, by VGLALALA (@ddxsuperman). None of them changes the shader translation or its cache key on any card.

- **XeSS extras** (`LARP_XESS_EXTRAS`): the title's reactive mask as XeSS's responsive mask, the Ultra Quality Plus preset and the layer's sharpening after XeSS. Unset, on with an Intel adapter and off on any other.
- **Diagnostic mode** (`LARP_DIAGNOSTIC`, off): a detailed log, a crash report naming the thread and the modules loaded outside System32, and a minidump in `LARP_CRASH_DUMP_DIR`.
- **Script hooks** (`LARP_SCRIPT_HOOKS`): a `;`-separated list of absolute paths of `.dll` or `.asi` files; only the listed files load, and nothing loads when the list is empty.
- **FSR** (`LARP_FSR_VERSION`) and, on AMD cards only, the upscaler's resources resolved before the title's transitions; `LARP_KEEP_SRV_LAYOUT=1` for trials on AMD.
- **Long-run card memory figures** in the 30-second memory summary.

</details>

<details>
<summary><b>3. Graphics vendors: what the layer does for each</b></summary>

- **Card choice** (from vodka): the high-performance order Windows gives, software adapters left out, a dedicated card preferred, and an integrated GPU kept only when no dedicated card passes the checks. Each card must have Direct3D 12 feature level 12_0, Shader Model 6.6 and enhanced barriers. Code: `crates/larp-gpu/src/host.rs` (`select_device`, `checked_device`, `prefer_discrete`).
- **NVIDIA:** DLSS, Reflex and Streamline, the NVIDIA driver profile, and 32-lane wave forms of the console's 64-lane compute programs.
- **AMD:** the vodka-rdna workarounds, by generation (RDNA 2, RDNA 4 and RX 9000), `LARP_HEAP_DIRECT` on by default, and FSR fixes.
- **Intel:** `LARP_NO_LIVE_QUADS=1` by default (Port from larp-amd 4.7.3, iceboerg00), which avoids a known crash of Intel's shader compiler, and the XeSS extras of item 2.
- **Integrated graphics:** the layer reads the video memory budget the system gives it, which for an integrated GPU comes from the PC's shared memory, and sizes its heaps as for a small card.
- **Wine and Proton** (from vodka): the layer finds Wine by itself and adapts its memory copies, caches and ray-tracing structures to it.

</details>

<details>
<summary><b>4. Stability fixes from MiniXS v2.2.0-rc.5</b> (four ports, since 0.6.0)</summary>

MiniXS v2.2.0-rc.5 by Androtim (commit `9b0b839`) gathered four stability fixes. JLVI ports each one onto its own code and credits its author:

- **Ray-tracing builds kept inside their range** (Port of larpcity #6369 by DixonEurAnoos, through MiniXS). Code: `crates/larp-gpu/src/rt.rs`.
- **Safe views** (Port of larpcity #6324 by ZerefDragnee1l, through MiniXS). Switch `LARP_SAFE_VIEWS` (on). Code: `crates/larp-gpu/src/draw.rs` and `shadow.rs`.
- **Guard for geometry chunk moves** (Port from MiniXS). Switch `LARP_TILES_MOVE_GUARD` (off). Code: `crates/larp-gpu/src/host.rs`.
- **Mouse buttons that stayed held** (Port of MiniXS #671). Code: `crates/larp-hle/src/modules/gameinput/mnk.rs` and `mouselook.rs`.

</details>

<details>
<summary><b>5. AMD-only CPU instructions handled before the title starts</b> (JLVI, plus two larpcity ports)</summary>

The Xbox Series processor has `insertq`, `extrq`, `monitorx`, `mwaitx`, `clzero` and `clwb`, which Intel processors lack, so each use used to trap into an exception handler. JLVI follows the executable's code from its `.pdata` function table, keeps only the sites it can prove safe, and rewrites them to native code before the first instruction of the title runs. The site list is cached per executable SHA-256, so later starts skip the scan.

- Load-time pass (JLVI): `crates/larp-loader/src/console_insn/eager/`, switch `LARP_NATIVE_EAGER`.
- Safe rewriting of code other threads may be running (JLVI): a three-step write separated by `FlushProcessWriteBuffers`, checked against reference models of each instruction in `console_insn/verif.rs`.
- Port: the SSE2 `insertq` thunk from larpcity #5559 and #5616 (`LARP_PATCH_INSERTQ`) and the in-place `monitorx`/`mwaitx` patch from larpcity #4581 (`LARP_PATCH_WAITS`).

</details>

<details>
<summary><b>6. Other fixes and switches</b></summary>

- **Loop budget for compute shaders** (Port of larpcity PR #3007, adapted): `LARP_SHADER_LOOP_BUDGET` (on).
- **Barrier merge rule** (Port of vodka PR #1320, now in vodka too): `access_covers` in `crates/larp-gpu/src/barriers.rs`.
- **Background threads on E-cores** (JLVI implementation, after MiniXS #608): `LARP_CORES_BG`.
- **Four settings on by default since 0.6.2:** `LARP_RECORD_PRIORITY`, `LARP_MIPS_UPLOAD_STREAM`, `LARP_RESIDENCY_PRIORITY` and `LARP_TEXTURE_AT_CACHE`; `0` turns each one off.
- **Measurement switches** (JLVI 0.5.3, off): seventeen CPU-side experiments, each writing its state to the log at start.

</details>

<details>
<summary><b>7. Work from other projects, credited</b></summary>

| Source | What JLVI took | Switches |
|---|---|---|
| vodka (skuza) v0.7.2 to v0.7.5 | Direct shader bindings, the falling rain fix, CPU, streaming, ray-tracing and audio work, Frame Warp, Rain Fix | `LARP_RAIN_FIX`, `LARP_FRAME_WARP_MAX_DEG`, `LARP_LPT_DYNAMIC_POP` |
| vodka-rdna (VGLALALA) | Radeon support, the 0.6.3 ports of item 2, and the launcher 0.4.0 features | `LARP_XESS_EXTRAS`, `LARP_DIAGNOSTIC`, `LARP_SCRIPT_HOOKS`, `LARP_FSR_VERSION` |
| larpcity / LarpCity | More than twenty fixes: heap pass, short record lists, upload accounting, scratch chunk sizes, XAsync lifetime | `LARP_SENDPREP_STRICT`, `LARP_UPLOAD_UNRESERVE`, `LARP_SAFECOPY_SMALL` |
| MiniXS (Androtim) | 32 MiB card heaps on 8 GB cards, Tight Alignment for placed textures, a stream budget fitted to output size and ray tracing, field of view, keyboard layouts | `LARP_TIGHT_ALIGNMENT`, `LARP_AUTO_STREAM_FIT`, `LARP_FOV_*` |
| larp-amd (iceboerg00) and its contributors | A log writer on its own thread, the fast-bcpack decoder, the Intel default and the 0.6.1 ports | `LARP_LOG_ASYNC`, `LARP_FAST_BCPACK`, `LARP_NO_LIVE_QUADS` |
| Frame Pacing Lab (Dimi42FR) | A freeze fix and the FSR frame-generation pacer options | `LARP_TINT_EXIT`, `LARP_PACER_SMOOTH` |
| vodka-fw (tomk134), through vodka | Reflex 2 Frame Warp prediction and reach | `frame_warp` in `settings.ini` |
| Beer-by-Foxhound, through vodka | Fullscreen hardening, memory figures, retried settings writes | none |

</details>

<details>
<summary><b>8. Safety choices</b> (JLVI)</summary>

- `jlvi.exe` has no updater, no telemetry and no network code; the title under it reaches loopback only.
- The launcher has no telemetry. Its only network access is the update check of this repository's releases; it downloads nothing without your confirmation and verifies every download against its SHA-256.
- vodka's and vodka-rdna's launchers (with their runtime downloads and updaters) are not part of JLVI.
- Mods load only when you turn them on in the launcher (`LARP_SCRIPT_HOOKS`); the layer's `mods` folder loads only with `LARP_MODS=1`.
- `scripts\build-release.ps1` refuses a checkout with uncommitted changes and checks that the packaged executable carries the build ID of the commit; every release lists SHA-256 sums.

</details>

---

## Build from source

<details>
<summary><b>Show how to build the layer and the launcher</b></summary>

You need Rust through rustup (the layer pins its toolchain in `rust-toolchain.toml`), Visual Studio Build Tools with the C++ x64 workload and the Windows SDK, and an x64 DirectX Shader Compiler (DXC), found through the `DXC` variable, the Windows Kits, the Vulkan SDK or `PATH`.

```powershell
# layer, debug: target\debug\jlvi.exe
cargo build -p larp
# layer, optimized for x86-64-v3
$env:RUSTFLAGS = '-C target-cpu=x86-64-v3'; cargo build --release -p larp
# release package and SHA256SUMS.txt in dist\
.\scripts\build-release.ps1
# launcher (Node.js 22 + pnpm)
Set-Location lanceur
pnpm --dir ui install --frozen-lockfile
if ($LASTEXITCODE) { throw 'pnpm install' }
pnpm --dir ui run build
if ($LASTEXITCODE) { throw 'pnpm build' }
cargo build --workspace --locked
```

Tests: `cargo test --workspace` at the root for the layer (the proof run of the final 0.6.3 commit passed 2,698 tests), and in `lanceur/` for the launcher, where `outils\tester-tout.ps1` adds the acceptance, privacy and security checks.

| Path | Content |
|---|---|
| `apps/` | The layer executable (`jlvi.exe`, Cargo package `larp`). |
| `crates/` | Loader, HLE of the Xbox Series GDK system calls (`larp-hle`), D3D12 backend (`larp-gpu`), shader recompiler (`larp-shader`), formats, game hooks. |
| `shaders/` | HLSL replacement shaders. |
| `scripts/` | Build, packaging and runtime scripts. |
| `third-party/` | Bundled third-party code under its own licenses. |
| `lanceur/` | The JLVI launcher. |

</details>

---

## Credits

JLVI stands on the work of many people:

- **vodka** by skuza and its contributors, the direct base of the layer ([skuza-oss/vodka](https://github.com/skuza-oss/vodka)), and **vodka-rdna** by VGLALALA ([VGLALALA/vodka-rdna](https://github.com/VGLALALA/vodka-rdna)), behind vodka's Radeon support and the launcher 0.4.0 features.
- **vodka-fw** by tomk134 ([tomk134/vodka-fw](https://github.com/tomk134/vodka-fw)) for Reflex 2 Frame Warp, and **Beer-by-Foxhound** ([readmet3xt-lab/Beer-by-Foxhound](https://github.com/readmet3xt-lab/Beer-by-Foxhound)) for hardening, both through vodka.
- **larp** and the **LarpCity** community ([larpcity/larp](https://github.com/larpcity/larp)), and **larp (CNF build)**.
- **VIctory** by Marvisak and **XCL** by ivall.
- **MiniXS** by Androtim ([Androtim/MiniXS](https://github.com/Androtim/MiniXS)) with PEVsufferer's fixes; **Revive** by Szabolcs05; **Boxon**; **DropItLikeItsHot**.
- **larp-amd** by iceboerg00 ([iceboerg00/larp-amd](https://github.com/iceboerg00/larp-amd)) and its pull request authors.
- **Frame Pacing Lab** by Dimi42FR ([Dimi42FR/frame-pacing-lab](https://github.com/Dimi42FR/frame-pacing-lab)).
- The Linux scripts follow vodka's, with credit to LarpCity, XiRIseven, HadesX23, dim-ghub, theolindqvistcode and portastorta.
- **Darner** by TrustNo1, **Community Enhanced larp**, **iPixzl/larp**, **OceanDrive** by SpaYco, **GIMZZY**, **VIctory-xmem** by lobomfz, **jaxe** by MrEikka, **VI-Ultrawide** by outcome, **Tequila** by recompdev, **larp-weather-fix** by sov87, **fast-bcpack** by SergeAx, **Clancy** by ka1qux, **Whiskey** by nerofrizzy, **larp-more-better**, **larp-frontier** by cuddlyblanket (credited through vodka), and **FFmpeg** as the XMA decoder reference.
- Bundled code: AMD D3D12 Memory Allocator (MIT), Opus 1.5.2 (BSD), libdeflate 1.27 (MIT).

## License

JLVI is released under **GPL-3.0-or-later** (see [LICENSE](LICENSE)). Third-party parts keep their own licenses and notices. Each binary release comes with the complete source of that exact build.

---

## Community and support

<p>
  <a href="https://discord.gg/W9fQn59dgT"><img src="https://img.shields.io/badge/Join-Discord-5865F2?style=for-the-badge&logo=discord&logoColor=white" alt="Join the Discord"></a>
</p>

Questions, session reports and news of new releases: join the project's Discord server at [discord.gg/W9fQn59dgT](https://discord.gg/W9fQn59dgT). **Something does not work on your PC, whatever its graphics card or system? Tell us there, so that it can be fixed.**

> [!TIP]
> Take JLVI only from the [Releases](https://github.com/Alekesiii/JLVI/releases) page of this repository, and check each archive against `SHA256SUMS.txt` before you open it.

### Reporting a problem

On Discord or in a [GitHub issue](https://github.com/Alekesiii/JLVI/issues), give the layer and launcher versions, your system, CPU, graphics card and driver, and what happened. On Windows, the launcher's **Prepare a report** button (Diagnostics page) builds a zip of sanitized logs, and **Copy a cleaned version** (Log page) cleans a single log; read what you attach first. Never attach title files, saves or caches.

---

<p align="center">
  <img src="assets/icon.png" alt="JLVI logo" width="64"><br>
  <sub>JLVI is an independent hobby project, released under GPL-3.0-or-later. · <a href="#top">Back to top</a></sub>
</p>
