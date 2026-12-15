#!/usr/bin/env bash
# Checks the Linux setup of JLVI (runner, prefix, tools, files), and optionally installs the verified Microsoft
# shader compiler beside jlvi.exe.
#
# Adapted for JLVI from vodka v0.7.5 linux/setup.sh (https://github.com/skuza-oss/vodka, GPL-3.0-or-later). The
# compiler source was identified by XiRIseven (#204). JLVI adds --deps (desktop launcher libraries and tools).
set -euo pipefail
# shellcheck source=linux/common.sh
source "$(dirname -- "${BASH_SOURCE[0]}")/common.sh"

usage() {
    echo 'Usage: bash linux/setup.sh [--check | --deps | --install-compiler]'
    echo '  --check             files, runner (Proton through umu-run, or Wine), prefix and shader compiler (default)'
    echo '  --deps              tools and libraries used by the scripts and by the JLVI launcher window'
    echo '  --install-compiler  downloads the Microsoft Windows SDK cabinet over HTTPS, verifies it and its DLL'
    echo '                      (SHA-256), and adds d3dcompiler_47.dll beside jlvi.exe. Review the SDK license first.'
    echo 'Only --install-compiler downloads files. Nothing else is changed.'
}

check_deps() {
    local missing=0 tool lib launcher
    for tool in bash realpath sha256sum od dd grep; do
        command -v "$tool" >/dev/null || { echo "Missing tool: $tool"; missing=1; }
    done
    for tool in umu-run wine curl cabextract xdg-open vulkaninfo; do
        if command -v "$tool" >/dev/null; then echo "Found: $tool"; else echo "Not found (optional): $tool"; fi
    done
    launcher=$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/.." && pwd -P)/launcher/jlvi-lanceur
    if [[ -x $launcher ]] && command -v ldd >/dev/null; then
        lib=$(ldd "$launcher" 2>/dev/null | grep 'not found' || true)
        if [[ -n $lib ]]; then
            echo 'The launcher window is missing libraries (install GTK 3 and WebKitGTK 4.1):'
            printf '%s\n' "$lib"
            missing=1
        else
            echo 'Launcher window libraries: found (GTK 3, WebKitGTK 4.1).'
        fi
    fi
    if ! command -v umu-run >/dev/null && ! command -v wine >/dev/null; then
        echo 'Install umu-launcher with GE-Proton or Proton Experimental (recommended), or Wine.'
        missing=1
    fi
    return "$missing"
}

[[ $# -le 1 ]] || die 'Pass only one setup option. See --help.'
case ${1:---check} in
    -h|--help) usage; exit 0 ;;
    # Private, read-only interface for the native launcher. No compiler required.
    --print-layout)
        layout
        printf '%s\0%s\0' "$bin/$exe_name" "$shaders"
        exit 0 ;;
    --deps)
        check_deps && echo 'Dependencies found.' || { echo 'Some dependencies are missing (see above).'; exit 1; }
        exit 0 ;;
    --check)
        preflight
        printf 'Runner: %s\nPrefix: %s\nSaves: %s\nCache: %s\n' "$command_path" "$WINEPREFIX" "$data" "$cache"
        if [[ $runner == proton ]]; then printf 'Proton: %s\n' "$PROTONPATH"; fi
        if ! command -v vulkaninfo >/dev/null; then
            echo 'Tip: install vulkan-tools and run vulkaninfo --summary to check your GPU.' >&2
        fi
        echo 'Files and runner found. Vulkan and game compatibility have not been tested.'
        exit 0 ;;
    --install-compiler) layout ;;
    *) usage >&2; exit 2 ;;
esac

if matches_hash "$compiler" "$compiler_sha"; then
    echo 'The verified shader compiler is already present.'
    exit 0
fi
[[ ! -e $compiler && ! -L $compiler ]] || die "Refusing to replace $compiler. Use a clean JLVI folder."
for tool in curl cabextract sha256sum; do
    command -v "$tool" >/dev/null || die "Install $tool to set up the Microsoft shader compiler."
done

# Microsoft Windows SDK x64 D3DCompiler_47, identified by XiRIseven (vodka #204).
# Verify the cabinet before extraction and the single DLL before publication.
url=https://download.microsoft.com/download/38ab8f6d-3676-4860-ae84-3361308b9d7f/KIT_BUNDLE_WINDOWSSDK_MEDIACREATION/Installers/61d57a7a82309cd161a854a6f4619e52.cab
member=fil3585cb2ea5db13cc0838f8d06b5c9679
temp=$(mktemp -d -- "$bin/.jlvi-compiler.XXXXXXXX")
trap 'rm -rf -- "$temp"' EXIT
curl -q --proto '=https' --proto-redir '=https' -fsSL --retry 2 -o "$temp/sdk.cab" "$url"
matches_hash "$temp/sdk.cab" d951f1eefc051643ed28a0ba8bee804097bb9d6e7ee309d5c1be04f8272c0486 ||
    die 'Microsoft SDK cabinet checksum mismatch. Nothing installed.'
cabextract -q -L -F "$member" -d "$temp" "$temp/sdk.cab"
matches_hash "$temp/$member" "$compiler_sha" || die 'Compiler checksum mismatch. Nothing installed.'
# A hard link publishes atomically, without replacing even a dangling symlink.
ln -T -- "$temp/$member" "$compiler" ||
    die 'Cannot publish the compiler. Use a writable Linux filesystem supporting hard links and a clean folder.'
printf 'Verified and installed %s\n' "$compiler"
