# JLVI profile format (version 1)

**English** · [Français](FORMAT.fr.md) · [Profile guide](../../docs/profiles.md)

A profile is a JSON file `<name>.json`. JLVI keeps them in `<root>\profils\`; this folder holds the examples. The
file is UTF-8 **without BOM**, strict JSON (no comment, no trailing comma).

The profile describes **exactly** what is launched: the package and its hash, the game folder, the save copy, the
cache, the working folder, the environment variables and the arguments. It is checked by
`outils\tester-profils.ps1` (see the end of this document).

> **Warning: a profile from someone else runs the program it points to.** Adding another person's profile to
> `profils\` amounts to running, with your rights, the executable named by its `paquet` field (`paquet.dossier` and
> `paquet.exe`), and handing it the folders it names. JLVI checks that executable's SHA-256, but the expected hash
> comes from the same profile: it proves the executable has not changed, not that it is safe. Only use profiles
> whose author you trust, read `paquet`, `variables`, `arguments` and `code_tiers` before the first session, and
> only launch a package you obtained yourself from a trusted source.

Field names are French words; the tables below give their meaning. The [profile guide](../../docs/profiles.md)
explains how to write a profile step by step.

## Tokens

Some texts accept tokens in braces, replaced at launch. Any other token, or a lone brace, makes the profile invalid.

| Token | Value | Allowed in |
|---|---|---|
| `{paquet}` | `paquet.dossier` | `cache`, `dossier_de_travail`, `variables`, `arguments` |
| `{jeu}` | game folder (field `jeu`, otherwise the package's `game-dir.txt`) | `variables`, `arguments` |
| `{donnees}` | `donnees` | `variables`, `arguments` |
| `{cache}` | `cache`, once its own tokens are replaced | `variables`, `arguments` |
| `{racine}` | root of JLVI's data, for example `%LOCALAPPDATA%\JLVI` | start of `donnees`, `cache`, `dossier_de_travail`; `variables`, `arguments` |
| `{nom}` | `nom` | in `donnees`, `cache`, `dossier_de_travail`; `variables`, `arguments` |
| `{travail}` | `{racine}\travail\{nom}` | `dossier_de_travail`, `variables`, `arguments` |

A path template starts either with a drive letter (`D:\…`), or with `{racine}`, `{paquet}` or `{travail}`, depending
on the field.

## Profile fields

| Field | Type | Required | Meaning |
|---|---|---|---|
| `format` | integer | yes | Format version. Equals `1`. |
| `nom` | text | yes | Name: 1 to 32 characters among unaccented letters, digits, `-` and `_`, starting with a letter or a digit, and never a reserved Windows name (`CON`, `PRN`, `AUX`, `NUL`, `COM0` to `COM9`, `LPT0` to `LPT9`, in any case). `profil_par_defaut` of `jlvi.json` follows the same rule. It equals the file name without `.json` (case ignored) and is unique. It is used in paths (`{nom}`) and in `parties.csv`. |
| `libelle` | text | yes | Label displayed in the interface. |
| `origine` | text | no | Where the profile comes from (script, settings, date read). |
| `paquet` | object | yes | The layer package: see the next table. |
| `jeu` | absolute path | no | Game folder. If it is missing, JLVI reads the first line of `game-dir.txt` in the package folder (BOM accepted, spaces removed), as the current scripts do. |
| `donnees` | absolute path, or `{racine}\…` | yes | Save copy the profile plays on. It becomes `LARP_DATA_DIR`. It cannot equal a forbidden folder, be inside one, or contain one (S1). Forbidden folders are: the game folder, the real saves, `source_des_sauvegardes`, `dossiers_proteges`, the package, `%LOCALAPPDATA%\larp`, `%LOCALAPPDATA%\victory`, `%APPDATA%\app.skuza.vodka` and the `UserData` folder at the root of each drive (`C:\UserData`, `D:\UserData`…). Two profiles never share a copy. |
| `source_des_sauvegardes` | absolute path | yes | Folder the copy comes from. It is protected automatically: JLVI reads it for the import, then never writes there. |
| `dossiers_proteges` | list of absolute paths | no | Protected folders of this profile. They are added to the common list of `jlvi.json`, for example the real saves when the source is another copy. |
| `cache` | absolute path, `{racine}\…` or `{paquet}\…` | yes | Shader cache. It becomes `LARP_CACHE_DIR`. It can be neither in the game folder nor in a save folder, and does not overlap `donnees`. `{paquet}\cache` reproduces the current launchers. A profile created by JLVI uses `{racine}\cache\{nom}-<first 16 characters of the hash>`, filled by an explicit copy (S6, S7). |
| `dossier_de_travail` | `{travail}`, `{paquet}`, `{racine}\…` or absolute path | no, `{travail}` by default | Current folder of the layer process. It cannot be inside the game folder. `{paquet}` reproduces `jouer-g7-keep.ps1` (`Set-Location` into the package; see point 1 of appendix C of the specification). |
| `prereglage` | text | no, `personnalise` by default | Preset of appendix A that the variables and arguments match: `leger` (light), `net` (sharp), `qualite` (quality), `sans-generation` (no frame generation) or `personnalise` (custom). In v1, it is a label: the launch follows `variables` and `arguments`. |
| `pipelines_minimum` | positive integer or zero | no, `50000` by default | Threshold of the "shaders ready" check (§4.1): minimal number of files in the most recent `cache\pipelines\blobs-*` folder. `0` turns the check off. A package recorded warm for the current NVIDIA driver (`<root>\shaders-chauds.json`, written after a session that made its whole queue again) passes the check whatever this number; another executable or another driver makes that memory obsolete. |
| `prefixe_journal` | text | no, the `nom` by default | Start of the log names: `<prefix>-YYYYMMDD-HHMMSS.log`, 1 to 64 characters like `nom` (never a reserved Windows name). G7, H2, H4 and H6 keep the one of the scripts (`jouer-g7-keep`…) so that `parties.csv` stays continuous. |
| `variables` | object, names and values as text | yes | Environment variables set by the profile, in file order. Names start with `LARP_`, `VICTORY_` or `MINIVI_`, in uppercase. Values are always quoted, and tokens are allowed in them. `LARP_DATA_DIR` must be `{donnees}`, and `LARP_CACHE_DIR` must be `{cache}`: both are required (S6). `LARP_MNK_BINDINGS`, if present, is under `{donnees}\`. `LARP_NO_MODS`, if present, is `1`. Without `code_tiers`, these variables are forbidden: `LARP_MODS_DIR`, `LARP_MFG_UNLOCKER`, `LARP_DLSS_INT8`, `LARP_DLSS_INT8_DIR` and `LARP_WEATHER_FIX` (S5). |
| `arguments` | list of texts | yes | Executable arguments, one per item, **without quotes**: JLVI handles quoting. The scripts put quotes around the game path because `Start-Process` joins the list with spaces. The list starts with `run` then `{jeu}\game_scarlett_master.exe`. It contains `--execute` and `--console series-s` or `--console series-x`. |
| `code_tiers` | boolean | no, `false` by default | `true` allows third-party code variables. The interface then marks the profile « modifié : code tiers » (modified: third-party code) (S5). |
| `notes` | list of texts | no | Remarks displayed on the profile's page. |

Any field missing from this table makes the profile invalid, so that a typo (`donees`) does not go unnoticed.

### Fields of `paquet`

| Field | Type | Required | Meaning |
|---|---|---|---|
| `dossier` | absolute path | yes | Package folder. JLVI opens it read-only (S7). |
| `exe` | path relative to the package, ending with `.exe` | yes | Layer executable, for example `bin\larp.exe`. |
| `famille` | text | yes | `larp`, `vodka`, `jlvi` or `minixs`. The family decides the default settings (appendix B) and the prohibitions: for example, never call the `nvprofile` subcommand of an executable of the `vodka` family. |
| `sha256_debut` | 16 lowercase hexadecimal characters | yes | Expected start of the executable's SHA-256 hash, as in the current scripts. |
| `sha256` | 64 lowercase hexadecimal characters | no to read the profile, **yes to play** | Full hash, read when the package is registered. It must start with `sha256_debut`. S10 compares it before each session, on the opened and locked executable that will be launched. Without it, the dry run warns and `jouer` refuses: 16 characters are not enough to recognise an executable. |
| `options_connues` | list of texts | no | Variables (`LARP_…`) or command-line options (`--…`) that the package accepts, and that the interface may offer to change (§2, point 31). |
| `dll_attendues` | list of `.dll` file names | no | DLLs present next to the executable when the package was registered. Any other DLL there blocks the launch (S5). If the list is missing, JLVI reads it at registration. It comes on top of the package registration (`jlvi-launcher.exe enregistrer-paquet`, `<root>\paquets-enregistres\<name>.json`), which records the hash of every executable and DLL of the package, subfolders included, and which `jouer` requires. |

## What JLVI does at launch, on top of the profile

From S5, S6 and appendix B of the specification:
- it clears every inherited `LARP_*`, `VICTORY_*` and `MINIVI_*`, case ignored as Windows does, then sets `variables`
  in order;
- it adds `LARP_NO_MODS=1` if missing, and `LARP_ULTRAWIDE=0` for vodka-based layers (families `vodka` and `jlvi`).
  `LARP_DATA_DIR` and `LARP_CACHE_DIR` always hold the paths of `donnees` and `cache`: another value is refused, a
  missing one is added. The dry run shows these additions separately, under « ajouts de JLVI » (JLVI's additions);
- if the profile has its own controls in JLVI (`<root>\touches\<PROFILE>.ini`, Touches page or
  `jlvi-launcher.exe touches`), it sets `LARP_MNK_BINDINGS` to the final path of that file, held by JLVI: a value set
  by the profile is replaced. Otherwise it sets it only if the profile asks for it, and only under `{donnees}\`:
  without it, the layer keeps its default location, as with the scripts;
- for a layer that reads them (names found in its exe, read only), it adds `LARP_FOV=0` when no `LARP_FOV_*` view is
  set, `LARP_LAUNCHER_SYNC=1` unless the profile sets it, and `LARP_F10_SYNC_PATH` on
  `<root>\f10-sync\<PROFILE>.json`, held by JLVI (a value set by the profile is replaced); `LARP_GAMEPAD_HIDE_CURSOR`
  follows `LARP_HIDE_PAD_CURSOR`; a `LARP_SCREENSHOT_DIR` in the game or the package folder is refused;
- it refuses a third-party code variable without `code_tiers`, and `LARP_NO_MODS` other than `1` without
  `code_tiers`;
- a setting requested on top of the profile (preset, interface) passes only if it is listed in
  `paquet.options_connues`; it can change neither `LARP_DATA_DIR`, nor `LARP_CACHE_DIR`, nor `LARP_NO_MODS`, nor
  `LARP_MNK_BINDINGS`. A variable replaces the profile's value in place, or is added after the profile's variables;
  an option `--…` replaces its value, or is inserted just before `--`;
- it resolves the final path of each folder, junctions included (T11), before comparing it with forbidden folders;
- it passes each value as it is, never evaluating it (S12);
- it checks the family mark `.jlvi-famille` of the `donnees` copy: a copy of another family is refused. A copy
  **without a mark** (made before JLVI, for example `play-g7-data` of the scripts) must first have the shape of a copy
  of this game's saves: a real folder, with no link or junction, that holds the title folder `7952987A`. Otherwise the
  launch is refused and nothing is written there. If it does, the snapshot is taken first (a copy under the root),
  then the mark of the package family is set by an atomic write: only `.jlvi-famille` is added, no save file is opened
  for writing, moved or deleted.

**Intended difference with `jouer-g7-keep.ps1` (decided by T15).** The comparison covers `variables` and
`arguments`. The script does not set `LARP_NO_MODS`: the variables of G7, H2, H4 and H6 are those of the script, in
the same order, with **a single extra line at the end, `LARP_NO_MODS=1`** (S5). `LARP_MNK_BINDINGS` is not added, to
stay identical to the script. The arguments are identical: the script puts quotes around the game path because
`Start-Process` joins the list with spaces, and Windows removes them when it reads the command line back. The script
only clears inherited `LARP_*`; JLVI also clears `VICTORY_*` and `MINIVI_*`. Golden test:
`jlvi-core\src\environnement.rs`, test `g7_donne_exactement_les_variables_et_les_arguments_du_script`.

## The six example profiles

| File | Package | Executable and hash | Saves (`donnees`) | Copy source | Notes |
|---|---|---|---|---|---|
| `g7.json` | `D:\JLVI\paquets\v1.2.6rc2-i2289-lodkey-3844-4630\Larp` | `bin\larp.exe`, `9914372c572606bd…` | `D:\JLVI\paquets\play-g7-data` | `D:\JLVI\paquets\v1.2.3\Larp\data` | Identical to `jouer-g7-keep.ps1 -Paquet G7` |
| `h2.json` | `D:\JLVI\paquets\v1.3.1rc3-i2289-lodkey-4630\Larp` | `bin\larp.exe`, `205ff7bf389d09f2…` | `D:\JLVI\paquets\play-h2-data` | same | Identical to `-Paquet H2`; same physical cache as H4 |
| `h4.json` | `D:\JLVI\paquets\v1.3.1rc4-i2289-4630\Larp` | `bin\larp.exe`, `774b46075f97f818…` | `D:\JLVI\paquets\play-h4-data` | same | Identical to `-Paquet H4`; same physical cache as H2 |
| `h6.json` | `D:\JLVI\paquets\v1.3.1main-i2289-4630\Larp` | `bin\larp.exe`, `45fd14abb162a73f…` | `D:\JLVI\paquets\play-h6-data` | same | Identical to `-Paquet H6` |
| `fpl-leger.json` | `C:\Games\XboxTitle` (Frame Pacing Lab pack) | `bin\larp-111-nvidia-memfix.exe`, `906158d40c5a1a03…` | `D:\JLVI\paquets\play-fpl-data` (to be created by copy) | `C:\Games\XboxTitle\data` | Variables and arguments of `jouer-fpl-leger.ps1` (default settings), except the saves and the cache, moved to copies (`D:\JLVI\paquets\play-fpl-cache`). Working folder `{travail}`, never the pack. |
| `vodka.json` | `D:\JLVI\paquets\vodka-0.5.5\Larp` | `bin\larp.exe` (vodka.exe renamed), `19043e468089703b…` | `D:\JLVI\paquets\play-vodka-data` | `D:\JLVI\paquets\play-g7-data` | Family `vodka`. `bin\streamline` does not exist in the package yet. `pipelines_minimum` is 0: the vodka cache keeps its pipelines in `pipelines\blobs`, with no key and no driver. |

The full hashes were read on 11/12/2026, read-only, and they all start with the expected beginning (vodka's is also
the one of its `BUILD.txt`).

The example paths are generic: `D:\JLVI\paquets\…` for the packages and the save copies, `C:\Games\XboxTitle` for the game
folder (where the Frame Pacing Lab pack is installed), `C:\Caches\…` in the notes. On another PC, replace these roots
with your own. `outils\tester-profils.ps1` maps each generic root to the real root of the reference scripts (see
[Checking](#checking)).

## Differences from the example in §5.5 of the specification

- `sha256_debut` (16 characters, as in the scripts) is added to `sha256` (64 characters).
- Explicit `variables` and `arguments` replace `console`, `images_par_seconde`, `budget_flux_mo` and `intro`. There
  is thus a single source of truth, and the T15 golden test reads directly from the profile. The interface derives
  the console from `--console` and the frame rate from `LARP_FRAME_RATE`.
- `nom` is a name without spaces (`G7`), and `libelle` the displayed text.
- To stay identical to the scripts, the G7, H2, H4, H6 and VODKA examples keep the cache in the package. G7, H2, H4
  and H6 also keep their working folder in the package. S6 and S7 ask for better: it is up to the import (T12, T14)
  to offer copying the cache.
- Files are named in lowercase (`g7.json`…), as task T02 asks, instead of `G7.json` (§5.3).

## Checking

```text
powershell -NoProfile -ExecutionPolicy Bypass -File outils\tester-profils.ps1
```

The script only reads. It does not run the reference scripts: it analyses them with the PowerShell parser. It checks
that:
- each profile is UTF-8 without BOM, passes `ConvertFrom-Json`, has its required fields, no unknown field and the
  right types;
- no data folder equals a forbidden folder, is inside one or contains one. The comparison is done on the text, then
  on the real path of the folders that exist. The cache and the working folder are not inside the game folder;
- G7, H2, H4 and H6 have exactly the variables (names, values, order) and the arguments of `jouer-g7-keep.ps1`, as
  well as its package, its executable, its hash, its save copy, its threshold, its log prefix and its working folder;
- FPL-leger has the variables and the arguments of `jouer-fpl-leger.ps1`, except `LARP_DATA_DIR` and
  `LARP_CACHE_DIR`, which lead to copies.

Before these checks, each generic root of the examples is replaced by the real root of this PC: the one given by
`-Correspondances 'example=real'`, otherwise the one the script derives from the common end between the save source
of G7, H2, H4, H6 and the `-RealData` of `jouer-g7-keep.ps1`, then between the package of FPL-leger and the `-Pack` of
`jouer-fpl-leger.ps1`. The same mapping applies to every field of every profile.

The comparison with the scripts has three parts:
- **against the scripts of this PC**, when they are there. When they are missing from their default place (public
  clone), it is reported as `[saut] … sautée : référence absente (…)` (skipped: reference missing) and counted, never
  passed silently. When they are given by `-ScriptG7`, `-ScriptFpl`, `$env:JLVI_JOUER_G7` or `$env:JLVI_JOUER_FPL`
  but missing, it is a failure;
- **against the frozen reference** `tests\donnees\profils\scripts-de-reference.json`: the same values, read from the
  scripts, with the example roots. It runs everywhere, also on a clone that does not have the scripts;
- **faithfulness of the frozen reference**: when the scripts are there, what they give (real roots replaced by the
  example roots) must be exactly the frozen reference. If a script changes on purpose, rewrite the reference with
  `outils\tester-profils.ps1 -EcrireReference tests\donnees\profils\scripts-de-reference.json`, which refuses any text
  that still contains a path, a user name or a machine name of this PC, then read the difference again.

Without a mapping (a clone without the scripts), the game folder and the real saves of the frozen reference
(`C:\Games\XboxTitle`, `D:\JLVI\paquets\v1.2.3\Larp\data`) are added to the forbidden folders.

The exit code is 0 if everything that ran passes (skipped comparisons included, counted in the summary), 1 otherwise.
The `-Dossier`, `-ScriptG7`, `-ScriptFpl`, `-DossierJeu`, `-VraiesSauvegardes`, `-Correspondances` and
`-ReferenceFigee` parameters let it run on a copy of the profiles. By default, the reference scripts are looked up in
the authors' own folder under `%USERPROFILE%` (see the script); elsewhere, give them explicitly, by parameter or by
variable.
