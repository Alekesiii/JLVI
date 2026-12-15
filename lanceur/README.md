# JLVI — launcher

**English** · [Français](README.fr.md)

JLVI is a Windows launcher. It runs the Xbox Series game **that you own**, from **your own dump**, on your
PC, through a compatibility layer of the larp family: the JLVI layer (a fork of vodka) or another compatible
package. It checks everything before launching, always plays on a **copy** of your saves, watches the game folder
during play and reports on every session.

> **This repository contains nothing from the game, and never will**: no game file, no game executable, no save, no
> shader cache, no dump. `outils\verifier-publication.ps1` refuses any publication that would contain one. You
> supply your game yourself, in a folder of your own (see [Installation](#installation)).

JLVI is an independent project: it is neither affiliated with nor endorsed by the game's publisher or developer.

**About language.** The launcher's messages are **in English by default**. For French, set `"langue": "fr"` in
`jlvi.json` or pass `--langue fr`; `"langue": "auto"` follows the Windows display language (French if it is neither
French nor English). Command names, options and profile fields stay French words: this page gives their meaning in
English. Messages are quoted here as the French version prints them, « … », with their meaning.

## Contents

- [What JLVI is](#what-jlvi-is)
- [What JLVI is not](#what-jlvi-is-not)
- [Project status](#project-status)
- [Requirements](#requirements)
- [Installation](#installation)
- [First run](#first-run)
- [Command line reference](#command-line-reference)
- [The window (jlvi-lanceur.exe)](#the-window-jlvi-lanceurexe)
- [Updates](#updates)
- [Shader warm-up (long first start)](#shader-warm-up-long-first-start)
- [End-of-session report](#end-of-session-report)
- [Controls](#controls)
- [Layer features set by JLVI](#layer-features-set-by-jlvi)
- [Guards](#guards)
- [Troubleshooting](#troubleshooting)
- [Security](#security)
- [Performance](#performance)
- [Where JLVI keeps its files](#where-jlvi-keeps-its-files)
- [Credits and license](#credits-and-license)
- [Contributing](#contributing)

## What JLVI is

- **A launcher**, in two executables: `jlvi-launcher.exe`, the command line, and `jlvi-lanceur.exe`, the graphical
  interface, a window with nine pages (see [The window](#the-window-jlvi-lanceurexe)). Both run the same checks,
  the same launch and the same report.
- It launches a **package** (the layer executable and its files) as described by a **profile**: a JSON file that
  states exactly what to launch, on which game, with which copy of the saves, which cache, which variables and which
  arguments.
- **Before** each session, it runs twelve checks, the [guards](#guards). One refusal, and nothing is launched.
- **During** the session, it logs everything, follows the shader warm-up in the console, and watches the game folder
  and the package folder: nothing may change there.
- **After** the session, it writes a [report](#end-of-session-report) in real frames per second and appends it to
  `parties.csv`, so you can compare your profiles on your own sessions. It also remembers when a package is
  [warm](#shader-warm-up-long-first-start).
- **Your real saves are never given to the game.** Each profile plays on its own copy, verified file by file, and
  JLVI takes a snapshot of it before each session.

## What JLVI is not

- **Not a way to get the game.** JLVI neither ships nor downloads any game file.
- **Not the compatibility layer.** This repository holds the launcher. The layer package (JLVI, vodka, larp or
  MiniXS) is obtained separately, with its own documentation.
- **Not a system tweaker.** JLVI changes neither Windows, nor the registry, nor drivers, nor the game folder, nor the
  package folder. When a system setting may help, it shows you how to change it: you act, if you want to.
- **Not online, except for its own updates.** JLVI's only network code is the window's update check, towards its
  public GitHub repository only: one request when it opens (if the setting is on) or when you click, then a download
  and an install only after you click. It sends nothing else. See [Updates](#updates).
- **Not a performance promise.** See [Performance](#performance).

## Project status

Version 0.3.0, in development.

| Part | Status |
|---|---|
| `jlvi-launcher.exe` (command line) | Commands `configurer` (configure for this PC), `machine` (PC survey), `profils` (profiles), `essai` (dry run), `jouer` (play), `bilan` (report, and `bilan --rattraper` to catch up missing reports), `diagnostic`, `importer-sauvegardes` (import saves), `enregistrer-paquet` (register a package), `preparer-shaders` (shader state), `parametres` (settings) and `profil` (edit a profile). See the [command line reference](#command-line-reference). |
| `jlvi-lanceur.exe` (Tauri 2 interface) | A window with nine pages: Jouer (play), Profils (profiles), Shaders, Bilans (reports), Journal (log), Diagnostic, Machine, Paramètres (settings) and À propos (about). See [The window](#the-window-jlvi-lanceurexe). `bilan --rattraper` is only on the command line. The original mock-ups are in `maquettes\`: open `maquettes\index.html` in a browser (static pages, no network). |
| Profiles | Written by hand following the [profile guide](docs/profiles.md), or created from an existing profile or an example (window: Profils and Paramètres pages; command line: `profil creer`, `profil dupliquer`), then changed field by field (Paramètres page, `profil modifier`). |

## Requirements

- **Windows 10 or 11, 64-bit**, with a normal account. JLVI refuses to run as administrator.
- **The game, which you own**: your own Xbox Series dump, in a folder that contains `game_scarlett_master.exe`.
- **A layer package**, and the hardware it needs. JLVI launches packages of the `jlvi`, `vodka`, `larp` and `minixs`
  families. The JLVI layer is based on vodka, which is built and tested on **NVIDIA GeForce RTX** cards only; vodka
  also needs Direct3D 12 with Shader Model 6.6 and an x86-64 CPU with AVX2. AMD and Intel graphics cards are not
  supported by this base today; other layers of the larp family target AMD. Always check your package's own
  requirements in its documentation.
- **Disk space** on the drive of the shader cache and of the save copy. JLVI warns below 5 GB free (configurable).
- **For the graphical interface only**: Microsoft Edge WebView2, shipped with Windows 11 and up-to-date Windows 10.
- **To build from source**: see [CONTRIBUTING.md](CONTRIBUTING.md).

## Installation

A release has up to three files, listed with their SHA-256 hashes in `SHA256SUMS.txt`:

| File | What it is |
|---|---|
| `JLVI-<version>-setup.exe` | **Per-user installer** (when the release has one). It never asks for administrator rights, installs into `%LOCALAPPDATA%\Programs\JLVI`, adds a Start menu entry (and a desktop shortcut if you leave it ticked), and downloads nothing. It refuses the game folder, JLVI's data root and a portable copy of JLVI, and never makes JLVI portable. Uninstalling (Settings, Installed apps) removes only the files it installed: your settings, profiles, save copies, caches and logs stay in the JLVI root. |
| `JLVI-<version>-win64.zip` | The same program without installer, **in portable mode**: `jlvi-launcher.exe`, `jlvi-lanceur.exe`, `LICENSE`, `version.txt`, `empreintes-sha256.txt` (the hashes of the files inside) and `jlvi-portable.txt`, which keeps JLVI's settings and data next to the executables (see [Portable mode](#portable-mode)). |
| `SHA256SUMS.txt` | One line per file above: `<sha256>  <name>`, as written by `sha256sum`. |

1. **Check the hashes** first. In PowerShell, in the download folder:

   ```powershell
   Get-FileHash -Algorithm SHA256 .\JLVI-*-setup.exe, .\JLVI-*-win64.zip
   ```

   Each hash must match its line of `SHA256SUMS.txt` (case ignored); with the zip, the executables inside must also
   match `empreintes-sha256.txt`. If a single one differs, do not use the file. Once you have a JLVI you trust, it
   checks the next downloads itself, read-only: `.\jlvi-launcher.exe verifier-sommes <folder>\SHA256SUMS.txt`, or
   **Vérifier un téléchargement** (check a download) on the About page (see below).
2. **Either run the installer**, in a normal session, **or unzip the zip** wherever you like, outside the game folder
   and outside the package folder.
3. **Open a normal console** (PowerShell, **not** "Run as administrator") in that folder, then:

   ```powershell
   .\jlvi-launcher.exe --aide
   ```

### Portable mode

The file `jlvi-portable.txt` next to `jlvi-lanceur.exe` and `jlvi-launcher.exe` turns on **portable mode**: both keep
`jlvi.json` and all of JLVI's data (profiles, save copies, caches, logs, snapshots, window data) in a `donnees` folder
next to them, instead of `%LOCALAPPDATA%\JLVI`. The zip contains this file; the installer never creates it, and
refuses to install into a folder that has it. Only its presence counts: its content is not read. Delete it to go back
to `%LOCALAPPDATA%\JLVI` (the `donnees` folder stays as it is; copy its contents yourself if you want to keep them).

The root guards apply as everywhere else. In addition, before reading any setting, each executable refuses portable
mode, writes nothing and says why (exit code 3 for `jlvi-launcher.exe`, an error box for the window) when `donnees`
would be in the game folder (`game_scarlett_master.exe` in JLVI's folder or one of its parents), in a layer package,
in the folder of another launcher (`%LOCALAPPDATA%\larp`, `%LOCALAPPDATA%\victory`, `%APPDATA%\app.skuza.vodka`,
`UserData` at a drive root), in a protected folder or the game folder named by the `jlvi.json` already there, under
Windows or Program Files, or when it is a link or a junction. JLVI never falls back silently to `%LOCALAPPDATA%\JLVI`:
move JLVI's folder, or delete the marker. Started from a network path, JLVI does not even look for the marker.
`--config` still chooses another `jlvi.json` explicitly. The window shows "portable mode" in its status bar, and the
About page says where the data are. Idea taken from MiniXS-Launcher v0.2.19 (`portable.txt`).

### Three folders not to mix up

| Folder | Example | What JLVI does with it |
|---|---|---|
| **Your game** (your dump) | `C:\Games\XboxTitle` | Reads it only, and watches it during play. Never writes anything there. |
| **The layer package** | `C:\Jeux\Couches\jlvi` | Reads it only (hashes of all its executables and DLLs), and watches it during play. |
| **The JLVI root** | `%LOCALAPPDATA%\JLVI` (default), or `donnees` next to the executables in [portable mode](#portable-mode) | Everything JLVI writes goes there: profiles, save copies, caches, logs, snapshots. |

Put your game in a folder of your own, outside this repository, outside the package folder and outside the JLVI root.
The profile points to it (field `jeu`, game). The paths above are examples: replace them with yours.

## First run

The examples use a profile named `JLVI-S`. Replace it with yours.

### 0. Let JLVI configure itself for your PC

```powershell
.\jlvi-launcher.exe configurer
```

JLVI surveys your PC, read-only: processor (P and E cores, AVX2, SSE4a), graphics cards (dedicated or integrated,
video memory, driver), memory, displays, Windows version, free space on each drive. It also looks for the game folder
(`MicrosoftGame.config` next to `game_scarlett_master.exe`) and for layer packages in your user folder and at the root
of each drive. It then shows the recommended configuration, each setting with its reason (console and stream budget,
upscaler, frame generation, E-cores, frame-rate cap…), and the `jlvi.json` that follows from it. Nothing is written
until you answer `o` (`--oui` writes without asking). An existing `jlvi.json` is never replaced without
`--remplacer`.

In the window (`jlvi-lanceur.exe`), the same proposal opens by itself when there is no `jlvi.json` yet, on the
**Machine** page: nothing is written until you click **Enregistrer cette configuration** (save this configuration),
and **Choisir un autre dossier racine** (choose another root folder) proposes the same configuration with another
root. The Machine page also shows the survey at any time and can propose the configuration again; replacing existing
settings asks for a confirmation.

`.\jlvi-launcher.exe machine` only shows the survey (`--json` for JSON). The recommendation rules are data, readable
and commented: [jlvi-core/textes/recommandations.json](jlvi-core/textes/recommandations.json). Every setting can still
be changed by hand in `jlvi.json`, on the Paramètres page or with `parametres` (see the
[profile guide](docs/profiles.md#jlvi-settings-jlvijson)).

### 1. Write a profile

Create the folder `%LOCALAPPDATA%\JLVI\profils\`, then a file `jlvi-s.json` in it, in UTF-8 **without BOM**. The
file name is the profile name (case ignored). A minimal example for a JLVI package:

```json
{
  "format": 1,
  "nom": "JLVI-S",
  "libelle": "JLVI en Series S",
  "paquet": {
    "dossier": "C:\\Jeux\\Couches\\jlvi",
    "exe": "jlvi.exe",
    "famille": "jlvi",
    "sha256_debut": "0123456789abcdef",
    "sha256": "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef"
  },
  "jeu": "C:\\Games\\XboxTitle",
  "donnees": "{racine}\\donnees\\{nom}",
  "source_des_sauvegardes": "C:\\Jeux\\Sauvegardes",
  "cache": "{racine}\\cache\\{nom}",
  "variables": {
    "LARP_DATA_DIR": "{donnees}",
    "LARP_CACHE_DIR": "{cache}"
  },
  "arguments": ["run", "{jeu}\\game_scarlett_master.exe", "--execute", "--console", "series-s"]
}
```

Field names are French: `nom` name, `libelle` label, `paquet` package, `dossier` folder, `famille` family, `jeu`
game, `donnees` data (the save copy), `source_des_sauvegardes` save source.

- `paquet.exe`: the path of the layer executable, relative to the package folder (for example `jlvi.exe` or
  `bin\larp.exe`, depending on the package).
- `sha256`: the full SHA-256 hash of that executable, lowercase (64 characters), and `sha256_debut` its first 16
  characters. **Playing requires `sha256`**: 16 characters are not enough to recognise an executable (the dry run
  reports it as a warning). Replace the example values with the output of the following command, after checking that
  it is the hash announced by the package's source:

  ```powershell
  (Get-FileHash -Algorithm SHA256 'C:\Jeux\Couches\jlvi\jlvi.exe').Hash.ToLower()
  ```

- `source_des_sauvegardes`: the data folder (`LARP_DATA_DIR`) of the layer you played with until now. JLVI reads it to
  make a copy, then never writes there. No saves yet? Create an empty folder to act as the source: the copy will be
  empty, and the layer will create your saves in it.
- `donnees` and `cache`: the save copy and the shader cache **of this profile**, under the JLVI root.

The [profile guide](docs/profiles.md) explains every field, the tokens in braces and the `jlvi.json` settings file.
The full format reference is [exemples/profils/FORMAT.md](exemples/profils/FORMAT.md).

> **Warning: a profile from someone else runs the program it points to.** Adding another person's profile to
> `profils\` amounts to running, with your rights, the executable named by its `paquet` field (`paquet.dossier` and
> `paquet.exe`), and handing it the folders it names. JLVI checks that executable's SHA-256, but the expected hash
> comes from the same profile: it proves the executable has not changed, not that it is safe. Only use profiles
> whose author you trust, read `paquet`, `variables`, `arguments` and `code_tiers` before the first session, and
> only launch a package you obtained yourself from a trusted source.

Then check that JLVI accepts the profile:

```powershell
.\jlvi-launcher.exe profils
```

A refused profile is listed with its reason (missing field, typo, forbidden path…).

### 2. Register the package

```powershell
.\jlvi-launcher.exe enregistrer-paquet --profil JLVI-S
```

JLVI records the SHA-256 hash of **every executable and DLL of the package**, subfolders included, under the root
(`paquets-enregistres\JLVI-S.json`). Before each session, it compares them with this record: an executable or DLL
that was changed, added or removed blocks "Play". The executable must have the profile's hash, otherwise nothing is
recorded. The cache and the save copy, if the profile keeps them inside the package, are not recorded. A link or a
junction inside the package is refused. **Do this again after each intended update of the package** (and first
update `sha256` in the profile if the executable changed). In the window, the Profils page has the same button,
after a confirmation.

### 3. PC diagnostic (optional)

```powershell
.\jlvi-launcher.exe diagnostic --profil JLVI-S
```

Read-only: graphics card and driver, memory, free space on the drives of the cache, the copy and the game, page file,
hardware-accelerated GPU scheduling (HAGS), preferred GPU of the executable, power, overlays, controller remappers,
display, Windows version. With a profile, it also shows the NVIDIA shader heap size, as the layer wrote it in the
profile's latest session log. Nothing is changed.

The page file line adds up the fixed page files of **all** drives (each file counted once, with its largest
maximum), as vodka 0.6.3 does: Windows uses them all at once. The Diagnostic page of the window also shows, for each
profile, its **render size**: the output size (`LARP_RESOLUTION`, else the copy's `settings.ini`, else the main
screen, assumed) times the profile's scale (`LARP_UPSCALER_SCALE`, else `settings.ini`, else 0.5), each side rounded
to the nearest multiple of 16 pixels as the layer does, the exact output size for DLAA (DLSS at scale 1). Example:
"render 960x544 for a 1920x1080 output, scale 0.5 (DLSS)". When the game keeps its own upscaler (`LARP_UPSCALER=off`)
the line says **TAAU**: the game picks its render size and the profile's scale is not used. On the Series S console
a native scale is rendered at Quality, as the layer does. The vodka and JLVI layers only read a number in
`LARP_UPSCALER_SCALE`; a name (`quality`) is said to be ignored for them.

### 4. Import your saves, as a copy

```powershell
.\jlvi-launcher.exe importer-sauvegardes --profil JLVI-S
```

JLVI copies `source_des_sauvegardes` into a `.partiel` folder, checks every file (list, size and SHA-256), makes sure
the source did not change during the copy, then renames the folder to `donnees` in one step. The source is only read.
The copy must not exist yet: JLVI never overwrites anything. It also marks the copy with the package family (file
`.jlvi-famille`), because each family writes its settings its own way.

Before copying anything, JLVI checks the save containers of the source (`7952987A\saves\<user>\<configuration>`) the
way the layer reads them: complete manifest, blob count, blobs present, the old `SARC0001` format included. If the
layer could not open a container (torn version, missing blob, a file in place of the container's folder), the import
stops without writing anything and names the containers at fault (for example « Conteneurs de sauvegarde
illisibles : Player, SARC0000 », unreadable save containers): choose another copy of your saves as the source, for
example an older backup. The finished copy is checked again before it is renamed. Finally, JLVI says how many
readable story saves the copy holds and the date of the most recent one, or that there is none: a sign that the source
is the wrong folder. Idea taken from vodka's 0.7.0 launcher (#886).

**Coming from another launcher** (vodka, LarpCity, larp, MiniXS, larp-amd, VIctory…)? In the window, **Importer mes
sauvegardes d'un autre lanceur…** (import saves from another launcher, Profils page) does all of this step in three
clicks: it lists the saves found on this PC (launcher, folder, date of the last save, number of files), lets you pick
one or choose a folder by hand, then the profile that receives them (or a new one), and makes the same verified copy.
Your original saves are only read, never changed, and a copy that already exists is never overwritten. See
[Coming from another launcher](docs/profiles.md#coming-from-another-launcher) for where each launcher keeps its saves.

### 5. Dry run

```powershell
.\jlvi-launcher.exe essai --profil JLVI-S
```

The dry run shows each guard with its verdict, the variables that would be set (JLVI's additions are marked), the
command line, the working folder and the name of the planned log. **Nothing is launched or written.**

### 6. Play

```powershell
.\jlvi-launcher.exe jouer --profil JLVI-S
```

In order: catching up the sessions left without a report (see
[Catching up a report](#catching-up-a-report-bilan---rattraper)), the guards, the prepared launch, the checked copy
(complete, right family), a snapshot of the copy in `copies-de-securite`, a record of the game and package folders,
the launch, the live follow-up of the shader warm-up while waiting for the end, the exit diagnostic, the warm-up
verdict (and its memory), the watch result, then the report and its line in `parties.csv`.

A copy made before JLVI (without a `.jlvi-famille` file) must have the shape of a copy of this game's saves: a real
folder, with no link or junction, that holds the `7952987A` folder. Otherwise it is a refusal and nothing is written
in it. If it does, the snapshot is taken first, then the copy is marked with the package family: only `.jlvi-famille`
is added, no save is touched.

**What is checked is what is launched.** To play, the package's executable and DLLs are opened once, locked against
writing, deletion and renaming, then hashed in full; they stay open until the process is created, and the executable
is launched by its final path. The layer receives the final paths (junctions followed) of the copy, the cache and the
working folder that the guards checked; they are checked again just before launch, then after the session. One
session at a time: a second session requested from the window or the command line is refused until the first one
ends.

**Keep the console open until the end.** Closing it does not close the game, but then the session report is only made
by the next `jouer`, or by `bilan --rattraper` (see [Catching up a report](#catching-up-a-report-bilan---rattraper)),
and a warm-up done during that session is not remembered.

On the first session, the shader guard refuses: that is expected, read
[Shader warm-up](#shader-warm-up-long-first-start).

Tip: with `"profil_par_defaut": "JLVI-S"` in `jlvi.json`, the `--profil` option becomes optional (see the
[profile guide](docs/profiles.md#jlvi-settings-jlvijson)).

## Command line reference

```text
jlvi-launcher.exe [--config <file or folder>] <command> [options]
```

| Command | What it does |
|---|---|
| `configurer [--oui] [--remplacer]` | First run: surveys this PC, shows the recommended configuration with its reasons, then writes `jlvi.json` once you confirm (`--oui`: without asking). An existing `jlvi.json` is only replaced with `--remplacer`. See [step 0](#0-let-jlvi-configure-itself-for-your-pc). |
| `machine [--json]` | Read-only survey of this PC: processor, graphics cards, memory, displays, Windows, drives, game folder and packages found. As text, or JSON with `--json`. |
| `profils` | Lists the valid profiles of `<root>\profils\` (the default profile is marked), then the refused files with their reason. |
| `essai [--profil <name>] [--jouer-quand-meme] [--memoire-video-quand-meme] [--sans-echec]` | Dry run: every guard with its verdict, then everything that would be launched. Nothing is launched or written. |
| `jouer [--profil <name>] [--essai] [--jouer-quand-meme] [--memoire-video-quand-meme] [--sans-echec]` | First catches up the report of sessions left without one, then checks, takes a snapshot of the save copy, launches the session, follows it to the end, then writes its report and appends it to `parties.csv`. With `--essai`, it is a dry run (no catch-up either). |
| `bilan <log> [--json]` | Report of any session log, measured the same way as after `jouer`. `--json` prints it as JSON. |
| `bilan --rattraper` | Catch-up: report of every session left without one (console closed during play), appended once to `parties.csv`. Takes no log and no `--json`. See [Catching up a report](#catching-up-a-report-bilan---rattraper). |
| `diagnostic [--profil <name>]` | Read-only PC diagnostic. With a profile, it also reads the drives of its cache, copy and game, and the preferred GPU of its executable. |
| `importer-sauvegardes [--profil <name>]` | Verified copy of the profile's save source to its save copy, which must not exist yet. The source's save containers are checked first: one the layer could not open stops the import (exit code 3). Then says how many readable story saves the copy holds. See [step 4](#4-import-your-saves-as-a-copy). |
| `enregistrer-paquet [--profil <name>]` | Records the SHA-256 hash of every executable and DLL of the package, subfolders included, in `<root>\paquets-enregistres\<name>.json`. `jouer` requires it; do it again after each intended update of the package. See [step 2](#2-register-the-package). |
| `verifier-sommes <SHA256SUMS.txt>`, or `verifier-sommes <file> --sha256 <hash>` | Checks a download (layer package, JLVI release) by its SHA-256 hashes, read-only, without network and without reading the settings. With a list (`sha256sum` format `<hash>  <name>` or `<hash> *<name>`, or `SHA256 (<name>) = <hash>`; a `.sha256` file is read the same way), each file it names next to it is read in full: « Conforme » (matches), « Différent » (different: do not use it), absent (not checked: a note such as `larp.exe (inside both zips)` is not a failure), or refused (absolute path, `..`, drive, NTFS stream, link or junction: never read). With `--sha256`, a single file is compared with the hash you paste. Exit code 0 when every file present matches, 3 otherwise, 2 for a malformed hash, 1 when the list cannot be read. Idea taken from vodka's proposal #1347, without its signature: a list proves a file is intact, not who published it, so take it from the same releases page. |
| `preparer-shaders [--profil <name>]` | Says where the package's shaders stand. This game cannot be prepared outside play, so the command shows the recorded warm-up state of the package and the shader guard's verdict; when a warm-up is still needed, it gives the command that does it by playing. Nothing is launched or written. Exit code 0 when the shader guard lets the profile play, 3 otherwise. |
| `parametres lister\|schema\|lire <key>\|modifier <key> <value>\|defaut <key>\|exporter <file>\|importer <file> [--json]` | Reads and changes the launcher settings (`jlvi.json`) one field at a time: `lister` lists every field with its value and its marks (default, advanced, fixed), `schema` gives the full schema as JSON, `lire` one field's sheet (label, description, value, default, allowed values, effect), `modifier` changes it after validation, `defaut` puts back its default value. `exporter` writes `jlvi.json` and every valid profile into one JSON file (`--remplacer` to overwrite it); `importer` validates the whole file, then replaces `jlvi.json` (keeping this PC's root) and adds or replaces its profiles. |
| `profil lire <name> [<key>]\|modifier <name> <key> <value>\|defaut <name> <key>\|creer <name> --paquet <folder> --sauvegardes <folder>\|dupliquer <name> <new>\|renommer <name> <new>\|supprimer <name> [--json]` | Reads and changes a profile: every field and variable, or one field's sheet; a variable is changed by its key, such as `variables.LARP_FRAME_RATE`, and `nom` renames. `creer` makes a profile (options `--exe`, `--famille`, `--libelle`, `--sha256`, `--jeu`); `dupliquer` copies one, with its own save copy (to import); `renommer` moves neither the save copy nor the cache; `supprimer` sets the profile file aside, without touching its save copy or its cache. |
| `touches lister\|lire [--cle <key>]\|modifier --cle <key> --valeur <keys or value>\|defaut --cle <key> or --tout\|exporter [--fichier <file.ini>] [--remplacer]\|importer --fichier <file>\|adapter --disposition azerty or qwertz [--profil <name>]` | Keyboard and mouse bindings of the profile, kept in `<root>\touches\<name>.ini` and given to the layer by `LARP_MNK_BINDINGS`. See [Controls](#controls). Exit codes: 0 success, 1 read or write error, 2 bad command line or refused value, 3 refusal (administrator, protected folder, link or junction, invalid imported file); after a refusal nothing is written. |

Options:

- `--config <file or folder>`: the launcher settings to read: a `jlvi.json` file, or the folder that contains it.
  Allowed before or after the command; given twice, the last one wins. Default: `%LOCALAPPDATA%\JLVI\jlvi.json`
  (`donnees\jlvi.json` next to the executable in [portable mode](#portable-mode)). A
  missing file gives the default settings, with its folder as the root; nothing is written. Example:

  ```powershell
  .\jlvi-launcher.exe --config D:\JLVI essai --profil JLVI-S
  ```

- `--profil <name>`: the profile (case ignored). Optional when `jlvi.json` has a `profil_par_defaut`.
- `--jouer-quand-meme` (play anyway): bypasses **only** the shader refusal, and only when no other refusal remains.
  The report is then marked « shaders non prêts » (shaders not ready).
- `--memoire-video-quand-meme` (video memory anyway): bypasses **only** the video memory refusal (the profile aims
  for more than 85% of the card's video memory), and only when no other refusal remains. Any other refusal still
  blocks.
- `--sans-echec` (safe mode, an idea taken from larpcity #1879): for a session that crashes at start. The profile is
  launched with the most careful settings, **without being changed**: `LARP_FRAME_GENERATION=off`, `LARP_RT=off` (no
  ray tracing), `LARP_DISPLAY_MODE=windowed`, `LARP_NO_MODS=1`, `LARP_ULTRAWIDE=0`; the profile's third-party code,
  advanced or experimental variables (`LARP_EXP_…`) and variables unknown to the catalog are left out, and so are the
  machine settings of `jlvi.json`. The other variables (picture, controls, game) and all arguments are kept. The
  session log says so in its header, and its report is shown but not added to `parties.csv`: its frames per second
  do not compare with the profile's. `LARP_RT` is part of the layer's warm manifest identity, so the first safe start
  may prepare shaders for longer.
- `--langue <fr, en or auto>`: language of the texts, before or after the command. By default the `langue` field of
  `jlvi.json`, otherwise English; `auto` follows the Windows display language (French if it is neither French nor
  English).
- For `parametres` and `profil`: `--avance` (advanced) allows changing an advanced setting or setting a variable that
  JLVI does not know; `--json` writes the result as JSON (and a failure as JSON on the error output); a value that
  starts with `--` is given after `--`. Before each write, the old version is kept as a snapshot in
  `<root>\instantanes-reglages` (the 50 most recent of each file).
- `--aide` (also `-h`, `--help`, `/?`) prints the help; `--version` (also `version`, `-V`) prints the version.

Exit codes are listed in [Troubleshooting](#exit-codes-of-jlvi-launcherexe) (`parametres` and `profil` have their
own, listed there too).

## The window (`jlvi-lanceur.exe`)

`jlvi-lanceur.exe` is the same launcher in a window. Start it from the release folder, in a normal session (never as
administrator: it refuses, with exit code 3). It reads the default settings, `%LOCALAPPDATA%\JLVI\jlvi.json` (or
`donnees\jlvi.json` next to it in [portable mode](#portable-mode)), and the
profiles of that root; it has no `--config` option. Only one window is open at a time: starting it again brings the
open window to the front. Its texts follow the `langue` setting, English by default. When there is no `jlvi.json` yet,
it opens on the Machine page with the proposed configuration (see [step 0](#0-let-jlvi-configure-itself-for-your-pc)).

The pages are in a side bar; À propos is at its bottom. **Ctrl+1** to **Ctrl+9** open the first to ninth tab, in the side bar's order, and **Ctrl+0** the tenth (by key position, so they also work on AZERTY keyboards).

| Page | What it shows and does |
|---|---|
| **Jouer** (play) | Choice of the profile, the verdict and the summary of the twelve guards of the dry run, the **Jouer** button, then the list of guards and the profile's summary (package and hash, save copy, preset, shaders, render size). **Lancer en mode sans échec…** (launch in safe mode), after a confirmation, launches the same profile like `jouer --sans-echec`, without changing it. Under the shader refusal alone, **Jouer quand même…** (play anyway) asks for a confirmation first; the video memory refusal is only bypassed on the command line. The session runs in the background with the same steps as `jouer` (catch-up of missing reports included): the window is minimized during play and comes back at the end. The page reads the session state again at most every 5 seconds, without animation, follows the shader warm-up live and shows the last 5-second block of the session. **Arrêter le jeu…** (stop the game), after a confirmation, first asks the game to close, like its window's close button, then forces it after 15 seconds if it is still open; it only ever stops the game started by this window, and unsaved progress is lost. After the session: the exit diagnostic, the folder alerts and the report of the last session. |
| **Profils** (profiles) | The valid profiles of the root, and the refused files with their reason. The selected profile's sheet: package (read only, with the layer version read from the first line of its `BUILD.txt`), save copy, cache and launch, snapshots, and **Enregistrer le paquet** (register the package, after a confirmation). The preset section also shows the render size. Under the save copy, **Importer les sauvegardes…** (import the saves) does what `importer-sauvegardes` does, after a confirmation that names the source and the copy; **Chercher des sauvegardes sur ce PC** (find saves on this PC) lists, read only, the data folders of other launchers (larp, LarpCity, vodka, victory, MiniXS under `%LOCALAPPDATA%`, vodka's `%APPDATA%\app.skuza.vodka`, the `data` folder of each profile's game) that hold readable story saves, newest first, never a folder under the JLVI root nor one reached through a link or junction; **Prendre comme source** (use as the source) writes it in the profile's `source_des_sauvegardes` with the checks of the Paramètres page (idea taken from vodka 0.7.0's launcher). **Essai à blanc** (dry run) shows the twelve guards; **Jouer avec ce profil** (play with this profile) opens the Jouer page on it. Also the protected folders. **Nouveau profil…** (new profile) copies an existing profile or an example of the repository under a new checked name, with its own save copy (`{racine}\donnees\{nom}`). **Importer un profil…** (import a profile) first shows the executable it would launch and its hash, with the warning about [profiles from someone else](#1-write-a-profile); it is saved only after a confirmation, and never over an existing profile. **Importer mes sauvegardes d'un autre lanceur…** (import saves from another launcher) opens a three-step assistant: the saves found on this PC (launcher, folder, last save, number of files) or a folder chosen by hand, then the profile that receives them (a profile without a save copy, or a new one), then a confirmation and the verified copy. When at least one source is found and no profile has a save copy yet, the page offers it at the top. See [Coming from another launcher](docs/profiles.md#coming-from-another-launcher). |
| **Shaders** | Where the shader warm-up stands, from the latest session log, read even while the game writes it, read again every 5 seconds while the page is shown and the window visible. **Préparer les shaders** (prepare the shaders) gives the same answer as `preparer-shaders` for the chosen profile. **Supprimer le cache** (delete the cache) empties the shader cache declared by a profile, after a confirmation that shows its final path, size and file count: never automatically, never by file date, and never a link or junction, the game, package or save folders, the JLVI root, a system folder or a drive root. The cache folder itself stays, empty. |
| **Bilans** (reports) | Every session of `parties.csv`, newest first, and the detailed report of a chosen session, made again from its log. The **comparison of two profiles** (optionally for one preset) averages their real frames per second and their 30 fps hold; sessions with shaders not ready are set aside, and with fewer than two sessions on a side, it says there are too few to conclude. |
| **Journal** (log) | The latest lines of `jlvi.log`, newest first, filtered by kind: everything, errors and warnings, refusals, copies, launches. **Suivre en direct** (follow live) shows the current (or latest) session log, read again at most every 5 seconds while the page is shown. **Copier une version assainie** (copy a cleaned version) writes a copy of a session log to `<root>\journaux\partage`, with your Windows profile folder, user name and PC name replaced: you attach it yourself, nothing is sent. |
| **Diagnostic** | What JLVI reads from the PC, like the `diagnostic` command (page files of all drives added up), then the render size of each profile, or TAAU. **Relire les valeurs** reads them again. |
| **Dépendances** (dependencies) | For the chosen profile, the components the layer loads next to the package's executable: Agility SDK (`D3D12Core.dll`), DLSS, DLSS Ray Reconstruction, Streamline, FSR, XeSS and SDL3. Each file's SHA-256 hash is compared with the one the JLVI layer pins in its `scripts\get-runtimes.ps1`: present and matching, other version, incomplete or missing, what the component is for, and whether the profile uses it. For what is missing, the page shows the command of the package's own `get-runtimes.ps1` with only the missing components, to copy and run yourself in a normal PowerShell: that script downloads from the publishers and writes into the package folder, so register the package again afterwards. JLVI itself downloads nothing, runs nothing and writes nothing there. |
| **Machine** | The read-only survey of this PC, like `machine`, and the recommended configuration with the reason for each setting, like `configurer`. **Enregistrer cette configuration** writes exactly the proposal shown; replacing an existing `jlvi.json` asks for a confirmation. Once it is saved, if saves from another launcher are found and no profile has a save copy yet, the page offers the assistant **Importer mes sauvegardes d'un autre lanceur…**. |
| **Mods** (launcher 0.4.0) | The `.dll` and `.asi` files you put yourself in the profile's mods folder (`<root>\mods\<profile>`, one subfolder per mod), each turned on one by one after a warning (third-party code, never online, at your own risk). Mod support is on by default with zero mods: the folder is created empty, and nothing is loaded until a file is turned on. The list goes to the layer through `LARP_SCRIPT_HOOKS`, only for a layer that reads it; `LARP_NO_MODS=1` stays set. JLVI downloads, copies and runs nothing. The Machine page also suggests a graphics quality (Low to Ultra) from the video memory and RAM, the Diagnostic page has the diagnostic mode, the cache checks (drive type, Defender exclusion: read only) and **Préparer un rapport** (a local zip of sanitized logs, nothing is sent), and the Controls page the Classic and Standard schemes: see [CHANGELOG.md](CHANGELOG.md). |
| **Paramètres** (settings) | Every setting of `jlvi.json` and of the chosen profile, built from the launcher's schema, in three sections: launcher settings, chosen profile, variables. Each field shows its label, description, value, allowed values, default value and the effect of a change; **Enregistrer** (save) and **Valeur par défaut** (default value) go through the same checks as `parametres` and `profil`, and a refusal is shown under the field. The advanced mode shows the advanced fields, with a warning. Profiles can be created, duplicated, renamed and deleted (with a confirmation), and the whole configuration exported to or imported from a `.json` file whose path you type. At the bottom, the **Updates** section: see [Updates](#updates). |
| **Controls** (Touches) | The keyboard and mouse bindings of the chosen profile, group by group (on foot, vehicle, aircraft, camera, menus, mouse and sensitivity): each action's keys as chips, **Change** waits for a key or a mouse button, plus add, remove and package value; mouse settings with a slider; conflicts as warnings; export, import and **Reset all to the package…** (after a confirmation); the keyboard layout and its adaptation. See [Controls](#controls). |
| **À propos** (about) | Version, build identifier, where the settings and data are (and portable mode), license and credits, built into the executable. A published release has an **Ouvrir la page des versions** (open the releases page) button that opens its public repository's releases page in your browser, and nothing else (checking for, downloading and installing an update from JLVI is in Paramètres: see [Updates](#updates)); compare the hash of what you download with `SHA256SUMS.txt`. **Vérifier un téléchargement** (check a download) does it for you, like `verifier-sommes`: type the full path of `SHA256SUMS.txt` (each file it names is read again), or of a single file and paste its announced hash; the result shows each file and the verdict. It runs outside the window's thread, reads only the files named, and writes nothing. The **Join our Discord** button, here and at the bottom of the side bar, opens the project's Discord invitation (`https://discord.gg/W9fQn59dgT`, fixed in the executable) the same way as the releases page: these two addresses are the only ones JLVI opens. |

Shaders, Bilans, Journal, Diagnostic and À propos only read, except the buttons named above. The page itself never
gives a program to launch: Jouer and Profils only send a profile name (looked up among the root's profiles, like
`--profil`) and the "play anyway" choice; the other pages send profile or log names, setting values, and for export
and import the path of a `.json` file, each checked by the launcher before any write. As on the command line, closing
JLVI does not close the game; while JLVI is still working for a session (checks, safety copy of your saves, report),
closing the window asks for a confirmation first. The window keeps its WebView data in `%LOCALAPPDATA%\JLVI\webview`
(`donnees\webview` in portable mode).
The page itself allows no remote origin and makes no request; the only network code is the update check, done by the
launcher in Rust (see [Updates](#updates)).

## Updates

Until launcher 0.2.0, JLVI had no network code at all. Since 0.3.0, at the user's request, the window can check for,
download and install a new release from the project's public GitHub repository (`github.com/Alekesiii/JLVI`). This is
JLVI's only network access, and it is deliberately narrow. Everything is in the **Updates** section at the bottom of
the **Paramètres** (settings) page; when a newer release is found, a discreet **Update available** badge appears
above the Discord button of the side bar.

1. **Check.** One HTTPS GET request to the GitHub releases API for that repository, exactly
   (`/repos/Alekesiii/JLVI/releases/latest`): when the window opens, if **Check for updates at startup** is on (it is
   by default; turn it off in that section), and each time you click **Check for updates**. With the setting off, no
   request is made at startup. The setting lives in `<root>\mises-a-jour\reglage.json`; an unreadable file counts as
   off. The answer is compared (SemVer) with this launcher's version, read from the name of the release's setup
   program (`JLVI-launcher-<x.y.z>-windows-x64-setup.exe`), and with the layer version of each JLVI profile, read from
   the first line of its package's `BUILD.txt`. The release title and notes are shown as plain text: nothing in them
   is interpreted as HTML. A draft or a pre-release is refused.
2. **Download and verify**, only after you click: `SHA256SUMS.txt`, then the release zip
   (`JLVI-<version>-windows-x64.zip`), go to `<root>\mises-a-jour\<version>\` (`%LOCALAPPDATA%\JLVI\mises-a-jour\...`),
   with a progress bar and a **Cancel** button. Sizes are capped (512 MB for the zip, 64 KB for the list, 1 MB for
   the API answer) and must equal what the API announces. The zip's SHA-256 hash must match its line of
   `SHA256SUMS.txt` and, when the API gives it, the `digest` GitHub computes itself; any difference refuses the zip and
   deletes it. A zip already there and still matching is reused.
   **Limit of this check:** `SHA256SUMS.txt` and the zip come from the same releases page. The hash proves the zip is
   intact and is the one the page lists; it does not prove who published it. Someone who took over the GitHub account
   could replace both. (The programs are not code-signed yet.)
3. **Install**, after a confirmation that shows the folder: the verified zip is unzipped into a **new folder next to
   the current installation** (`JLVI-<version>` next to the folder that holds `launcher\` when the launcher runs from
   an unzipped release, else next to the package of the first JLVI profile, else `<root>\versions\`), never over an
   existing folder (`-2`, `-3`... are added), never inside the game, saves, package or other launchers' folders (same
   guards as the rest of JLVI). The zip is read by the launcher itself: plain zip only, names checked (no `..`, no
   absolute path, no drive or NTFS stream, no reserved Windows name, no duplicate), sizes bounded, CRC checked; a
   failure removes the partial folder. Nothing from the download is run. Your profiles, save copies, caches and logs
   stay in the JLVI root: nothing is lost, and the old version is untouched.
4. **Point a profile at the new package** (JLVI profiles only, after a confirmation): the profile's `paquet.dossier`
   becomes the new folder, `sha256_debut` and `sha256` are read from the new executable, then the package is
   registered again, as **Enregistrer le paquet** would. The cache and the save copy of the profile do not change. You
   can switch back in Paramètres.
5. **Open the new launcher**, after a confirmation (refused during a session): its `launcher\jlvi-lanceur.exe` is
   first checked against `launcher\empreintes-sha256.txt` of the verified zip; then this window closes, gives up the
   single-window lock and starts the new launcher, with no argument and no elevation. You can also start it yourself
   later. Tauri cannot replace a running executable in place, so the new launcher always lives in its new folder; your
   shortcuts still point to the old one until you change them.

Network rules, checked by `outils\verifier-securite.ps1` and by the tests: the only addresses allowed, checked before
each request and after each redirect, are `https://api.github.com/repos/Alekesiii/JLVI/releases/latest`,
`https://github.com/Alekesiii/JLVI/releases/download/<tag>/<file>` and GitHub's file hosts it redirects to
(`release-assets.githubusercontent.com`, `objects.githubusercontent.com`, path `/github-production-release-asset/...`).
HTTPS only (TLS 1.2 or 1.3, certificate checked by Windows), no automatic redirect, no cookie, no authentication, the
system proxy. The requests are made by Windows' own HTTPS stack (WinHTTP, through the `windows-sys` crate already
used): no network crate was added, and the build stays offline. In the whole repository, only
`jlvi-ui\src\mises_a_jour.rs`, the files of `jlvi-ui\src\mises_a_jour\` and one line of `jlvi-ui\Cargo.toml` may cite
WinHTTP or the GitHub releases API. The page itself still has no network access (CSP), Tauri has no HTTP or updater
plugin and no new permission besides the launcher's own commands, and `jlvi-launcher.exe` (the command line) has no
network code. JLVI sends no statistics and no reports.

## Shader warm-up (long first start)

The layer translates the console's graphics programs and creates **pipelines** for your graphics card. It keeps them
in the profile's cache (`LARP_CACHE_DIR`). With an empty cache, the session starts with a long compilation: the
layer shows a compilation banner, the picture stutters and the CPU runs flat out. The launcher's texts estimate 15 to
45 minutes; that is an order of magnitude, not a measurement on your PC.

With this dump, shaders cannot be prepared outside the game: its archives are RPF files, with no program container
that the layer can read without playing. **The cache fills up while you play**, and JLVI guides that warm-up.

On the first run:

1. `jouer` refuses: « Shaders non prêts : 0 pipelines sur 50 000. » (shaders not ready). The shader guard counts the
   pipelines in the cache and compares them with the profile's threshold (`pipelines_minimum`, 50,000 by default).
   When this is the only refusal, JLVI says so and suggests the next command.
2. Run a **warm-up session**:

   ```powershell
   .\jlvi-launcher.exe jouer --profil JLVI-S --jouer-quand-meme
   ```

   At start, the layer queues the pipelines of earlier sessions and makes them again. The console follows this live:
   « Préparation des shaders : N restants sur M… » (N left out of M), at most one line every 5 seconds of log, then
   « Shaders prêts » (shaders ready) as soon as the whole queue is made. Play normally, moving around the world,
   until the compilation banner is gone, then quit the game properly.
3. At the end, JLVI gives the warm-up verdict of the start: warm, cold, or not judged yet. If the session left the
   package **warm** (warm start, or the whole queue made during the session), JLVI **remembers it**: it records the
   package in `shaders-chauds.json` under its root, keyed by the SHA-256 hash of the package executable, with the
   NVIDIA driver version read before the session. If the queue was not finished, nothing is recorded: play again
   until it is.
4. The report of a warm-up session is marked « shaders non prêts »: it includes compilation and does not compare with
   others.
5. From then on, the shader guard lets this package play, as long as neither its executable nor the NVIDIA driver
   changes. The dry run shows it: « shaders chauds : paquet mémorisé chaud pour le pilote … » (warm shaders: package
   recorded warm for driver …).

To see where a profile stands without launching anything:

```powershell
.\jlvi-launcher.exe preparer-shaders --profil JLVI-S
```

It explains why the game cannot be prepared outside play, shows the recorded warm-up state of the package (warm for
which driver, no memory, memory for another driver or another executable) and the shader guard's verdict. Exit code
0 means there is nothing to prepare; 3 means a warm-up session is still needed, and the command to run is printed.

Good to know:

- **The memory belongs to one executable and one driver.** A new package version (new hash) or a new NVIDIA driver
  makes it obsolete: the guard says so and goes back to counting pipelines. The memory needs the NVIDIA driver
  version; when it cannot be read, nothing is recorded and the pipeline count decides.
- **New driver, new card.** larp layers keep their pipelines in one folder per card and per driver: after a driver
  update, the guard refuses again (« nouveau pilote détecté », new driver detected) and a new warm-up is needed. The
  old folder stays in place. A pipeline folder started for another card (for example the integrated GPU chosen
  instead of the NVIDIA card) is never covered by the memory. vodka and JLVI layers keep everything in a single
  `blobs` folder, but the first start after a driver update is still longer: the driver rebuilds its own cache.
- **On a laptop with two GPUs**, check that the game runs on the fast card and not on the integrated one
  (`diagnostic` shows the executable's preferred GPU).
- **JLVI never deletes a shader cache on its own.** Do not delete a cache based on file dates either: old pipelines
  are still in use.
- **The check can be turned off** for a profile with `"pipelines_minimum": 0`, at the cost of skewed reports while
  the cache is not warm.
- **In the session log**, the layer announces the queue at start (`earlier runs are queued listed=N`), then reports
  every 5 seconds how many pipelines are still being made (`(N being made)`). This is what JLVI reads for the live
  follow-up and the verdict.

## End-of-session report

At the end of each session started by `jouer`, JLVI reads the session log, prints its report and appends a line to
`parties.csv`. You can also report on any log:

```powershell
.\jlvi-launcher.exe bilan "$env:LOCALAPPDATA\JLVI\journaux\JLVI-S-20261211-210405.log"
.\jlvi-launcher.exe bilan <log> --json
```

How it measures:

- Measurement starts **30 s after entering the world** (the first frames-per-second line with 500 or more objects
  drawn). At least 40 s in the world are needed, otherwise the report says there is nothing to measure.
- It works **in blocks of about 5 s**, from the layer's pacing lines. Menu or pause blocks (fewer than 300 objects
  per frame) are set aside and counted separately.

What it gives:

| Line | Meaning |
|---|---|
| Real frames per second | Frames rendered by the game in the kept blocks, divided by their seconds. Frames inserted by frame generation are not included. With the block median and the slowest block. |
| 30 fps hold | Share of blocks at 29.5 fps or more, and longest drop below that, in seconds. |
| Stutters | Blocks containing a frame of 100 ms or more, and the worst frame. |
| Objects drawn per frame | Average: a hint of the scene's load. |
| Display | Game window size, DLSS render size, Alt+Enter toggles. JLVI warns when the window is smaller than the output. |
| End of session | Always the last line, even without a measurement: if the log names a lost graphics card (`0x887A0004` to `0x887A0007`, `DEVICE_REMOVED`, `DEVICE_HUNG`, `DEVICE_RESET`), the code, the number of lines and the UTC time of the first one; otherwise "no loss". In JSON (`--json`), the `card_lost` field. |

`parties.csv` (in `journaux\`) keeps one line per measured session, in machine format (decimal point), with the
profile, the package executable's hash, the preset and the shader state at launch.

To compare two profiles fairly: same PC state (plugged in, same programs open), warm shaders, same settings, several
sessions on each side. A single session is not enough to conclude.

### Catching up a report (`bilan --rattraper`)

Closing the console during a session does not close the game, but then neither the end of the session, nor its
report, nor its line in `parties.csv` is made. Such a session is **caught up** at the start of the next `jouer` (not
of a dry run, which writes nothing), or right away with:

```powershell
.\jlvi-launcher.exe bilan --rattraper
```

Use it after closing a console by mistake during a session, or before comparing profiles, so that `parties.csv` holds
every session. It takes no log and no `--json`; `--config` chooses the settings, hence the root whose `journaux\`
folder is read.

For each session log of `journaux\` that starts with JLVI's header and has no end mark:

- if the game is still writing in it, the session is left for later: « Le jeu écrit encore dans … » (the game is
  still writing in it; its report will be caught up once the session is over);
- otherwise JLVI reads the profile, the package executable's hash, the preset and "shaders ready" from the log header
  (the profile, if missing there, from `jlvi.log`; the preset and the shader state stay empty when the header does not
  have them, they are never guessed). It prints « Partie du … sans bilan (…) : bilan fait maintenant. » (session
  without a report: report made now) and the report, appends the line to `parties.csv` once, closes the log (end mark
  with an unknown exit code), and notes the catch-up in `jlvi.log`;
- a log whose profile (header, then `jlvi.log`) or hash cannot be found is skipped with a message (« Journal …
  ignoré »): nothing is added to `parties.csv` and the log is not changed; `bilan <log>` can still report on it;
- if the log cannot be read, or `parties.csv` cannot be written, the message says so and the log stays open: the next
  catch-up takes it again.

The command ends with « Parties sans bilan rattrapées : N. » (sessions caught up: N), or « Aucune partie sans bilan à
rattraper dans … » (no session to catch up). Exit code 0, even when a session is still running; 1 when a log was
skipped or could not be caught up, or when the logs folder cannot be read.

**A session never gets two lines in `parties.csv`.** The normal end of a session and every catch-up append under the
same lock, the file `parties.csv.verrou` next to `parties.csv`, and only if the `log` column does not hold that log
yet. This stays true when two consoles catch up at the same time, or when a catch-up stopped between the append and
the closing of the log: the next one finds the line, adds nothing and closes the log (« … a déjà sa ligne dans
parties.csv », already has its line). The lock file stays in place: only its exclusive opening counts, and Windows
releases it when the process ends, even after a crash. A launcher waits at most 10 seconds for another one to
release it; after that, it is a write error (code 1) and the log will be caught up later.

## Controls

The **Controls** page of the window (**Touches** in French), and `jlvi-launcher.exe touches …`, change the layer's keyboard and
mouse bindings, profile by profile: every action of the layer's `bindings.ini` (the pad buttons A, B, X, Y, LB, RB,
LT, RT, LS, RS, the D-pad, Menu and View, both sticks, and named actions such as Headlights, QuickThrow, Dive,
Handbrake or Focus) and its mouse settings (sensitivities, invert Y, sprint mode, on-screen button prompts…).

- **Where they are kept.** Never in the package folder or the game folder. The first change copies the bindings the
  layer would read without JLVI (the package's `bindings.ini`, otherwise the layer's defaults) to
  `<root>\touches\<PROFILE>.ini`, and only this file changes after that: atomic writes, the previous version kept in
  `touches\instantanes` (at most one per minute, never deleted). From then on, each launch sets `LARP_MNK_BINDINGS`
  to the final path of this file; the variable is held by JLVI, and a value set by the profile is replaced. Without
  this file nothing changes: the layer finds its `bindings.ini` by itself, as before. Renaming a profile renames its
  file; deleting a profile sets its file aside in `touches\instantanes`.
- **Changing a key.** Each action shows its keys as chips, with **Change** (waits for a key or a mouse button; Esc
  cancels), **Add a key**, **Remove** and **Package value**. The name recorded is the one the layer will read: a Windows virtual key, so for a letter, the letter printed
  on the key in your keyboard layout. Settings use a slider, a switch or a list. Adding or removing a key starts from
  the file as it is on disk (the F10 menu may have rewritten it), and the page reads the file again when the window
  comes back to the front.
- **When it applies.** Depending on its version, the layer reads the file when the game starts, or also while it runs
  (vodka 0.6.2 and later): a change made in JLVI during a session applies at the latest to the next session. In game,
  the layer's own F10 menu (Controls) applies changes at once and writes them to the same file.
- **Scope zoom.** **Mouse wheel zooms the scope** (`ScrollScopeZoom`, also `LARP_SCROLL_SCOPE_ZOOM`) makes the wheel
  zoom a sniper scope instead of switching weapons. Off by default.
- **Checks.** Each value is checked before anything is written: an unknown key name, two keys for an action that
  takes one, or a value out of range is refused, because the layer would reject the whole file and turn keyboard and
  mouse off. An imported file is checked as a whole and refused, with nothing written, if the layer could not read it.
  Conflicts (one key on two actions that act at the same time, or a key the layer keeps for itself, such as F10) are
  shown as warnings.
- **AZERTY and QWERTZ keyboards.** The package's bindings are meant for QWERTY (W, A, S, D to move). Two ways, never
  both at once:
  - **Letter reading** (`KeyboardLayout` in the file, or `LARP_KEYBOARD_LAYOUT` in the profile, which wins), for a layer
    that has it (JLVI layer with the MiniXS game features): *automatic* reads the letter printed on the key (the
    layer's default); *by position* reads each letter at its place on a QWERTY keyboard, whatever the Windows layout,
    so W, A, S, D stay under the same fingers (advised for AZERTY); *AZERTY* and *QWERTZ* do the same without asking
    Windows.
  - **Adapt the letters** (automatic reading only) swaps A and Q, W and Z (AZERTY) or Y and Z (QWERTZ) in every action,
    once: a comment line marks the file, a second press changes nothing, and **Put back the QWERTY letters** undoes
    it. The button is greyed out while the layer reads by position. Switching the reading to a position mode (on this
    page, in Settings, or in game through F10) first puts back the letters the button swapped, in the same write;
    before each session JLVI checks it again, so letters are never swapped twice.

```powershell
jlvi-launcher.exe touches lister --profil G7
jlvi-launcher.exe touches modifier --profil G7 --cle Headlights --valeur J
jlvi-launcher.exe touches modifier --profil G7 --cle A --valeur "Shift, Mouse5"
jlvi-launcher.exe touches defaut --profil G7 --cle Headlights          # or --tout for everything
jlvi-launcher.exe touches exporter --profil G7 --fichier C:\Jeux\my-controls.ini
jlvi-launcher.exe touches importer --profil G7 --fichier C:\Jeux\my-controls.ini
jlvi-launcher.exe touches adapter --profil G7 --disposition azerty
jlvi-launcher.exe touches adapter --profil G7 --disposition qwerty       # puts the swapped letters back
jlvi-launcher.exe touches modifier --profil G7 --cle KeyboardLayout --valeur physical
```

## Layer features set by JLVI

For a layer that reads them (the JLVI layer with the game features of MiniXS v2.1.2), JLVI sets a few variables
itself. It looks for their names in the layer's exe, read only, before each launch: a variable a layer does not read
would change the identity of its warm pipeline manifest for nothing (a heavy start), so older packages get none of
them. The dry run shows them as JLVI additions.

- **Field of view.** `LARP_FOV_THIRD_ON_FOOT`, `LARP_FOV_THIRD_VEHICLE`, `LARP_FOV_FIRST_ON_FOOT` and
  `LARP_FOV_FIRST_VEHICLE` (Settings page): horizontal degrees at 16:9, 80 to 120 in steps of 5; not set, the game's
  own view. When none is set, JLVI passes `LARP_FOV=0`: the hook is not placed and the game is left unchanged.
- **F10 sync.** JLVI sets `LARP_LAUNCHER_SYNC=1` (a profile can set 0 to turn it off) and `LARP_F10_SYNC_PATH` to
  `<root>\f10-sync\<PROFILE>.json` (a profile value is replaced). In game, F10 can then change what a profile variable
  sets, and writes each change to that file: `{"version": 1, "updated_unix_ms": …, "changes": {settings.ini key: value},
  "env": {VARIABLE: value, or "" to remove it}}`. When the session ends (or before the next one, if JLVI did not see the
  end), JLVI reads the file, shows the changes, carries the `env` variables over into the profile with a snapshot of
  the previous version and the same refusals as the Settings page outside advanced mode (unknown, advanced, held by
  JLVI, third-party code, paths, or a value of the wrong type: that variable alone is left out), then sets the file
  aside in `<root>\f10-sync\lus` (the 50 latest per profile are kept). A file that is not this format, too large or
  of another version changes nothing and is set aside too. Nothing is written in the game folder or a package.
- **Pad cursor.** `LARP_HIDE_PAD_CURSOR=1` (vodka's name) hides the mouse cursor while a controller is used; JLVI also
  sets the old MiniXS name, `LARP_GAMEPAD_HIDE_CURSOR`, for a layer that only reads that one.
- **F12 captures.** `LARP_SCREENSHOT_DIR`: the Settings page suggests `{racine}\captures\{nom}`, under JLVI's root;
  a folder in the game, a package or saves is refused.

## Guards

Before each session and each dry run, JLVI runs twelve checks, in this order. Each one returns **OK**,
**Avertissement** (warning: reported, the session may start) or **Refus** (refusal: nothing is launched).

| # | Guard | Refused when… | What to do |
|---|---|---|---|
| 1 | Not administrator | JLVI runs as administrator, or elevation cannot be read. | Close the console and reopen it normally. |
| 2 | No game running | A process whose name starts with `larp`, `vodka`, `jlvi`, `MiniXS` or `victory` is already running (the launcher excepted), or the process list cannot be read. | Close the other session or launcher. Two sessions never share a copy or a cache. |
| 3 | No measurement series | The flag file of a measurement series exists (`drapeau_banc` in `jlvi.json`), or its presence cannot be read. JLVI only reads it. | Wait for the series to end. Without that file, the guard passes. |
| 4 | A copy, not the real saves | The game folder is unknown (no `jeu` field and no readable `game-dir.txt`), the copy does not exist, or its final path (junctions followed) leads to a protected folder: your real saves, the copy's source, the game or package folder, or another launcher's default folder. | Import the copy (`importer-sauvegardes`), or fix `donnees`. |
| 5 | Data and cache owned by JLVI | The profile is not isolated: cache or working folder inside the game folder or a protected folder, overlapping cache and copy, network path… | Put `donnees` and `cache` under the JLVI root, one folder per profile. |
| 6 | Package executable matches | The executable is missing, unreadable, or its SHA-256 differs from `sha256`. Without `sha256`, only 16 characters are compared (`sha256_debut`): warning, and `jouer` refuses. | If the executable changed on purpose (new version), update the hash in the profile, then register the package again. Otherwise, do not play with it. |
| 7 | No unknown DLL | A DLL next to the executable is not in `dll_attendues`. Without that list: `winmm.dll`, `version.dll`, `dxgi.dll` or `hid.dll` (other DLLs give a warning). Also a warning when the executable asks for its own D3D12 runtime (`D3D12SDKVersion` export) and `D3D12Core.dll` is missing where it says (`bin\D3D12\` for larp): the game may then stop at startup (0x887E0003). | Remove the DLL, or add it to `dll_attendues` if you know where it comes from. For `D3D12Core.dll`, put back the package's whole `D3D12` folder. |
| 8 | Package executables and DLLs match | The package was never registered, its record cannot be read, an executable or DLL (subfolders included) was changed, added or removed since, or the package contains a link or a junction. | If the package update is intended: `enregistrer-paquet`. Otherwise, put the original files back. |
| 9 | Shaders ready | The cache cannot be read; or the package is not recorded warm for the current NVIDIA driver and the cache holds fewer pipelines than `pipelines_minimum`. | See [Shader warm-up](#shader-warm-up-long-first-start). |
| 10 | Free space | Never refused. Warning below `place_libre_minimum_go` (5 GB by default) on the cache drive, or if free space cannot be read. | Free some space. |
| 11 | Video memory | The video memory the profile aims for is above 85% of the fast card's (the Frame Pacing Lab pack's rule): `--card-budget` or `LARP_CARD_TARGET_MB` if there is one, otherwise the console preset (Series X: 14,500 MB; Series S: 6,200 MB, minus what `--stream-budget` takes off 3977). Unreadable video memory: a warning only. | On an 8 GB card: `--console series-s --stream-budget 3977`, with no higher target. Or bypass this refusal with `--memoire-video-quand-meme`, if you accept a session at a few frames per second. |

| 12 | Game archives | The game folder is unknown, or one of its essential archives is missing, empty or unreadable: `appdata0.rpf` next to the title executable, and `data\ttdb\graphics\ttdb_graphics.ttpf`. An `appdata0.rpf` found in a subfolder is named: the title executable is then not next to its archives. Without them, the game stops on one of its own checks (0x80000003) without any message (larp-amd #1029). JLVI only reads the game folder (`metadata`, folder listing). | Put `game_scarlett_master.exe` in the same folder as the `.rpf` archives, or copy the game again. |

**"Play anyway".** Two refusals can be bypassed, each with its own option, and only when no other refusal remains:
the shader refusal with `--jouer-quand-meme` (the session report is then marked « shaders non prêts »), and the video
memory refusal with `--memoire-video-quand-meme`. All other refusals block.

Other refusals can happen after the guards, still before launch: a third-party code variable without
`"code_tiers": true` (see [Security](#security)), a profile without `sha256`, a session already running in JLVI, an
unfinished copy (a `.partiel` folder next to it), a copy made for another package family, an unmarked copy that does
not have the shape of a copy of this game's saves, or a junction of the copy, the cache or the working folder that
leads elsewhere since the guards.

## Troubleshooting

### Exit codes of `jlvi-launcher.exe`

| Code | Meaning | What to do |
|---|---|---|
| 0 | Success. For `jouer`: session ended with code 0, game and package folders untouched. For `preparer-shaders`: nothing to prepare. For `verifier-sommes`: every file present matches. For `parametres` and `profil`: done, or nothing to change. | — |
| 1 | Error: unreadable file or file that cannot be written, launch impossible, unreadable log, report impossible; for `bilan --rattraper`, a log skipped or not caught up. | Read the message: it gives the path and the reason. |
| 2 | Wrong command line: unknown command or option, missing value, no profile chosen, unknown profile; for `parametres` and `profil`, unknown setting or profile. | `.\jlvi-launcher.exe --aide`, then `profils` for exact names. |
| 3 | Refusal: JLVI run as administrator or elevation unreadable (for any command, before any read or write), a guard, an invalid profile, an unfinished copy or one of another family, an unmarked copy without the shape of a copy of this game, a copy already present. For `preparer-shaders`: the shaders cannot be prepared outside play and the package is not (or no longer) recorded warm. For `configurer`: `jlvi.json` already present without `--remplacer`, or the write not confirmed. For `parametres` and `profil`: value or operation refused (limits, path to the game or the real saves, unknown variable, invalid import), nothing was written. For `importer-sauvegardes`: also a save container of the source the layer could not open. For `verifier-sommes`: a file differs, a file present could not be checked, or nothing could be checked. **Nothing was launched or copied.** | Read the refusal and its explanation; `essai` shows every guard. |
| 4 | Session ended with a game exit code other than 0. The diagnostic is printed. | See [The game stopped](#the-game-stopped). |
| 5 | The game folder or the package folder changed during the session, or the copy, the cache or the working folder no longer leads to the folder given to the game (a junction changed), whatever the game's exit code. | See [Changed folders](#changed-folders-code-5). |

### Common refusals

- **« JLVI refuse de tourner en administrateur »** (refuses to run as administrator): the console was opened as
  administrator. Reopen it normally.
- **« le paquet de … n'est pas enregistré »** (package not registered): run `enregistrer-paquet --profil <name>`
  once.
- **« des exe ou des DLL du paquet … ont changé depuis son enregistrement »** (package executables or DLLs changed
  since it was registered): if you updated the package on purpose, register it again; otherwise put the original
  files back (the files involved are named).
- **« le profil … n'a pas l'empreinte complète de l'exe »** (no full executable hash): add the `sha256` field
  (64 characters) to the profile.
- **« une partie est déjà en cours dans JLVI »** (a session is already running in JLVI): wait for the end of the
  session started from the window or another console.
- **« le dossier de données … n'existe pas »** (data folder does not exist): the copy has not been made yet. Run
  `importer-sauvegardes`.
- **« la copie … est inachevée (dossier .partiel) »** (unfinished copy): an import was interrupted. Look at the
  `.partiel` folder, delete it yourself, then import again: JLVI does not delete it for you.
- **« la copie … a été faite pour la famille … »** (copy made for another family): each package family has its own
  copy. Create another profile, with its own `donnees`, for the other family.
- **« la copie … n'a pas de marque de famille, et elle n'a pas la forme d'une copie des sauvegardes de ce jeu »**
  (unmarked copy without the expected shape): the profile's `donnees` folder is not a copy of these saves (no
  `7952987A` folder, or a link or junction). Check the profile path, or import a new copy.
- **« Profil inconnu »** (unknown profile) or **refused profile**: run `profils`. The file name must match the `nom`
  field, and any unknown field is refused (so that a typo does not go unnoticed).
- **« Shaders non prêts »** (shaders not ready): see [Shader warm-up](#shader-warm-up-long-first-start).
- **« Chauffe mémorisée pour le pilote …, mais le pilote est maintenant … »** (warm-up recorded for another driver)
  or **« … pour un autre exe »** (for another executable): the memory is obsolete. Do a new warm-up session.

### The game stopped

After the session, JLVI explains the game's exit code, and shows the end of the copy's `crashes.log` when it exists:

- **0xC0000005**, memory access violation: if it happens again at the same spot, note the moment and keep the log.
  When the crash report names the module, the address and an advice follow, as in vodka 0.6.3 and 0.7.0: AMD's
  shader compiler (`amdxc64.dll`: update the Radeon driver, try Series S), the NVIDIA driver or frame generation
  (`nvwgf2umx.dll`, `sl.interposer.dll`, MFG-Unlocker: turn off frame generation, update the driver), the game's
  30-second watchdog, or the game's own code (page file managed by Windows, `.rpf` archives copied again).
- **0x887A0005**, the graphics card was "removed" (the driver was reset). A frequent cause on NVIDIA is a shader heap
  that is too small. JLVI gives you the command to run **yourself** in an administrator console, then to close; it
  never runs it.
- **0x887E0003** (`D3D12_ERROR_INVALID_REDIST`): Windows refused the D3D12 runtime the package executable asks for,
  most likely because `D3D12Core.dll` is missing from the `D3D12` folder next to the executable (`bin\D3D12\` for
  larp), or is not the expected version. Put the whole package back, not only the executable. The DLL guard already
  warns about it before the session. D3D12's message alone (`The D3D12 SDK version configuration of the host exe is
  invalid`), which the layer sometimes writes without the code, counts too (vodka 0.7.0).
- **Code 1 at startup, unknown game version** (vodka 0.7.0): the layer's last line says it has no table for this
  build of the game executable (`no table of the pieces' functions for this build`). Choose, in the profile (`jeu`
  field), a game folder whose `game_scarlett_master.exe` the package supports, or get the package version made for
  your executable.
- **0xC0000409 after an unresolved import** (vodka proposal #1327): the layer stopped right after the game called a
  function it does not provide yet (`larp: unimplemented import DLL!function called`). JLVI names `DLL!function`:
  nothing to change on your PC; give this name to the package's authors, or try a newer package.
- **0x887A0006** (device hung) is explained like 0x887A0005. **0x887A0007** (`DXGI_ERROR_DEVICE_RESET`): according
  to Windows, another application most often sent invalid commands to the card; close overlays and capture software,
  update the driver. These graphics card codes keep their meaning even after a Rust panic, whose message is added.
- **Error 1455** (`ERROR_COMMITMENT_LIMIT`, exit code or `os error 1455` in the log): the page file is too small. Let
  Windows manage it, with free space on its drive, or make it larger; the Diagnostic page shows the current setting.
  JLVI never changes it.
- **`LLVM ERROR: out of memory`** in the log: the shader compiler ran out of memory.
- **0xC000001D** (`STATUS_ILLEGAL_INSTRUCTION`): an instruction this processor refuses. On an Intel processor, an
  SSE4a instruction of the console (`insertq`, `extrq`) the layer did not replace, or a layer built for another
  processor (a "native" build made on another PC): take the package build meant for all x86-64 processors. The
  address is shown when the crash report gives it.
- **0x80000003** (`STATUS_BREAKPOINT`), an assertion of the game, with its address. The addresses vodka 0.6.1 to
  0.6.3 documented in the game image get their own advice: `+0x3E42541` (`ttdb_graphics.ttpf` missing),
  `+0x2237178` and `+0x2237320` (`appdata0.rpf` missing or damaged), `+0x2219650` (native/DLAA on Series S),
  `+0x1CE6E13` and `+0x29DEFB1` (damaged `.rpf` archive), `+0x2215C35` and `+0x23CF683` (the game's 30-second
  watchdog). When the layer could not read `packs.rpf` twice just before the stop at `+0x4DA6315` (vodka 0.7.0,
  #927), the advice is to check the game files: copy `packs.rpf` again from your dump.
- **Code 78**, or `host device: unsupported GPU` in the log: the layer refused the graphics card at start (larp and
  vodka give this code): no DirectX ray tracing (DXR), `SV_Barycentrics` or mesh shaders (SM 6.6).
- **Rust panic** of the layer, **C++ exception** of the game: the original message is shown as is.
- **Other code**: the session log is the first thing to read.

These codes are recognized from the exit code and from the session log (the last `unhandled exception` line of the
layer's crash report), like 0x887E0003; each meaning was checked in `winerror.h` or `ntstatus.h` of the Windows SDK.

In the window, three causes also get a **repair shortcut** under the diagnostic (idea taken from vodka 0.7.0): a
button that opens the page where to act, and changes nothing itself. 0x887E0003 opens **Dépendances** (check
`D3D12Core.dll`), an unknown game version opens **Paramètres** (the profile's `jeu` field), error 1455 opens
**Diagnostic** (page file).

### Changed folders (code 5)

JLVI records the game folder and the package folder before the session, and compares them afterwards. It never
writes there: a change therefore comes from another program, or from the layer itself. The message lists added,
modified or deleted files. Check them, and restore your game from your own backup if needed.

### Useful files

Under the JLVI root (`%LOCALAPPDATA%\JLVI` by default):

- `journaux\jlvi.log`: one timestamped line per launcher action (copies, refusals and their reason, launches, exit
  codes, warm-up memory, caught-up reports);
- `journaux\<profile>-YYYYMMDD-HHMMSS.log`: each session's log, with a header (profile, package, hash, preset,
  shaders ready, variables, command line, working folder), then the layer's lines, in English, as they are;
- `journaux\parties.csv`: the report history, one line per measured session (`parties.csv.verrou` guards it during
  an append, see [Catching up a report](#catching-up-a-report-bilan---rattraper));
- `shaders-chauds.json`: the warm-up memory (see [Shader warm-up](#shader-warm-up-long-first-start)).

Before sharing a log, remove your user name, your PC name and your paths from it.

## Security

- **Never as administrator.** The executables start in normal mode (`asInvoker` manifest), and JLVI refuses to go on
  if it is elevated. As administrator, a layer could change your PC's NVIDIA profile; JLVI never needs that.
- **Windows DLLs from System32 only.** The executables never load a DLL that sits next to them (in your Downloads
  folder, for example): from the first line, DLL search is limited to System32, the imports Windows resolves before
  that are limited to System32 too (`/DEPENDENTLOADFLAG`), the Visual C++ runtime is built in, and `dxgi.dll` and
  `powrprof.dll` are loaded on demand from System32. `outils\verifier-binaires.ps1` checks the released executables.
- **Network: updates from the project's GitHub repository only.** The window checks the releases API of
  `github.com/Alekesiii/JLVI` at startup (setting on by default, can be turned off) and when you click; downloading,
  installing and opening the new launcher each need your click, and a confirmation for the last two. Fixed addresses,
  HTTPS only, nothing else sent (see [Updates](#updates)). The interface allows no remote origin (CSP) and has a
  single capability: the launcher's commands. The command line has no network code.
- **No system changes**: no registry, no page file, no driver, no NVIDIA profile. JLVI shows the steps; you act.
- **Nothing is written to the game folder or the package folder**, and both are watched during the session
  (code 5).
- **Your real saves are never given to the game**, not even through a junction: every path is resolved before being
  compared with protected folders, and the layer receives the checked final path, checked again just before launch.
- **Mods and third-party code off by default.** JLVI always sets `LARP_NO_MODS=1`. It refuses `LARP_MODS_DIR`,
  `LARP_MFG_UNLOCKER`, `LARP_DLSS_INT8`, `LARP_DLSS_INT8_DIR` and `LARP_WEATHER_FIX` unless the profile says
  `"code_tiers": true`, and the profile is then marked « modifié : code tiers » (modified: third-party code). It also
  refuses an unknown DLL next to the package executable.
- **Weather fix: kept, never recommended.** MiniXS removed `LARP_WEATHER_FIX` (MiniXS-Launcher v0.2.21, PR #32)
  after 0x887A0006 crashes, the graphics card lost. JLVI keeps it for a profile that allows third-party code, but no
  recommendation and no preset (the Lab protocol's included) ever turns it on, and JLVI warns when it is at `1`: on
  the Play page, in the dry run, when the profile is changed, and in `jouer` and `essai`.
- **Clean environment.** JLVI clears inherited `LARP_*`, `VICTORY_*` and `MINIVI_*` variables, then sets only the
  profile's. Values are passed as they are, never evaluated by an interpreter.
- **Limited deletions.** Without your confirmation, JLVI deletes only its own oldest snapshots, and only those it
  created: the copies of `copies-de-securite` that carry its `.jlvi-copie` marker (it keeps 20 per profile), and the
  settings snapshots of `instantanes-reglages` (it keeps the 50 most recent of each file). With your confirmation, the
  Shaders page can empty a profile's shader cache. Deleting a profile only sets its file aside; its save copy and its
  cache are never touched.
- **Hashes checked.** The package executable is compared with its full hash (`sha256`), and every executable and DLL
  of the package with its record (`enregistrer-paquet`), before each session, without cache, on the very files that
  will be launched. DLSS, FSR and Streamline paths (`LARP_DLSS_PATH`, `LARP_FSR_PATH`, `LARP_STREAMLINE_DIR`) that do
  not lead into the package are third-party code. Also check JLVI's hashes when you download a release (see
  [Installation](#installation)).
- **A profile from someone else is not inert data**: it names the executable JLVI launches, and its hash comes from
  it. Only use it if you trust its author (see [Write a profile](#1-write-a-profile)).

## Performance

JLVI promises no frame rate, and this document gives none. Performance depends on the layer, its package, your CPU,
your graphics card and its video memory, the preset, the shader state and power (plugged in or on battery). On the
authors' laptop, measurements in real play show that the CPU is most often the limit.

The launcher itself does not make the game faster: it launches the layer as the profile describes it. What it brings
is measurement. The end-of-session report measures your own sessions, the same way every time, so you can compare
your profiles on your PC.

## Where JLVI keeps its files

```text
%LOCALAPPDATA%\JLVI\            default root (field "racine" of jlvi.json to change it); in portable mode,
                                the donnees folder next to the executables
├─ jlvi.json                    launcher settings (optional; another file or folder with --config); written by configurer
├─ profils\                     one <name>.json file per profile
├─ donnees\<profile>\           save copy (if the profile puts it here, as advised)
├─ cache\<profile>\             shader cache (same)
├─ travail\<profile>\           layer working folder (default)
├─ copies-de-securite\          snapshots of the copies, taken before each session
├─ journaux\                    jlvi.log, session logs, parties.csv and its lock parties.csv.verrou
│  └─ partage\                  cleaned copies of session logs, to attach yourself
├─ surveillance\                reference records of the game, package and working folders
├─ paquets-enregistres\         SHA-256 hashes of the executables and DLLs of each registered package
├─ instantanes-reglages\        snapshots of jlvi.json and of the profiles before each change, and deleted profiles
├─ touches\<profile>.ini        keyboard and mouse bindings of a profile, once changed (and instantanes\, exports\)
├─ empreintes.json              cache of the executables' SHA-256 hashes (display only)
├─ shaders-chauds.json          warm-up memory: warm packages, by executable hash and NVIDIA driver
├─ mises-a-jour\                update setting (reglage.json) and verified downloads, one folder per version
└─ webview\                     interface window data
```

Before any write, even a refusal noted in `jlvi.log`, JLVI checks that the root is neither the game, package or
saves folder nor inside one of them, and that `journaux`, `copies-de-securite`, `surveillance`,
`paquets-enregistres` and `touches` are real folders, never links or junctions. Otherwise it refuses without writing anything.

Outside these folders, the layer itself writes at least the NGX logs to `%TEMP%`.

## Credits and license

JLVI is released under the **GPL-3.0 or later** license (GPL-3.0-or-later): see [LICENSE](LICENSE). Code taken
from other projects keeps its original notice.

Thanks to the authors and contributors of:

- **vodka**, by skuza (`skuza-oss/vodka`): the base of the JLVI layer (vodka v0.5.5, commit `8c65543`).
- **larp** and the **LarpCity** community (`larpcity/larp`): the original compatibility layer, of which vodka is a
  fork.
- **MiniXS** (`Androtim/MiniXS`): its layer and its launcher, MiniXS-Launcher.
- **larp-amd** (`iceboerg00/larp-amd`); the game archive guard follows its pull request #1029 by Jgmro.
- **vodka-rdna** (`VGLALALA/vodka-rdna`, v1.4.1-pre.1 and pre.2): the hardware qualities, the diagnostic mode, the
  report to attach, the Mods tab, the diagnostic presets, the cache checks and the key schemes of launcher 0.4.0 follow
  its launcher (see [CHANGELOG.md](CHANGELOG.md)).

The exit diagnostics, the page files added up across drives and the render size preview follow the launcher of
vodka 0.6.1 to 0.6.3; the safe mode follows an idea of larpcity #1879.

The JLVI layer carries fixes ported from larp, MiniXS and larp-amd; its own README and changelog list them. Each
project keeps its own license, and the layer packages you launch with JLVI have theirs.

## Contributing

Contributions are welcome. The documentation is written in English first, with a French translation next to it
(`*.fr.md` files and `docs\fr\`). In this version, the code and its comments are in French; the interface texts are
written in French first (`jlvi-core\textes\fr.json`, the reference) and shown in English by default.
Before any proposal:

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File outils\tester-tout.ps1
powershell -NoProfile -ExecutionPolicy Bypass -File outils\verifier-publication.ps1
powershell -NoProfile -ExecutionPolicy Bypass -File outils\verifier-confidentialite.ps1 -Depot . -NonSuivis
```

The rules, the repository layout, building and testing are described in [CONTRIBUTING.md](CONTRIBUTING.md). Never
attach a game file, a save, a cache or an uncleaned log to a contribution.
