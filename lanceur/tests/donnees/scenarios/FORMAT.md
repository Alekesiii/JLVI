# Fake package scenario format

**English** · [Français](FORMAT.fr.md)

`jlvi-faux-larp` (task T10) plays a scenario in place of the real layer. It writes lines on its standard output or
its error output at the requested time, runs the directives, then exits with the requested code. This tests the
launcher without the game: shader analysis (T16), launch and diagnostics (T19), watching the game folder (T1D),
preparation banner (T33), journal (T35) and session in progress (T37).

A scenario is **data**. Neither the launcher nor the fake executable runs its text (rule S12).

The format keywords are French words and must be written as shown: `sortie` (standard output), `erreur` (error
output), `ecrire` (write), `exit`, and the header keys `titre`, `code attendu`, `durée`, `d'après`, `attendu`.

## 1. The file

- Folder `tests\donnees\scenarios\`, name `NN-description.txt` (for example `04-plantage-acces-memoire.txt`).
- UTF-8 encoding. A BOM, if any, is ignored. LF or CRLF line endings.
- Each line is of one of the following types (`⇥` = one tab U+0009, **never spaces**):

| Type | Form | Example |
|---|---|---|
| empty | nothing, or only spaces | |
| comment | starts with `#` | `# Entrée dans le monde.` |
| event | `délai_ms⇥flux⇥texte` (delay, stream, text) | `55330⇥erreur⇥{h}  INFO larp_gpu::host: 17.8 fps, …` |
| directive | `délai_ms⇥ecrire⇥chemin` (delay, write, path) | `30500⇥ecrire⇥MicrosoftGame.config` |
| end | `exit⇥code` | `exit⇥0xC0000005` |

## 2. Required header

Each scenario starts with comments that say what it plays and what the launcher must show:

```text
# titre : Plantage par accès mémoire (0xC0000005) en pleine partie
# code attendu : 0xC0000005
# durée : 63,4 s
# d'après : (facultatif) journal ou source dont les lignes sont tirées
# attendu :
#   - ce que le lanceur doit lire, afficher ou signaler, avec les délais
```

- `titre` is the title; `d'après` (optional) names the log or source the lines come from; `attendu` lists what the
  launcher must read, show or report, with the delays.
- `code attendu` (expected code) is the same code as the one of the `exit` line.
- `durée` (duration) is the delay of the last line (event or directive), in seconds, to the nearest 0.1 s, written
  with a decimal comma. It is the moment the fake process ends.

## 3. Events: `délai_ms⇥flux⇥texte`

**délai_ms** (delay): integer from 0 to 86,400,000. It is the number of milliseconds **since the fake process
started**, not since the previous line. Each delay is greater than or equal to the previous one. Equality is
allowed, because the real layer often writes several lines in the same millisecond.

**flux** (stream): `sortie` (standard output) or `erreur` (error output). This is where the real layer writes:

| Layer lines | Stream |
|---|---|
| Timestamped log (`INFO`, `WARN`, `ERROR`), that is the bench's `.err.log` | `erreur` |
| `prepare-shaders` and `translate` (`PROGRESS a/b`, `prepared …`, `programs N translated of M`) | `sortie` |
| Crash report (`larp: unhandled exception …`, registers, stack) | `erreur` |

**texte** (text): everything after the second tab, tabs included. It is written as is, followed by an LF line feed,
like the layer's `println!` and `eprintln!`. It may be empty. Control characters are forbidden, except tab and ESC
(the latter allows testing ANSI colours).

**`{h}`**: this exact three-character sequence is replaced by the line's UTC timestamp, in the layer's format:
`YYYY-MM-DDTHH:MM:SS.ffffffZ` (6 decimals). It equals **the fake process start time + délai_ms**. The report, which
relies on these times (entering the world, 5 s blocks), therefore stays right even if the fake executable replays
faster. Other braces stay as they are, because the layer writes some too (`{}`).

The fake executable flushes the stream after each line. When the launcher gathers both streams into a single log
(T19), the order stays that of the file.

### Real lines used in the scenarios

After the timestamp come two spaces before `INFO` and `WARN`, a single one before `ERROR`.

