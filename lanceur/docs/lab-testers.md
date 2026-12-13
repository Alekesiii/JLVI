# For PortWatch Lab testers

[Version française](fr/testeurs-lab.md)

This page explains the three things the JLVI launcher does for PortWatch Lab testers: the **Lab protocol preset**
with its compliance check, the **Lab report helper**, and the **pre-flight check**. None of them uses the network,
none of them needs administrator rights, and nothing is ever sent anywhere: you copy the report into the Lab form
yourself.

## 1. The Lab protocol preset

The Lab protocol asks for:

- output **3840x2160**, rendered at **2560x1440** and upscaled with **DLSS Quality** (or **FSR Quality**, or **XeSS
  Ultra Quality**: the same 1/1.5 scale, 0.667);
- driver supersampling (**DSR** on NVIDIA, **VSR** on AMD) is fine to reach 4K on a smaller screen;
- **no frame generation of any kind**;
- **ray tracing On**, as on the Series X (or **Off**, reported as a separate mode);
- **Series X quality**.

### In the window

Open **Profiles**, pick your profile. The **PortWatch Lab protocol** section shows:

- `Lab protocol: compliant (RT On)` (or `RT Off`), or `Lab protocol: not compliant (N to fix)`;
- each point, with what is wrong and what the protocol wants: output, upscaler, render size, frame generation,
  console, stream budget, quality (texture detail, draw distance, crowd and traffic), ray tracing mode;
- notes that do not break compliance: frame cap other than 60, video memory not written to the log.

The check uses the profile's **effective** settings, in the order the layer reads them: the profile's variable, then
the machine settings of `jlvi.json` that the profile receives, then the `settings.ini` of the profile's save copy,
then the layer's own default.

Choose the upscaler (DLSS, FSR or XeSS) and click **Apply Lab protocol (RT On)** or **Apply Lab protocol (RT Off)**.
The preset writes, in one validated write with a snapshot of the old profile:

| Setting | Value |
|---|---|
| `LARP_RESOLUTION` | `3840x2160` |
| `LARP_UPSCALER` | `dlss`, `fsr` or `xess` |
| `LARP_UPSCALER_SCALE` | `0.667` |
| `LARP_FRAME_GENERATION` | `off` |
| `LARP_FRAME_RATE` | `60` (the layer's maximum) |
| `LARP_RT` | `hardware` (RT On) or `off` (RT Off) |
| `LARP_TEXTURE_DETAIL`, `LARP_DRAW_SCALE`, `LARP_CROWD_DENSITY`, `LARP_TRAFFIC_DENSITY` | `full`, `100%`, `100%`, `100%` |
| `LARP_MEM_LOG` | `1` (video memory written to the log for the Lab report) |
| arguments | `--console series-x`, and `--stream-budget` removed |

Each profile still plays on its own copy of the saves; nothing is written into the game folder or the package.

**8 GB graphics cards.** Series X quality targets about 14,500 MB of video memory. On a card with less memory, the
launcher's video memory guard refuses the launch unless you confirm it (`--memoire-video-quand-meme` on the command
line). This is the protocol's choice, not a bug: expect low fps on such cards, and say so in your notes.

### On the command line

```
jlvi-launcher.exe protocole-lab --profil MYPROFILE                    # check only
jlvi-launcher.exe protocole-lab --profil MYPROFILE --rt on            # apply the preset (RT On), then check
jlvi-launcher.exe protocole-lab --profil MYPROFILE --rt off --upscaler xess
```

Exit code 0 when the profile is compliant, 3 when it is not.

## 2. The Lab report helper

After a session, open **Summaries**, pick the session, then click **Lab report**. The launcher reads the session log
(read-only) and fills in what the Lab form asks, as a plain English text block, with a **Copy** button:

| Form field | Where it comes from |
|---|---|
| Build, Version | `JLVI`, the layer version (`BUILD.txt` of the package) and the launcher version |
| PC | processor, graphics card and its memory, RAM, Windows |
| Upscaler, Ray tracing | the variables set for the session, read in the log header |
| Furthest step | Doesn't start, Exe runs, First frame, Main menu, In the world, Playable (see below) |
| Time played (min) | from the session's start mark to its end mark |
| Crashes | an unhandled exception or a panic in the log, or a Windows error exit code (0x80000000 and up); a forced stop is not a crash |
| Average, lowest, highest fps | the layer's per-second lines **in the world** (**1,000 draws/frame or more**) |
| Video memory used (GB) | peak of the layer's own count (`the card's own memory in use`), written with `LARP_MEM_LOG=1` |
| RAM used by the game process (GB) | peak working set of the game process (`jlvi.exe`, where the game runs), read by the launcher when the session ends |
| Frame-time log, Screenshot | not made by JLVI: attach your own (PresentMon, CapFrameX or OCAT for frame times) |

The notes add the Lab protocol check of the session's own settings, the minutes in the world, the JLVI bench measure
(real fps), the exit code and the log name.

**Furthest step**, as JLVI judges it from the log: no line from the game (doesn't start); lines but no frame (exe
runs); a frame presented (first frame); frames for 20 s or more without the world (main menu); a per-second line at
1,000 draws/frame or more (in the world); and **Playable**: at least 10 minutes in the world, 20 fps or more on
average, no crash. Change it in the form if you disagree.

**Time in the world** counts the gaps between consecutive in-world lines, each at most 5 s: a pause or a loading
screen between them does not count.

On the command line:

```
jlvi-launcher.exe rapport-lab --profil MYPROFILE                 # the profile's latest session
jlvi-launcher.exe rapport-lab D:\JLVI\journaux\MYPROFILE-20261213-100000.log
```

## 3. The pre-flight check

In **Profiles**, click **Check this PC for the Lab**, or run `jlvi-launcher.exe preparation-lab --profil MYPROFILE`.
Each point is ready, to do, or unknown, with a plain-English fix:

| Check | Fix when missing |
|---|---|
| Visual C++ 2015-2022 x64 runtime (`vcruntime140.dll`, `vcruntime140_1.dll`, `msvcp140.dll` in System32) | install the Microsoft Visual C++ 2015-2022 Redistributable (x64), `vc_redist.x64.exe` |
| D3D12 Agility runtime next to the layer (`D3D12Core.dll` where the layer's exe asks for it) | run the package's `scripts\get-runtimes.ps1` yourself (it downloads into the package), then register the package again |
| The main display can output 3840x2160 (display mode list) | turn on DSR (NVIDIA) or VSR (AMD): 2.25x on a 2560x1440 display, 4.00x on a 1920x1080 one |
| Free space for the shader cache (the profile's cache drive, against `place_libre_minimum_go`) | free space, or move the profile's cache to another drive |
| AVX2 processor | test on a processor with AVX2 |

The launcher never installs, downloads or changes anything: it tells you what to do.

## Limits

- The report reads the **log**: a session played with another launcher has no RAM line and, without
  `LARP_MEM_LOG=1`, no video memory line.
- Video memory is the layer's own count for the game process (DXGI), every 10 s: a short peak between two lines is
  not seen.
- The fps come from the layer's per-second lines, not from a frame-time capture: attach a PresentMon, CapFrameX or OCAT
  log if the Lab asks for frame times.
- The furthest step and Playable are JLVI's reading of the log; the form is yours.
