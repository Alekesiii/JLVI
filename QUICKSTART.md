# JLVI 0.6.3 - quick start for testers

One download holds everything: the JLVI layer (`jlvi.exe`) at the root of the archive and the JLVI launcher in
`launcher\`. This page takes you from the download to your first session in five steps, then explains the
PortWatch Lab test protocol and its one-click preset, the Lab report, where the logs are and how to report a problem.

This page is for Windows. On Linux, take the `JLVI-<version>-linux-x86_64.tar.gz` archive of the same release and
follow `linux/README.md` inside it (Proton through umu-launcher, or Wine with vkd3d-proton).

JLVI contains no game file. You need your own copy of the title (your own console dump): the folder that holds its
`game_scarlett_master.exe`. Nothing in this archive is ever written into that folder.

## Prerequisites

| What | Details |
|---|---|
| Windows | Windows 10 or 11, 64-bit, with a normal account. JLVI refuses to run as administrator. |
| Processor | x86-64 with **AVX2** (x86-64-v3: AVX2, BMI1/BMI2, FMA, F16C, LZCNT, MOVBE). Step 3 (`configurer`) tells you whether your CPU has AVX2. |
| Graphics card | JLVI is compatible with **NVIDIA GeForce RTX 20, 30, 40 and 50**, **AMD Radeon RX 6000 and newer**, **Intel Arc** and **Intel integrated graphics**. The card and its driver need Direct3D 12 at feature level 12_0 with Shader Model 6.6, enhanced barriers and mesh shaders; ray tracing uses DXR 1.1. Use a recent driver. Something does not work on your card? Tell us on the [Discord server](https://discord.gg/W9fQn59dgT) so that it can be fixed. |
| Visual C++ runtime | **Microsoft Visual C++ 2015-2022 Redistributable (x64)**. `jlvi.exe` needs `VCRUNTIME140.dll`, `VCRUNTIME140_1.dll` and `MSVCP140.dll`. Get `vc_redist.x64.exe` from Microsoft's own website (page "Latest supported Visual C++ Redistributable downloads"). If it is missing, `jlvi.exe` stops at once with a "VCRUNTIME140_1.dll was not found" message. |
| Disk space | About **20 GB free on the system drive (C:)**: the launcher keeps the shader cache and your save copy in `%LOCALAPPDATA%\JLVI`. It warns below 5 GB. |
| Time | **The first start builds the shader cache: count 30 to 50 minutes** of stutter and a busy CPU. Later starts reuse the cache. Coming from 0.6.2, your cache is kept; coming from 0.6.1 or earlier, it is rebuilt once. |
| Internet | For step 2 (third-party runtimes) and for the launcher window's update check (GitHub only; turn **Check for updates at startup** off in **Settings > Updates** if you want no request at start). The layer `jlvi.exe` and the command line `jlvi-launcher.exe` have no network code. |

## The five steps

All commands are for **PowerShell** opened normally (not "Run as administrator"). The examples use
`C:\JLVI\JLVI-0.6.3` for the extracted folder, `D:\Games\MyDump` for your game folder and `TEST` for the profile
name: replace them with your own.

### 1. Download, check, extract

1. Download `JLVI-0.6.3-windows-x64.zip` and `SHA256SUMS.txt` from the same release page.
2. Check the archive, in the download folder:

   ```powershell
   Get-FileHash -Algorithm SHA256 .\JLVI-0.6.3-windows-x64.zip
   ```

   The hash must equal the line of `SHA256SUMS.txt` (case ignored). If it differs, do not use the file.
3. Right-click the zip, **Properties**, tick **Unblock** if it is shown, **OK**.
4. Extract it to a folder of your own, for example `C:\JLVI\JLVI-0.6.3`: **not** inside the game folder, not under
   `Program Files`, not on a network drive. You get `jlvi.exe`, `shader-replace\`, `scripts\`, `licenses\`,
   `launcher\` and the text files.

The programs are not code-signed: if Windows SmartScreen shows "Windows protected your PC", click **More info**, then
**Run anyway**, only for files whose hashes you checked (`BUILD.txt` lists the hashes of the three programs).

### 2. Install the prerequisites and the runtimes

1. Install the **Visual C++ 2015-2022 Redistributable (x64)** (link above) and restart if it asks.
2. Download the third-party runtimes into the JLVI folder. The script fetches each one from its publisher and checks
   the SHA-256 digest pinned in it:

   ```powershell
   cd C:\JLVI\JLVI-0.6.3
   powershell -NoProfile -ExecutionPolicy Bypass -File .\scripts\get-runtimes.ps1 -Components DLSS,Streamline,FSR,SDL3
   ```

   `D3D12` (Direct3D 12 Agility SDK) and `DLSS` are needed for the protocol below; `SDL3` is for game controllers.
   Add `-WhatIf` first if you want to see what it would write. Do it **before** step 4: the launcher records the
   DLLs of the folder when it registers it.

### 3. Set up your profile

**First session or recovery** — Close Vodka, extract the complete ZIP into a new folder and open the launcher from there. In **Profiles**, select the existing profile, choose **Connect this profile to JLVI** and point it to the new package. Review the files and click **Register the package…**. If the save copy is missing, retry importing into that profile. Interrupted copies are preserved under numbered names such as `JLVI.partiel-1`. Resolve any other refusals first, then choose **Play anyway…** for initial shader compilation.

The Windows ZIP includes Microsoft D3D12Core.dll (Agility SDK 1.620.2). Use and redistribution of this component require agreement to the Microsoft terms in D3D12/LICENSE.txt.

**Launcher 0.4.3 for Windows** — Open `launcher\jlvi-lanceur.exe`, review and save the proposed configuration, then click **Set up JLVI**. Select the folder containing `jlvi.exe`, your game folder and the source of your saves. For a fresh start, select a separate empty folder.

Already have a profile pointing to the wrong drive? Go to **Profiles**, select it and click **Connect this profile to JLVI**. Check the three folders before confirming. This updates the package settings and reads the hash of your own executable. Only use a trusted download or your own build. Review the package before registering it, import your saves if needed and run a dry run. Existing saves are left in place.

The following commands are the alternative command-line steps.

```powershell
cd C:\JLVI\JLVI-0.6.3
.\launcher\jlvi-launcher.exe configurer
```

It surveys your PC (read-only: CPU and AVX2, graphics card and driver, memory, displays, free space), shows the
recommended settings with their reasons, and writes `%LOCALAPPDATA%\JLVI\jlvi.json` only when you answer `o` (yes).

Then create the profile. `--sauvegardes` is the folder your saves are copied **from** (JLVI only reads it). No saves
yet? Create an empty folder first: `New-Item -ItemType Directory C:\JLVI\saves-start`.

```powershell
.\launcher\jlvi-launcher.exe profil creer TEST --paquet "C:\JLVI\JLVI-0.6.3" --exe jlvi.exe --famille jlvi --jeu "D:\Games\MyDump" --sauvegardes "C:\JLVI\saves-start"
.\launcher\jlvi-launcher.exe profil modifier TEST variables.LARP_DLSS_PATH '{paquet}\dlss'
.\launcher\jlvi-launcher.exe profil modifier TEST variables.LARP_FSR_PATH '{paquet}\fsr'
```

The launcher reads the SHA-256 of `jlvi.exe` itself. The two `modifier` lines point the profile at the `dlss\` and
`fsr\` folders that step 2 created next to `jlvi.exe` (a new profile expects them under `bin\`). Now apply the
Lab protocol preset of the next section (it also switches the profile to Series X quality, `--console series-x`),
then check the whole profile with `.\launcher\jlvi-launcher.exe profil lire TEST`.

### 4. Register the package, copy your saves, dry run

```powershell
.\launcher\jlvi-launcher.exe enregistrer-paquet --profil TEST
.\launcher\jlvi-launcher.exe importer-sauvegardes --profil TEST
.\launcher\jlvi-launcher.exe essai --profil TEST
```

- `enregistrer-paquet` records the hash of every program and DLL of the folder; a changed file later blocks "play".
  Run it again if you add or update runtimes.
- `importer-sauvegardes` makes a checked copy of your saves under `%LOCALAPPDATA%\JLVI`. The session plays on that
  copy, never on the original.
- `essai` (dry run) shows every check and the exact launch, and launches nothing. On a first run, the only refusal
  should be "Shaders non prêts" (shaders not ready): that is expected.

### 5. First session: build the shader cache

```powershell
.\launcher\jlvi-launcher.exe jouer --profil TEST --jouer-quand-meme
```

`--jouer-quand-meme` (play anyway) passes only the "shaders not ready" refusal. On a graphics card with less than
about 14.5 GB of video memory (an 8 GB card, for example), the Series X quality of the Lab preset is also refused by
the video memory guard: add `--memoire-video-quand-meme` to the same line to confirm it (see the next section). The
first start takes **30 to 50 minutes**: the layer shows a compilation banner, the picture stutters and the CPU runs flat out. Play normally and
move around until the banner is gone, then quit the game from its menu. **Keep the console open until the end**: the
launcher then writes the session report and remembers that the cache is warm. This first session does not count as a
measurement.

From then on, play with `.\launcher\jlvi-launcher.exe jouer --profil TEST`, or open the window
`launcher\jlvi-lanceur.exe`, choose the profile on the **Jouer** (play) page and click **Jouer**.

## PortWatch Lab protocol

Use the same settings for every measured session, so that results from different testers compare. The launcher sets
all of them in one go with its **Lab protocol preset**.

| Setting | Value |
|---|---|
| Output | 3840x2160 (4K). Display below 4K: turn on DSR in the NVIDIA Control Panel (Manage 3D settings, **DSR - Factors**: 4.00x on a 1080p display, 2.25x on a 1440p display; VSR is the AMD equivalent), set the Windows desktop to 3840x2160 before the session and back after. |
| Upscaler | DLSS Quality: rendered at 2560x1440, scale 0.667 (FSR Quality or XeSS Ultra Quality are accepted too). |
| Ray tracing | On, as on the console (`LARP_RT=hardware`). A session with ray tracing off is a separate mode, reported as "RT Off". Never use the safe-mode launch (`--sans-echec`) for a measurement: it turns ray tracing off. |
| Frame generation | Off, of any kind. |
| Frame-rate cap | 60. |
| Quality | **Series X**: the preset switches the profile to `--console series-x` and removes any `--stream-budget`. |

Apply the preset, then check the profile:

```powershell
.\launcher\jlvi-launcher.exe protocole-lab --profil TEST --rt on --upscaler dlss
.\launcher\jlvi-launcher.exe protocole-lab --profil TEST
```

The first line writes the preset into the profile in one checked write, and keeps a snapshot of the old profile:
`LARP_RESOLUTION=3840x2160`, `LARP_UPSCALER=dlss`, `LARP_UPSCALER_SCALE=0.667`, `LARP_FRAME_GENERATION=off`,
`LARP_FRAME_RATE=60`, `LARP_RT=hardware`, the game's own level for textures, draw distance, crowd and traffic,
`LARP_MEM_LOG=1` (video memory written to the log, for the Lab report), and the arguments `--console series-x`
without `--stream-budget`. The second line only checks: it shows `compliant` or each point to fix, and ends with
code 0 when the profile is compliant, 3 when it is not. In the window it is one click: page **Profiles**, choose the
profile, section **PortWatch Lab protocol**, choose the upscaler, then **Apply Lab protocol (RT On)**.

**Series X quality on an 8 GB card.** Series X quality asks for about 14.5 GB of video memory. On a card with less,
the launcher's video memory guard refuses the launch until you confirm it: on the command line, add
`--memoire-video-quand-meme` to `essai` and `jouer`. This is the protocol's choice, not a bug: expect lower frame
rates on such a card, and say so in your notes.

**Check the PC before testing.** `.\launcher\jlvi-launcher.exe preparation-lab --profil TEST` (window: page
**Profiles**, **Check this PC for the Lab**) checks, read-only, the Visual C++ runtime, the D3D12 Agility runtime next
to the layer, the 3840x2160 display mode, the free space for the shader cache and AVX2. Each point is "ready", "to
do" or "unknown", with what to do yourself; the launcher installs, downloads and changes nothing.

**About the frame-rate cap.** The layer reads no `options.ini` and has no cap file of its own: the cap is the
`LARP_FRAME_RATE` value that the launcher sets in the layer's environment at every launch (accepted values: 20, 30,
40 and 60; 60 is the highest the layer offers). `configurer` recommends 60 for every PC, but the value that counts
is the profile's: the preset sets it to 60, and the dry run (`essai`) lists every variable passed to the layer.
Changing `LARP_RESOLUTION`, the upscaler, ray tracing or the console quality can make the next start rebuild part of
the cache: do a warm-up session again before measuring.

## Lab report, ready to copy

After a measured session, open the window `launcher\jlvi-lanceur.exe`, page **Summaries**, choose the session, click
**Lab report**, then **Copy**. You get a plain English block that answers the PortWatch Lab form: build and versions,
PC, upscaler, ray tracing, furthest step, time played, crashes, average, lowest and highest fps in the world, video
memory and RAM used, and the protocol check of that session. Paste it into the form yourself: nothing is sent
anywhere. Add your own screenshot and, if you have one, a frame-time log (PresentMon, CapFrameX or OCAT). The same
block on the command line: `.\launcher\jlvi-launcher.exe rapport-lab --profil TEST` (latest session of the profile).

## Process name

The game runs inside **`jlvi.exe`**: select that process in overlays, frame-time tools (PresentMon, CapFrameX...),
Task Manager and the NVIDIA Control Panel. The launcher processes are `jlvi-launcher.exe` (command line) and
`jlvi-lanceur.exe` (window); they are not the game.

## Where the logs are

Everything the launcher writes is under `%LOCALAPPDATA%\JLVI` (paste that into the Explorer address bar):

| File | Content |
|---|---|
| `journaux\TEST-YYYYMMDD-HHMMSS.log` | Session log: the layer's own log for that session, with a header (profile, package, hash, settings). |
| `journaux\jlvi.log` | One line per launcher action: checks, refusals and their reason, copies, launches. |
| `journaux\parties.csv` | One line per measured session (frames per second, 30 fps hold...). |
| `journaux\partage\` | Cleaned copies of session logs, made by the window (see below). |

`.\launcher\jlvi-launcher.exe bilan "<path of a session log>"` prints the report of any session log.

## How to report a problem

1. Make a **cleaned copy** of the session log: open `launcher\jlvi-lanceur.exe`, page **Journal**, **Copier une
   version assainie** (copy a cleaned version). It writes the copy to `%LOCALAPPDATA%\JLVI\journaux\partage` with your
   Windows profile folder, user name and PC name replaced. Nothing is sent anywhere.
2. Save the PC diagnostic: `.\launcher\jlvi-launcher.exe diagnostic --profil TEST > diagnostic.txt`.
3. Open an issue on the **Issues** tab of the project page you downloaded this release from. Give:
   - the version: the first lines of `BUILD.txt` and the output of `.\launcher\jlvi-launcher.exe --version`;
   - CPU, graphics card, driver version, memory, Windows version (all in `diagnostic.txt`);
   - whether you followed the PortWatch Lab protocol, and any setting you changed;
   - what you did, what you expected, what happened, and whether it happens again;
   - the cleaned log and `diagnostic.txt` as attachments.
4. Never attach saves, game files, the shader cache or anything from the game folder.

## Community

Questions, test results and help between testers: join the project's Discord server at
<https://discord.gg/W9fQn59dgT>. A problem report with its logs still goes in an issue, as described above.

## If something goes wrong

- **"VCRUNTIME140_1.dll was not found"**: install the Visual C++ 2015-2022 Redistributable (x64), step 2.
- **The launcher says it refuses to run as administrator**: open PowerShell normally.
- **A refusal in `essai`**: read its reason; most are a wrong path in the profile (`profil lire TEST` shows them,
  `profil modifier` changes them) or a package changed after `enregistrer-paquet` (run it again).
- **A refusal for video memory with the Lab preset** (a card with less than about 14.5 GB): expected with Series X
  quality; add `--memoire-video-quand-meme` to confirm, as explained in the protocol section.
- **"Shaders non prêts" after a warm-up session**: the warm-up did not finish; play a little longer, or a new NVIDIA
  driver was installed (a driver update needs a new warm-up).
- **The game crashes at start**: report it (see above) with the cleaned log. For a quick check only, the safe-mode
  launch `jouer --profil TEST --sans-echec` uses the most careful settings; its sessions are not measurements.
