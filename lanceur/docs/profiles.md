# Profile guide

**English** · [Français](fr/profils.md) · [Back to the README](../README.md)

A **profile** states exactly what JLVI launches: the layer package and its hash, the game folder, the save copy, the
shader cache, the working folder, the environment variables and the arguments. Nothing else is launched.

This guide explains how to write a profile step by step. Field names are in French; their meaning is given below.
The full reference, field by field, is [exemples/profils/FORMAT.md](../exemples/profils/FORMAT.md).

## Contents

- [Where profiles go](#where-profiles-go)
- [JLVI settings (jlvi.json)](#jlvi-settings-jlvijson)
- [A complete profile](#a-complete-profile)
- [Field by field](#field-by-field)
- [Tokens](#tokens)
- [What JLVI adds at launch](#what-jlvi-adds-at-launch)
- [Recipes](#recipes)
- [Coming from another launcher](#coming-from-another-launcher)
- [Checking a profile](#checking-a-profile)
- [Changing settings without editing the files](#changing-settings-without-editing-the-files)
- [The repository's examples](#the-repositorys-examples)

## Where profiles go

- A profile is a `<name>.json` file in `<root>\profils\`. The root is `%LOCALAPPDATA%\JLVI` by default.
- The file is **UTF-8 without BOM**, **strict JSON**: no comment, no comma after the last item. In a JSON string,
  each `\` of a path is written `\\`.
- The file name, without `.json`, equals the `nom` field (case ignored).
- An unknown field makes the profile invalid, so that a typo (`donees`) does not go unnoticed.

```powershell
.\jlvi-launcher.exe profils
```

lists the valid profiles (the default profile is marked), then the refused files with their reason.

> **Warning: a profile from someone else runs the program it points to.** Adding another person's profile to
> `profils\` amounts to running, with your rights, the executable named by its `paquet` field (`paquet.dossier` and
> `paquet.exe`), and handing it the folders it names. JLVI checks that executable's SHA-256, but the expected hash
> comes from the same profile: it proves the executable has not changed, not that it is safe. Only use profiles
> whose author you trust, read `paquet`, `variables`, `arguments` and `code_tiers` before the first session, and
> only launch a package you obtained yourself from a trusted source.

## JLVI settings (jlvi.json)

This file is **optional**. JLVI looks for it in `%LOCALAPPDATA%\JLVI\jlvi.json`, or where `--config` points: a
`jlvi.json` file, or the folder that contains it (`--config D:\JLVI` reads `D:\JLVI\jlvi.json`). `--config` is
allowed before or after the command. If the file does not exist, JLVI uses the default settings, with the folder
where the file should have been as the root; it writes nothing.

| Field | Required | Meaning |
|---|---|---|
| `format` | yes | Format version: `1`. |
| `racine` | yes | Root of JLVI's data: a full path, on a drive of this PC (not a network path), outside protected folders. Profiles are then read from `<root>\profils\`. |
| `profil_par_defaut` | no | Profile used when `--profil` is missing. Same rule as a profile's `nom` field. |
| `dossiers_proteges` | no | Protected folders shared by all profiles, for example your real saves. The game will never play in them. |
| `drapeau_banc` | no | Flag file of an automated measurement series: while it exists, JLVI refuses to launch. JLVI only reads it, never creates or deletes it. If you do not run measurement series, ignore this field. |
| `place_libre_minimum_go` | no, `5` by default | Warning below this many free GB on the cache drive. |
| `langue` | no, `en` by default | Language of the texts: `en` (English, the default), `fr`, or `auto` for the Windows display language (French if it is neither French nor English). The `--langue` option of `jlvi-launcher.exe` takes precedence. |
| `dossier_du_jeu` | no | Game folder found on this PC by `jlvi-launcher.exe configurer`, to copy into the `jeu` field of your profiles. |
| `prereglage` | no | Preset recommended for this PC: `leger`, `net`, `qualite`, `sans-generation` or `personnalise`. |
| `reglages` | no | Layer settings recommended for this PC, in order: a `LARP_…` variable or a `--…` option, and its value as text (`"--console": "series-s"`, `"LARP_UPSCALER": "dlss"`…). Never `LARP_DATA_DIR`, `LARP_CACHE_DIR`, `LARP_NO_MODS`, `LARP_MNK_BINDINGS`, nor a third-party code variable. At launch, only the `LARP_…` variables listed in the profile's `paquet.options_connues` and not set by the profile itself are passed: the profile wins, and the console and the other `--…` options stay its own. |

The last three fields are written by `jlvi-launcher.exe configurer` (or the window's Machine page), from the survey
of your PC and the rules in [jlvi-core/textes/recommandations.json](../jlvi-core/textes/recommandations.json); each can
be changed by hand. An existing `jlvi.json` is never replaced without `--remplacer` or a confirmation in the window.

Example, with a root on another drive:

```json
{
  "format": 1,
  "racine": "D:\\JLVI",
  "profil_par_defaut": "JLVI-S",
  "dossiers_proteges": ["C:\\Jeux\\Sauvegardes"],
  "place_libre_minimum_go": 20
}
```

Without `--config`, the file itself stays in `%LOCALAPPDATA%\JLVI\`; with this example, profiles are read from
`D:\JLVI\profils\`.

## A complete profile

```json
{
  "format": 1,
  "nom": "JLVI-S",
  "libelle": "JLVI en Series S",
  "origine": "written by hand from docs/profiles.md",
  "paquet": {
    "dossier": "C:\\Jeux\\Couches\\jlvi",
    "exe": "jlvi.exe",
    "famille": "jlvi",
    "sha256_debut": "0123456789abcdef",
    "sha256": "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef",
    "dll_attendues": ["msvcp140.dll"]
  },
  "jeu": "C:\\Games\\XboxTitle",
  "donnees": "{racine}\\donnees\\{nom}",
  "source_des_sauvegardes": "C:\\Jeux\\Sauvegardes",
  "cache": "{racine}\\cache\\{nom}",
  "dossier_de_travail": "{travail}",
  "pipelines_minimum": 50000,
  "variables": {
    "LARP_DATA_DIR": "{donnees}",
    "LARP_CACHE_DIR": "{cache}",
    "LARP_DLSS_PATH": "{paquet}\\bin\\dlss",
    "LARP_FSR_PATH": "{paquet}\\bin\\fsr"
  },
  "arguments": ["run", "{jeu}\\game_scarlett_master.exe", "--execute", "--console", "series-s"],
  "notes": ["First session: shader warm-up with --jouer-quand-meme."]
}
```

Paths, hashes and the DLL list are examples: replace them with those of your PC and your package. The
`LARP_DLSS_PATH` and `LARP_FSR_PATH` variables are only useful if your package documents them.

## Field by field

### Identity

| Field | Required | Meaning |
|---|---|---|
| `format` | yes | Format version: `1`. |
| `nom` | yes | Name: 1 to 32 characters among unaccented letters, digits, `-` and `_`, starting with a letter or a digit, and never a reserved Windows name (`CON`, `NUL`, `COM1`…). It is used in paths (`{nom}`), session log names and `parties.csv`. Two profiles never share a name. |
| `libelle` | yes | Displayed label. |
| `origine` | no | Where the profile comes from: free text. |
| `notes` | no | List of remarks. |

### The package (`paquet`)

| Field | Required | Meaning |
|---|---|---|
| `dossier` | yes | Package folder. JLVI only reads it, and watches it during the session. |
| `exe` | yes | Path of the layer executable, relative to the package folder, ending with `.exe` (for example `jlvi.exe` or `bin\larp.exe`). |
| `famille` | yes | Family: `jlvi`, `vodka`, `larp` or `minixs`. It decides JLVI's additions at launch and the mark of the save copy. |
| `sha256_debut` | yes | The first 16 characters, lowercase, of the executable's SHA-256 hash. |
| `sha256` | to play | The full hash (64 lowercase characters), which must start with `sha256_debut`. It is the one compared before each session. Without it, the profile is read and the dry run warns, but `jouer` refuses: 16 characters are not enough to recognise an executable. |
| `dll_attendues` | no | Expected DLLs next to the executable. Any other DLL there blocks the launch. Without this list, JLVI refuses `winmm.dll`, `version.dll`, `dxgi.dll` and `hid.dll`, and warns about the others. |
| `options_connues` | no | Variables (`LARP_…`) or options (`--…`) that the package accepts and that a setting may change later. A setting missing from this list is never passed to the layer. |

To read the hash and the DLLs, in PowerShell:

```powershell
$exe = 'C:\Jeux\Couches\jlvi\jlvi.exe'
(Get-FileHash -Algorithm SHA256 $exe).Hash.ToLower()
Get-ChildItem -LiteralPath (Split-Path $exe) -Filter *.dll -File | ForEach-Object Name
```

Then register the package once:

```powershell
.\jlvi-launcher.exe enregistrer-paquet --profil <name>
```

JLVI records the SHA-256 hash of every executable and DLL of the package, subfolders included (except the cache and
the save copy if they are kept there), in `<root>\paquets-enregistres\<name>.json`. `jouer` requires this record and
refuses any executable or DLL changed, added or removed since, as well as a link or a junction inside the package.
The executable must have the profile's hash, otherwise nothing is recorded.

When you change the package version, the hash changes: the executable guard refuses until the profile is updated, and
the binaries guard until the package is registered again. That is on purpose. Check the new hash with the package's
source, put it in `sha256`, then run `enregistrer-paquet` again.

The `LARP_DLSS_PATH`, `LARP_FSR_PATH` and `LARP_STREAMLINE_DIR` variables name DLLs loaded by the layer: if their final
path (junctions followed) does not lead into the package folder, it is third-party code, refused without
`"code_tiers": true`.

### The game (`jeu`)

Your game folder, which contains `game_scarlett_master.exe`. It is optional: if it is missing, JLVI reads the first
line of the `game-dir.txt` file in the package folder. JLVI reads this folder, watches it during the session and
never writes anything there.

### Saves

| Field | Required | Meaning |
|---|---|---|
| `donnees` | yes | The save copy this profile plays on. It becomes `LARP_DATA_DIR`. Advice: `{racine}\donnees\{nom}`. |
| `source_des_sauvegardes` | yes | The folder the copy comes from. JLVI reads it for the import, protects it, and never writes there. |
| `dossiers_proteges` | no | Protected folders of this profile, on top of those of `jlvi.json`. For example your real saves, when the source is itself a copy. |

`donnees` cannot equal a protected folder, be inside one, or contain one. Protected folders are: the game folder, the
package folder, the save source, the `dossiers_proteges` of the profile and of `jlvi.json`, and the default folders
of other launchers (`%LOCALAPPDATA%\larp`, `%LOCALAPPDATA%\victory`, `%APPDATA%\app.skuza.vodka`…). The comparison
uses the final path, junctions followed.

Two profiles never share a copy. An imported copy carries the mark of its package family: a package of another
family is refused on that copy, because each family writes its settings its own way.

A copy made before JLVI (without a `.jlvi-famille` file) must have the shape of a copy of this game's saves: a real
folder, with no link or junction, that holds the `7952987A` folder. Otherwise the launch is refused and nothing is
written there. If it does, `jouer` takes the snapshot first, then marks the copy with the package family: only
`.jlvi-famille` is added, no save is touched.

### The shader cache

| Field | Required | Meaning |
|---|---|---|
| `cache` | yes | The profile's shader cache. It becomes `LARP_CACHE_DIR`. Advice: `{racine}\cache\{nom}`. It can be neither in the game folder nor in a save folder, and does not overlap `donnees`. `{paquet}\cache` is allowed, to reproduce older launchers. |
| `pipelines_minimum` | no, `50000` by default | Threshold of the shader guard: minimal number of pipelines in the cache's most recent pipeline folder. `0` turns the check off. A package recorded warm for the current NVIDIA driver passes the guard whatever this number. |

After a session that leaves the package warm, JLVI records it in `<root>\shaders-chauds.json`, keyed by the SHA-256
hash of the package executable and the NVIDIA driver version. Another executable or another driver makes that memory
obsolete. See [the shader warm-up](../README.md#shader-warm-up-long-first-start).

### The working folder (`dossier_de_travail`)

The current folder of the layer process. `{travail}` by default, that is `<root>\travail\<name>`. It cannot be inside
the game folder.

### What is launched

| Field | Required | Meaning |
|---|---|---|
| `variables` | yes | Environment variables, set in file order. Names start with `LARP_`, `VICTORY_` or `MINIVI_`, in uppercase; values are quoted strings. `LARP_DATA_DIR` is `{donnees}` and `LARP_CACHE_DIR` is `{cache}`: both are required. `LARP_NO_MODS`, if present, is `1`. `LARP_MNK_BINDINGS`, if present, is under `{donnees}\`; if the profile has its own controls in JLVI (`touches\<PROFILE>.ini`), JLVI holds this variable and replaces its value. |
| `arguments` | yes | Executable arguments, one per item, **without quotes**: JLVI handles quoting. The list starts with `run` then `{jeu}\game_scarlett_master.exe`, and contains `--execute` and `--console series-s` or `--console series-x`. Arguments after `--` go to the game. |
| `code_tiers` | no, `false` by default | `true` allows third-party code variables (`LARP_MODS_DIR`, `LARP_MFG_UNLOCKER`, `LARP_DLSS_INT8`, `LARP_DLSS_INT8_DIR`, `LARP_WEATHER_FIX`). The profile is then marked « modifié : code tiers ». |

### Other fields

| Field | Required | Meaning |
|---|---|---|
| `prereglage` | no, `personnalise` by default | Preset: `leger`, `net`, `qualite`, `sans-generation` or `personnalise`. In version 1, it is a label, recorded in `parties.csv`: the launch follows `variables` and `arguments`. |
| `prefixe_journal` | no, the `nom` by default | Start of the session log names: `<prefix>-YYYYMMDD-HHMMSS.log`. |

## Tokens

Some texts accept tokens in braces, replaced at launch in a single pass (an inserted value is never read again). Any
other token, or a lone brace, makes the profile invalid.

| Token | Value | Allowed in |
|---|---|---|
| `{racine}` | the JLVI root | at the start of `donnees`, `cache` and `dossier_de_travail`; `variables`, `arguments` |
| `{nom}` | the `nom` field | `donnees`, `cache`, `dossier_de_travail`, `variables`, `arguments` |
| `{paquet}` | `paquet.dossier` | `cache`, `dossier_de_travail`, `variables`, `arguments` |
| `{travail}` | `<root>\travail\<name>` | `dossier_de_travail`, `variables`, `arguments` |
| `{jeu}` | the game folder | `variables`, `arguments` |
| `{donnees}` | `donnees` | `variables`, `arguments` |
| `{cache}` | `cache`, with its own tokens replaced | `variables`, `arguments` |

A path starts either with a drive letter (`C:\…`) or with a token allowed in that place.

## What JLVI adds at launch

- It clears inherited `LARP_*`, `VICTORY_*` and `MINIVI_*` variables (case ignored), then sets `variables` in order.
- It adds `LARP_NO_MODS=1` if missing, and `LARP_ULTRAWIDE=0` for the `vodka` and `jlvi` families.
- For a layer that reads them (names found in its exe, read only): `LARP_FOV=0` when no `LARP_FOV_*` view is set,
  `LARP_LAUNCHER_SYNC=1` unless the profile sets it, and `LARP_F10_SYNC_PATH=<root>\f10-sync\<PROFILE>.json` (a
  profile value is replaced). `LARP_GAMEPAD_HIDE_CURSOR` follows `LARP_HIDE_PAD_CURSOR`. A `LARP_SCREENSHOT_DIR` in
  the game or the package folder is refused.
- `LARP_DATA_DIR` and `LARP_CACHE_DIR` always hold the paths of `donnees` and `cache`: another value is refused, a
  missing one is added.
- It resolves the final path of each folder, junctions included, before comparing it with protected folders.
- It passes each value as it is, never evaluating it.

The dry run shows these additions separately, marked « ajout de JLVI ».

## Recipes

### A vodka or JLVI package

The example profile above, with `"famille": "vodka"` or `"famille": "jlvi"`. These layers keep their pipelines in a
single `cache\pipelines\blobs` folder.

### A larp package

`"famille": "larp"`, and usually `"exe": "bin\\larp.exe"`. These layers keep their pipelines in one folder per card
and per driver (`blobs-windows-v1-<card>-<driver>-plain`): after a driver update, the shader guard refuses again,
until a new warm-up.

### One more family

One profile per family, each with its own `donnees` (its own copy, imported from the same source if you like) and
its own `cache`.

### Taking saves from another launcher

Put that launcher's data folder (its `LARP_DATA_DIR`) in `source_des_sauvegardes`. It will only be read. If that
source is itself a copy, add your real saves to `dossiers_proteges`. In the window, the assistant of the next section
does it for you.

## Coming from another launcher

If you played with another launcher until now (vodka, LarpCity, larp, MiniXS, larp-amd, VIctory…), the window does
the import for you. On the **Profils** page, click **Importer mes sauvegardes d'un autre lanceur…** (import saves from
another launcher). The window also offers it by itself, once the configuration is saved on the **Machine** page and on
top of the Profils page, as long as at least one source is found and no profile has a save copy yet.

1. **Where are your saves?** The assistant lists, read only, the save folders found on this PC, newest first: the
   launcher, the folder, the date of the last save and the number of files. **Choose** takes one. **Choose a folder…**
   checks a folder you type: the launcher's `data` folder (the one that contains `7952987A`), its `7952987A` folder,
   or the launcher's folder that contains `data` (a LarpCity or larp-amd package). A folder is refused if it has no
   `7952987A` folder, no readable story save, a save container the game could not open, if it is inside the JLVI
   root, or if it or one of its parents is a link or a junction.
2. **Which profile receives them?** A profile without a save copy yet, or **Create a new profile** (from a model, like
   **Nouveau profil…**, with its own copy `{racine}\donnees\{nom}`; a model without a readable game folder takes the
   one found by the Machine page). A profile that already has a copy never receives another: the assistant offers to
   create a new profile or to cancel.
3. **Check, then copy.** The summary shows the source and the copy. *Your original saves are only read, never
   changed.* The source becomes the profile's `source_des_sauvegardes` (with the checks of the Paramètres page), then
   JLVI makes the same verified copy as `importer-sauvegardes` (size and SHA-256 of every file, never over an existing
   copy). If the copy is refused, an existing profile gets its previous source back.

Where each launcher keeps its saves (the folder that contains `7952987A`), and how JLVI finds it. Sources: the code
and documentation of each project (`crates/larp-core/src/config.rs` of the larp core, `launcher/src-tauri/src/config.rs`
of vodka and vodka-rdna, `src-tauri/src/config.rs` of MiniXS-Launcher, `docs/faq.md` and
`docs/setup-and-quickstart.md` of LarpCity, the README of larp-amd).

| Launcher | Where its saves are | How JLVI finds them |
|---|---|---|
| larp.exe, vodka.exe, MiniXS or larp-amd started on their own, AmericasLauncher | `%LOCALAPPDATA%\larp\data` (default of `LARP_DATA_DIR` in the larp core) | read there |
| LarpCity package (`series-s.cmd`, `series-x.cmd`) | `Larp\data`, next to the `.cmd` files and to `bin\` | the `data` of each layer package found by the Machine page's search (your user folder and the root of each fixed drive, 3 levels); otherwise choose the `Larp` folder by hand |
| larp-amd (`launcher.cmd`) | `data\` next to `launcher.cmd`, one per unzipped version | same as LarpCity |
| vodka launcher | `paths.dataDir` of `launcher-config.json` in `%APPDATA%\app.skuza.vodka`; by default `<game folder>\data` if that folder exists, else `%APPDATA%\app.skuza.vodka\data` (`F:\UserData\larp-launcher\data` when `F:\UserData` exists) | reads `launcher-config.json`, then the `data` of the game folders (profiles, Machine page) |
| vodka-rdna launcher | the same, under `%APPDATA%\app.vglalala.vodka-rdna` (`F:\UserData\vodka-rdna-launcher`) | same as vodka |
| VIctory, FoxHound, MiniXS Launcher | `%LOCALAPPDATA%\victory\data`, and `data-profile2`… for other MiniXS profiles | read there |
| MiniXS Launcher with its own folders | `data_dir` of a profile, or `<data_root_dir>\data`, in `%LOCALAPPDATA%\minivi-launcher\config.json`; in portable mode, `portable-data\data` next to its exe | reads `config.json`, and `portable-data` of its install folder under `%LOCALAPPDATA%` |
| Darner | `%LOCALAPPDATA%\darner\data` | read there |
| Any launcher | the folder named by `LARP_DATA_DIR` or `VICTORY_DATA_DIR` in your Windows session | read there |
| A copy kept for a bench or a game, a portable `data` folder | wherever you put it | **Choose a folder…** |

Under `%LOCALAPPDATA%`, JLVI also looks at every folder whose name contains `larp`, `vodka`, `victory`, `foxhound`,
`minixs`, `minivi`, `darner`, `americas` or a folder named after the game, its `data`, and the `data` of each of its subfolders. A settings file
of another launcher is read only if it is a plain file of at most 1 MiB. Nothing is ever written in these folders,
and no link or junction is followed. The older MiniXS format (`00000000-0000-0000-0000-00007952987a` instead of
`7952987A`) is not recognised: let MiniXS convert it first.

## Checking a profile

1. `.\jlvi-launcher.exe profils`: is the profile accepted?
2. `.\jlvi-launcher.exe essai --profil <name>`: every guard, the variables (JLVI's additions marked), the command
   line and the working folder. Nothing is launched or written.
3. `.\jlvi-launcher.exe preparer-shaders --profil <name>`: where the package's shaders stand (warm-up memory and
   shader guard verdict). Nothing is launched or written.

To check a profile against a settings file other than the default one, add `--config <file or folder>`.

## Changing settings without editing the files

The window's **Paramètres** page and the `parametres` and `profil` commands change `jlvi.json` and the profiles one
field at a time, from the same schema: each field has its type, its limits or allowed values, its default value and
the effect of a change. A value is checked before anything is written (type, limits, no control character, then the
whole file); a path where JLVI or the layer writes (root, save copy, cache, working folder, export file) is never
accepted inside the game folder or the real saves, junctions followed. A variable that JLVI does not know, and a field
marked "advanced", only change in advanced mode (`--avance`, or the page's advanced mode).

```powershell
.\jlvi-launcher.exe parametres lister
.\jlvi-launcher.exe parametres modifier place_libre_minimum_go 20
.\jlvi-launcher.exe profil lire JLVI-S
.\jlvi-launcher.exe profil modifier JLVI-S variables.LARP_FRAME_RATE 60
.\jlvi-launcher.exe profil dupliquer JLVI-S JLVI-S-test
```

Every write is atomic, and the old version is kept first in `<root>\instantanes-reglages` (the 50 most recent of each
file). Deleting a profile sets its file aside in the same folder: its save copy and its cache are never touched.
`parametres exporter <file>` writes `jlvi.json` and every valid profile into one JSON file; `parametres importer
<file>` validates the whole file before the first write, then replaces `jlvi.json` (keeping this PC's root) and adds
or replaces its profiles. Exit codes: 0 done (or nothing to change), 1 read or write impossible, 2 wrong command line
or unknown setting or profile, 3 value or operation refused, nothing written.

## The repository's examples

The [exemples/profils](../exemples/profils/) folder holds the authors' profiles, with generic paths
(`D:\JLVI\paquets\…`, `C:\Games\XboxTitle`). They reproduce older launch scripts exactly: their cache and working folder
stay inside the package. They are not meant to be used as they are. For your profiles, prefer folders under the JLVI
root, as in this guide.

`outils\tester-profils.ps1` checks these examples. It compares them everywhere with the frozen reference
`tests\donnees\profils\scripts-de-reference.json`, taken from the authors' launch scripts. Those scripts are not in
the repository: where they are missing, the direct comparison with them is reported as skipped and counted, never as
passed (see [CONTRIBUTING.md](../CONTRIBUTING.md#tests)).
