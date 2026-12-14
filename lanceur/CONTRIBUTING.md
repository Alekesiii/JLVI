# Contributing to JLVI

**English** · [Français](CONTRIBUTING.fr.md) · [Back to the README](README.md)

Thank you for wanting to help. This document says what is not negotiable, how the repository is laid out, how to
build and test, and what to check before proposing anything.

## What is not negotiable

1. **Nothing from the game, ever.** No game file, game executable, save, shader cache, dump, capture or uncleaned
   log in the repository, in an issue or in a proposal. `outils\verifier-publication.ps1` checks it.
2. **Nothing from your PC.** No path of your PC, user name, machine name, e-mail address or token. Examples use
   generic paths (`C:\Games\XboxTitle`, `D:\JLVI\…`, `%LOCALAPPDATA%\JLVI`). `outils\verifier-confidentialite.ps1` checks
   it.
3. **Security rules S1 to S12** below. `outils\verifier-securite.ps1` checks part of them; tests and review do the
   rest.
4. **Languages.** The documentation is written in English first; each page has a French translation next to it
   (`*.fr.md` files, `docs\fr\`). A documentation change updates both, or says in the proposal that the translation
   is behind. In this version, the code (names and comments) and most commit messages are in French: keep the style
   of the file you touch. The visible texts are written in French first (`jlvi-core\textes\fr.json`, the
   reference); the launcher shows them in English by default. Technical names (file names, `LARP_*` variables, DLSS,
   SHA-256…) stay as they are.
5. **License**: the project is under GPL-3.0-or-later. A contribution is published under the same license. Code taken
   from another project keeps its original notice, and its license must be compatible.

### Rules S1 to S12

Code and tests cite them by number.

| Rule | Content |
|---|---|
| S1 | The game never plays on the real saves: only on a verified copy. Protected folders are compared on their final path, junctions followed. |
| S2 | Never as administrator: refusal at start, `asInvoker` manifest, no elevation request. |
| S3 | No write to the registry or the system. The diagnostic reads, and shows the steps. |
| S4 | No network code, no automatic update, with one narrow exception since launcher 0.3.0: the update module (`jlvi-ui\src\mises_a_jour.rs` and the files of `jlvi-ui\src\mises_a_jour\`) may call WinHTTP towards the project's GitHub releases only, and nothing runs, downloads or installs without the user's click (see the README, Updates). No network crate pulled in by the repository's code. |
| S5 | Mods and third-party code off by default: `LARP_NO_MODS=1`, third-party code variables refused without `code_tiers`, unknown DLLs refused. |
| S6 | Data and cache owned by each profile: `LARP_DATA_DIR` and `LARP_CACHE_DIR` always set. |
| S7 | Nothing is written to the game folder or to a package folder; both are watched during the session. |
| S8 | The only automatic deletion: old snapshots in `copies-de-securite` that carry the `.jlvi-copie` marker, outside links and junctions. |
| S9 | No session while a game or another launcher is running, or during a measurement series; a warning when space is short. |
| S10 | The package executable is compared with its full SHA-256 hash before each session, and every executable and DLL of the package with its record, without cache, on the opened and locked files that will be launched. |
| S11 | Closing the launcher never closes the game. |
| S12 | A value (profile, log, scenario) is never evaluated or interpreted: no interpreter started, no value read again after replacement. |

## The repository

| Folder | Content |
|---|---|
| `jlvi-core\` | Library: all the logic, one module per topic (`profils`, `config`, `chemins`, `gardes`, `environnement`, `lancement`, `surveillance`, `sauvegardes`, `shaders`, `chauffe`, `journal`, `bilan`, `diagnostic`, `empreintes`, `reglages`, `textes`). |
| `jlvi-core\textes\` | `fr.json`, every visible text, `en.json`, their English translation (same keys, same parameters), and `README.md`, their writing rules. |
| `jlvi-cli\` | `jlvi-launcher.exe`, the command line. The commands live in the `jlvi_cli` library, so that end-to-end tests can call them. |
| `jlvi-faux-larp\` | Fake layer executable: it replays a scenario of `tests\donnees\scenarios\`. It lets the launcher be tested without the game. |
| `jlvi-ui\` and `ui\` | `jlvi-lanceur.exe`, the Tauri 2 interface, and its pages (TypeScript without a framework; only npm dependency: `typescript`). |
| `outils\` | PowerShell scripts: tests (`tester-*.ps1`), checkers (`verifier-*.ps1`), release build (`construire-version.ps1`) and `comparer-essai.ps1`, which compares the launcher's dry run with the dry run of an existing PowerShell shortcut. |
| `tests\donnees\` | Test data: session logs and expected reports (`bilan\`), warm-up logs (`chauffe\`), fake executable scenarios (`scenarios\`, format in [FORMAT.md](tests/donnees/scenarios/FORMAT.md)). |
| `exemples\profils\` | Example profiles and [FORMAT.md](exemples/profils/FORMAT.md), the format reference. |
| `docs\` | User guides: [profiles.md](docs/profiles.md), and their French translation in `docs\fr\`. |
| `maquettes\` | Static mock-ups of the interface, and [VALIDATION.md](maquettes/VALIDATION.md) to review them. |

## Tools you need

- Windows 10 or 11, with Windows PowerShell 5.1 (the scripts of `outils\`).
- Rust **1.98.1** with `rustfmt` and `clippy`: `rust-toolchain.toml` pins the version.
- For the interface: Node.js and pnpm. Microsoft Edge WebView2 to run it.
- Optional: Python 3 and the reference script, so that `outils\tester-bilan.ps1` also compares the reports with that
  script. Without them, that comparison is skipped and counted (see [Tests](#tests)).

## Building

The first time, `cargo fetch` downloads the crates of `Cargo.lock`. After that, everything builds without network:

```powershell
cargo build -p jlvi-cli --offline -j 2          # jlvi-launcher.exe
pnpm -C ui install --frozen-lockfile             # once
pnpm -C ui build                                 # interface pages, in ui\dist
cargo build -p jlvi-ui --offline -j 2            # jlvi-lanceur.exe, pages embedded from ui\dist
```

- Pages are embedded at compile time: build `ui\` before `jlvi-ui`. Without `ui\dist`, `build.rs` puts in a
  placeholder page, which `construire-version.ps1` refuses.
- `CARGO_TARGET_DIR` can put the build output outside the repository.
- `-j 2` keeps the PC usable. Do not build during a measurement series: the build would skew the measurement.

### Release build

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File outils\construire-version.ps1 -Verifier
powershell -NoProfile -ExecutionPolicy Bypass -File outils\construire-version.ps1 -Sortie <new folder>
```

The script requires a clean git tree, runs the three checkers and `tester-tout.ps1`, builds the interface then both
executables in release mode (`--locked --offline`), removes the PC's paths from the executables, and writes into a
new folder `jlvi-launcher.exe`, `jlvi-lanceur.exe`, `LICENSE`, `version.txt` and `empreintes-sha256.txt`. Next to
them, `outils\empaqueter-version.ps1` adds the release packages: `JLVI-<identifier>-win64.zip` (those five files, in
a fixed order with the commit date: the same content gives the same zip), the per-user installer
`JLVI-<identifier>-setup.exe` built from `outils\installateur\jlvi.nsi` when NSIS 3 (`makensis.exe`) is installed
(`-Makensis`, `JLVI_MAKENSIS`, the PATH or Program Files; `-ExigerInstallateur` makes it required,
`-SansInstallateur` skips it; the installer is never run by the scripts), and `SHA256SUMS.txt` (zip and installer,
`sha256sum` format). Nothing else. `-DepotPublic https://github.com/<account>/<repo>` gives the public repository's
address at build time (`JLVI_DEPOT_PUBLIC`): the About page then gets its button that opens the releases page in the
browser. Before writing the output, it also requires hardened executables (`verifier-binaires.ps1 -Exiger`, see
below).
`-Verifier` runs the checks without building anything. `ui\node_modules` must already exist: the script does not use
the network.

## Tests

Everything goes through a single script:

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File outils\tester-tout.ps1
```

It runs each `tester-*.ps1` of `outils\` (and fails if one of them is missing from its list), then
`cargo test --workspace --offline -j 2`, then `verifier-securite.ps1` on the repository, then
`verifier-confidentialite.ps1` on the content (HEAD and the working tree, without the history). It ends with the
summary of the skipped comparisons (see below). `-SansRust` skips the Rust tests: it says so and counts them among
the skips.

| Test | What it checks |
|---|---|
| `tester-textes.ps1` | `fr.json`: encoding, keys, documented parameters, French typography. |
| `tester-synchroniser-textes.ps1` | `synchroniser-textes.ps1` on test files, then the repository's `fr.json` and `en.json`: same keys, same parameters. |
| `tester-profils.ps1` | The example profiles: format, folder isolation, and equality with the authors' launch scripts, frozen in `tests\donnees\profils\scripts-de-reference.json`. |
| `tester-bilan.ps1` | The report test data and their expected results, compared with the reference script `play-summary.py`. |
| `tester-comparer-essai.ps1` | `comparer-essai.ps1`, on invented outputs, a fake shortcut and a fake launcher. |
| `tester-scenarios.ps1` | The format of the fake executable's scenarios. |
| `tester-verifier-*.ps1` | The checkers (`verifier-*.ps1`), on temporary test repositories, and for `verifier-binaires.ps1` on small PE files built for the test, then on the release executables when they exist. |
| `tester-construire-version.ps1` | The refusals of `construire-version.ps1`, without a real build. |
| `tester-empaqueter-version.ps1` | `empaqueter-version.ps1` with a fake `makensis`: the zip, the two generated file lists of the installer, `SHA256SUMS.txt`, its refusals, and a read of `jlvi.nsi` (per user, nothing downloaded or run, uninstall limited to the installed files). |
| `cargo test` | The Rust tests, including full sessions with the fake executable (`jlvi-cli\tests\partie.rs`) and the report compared with the `*.attendu.json` files. |

**Some comparisons need references that are not in the repository.** The repository keeps a frozen copy of them,
checked everywhere; the comparison with the original runs only where the original is present:

- `tester-verifier-securite.ps1` reads vodka's launcher as a counter-example (it must find network code, elevation,
  registry writes… in it), without changing it. Everywhere, it checks the frozen extract of that launcher written in
  the test. With the real launcher, it checks the launcher too, and verifies that each line of the extract is found
  in it, in order. Clone `skuza-oss/vodka` into a `vodka-src` folder next to your JLVI clone, or give
  `-Vodka <vodka launcher folder>` or the `JLVI_VODKA` variable.
- `tester-bilan.ps1` checks the logs and expected results of `tests\donnees\bilan` everywhere. It also compares them
  with the authors' reference script `play-summary.py`, and reads the log of a real session: give Python and the
  script with `-Python` and `-Script` (or `JLVI_PYTHON` and `JLVI_PLAY_SUMMARY`), the log with `-JournalReel` (or
  `JLVI_JOURNAL_REEL`).
- `tester-profils.ps1` compares the example profiles everywhere with the frozen reference
  `tests\donnees\profils\scripts-de-reference.json`. With the authors' launch scripts (`-ScriptG7` and `-ScriptFpl`,
  or `JLVI_JOUER_G7` and `JLVI_JOUER_FPL`), it also compares the profiles with these scripts, and checks that the
  frozen reference is faithful to them.
- In `cargo test`, the real-log oracle of the report (`bilan_oracle_reel`) reads the log given by
  `JLVI_JOURNAL_REEL`. When the variable is not set, `tester-tout.ps1` gives it the same default log as
  `tester-bilan.ps1` if that log exists, and counts the oracle as skipped otherwise. The Rust oracles that only run on
  demand (`JLVI_BILAN_DIFFERENTIEL`, `JLVI_JOURNAUX_REELS`, `JLVI_SETTINGS_REEL`, `JLVI_COUCHE_MNK`) are named in a
  final note when their variable is missing; they are neither run nor counted. `JLVI_COUCHE_MNK` gives the layer's
  `mnk.rs` (or the layer's repository): the controls catalogue (`jlvi-core\src\touches\catalogue.rs`: key names,
  actions, settings, the layer's default file) is then compared to it (`catalogue_conforme_a_la_couche`).

A reference missing from its default place (as on a public clone) does not make the run fail: the comparison is
reported by a line `[saut] … sautée : référence absente (…)` (skipped: reference missing). `tester-tout.ps1` counts
these skips and repeats them at the end (`Comparaisons sautées : N`), then concludes
`RESULTAT : tout passe, N comparaison(s) sautée(s)`. A skipped comparison is never counted as passed. A reference
given explicitly (parameter or variable) but missing is a failure. With `-ExigerReferences`, every skip becomes a
failure: on the PC that has the references, `tester-tout.ps1 -ExigerReferences` passes with 0 skipped comparisons.
Say in your proposal how many comparisons were skipped.

Test rules:

- A test never launches the game: it uses `jlvi-faux-larp` and its scenarios.
- A test writes only to temporary folders, never to a real JLVI root, real saves or a real cache.
- A real log is never copied into the repository: the test that reads one (`JLVI_JOURNAL_REEL`) reads it in place.

## Before proposing

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File outils\tester-tout.ps1
powershell -NoProfile -ExecutionPolicy Bypass -File outils\verifier-publication.ps1
powershell -NoProfile -ExecutionPolicy Bypass -File outils\verifier-confidentialite.ps1 -Depot . -NonSuivis
powershell -NoProfile -ExecutionPolicy Bypass -File outils\verifier-securite.ps1
cargo fmt --all --check
cargo clippy --workspace --offline -j 2
```

| Checker | What it refuses |
|---|---|
| `verifier-publication.ps1` | In tracked files: executables and archives (`.exe`, `.dll`, `.pdb`, `.zip`…), saves and caches (`.sav`, `.nvph`, `cache/pipelines`, `cache/shaders` paths…), the game executable under its name, any file over 5 MB. |
| `verifier-confidentialite.ps1` | In files, history and commit authors: Windows profile paths, the user name and name of this PC, e-mail addresses, tokens and keys, paths whose top-level folder exists on this PC. `JLVI_CHEMINS_INTERNES` and `JLVI_MOTS_INTERDITS` add your own forbidden items, without writing them into the repository. Found text is never printed in clear. |
| `verifier-securite.ps1` | In the code: network and updates, elevation, registry or system writes, forbidden paths, mod variables set by default, an interpreter started from the code. A read-only mention is accepted with the comment `jlvi-securite: lecture seule` on the line; an action never is. |
| `verifier-binaires.ps1` | In `jlvi-launcher.exe` and `jlvi-lanceur.exe` built in release mode: an import of `dxgi.dll`, of `powrprof.dll` or of the Visual C++ runtime (`VCRUNTIME140.dll`, `MSVCP140.dll`, `ucrtbase.dll` by its name), a `DependentLoadFlags` other than `0x800`, a missing manifest or one other than `asInvoker`. `tester-tout.ps1` runs it when the release executables exist (otherwise the check is counted as skipped); `construire-version.ps1` requires it. |
| `verifier-interface.ps1` | In the interface (`ui\`, `jlvi-core\textes\*.json`, `jlvi-ui\tauri.conf.json`): any emoji, written in clear or escaped (the window's icons are SVG), and any trace of the demonstration's fake Tauri API (`ui\demo\`) in the built window. `tester-verifier-interface.ps1` runs it on the repository. |

Each one exits with code 0 when nothing is blocking. Each script prints its full help with
`Get-Help .\outils\<script>.ps1 -Full`, or describes itself in its header comment.

## Writing code

- `rustfmt` (lines of 120 characters at most, `rustfmt.toml`), and no new `clippy` warning.
- Every `unsafe` block carries a `// SAFETY:` comment that says why it is safe.
- As few dependencies as possible, and no network crate (the update module uses Windows' own WinHTTP through `windows-sys`).
- A Windows DLL that is not a "KnownDLL" (`dxgi.dll`, `powrprof.dll`…) is never imported (`#[link]`, or a
  `windows-sys` function that would link it): it is loaded through `jlvi_core::dll::fonction`, from System32 only.
  `outils\verifier-binaires.ps1` refuses an executable that imports it.
- **No hard-coded visible text**: everything goes through a key of `jlvi-core\textes\fr.json`. Follow the rules of
  `jlvi-core\textes\README.md` (informal "tu", short sentences, French typography, a refusal always says what to
  do), then run `outils\tester-textes.ps1`. Add the same key, translated, to `en.json` (section 6 of the same
  README): `outils\synchroniser-textes.ps1` lists what is still missing, and `cargo test` fails while the two files
  differ.
- All logic goes into `jlvi-core`, with its tests. What touches the system (processes, drives, elevation) is read
  separately, so that the decision can be tested with fake states (see `gardes::relever` and `gardes::decider`).
- A format change (profile, `jlvi.json`, `parties.csv`) updates [exemples/profils/FORMAT.md](exemples/profils/FORMAT.md)
  and [docs/profiles.md](docs/profiles.md), and their French translations
  ([FORMAT.fr.md](exemples/profils/FORMAT.fr.md), [docs/fr/profils.md](docs/fr/profils.md)).

## Commit messages

In English or in French, in the present tense, with the touched area first (for example `Report: …`,
`Guards: …`, or `Bilan : …`, `Gardes : …`). No personal name or address in the author: `verifier-confidentialite.ps1`
also reads the history.
