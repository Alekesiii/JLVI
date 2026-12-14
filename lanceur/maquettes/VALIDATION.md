# Reviewing the JLVI launcher mock-ups (task T05)

**English** · [Français](VALIDATION.fr.md)

These mock-ups are **static**: nothing is wired, no button acts. Only the "États" (states) buttons of the dotted
strip above each window change what is shown. The data are examples. Two values are real: the start of the G7 keep
hash (`9914372c572606bd`) and the report of the session of 10/12/2026 at 12:51 (24.46 real frames per second; median
25.1; slowest 12.7). The game folder is hidden on purpose: it appears as `‹dossier du jeu›`.

The mock-ups are in French, like the launcher's texts in this version: the checks below include French typography.

## 1. Open

Double-click `maquettes\index.html`: the page opens in Edge. There is nothing to install or build, and no Internet
access. You move from one screen to another with the window's tabs, or with the table of contents.

## 2. Set the three sizes

On the 2560x1440 display, look at each screen at 100 %, 125 % and 150 %.

- **Exact method**: Windows Settings, System, Display, Scale: 100 %, then 125 %, then 150 %. In Edge, reset the zoom
  to 100 % with `Ctrl+0`.
- **Quick method**, without touching Windows: use Edge's zoom (`Ctrl` and `+`, `Ctrl` and `-`).
  - Windows at 100 %: Edge zoom at 100 %, 125 % and 150 %.
  - Windows at 150 %: Edge zoom at 67 % (that is 100 %), 80 % (that is 120 %, the closest to 125 %) and 100 % (that
    is 150 %).

To also check the minimum window size (1040x700), shrink Edge's window: the layout switches to one column, without a
horizontal scroll bar (except inside the large tables).

## 3. What to look at for each size

Tick what is right, note the rest.

### Everywhere

- [ ] The text reads without effort, including the small grey texts (paths, remarks, codes S1 to S10).
- [ ] No text cut, overlapping or overflowing the window; no horizontal scrolling of the page.
- [ ] The three states are told apart without hesitation: **green** with a tick (compliant), **amber** with a
      triangle (warning, you can play), **red** with a cross (refusal, Play blocked). Each state also has a word.
- [ ] Everything is in French, with French typography: a space before « : ; ? », « » quotes, decimal comma (24,46),
      space as thousands separator (83 521). Only technical names (DLSS, SHA-256, `LARP_*`, file names) and the
      layer's raw lines in the Journal screen stay in English.
- [ ] No game or publisher name or logo. The tool looks like a technical tool, not like a game.
- [ ] The bar at the bottom of the window always recalls: root `D:\JLVI`, network: GitHub only, for updates, not as administrator.

### Play (`jouer.html`)

- [ ] **Ready to play**: at a glance you see the profile, the package with its « conforme » (matching) hash, the save
      copy (« une copie ») and the folder of the protected real saves, the preset, the shaders ready.
- [ ] The list of checks and the Play button form a clear block; the sentence above the button says why you can
      play.
- [ ] The last report (24.46 real frames per second) stands out without crushing the rest.
- [ ] **Refusal**: the red line is the first of the list, with its reason and its two actions; the Play button is
      greyed out; the « Jouer quand même » (play anyway) confirmation says clearly what you risk. The six « autres
      refus » (other refusals) are readable.
- [ ] **Session running**: the banner says that closing JLVI does not close the game; « Arrêter le jeu… » (stop the
      game) is red, with a confirmation that mentions lost progress.
- [ ] **Dry run**: the command, the working folder and the 12 variables are readable; it is clear that nothing was
      launched.
- [ ] **Administrator**: the refusal is unambiguous, and says how to restart.

### Profiles (`profils.html`)

- [ ] The page clearly shows that the package is **read-only**, that the game sees **only the copy**, and that the
      source is **protected** and unchanged.
- [ ] The « modifié en jeu (F10) » (changed in game) marker and the « Réappliquer » (reapply) button are visible
      without being alarming.
- [ ] **New profile**: the steps follow each other; the copy bar, the `.partiel` folder and the source check are
      understandable.
- [ ] **Refused folder**: it is clear why the junction is refused, and what to do instead.

### Shaders (`shaders.html`)

- [ ] The table of profiles reads from one line to the next; H6 keep and VODKA stand out in red.
- [ ] The explanation of the driver change is clear, and says that the old folder is not deleted.
- [ ] **Preparation**: step, percentage, count, elapsed and remaining time, Stop button, « CPU à fond » (CPU flat
      out) reminder.
- [ ] **Deletion**: the confirmation shows the folder, the size, and the button says what it deletes.

### Reports (`bilans.html`)

- [ ] The report repeats exactly the real figures of the session of 10/12 at 12:51.
- [ ] The `parties.csv` table stays readable; the greyed « non prêts » (not ready) session and the « réelle » (real)
      line are easy to spot.
- [ ] The comparison says honestly that a single session is not enough to conclude.

### Journal (`journal.html`)

- [ ] The French header (profile, hash, variables, command line) is distinct from the raw lines.
- [ ] **Crash**: the error line stands out in red, and the French diagnostic gives the steps without JLVI launching
      anything.
- [ ] **Launcher actions** and **cleaned copy**: the refusals and the `<UTILISATEUR>`, `<PC>`, `<DOSSIER_DU_JEU>`
      replacements are visible.

### Diagnostic (`diagnostic.html`)

- [ ] The title « rien n'est modifié sur ton PC » (nothing is changed on your PC) is clearly visible; each value says
      where it was read.
- [ ] The `nv-profile --mb 2048` command is presented as an action **to do yourself**.

### About (`a-propos.html`)

- [ ] The version, the license and the full hash of `jlvi-lanceur.exe` are readable; long hashes wrap without
      overflowing.
- [ ] The two buttons (releases page, file check) say clearly that JLVI downloads nothing.

## 4. Points to decide

1. **Informal "tu"**: the texts use "tu", like the specification (« branche le secteur », « ferme-le »). Keep it?
2. **Codes S1 to S10** in grey to the right of the checks: useful to link with the specification, or to remove?
3. **Two columns** on the Play screen when the window is wide (settings on the left, checks and Play on the right),
   a single one below about 1100 px: is that right?
4. **Fonts**: Bahnschrift for titles and numbers, Segoe UI for text, Cascadia Mono or Consolas for paths. All are
   already in Windows.
5. **Raw lines in English** in the journal: the specification keeps them as they are, with a French explanation
   next to them. To be confirmed.

## 5. What the agent has already checked

- No `http` or `https` address, no remote resource: a single local style sheet, no font or image loaded, no external
  script. The only JavaScript, inline, switches the states; without it, all the states are shown one under the
  other.
- The eight HTML pages are well formed (closed tags, no block inside a paragraph), in `lang="fr"` and UTF-8.
- French typography applied and checked by script; visible English words searched for: only technical names and the
  layer's raw lines remain.
- Screenshots taken at 150 % (1707 px wide), at 100 % (2560 px) and at 1040 px: no overflow found.
