# JLVI for Linux x86-64 (experimental)

This archive holds the same `jlvi.exe` and `shader-replace/` as the Windows archive of this version, the JLVI
launcher built for Linux (`launcher/jlvi-lanceur`, window; `launcher/jlvi-launcher`, command line) and the scripts
of `linux/`. `jlvi.exe` runs under Proton (umu-launcher) or Wine with vkd3d-proton.

**Not tested in play on Linux by the JLVI authors.** The launcher, the scripts and this archive were checked on a
Linux machine without the title. Please report what works and what does not.

## Needs

- x86-64 CPU with AVX2, a Vulkan driver supported by vkd3d-proton, your own copy of the title.
- umu-launcher with GE-Proton 11-16 or newer (or Proton Experimental), or Wine with x64 vkd3d-proton and DXVK.
- curl and cabextract for the shader compiler download.
- Launcher window: GTK 3, WebKitGTK 4.1, glibc 2.35 or newer (Ubuntu 22.04, Debian 12, Fedora 36 or newer).

## First run

```bash
sha256sum JLVI-0.6.3-linux-x86_64.tar.gz      # compare with SHA256SUMS.txt of the release
tar -xzf JLVI-0.6.3-linux-x86_64.tar.gz && cd JLVI-0.6.3
bash linux/setup.sh --deps                    # what is found, what is missing (reads only)
bash linux/setup.sh --install-compiler        # Microsoft d3dcompiler_47.dll, SHA-256 checked (review its license)
bash linux/setup.sh --check
./launcher/jlvi-lanceur                       # the window; or ./launcher/jlvi-launcher --help
```

In the launcher, use this folder (the one with `jlvi.exe`) as the package. Without the launcher:

```bash
bash linux/run.sh --prepare balanced "/path/to/title"
LARP_FRAME_RATE=60 bash linux/run.sh "/path/to/title" -- --console series-s
```

`JLVI_RUNNER=wine` selects Wine. `bash linux/desktop-entry.sh` adds a menu entry. Updates on Linux: the launcher
finds and checks the new archive (SHA-256); extract it into a new folder yourself.

More: `linux/README.md`. License: GPL-3.0-or-later (`LICENSE`, `launcher/LICENSE`). The Linux scripts are adapted
from vodka v0.7.5 (skuza-oss/vodka) and its contributors LarpCity, XiRIseven, HadesX23, dim-ghub, theolindqvistcode
and portastorta.
