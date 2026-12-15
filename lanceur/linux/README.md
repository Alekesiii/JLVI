# JLVI on Linux (experimental)

JLVI is a Windows program (`jlvi.exe`). On Linux it runs under **Proton** (through
[umu-launcher](https://github.com/Open-Wine-Components/umu-launcher)) or **Wine**, with
[vkd3d-proton](https://github.com/HansKristian-Work/vkd3d-proton) for Direct3D 12. The Linux archive contains the
same `jlvi.exe` and shaders as the Windows archive, a native Linux build of the JLVI launcher (window and command
line), and the scripts of this folder:

| Script | Purpose |
| --- | --- |
| `setup.sh --deps` | Lists the tools and libraries found (umu-run, Wine, curl, cabextract, GTK 3 / WebKitGTK 4.1 for the window). Reads only. |
| `setup.sh --check` | Checks the files, the runner (Proton or Wine), the prefix and the shader compiler. Reads only. |
| `setup.sh --install-compiler` | Downloads the Microsoft Windows SDK cabinet over HTTPS, checks its SHA-256 and the SHA-256 of the extracted `d3dcompiler_47.dll`, and puts the DLL beside `jlvi.exe`. Review the Windows SDK license first. Only this option downloads anything. |
| `run.sh` | Starts `jlvi.exe` under Proton or Wine (play, `--dry-run`, `--prepare full|balanced|fast`, `--config`, `--print-env`). |
| `run.sh --exec` | Used by the JLVI launcher: runs the core with the launcher's arguments and environment, converting absolute Linux paths to `Z:\...` Windows paths. |
| `desktop-entry.sh` | Adds a "JLVI" entry to the desktop menu for this folder (`--remove` takes it away). |

**Nothing here has been tested in play on Linux by the JLVI authors.** The scripts, the launcher and the archive
were checked on a Linux machine without the title. Reports from Linux players are welcome.

## Requirements

- x86-64 processor with AVX2 (x86-64-v3), 64-bit Linux, a GPU and Vulkan driver supported by vkd3d-proton
  (Shader Model 6.6, enhanced barriers, ray tracing). Check `vulkaninfo --summary`.
- umu-launcher with GE-Proton 11-16 or newer (preferred) or Proton Experimental; or Wine with x64 vkd3d-proton
  (`d3d12.dll`, `d3d12core.dll`) and DXVK (`dxgi.dll`) in a dedicated 64-bit prefix.
- curl and cabextract (only for `--install-compiler`), coreutils, grep, bash.
- For the launcher window: GTK 3, WebKitGTK 4.1 (`libwebkit2gtk-4.1-0` on Ubuntu 22.04 or newer, Debian 12),
  `xdg-utils`, a graphical session (X11 or Wayland). The binaries need glibc 2.35 or newer.
- Your own copy of the title.

## Quick start (terminal)

```bash
sha256sum JLVI-0.6.3-linux-x86_64.tar.gz      # compare with SHA256SUMS.txt
tar -xzf JLVI-0.6.3-linux-x86_64.tar.gz
cd JLVI-0.6.3
bash linux/setup.sh --deps
bash linux/setup.sh --install-compiler        # once; review the Windows SDK license first
bash linux/setup.sh --check
bash linux/run.sh --print-env "/path/to/title"
bash linux/run.sh --prepare balanced "/path/to/title"
LARP_FRAME_RATE=60 bash linux/run.sh "/path/to/title" -- --console series-s
```

Only the last command starts play. The folder may contain `game_scarlett_master.exe` directly or in a `game/`
subfolder. Put `jlvi.exe` options after `--`.

## Launcher

Start `launcher/jlvi-lanceur` (window) or `launcher/jlvi-launcher` (command line, `--help`). The launcher keeps its
settings and data in `$XDG_DATA_HOME/JLVI` (usually `~/.local/share/JLVI`), or in `launcher/donnees` beside it when
`launcher/jlvi-portable.txt` exists. Profiles point to this folder as the package (the folder with `jlvi.exe`);
the launcher runs `linux/run.sh --exec` for it, with the same variables as on Windows (frame cap, priority, RT
options...). `JLVI_RUNNER=wine` selects Wine instead of Proton.

On Linux the launcher:

- refuses to run as root, like it refuses an administrator on Windows;
- keeps the same folder guards: no saves, prefix, cache or copies inside protected folders (real saves, the game
  folder, vodka's `~/.local/share/vodka` and `~/.config/vodka`), symbolic links followed, network mounts (NFS, SMB,
  SSHFS...) refused;
- checks for updates with `curl` on the GitHub releases API of this project only, downloads the Linux archive and
  `SHA256SUMS.txt`, and checks the SHA-256. It does not unpack the new version: extract it into a new folder;
- stops the game (button "Stop the game") by sending `SIGTERM`, then `SIGKILL`, to the process group it started;
- reads the hardware from `/sys/class/drm`, `/proc/driver/nvidia`, `/proc/meminfo` and `/etc/os-release`. Windows
  settings (page file, HAGS, power plan) show as unknown.

## Folders

- Saves (standalone `run.sh`): `$XDG_DATA_HOME/jlvi/data`; prefix: `$XDG_DATA_HOME/jlvi/proton` or `.../wine`;
  cache: `$XDG_CACHE_HOME/jlvi`. Override with `LARP_LINUX_DATA`, `LARP_LINUX_CACHE` and `WINEPREFIX`. They never
  share vodka's folders.
- Under Proton, standalone `run.sh` writes the layer log to `$XDG_CACHE_HOME/jlvi/last-run.log` (some Proton
  versions lose the console output). `LARP_LOG_FILE=` turns it off.

## Credits and license

GPL-3.0-or-later. These scripts are adapted from the Linux scripts of
[vodka](https://github.com/skuza-oss/vodka) v0.7.5 (`linux/`), with thanks to its authors and contributors:
LarpCity (original Linux scripts), XiRIseven (#204: Proton launch, compiler source, NVIDIA tests), HadesX23 (#1103:
GE-Proton choice), dim-ghub (#1820: launcher on Linux), theolindqvistcode (#745, #746) and portastorta.
`d3dcompiler_47.dll`, Proton, umu-launcher, Wine, vkd3d-proton and DXVK are not included.