| Role | Form (from the bench logs and the vodka sources) |
|---|---|
| Pacing (the report's 5 s blocks) | `{h}  INFO larp_gpu::host: times between presents over 152 frames: shortest 32.7 ms, median 33.3, 95th percentile 33.8, 99th 33.9, longest 34.1; change from one to the next: median 0.3 ms, 95th percentile 1.0, largest 1.1` |
| Frames per second, objects, pipelines being prepared | `{h}  INFO larp_gpu::host: 30.0 fps, 33.3 ms/frame (4.6 ms preparing: copies 0.1 ms 0.2 MB; 0.0 ms on the GPU; 0.1 ms copying back 0.0 MB), 2420 draws/frame; dropped per frame: 0 without a host pipeline (0 being made), 0 indirect executions`. The recent larp family adds `; the card about 72% busy` |
| In the world (recent larp family only, absent from the vodka base) | `{h}  INFO larp_gpu::sessionwatch: session watch (LARP_SESSION_WATCH=0 for none): minute 1: in the world 18.0 fps with 0.1 ms a frame waiting for the GPU; …` |
| Pipelines known from earlier sessions | `{h}  INFO larp_gpu::pipeline::make: pipelines: those of the title's creations in earlier runs are queued listed=87581 queued=87581 …` |
| Shader preparation | `PROGRESS 64/1000` (every 64 containers, then at the last one), then `prepared     998/1000 shaders (412 cached, 586 newly translated, 998 pipelines, 2 skipped)` |
| Translation | `programs     40210 translated of 40623 (91234567 IR instructions)` |
| Crash | `larp: unhandled exception 0xc0000005 at larp.exe+0x1f3a2c0 (read 0x18: nothing mapped there)`. The code is lowercase in the line; the exit code is 0xC0000005 |
| Card lost | `{h} ERROR larp_gpu::host: host GPU device removed while waiting for …; device removed: <Windows message> (0x887A0005); …` |

Entering the world, in the sense of the report (`play-summary.py`), is the first frames-per-second line with **500
objects or more**. A block with fewer than 300 objects counts as menu or pause.

## 4. `ecrire` directive: `délai_ms⇥ecrire⇥chemin`

It is used to test rule S7 (nothing is written to the game folder) and task T1D.

- **Effect**: at the given delay, `jlvi-faux-larp` appends the line `jlvi-faux-larp : écriture de test (délai N ms)`
  to the end of the file, and creates the file if it does not exist (but never a folder). An existing file is thus
  modified (size, date and SHA-256 change), and a new file appears in the top-level list. The after-session hash
  must see both cases.
- The directive writes nothing on the streams. If the write fails, a line `jlvi-faux-larp: écriture refusée : …` goes
  to `erreur`, and the scenario goes on.
- **Base folder**: that of the fake game, which the launcher passes to the layer as it would for the real one (game
  argument, otherwise the package's `game-dir.txt`).
- **Path**: relative, with `\` or `/` as separator. Forbidden:
  - `..` and `.`;
  - a drive letter, the `:` character and a leading slash;
  - the characters `< > " | ? *`;
  - Windows reserved names (`CON`, `NUL`, `COM1`…);
  - a name ending with a space or a dot.

  `outils\tester-scenarios.ps1` refuses any path that breaks these rules.
- **Safeguards of the fake executable** (to be kept in T10, rules S7 and 6.1-2):
  - `ecrire` runs only if the fake game folder contains the marker file `.jlvi-faux-jeu`;
  - the write is refused if the final path (junctions resolved) leaves the fake game;
  - the real game folder is never touched.

## 5. `exit⇥code` line

- There is a single `exit` line, and it is the last one (comments and empty lines aside).
- The fake process ends right after the last line, with this 32-bit code. In Rust:
  `std::process::exit(code as i32)`.
- The code is written in decimal (`0`, `78`) or as `0x` followed by 8 hexadecimal digits, uppercase or lowercase
  (`0xC0000005`).

Known codes (from vodka's `diagnose_exit_code`):

| Code | Decimal | Meaning | Expected launcher diagnostic (in French in the launcher) |
|---|---|---|---|
| `0` | 0 | normal end | none |
| `1` | 1 | general error (option refused, missing file…) | stop on error, with the end of the log |
| `78` | 78 | card without DXR ray tracing | card not supported |
| `101` | 101 | Rust panic of the layer | internal error of the layer, with the `panicked at` line |
| `0xC0000005` | 3221225477 | memory access | crash by memory access, with a lead depending on the module (game, driver, AMD compiler) |
| `0x887A0005` | 2289696773 | graphics card lost | card "removed": often the NVIDIA shader heap too small, with the steps |
| `0x887A0006` | 2289696774 | graphics card hung | same diagnostic as 0x887A0005 |
| `0xC0000409` | 3221226505 | emergency stop | video memory, page file or integrated card chosen |
| `0x80000003` | 2147483651 | game assertion | game files to check, `crashes.log` |
| `0xE06D7363` | 3765269347 | unhandled C++ exception | what was thrown, with a lead (driver, DLSS, memory) |

To add a code, put it both in this table and in `$CodesConnus` of `outils\tester-scenarios.ps1`.

## 6. The scenarios

| File | Duration | Code | What it tests | Tasks |
|---|---|---|---|---|
| `01-demarrage-normal.txt` | 75.9 s | 0 | `listed=87581`, `(37322 being made)` then 0, menus, world at 55.3 s, `in the world` line | T16, T19 |
| `02-preparation-shaders.txt` | 75.3 s | 0 | `PROGRESS 0/1000` to `1000/1000` on the output, with a pace that slows down after 384 | T16, T33 |
| `03-partie-3-minutes.txt` | 180.6 s | 0 | Pacing lines every 5 s, known report (29.02 real frames per second); closing the launcher does not kill the game | T18, T19, T37 |
| `04-plantage-acces-memoire.txt` | 63.4 s | 0xC0000005 | Crash report on the error output, highlighted line, diagnostic | T19, T35 |
| `05-carte-graphique-perdue.txt` | 50.2 s | 0x887A0005 | `ERROR` lines (Windows text in French), lost card diagnostic | T19, T35 |
| `06-ecriture-dossier-jeu.txt` | 51.9 s | 0 | Two `ecrire` in the fake game (file modified, file added): S7 alert despite code 0 | T1D, T19 |
| `07-demarrage-tres-lent.txt` | 481.9 s | 0 | `listed=0`, `(N being made)` rising then falling to 0, world at 451.9 s | T16, T33 |
| `08-traduction-pipelines.txt` | 48.5 s | 0 | 45 s without progress, then `programs 40210 translated of 40623` | T16 |
| `09-chauffe-froide-inachevee.txt` | 59.6 s | 0 | `listed=83521`, `(N being made)` counts about every 5 s, more than half being made 30 s after the announcement (cold), queue not finished at close: live follow-up without « Shaders prêts », warm-up not recorded | milestone 201 |
| `10-chauffe-chaude.txt` | 45.3 s | 0 | `listed=83521`, queue made again in 16 s (`every queued one is made`), 0 being made 30 s after the announcement (warm): « Shaders prêts », package recorded warm | milestone 201 |

The lines come from real bench logs (`s44-a1`, `vodka-w1`) read read-only, and from the vodka sources
(`translate.rs`, `crash.rs`, `host.rs`); those of 09 and 10 come from the warm-up logs of `tests\donnees\chauffe`
(milestone 201). Paths in them are replaced by `X:\faux-paquet` and `X:\faux-jlvi`. The reports announced for 03 and
04 were checked with `play-summary.py`, on the scenarios rendered with `{h}` from 2026-12-11T10:00:00Z.

## 7. Proposals for `jlvi-faux-larp` (T10)

These choices belong to T10:
- **Choosing the scenario**: for example a `JLVI_FAUX_SCENARIO` variable (path of the file). It belongs to none of the
  families the launcher clears (`LARP_*`, `VICTORY_*`, `MINIVI_*`).
- **Fast replay**: a factor that divides the delays, to play 07 in less than a minute. The `{h}` timestamps stay
  computed from the scenario's delays, so the report does not change.
- **Reading**: the fake executable refuses a scenario that does not pass `tester-scenarios.ps1`, with a message on
  `erreur` and code 1.

## 8. Checking the scenarios

```text
powershell -NoProfile -File outils\tester-scenarios.ps1
```

The script reads each `*.txt` of the folder (or of the one given with `-Dossier`). It checks the encoding, the
header, the form of each line, increasing delays, the presence of at least one event, the single and final `exit`
line, a known code equal to the expected code, the duration and the `ecrire` paths. It exits with code 0 if
everything is compliant, otherwise with code 1, giving the line number and the reason.
