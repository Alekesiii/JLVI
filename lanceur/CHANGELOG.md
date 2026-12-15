# Changelog of the JLVI launcher

French version: [CHANGELOG.fr.md](CHANGELOG.fr.md).

## 0.4.0

Launcher features taken from the launcher of **vodka-rdna** (`VGLALALA/vodka-rdna`, GPL-3.0), versions
v1.4.1-pre.1 and v1.4.1-pre.2 (commit `20b03d55a`), adapted to JLVI's rules: nothing is written without a click,
nothing needs administrator rights, nothing is downloaded, and the launcher still talks only to its own GitHub
repository.

- **Graphics quality for your hardware** (Machine page): Low, Medium, High and Ultra, suggested from the video memory
  and the RAM read on this PC (vodka-rdna's thresholds: 8 GB / 16 GB for Medium, 12 GB / 16 GB for High, 16 GB / 32 GB
  for Ultra), with a clear explanation of why. A quality above the PC is only applied with an explicit "Force" box and
  its warning. A quality only sets the resolution, the render scale and the texture detail of the chosen profile;
  frame generation, upscaling and the 60 fps limit stay the profile's. From vodka-rdna's hardware-gated presets
  (`presets.rs`).
- **Diagnostic mode** (Diagnostic page, and `mode_diagnostic` in Settings), off by default: the layer gets
  `LARP_DIAGNOSTIC=1`, and writes its crash log (`LARP_CRASH_LOG`) and memory dumps (`LARP_CRASH_DUMP_DIR`) to
  `journaux\diagnostic\<profile>`. Each variable is only set for a layer that reads it. The Play page shows
  "Diagnostic mode active" during the session. From vodka-rdna's Diagnostic Mode.
- **Prepare a report** (Diagnostic page): a zip of the sanitized logs (no personal path, user name, PC name or email
  address), the session summaries and a non-personal hardware summary, saved in the folder you choose. Nothing is sent.
  Memory dumps are left out (they can hold personal data). The zip is written without any new library. From
  vodka-rdna's "Zip Logs for a Report" (`report.rs`).
- **Mods tab**: lists the `.dll` and `.asi` files of the profile's mods folder (`<root>\mods\<profile>`, one subfolder
  per mod), each turned on one by one after a clear warning (third-party code, never online, at your own risk). Mod
  support is on by default with zero mods: the folder is created empty and nothing is loaded until a file is turned on.
  The list goes to the layer through `LARP_SCRIPT_HOOKS` (full paths, `;`-separated), only for a layer that reads it;
  `LARP_NO_MODS=1` stays set. A `LARP_SCRIPT_HOOKS` written by hand in a profile is third-party code (`code_tiers`).
  From vodka-rdna's Mods & Script Hooks manager (`mods.rs`).
- **Custom environment variables**: the Settings editor already existed (with the refusal of system and reserved
  variables such as `PATH`); it gains one-click diagnostic presets (`LARP_LOG`, `LARP_D3D12_DRED`,
  `LARP_D3D12_DEBUG`). From vodka-rdna's custom environment variables presets (#82).
- **PC checks** (Diagnostic page), read only: the type of the cache drive (NVMe, SATA SSD, hard drive, with advice for a
  hard drive) and whether the cache folder is excluded from Microsoft Defender's real-time scanning. JLVI only checks
  and explains how to add the exclusion yourself; it never applies it (that would need administrator rights). From
  vodka-rdna's PC Setup checks (`pcsetup.rs`).
- **Key schemes** (Controls page): "Classic" and "Standard" on-foot schemes in one click, next to the AZERTY
  adaptation. From vodka-rdna's controls presets (#81).

Not taken from vodka-rdna: the automatic sync of replacement shaders from another repository (JLVI only connects to
its own repository), and the automatic Defender exclusion (it needs administrator rights).
