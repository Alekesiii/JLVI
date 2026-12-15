#!/usr/bin/env bash
# Offline tests of linux/common.sh, run.sh and setup.sh: fake Proton, umu-run, Wine, curl and cabextract in a
# scratch folder. Never runs a Windows program, never uses the network, never touches real saves.
# Adapted from vodka v0.7.5 linux/tests/launcher.sh (GPL-3.0-or-later).
set -euo pipefail
scripts=$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/.." && pwd -P)
scratch=$(mktemp -d)
trap 'rm -rf -- "$scratch"' EXIT
package="$scratch/JLVI & Games"
game="$scratch/Title %1/game/game_scarlett_master.exe"
mkdir -p "$package"/{linux,shader-replace} "$(dirname -- "$game")" "$scratch/bin" "$scratch/Proton"
cp "$scripts"/{common,run,setup}.sh "$package/linux/"
touch "$package/jlvi.exe" "$game" "$scratch/Proton/proton"
chmod +x "$scratch/Proton/proton" "$package/linux/run.sh"
printf shader > "$package/shader-replace/0123456789abcdef.pixel.dxil"
run=$package/linux/run.sh
setup=$package/linux/setup.sh

# Isolate system-wide Proton discovery, and replace the compiler pins in the test copy.
sed -i "s|/usr/share/steam|\$HOME/system/steam|g" "$package/linux/common.sh"
cab_hash=$(printf cabinet | sha256sum)
dll_hash=$(printf compiler | sha256sum)
sed -i -E "s/^    compiler_sha=.*/    compiler_sha=${dll_hash%% *}/" "$package/linux/common.sh"
sed -i -E "/^matches_hash .*sdk.cab/s/[0-9a-f]{64}/${cab_hash%% *}/" "$setup"
cat > "$scratch/bin/curl" <<'STUB'
#!/usr/bin/env bash
set -eu
while [[ $1 != -o ]]; do shift; done
printf %s "${CAB:-cabinet}" > "$2"
echo downloaded >> "$RECORD.curl"
STUB
cat > "$scratch/bin/cabextract" <<'STUB'
#!/usr/bin/env bash
set -eu
[[ $3 == -F && $5 == -d ]]
printf %s "${DLL:-compiler}" > "$6/$4"
STUB
cat > "$scratch/bin/umu-run" <<'STUB'
#!/usr/bin/env bash
set -eu
printf '%s\n' "$@" > "$RECORD"
env | grep -E '^(LARP_|WINE|PRESSURE_VESSEL|PROTONPATH|GAMEID|VKD3D)' | sort > "$RECORD.env"
printf '%s\n' "$PWD" > "$RECORD.pwd"
exit "${STATUS:-0}"
STUB
cp "$scratch/bin/umu-run" "$scratch/bin/wine"
chmod +x "$scratch/bin/"*
export HOME="$scratch/home" PATH="$scratch/bin:/usr/bin:/bin" RECORD="$scratch/args"
export PROTONPATH="$scratch/Proton" JLVI_RUNNER=proton WINEPREFIX="$scratch/prefix"
export LARP_LINUX_DATA="$scratch/saves" LARP_LINUX_CACHE="$scratch/cache"
unset JLVI_CORE WINE LARP_GAME_EXE LARP_LOG_FILE XDG_DATA_HOME XDG_CACHE_HOME
cd -- "$scratch"

reject() {
    local expected=$1
    shift
    if "$@" > "$scratch/error" 2>&1; then
        printf 'Unexpected success: %s\n' "$*" >&2
        exit 1
    fi
    grep -Fq -- "$expected" "$scratch/error" || { echo "expected: $expected" >&2; cat "$scratch/error" >&2; exit 1; }
}
ok() { printf 'ok - %s\n' "$*"; }

# Compiler: refused while missing, then installed from the (fake) verified cabinet, never over an existing file.
reject 'Missing Microsoft shader compiler' bash "$setup" --check
printf private > "$package/D3DCompiler_47.dll"
reject 'Refusing to replace' bash "$setup" --install-compiler
rm "$package/D3DCompiler_47.dll"
reject 'cabinet checksum mismatch' env CAB=bad bash "$setup" --install-compiler
reject 'Compiler checksum mismatch' env DLL=bad bash "$setup" --install-compiler
[[ ! -e $package/d3dcompiler_47.dll ]]
bash "$setup" --install-compiler > /dev/null
[[ $(cat "$package/d3dcompiler_47.dll") == compiler ]]
bash "$setup" --check > "$scratch/check"
grep -Fq "Proton: $scratch/Proton" "$scratch/check"
ok 'setup.sh --install-compiler and --check'

# Standalone run: paths converted, --execute added only to play, --prepare mapped to prepare-shaders.
bash "$run" --print-env "$game" -- --console series-s > "$scratch/env"
grep -Fq 'LARP_SHADER_REPLACE=Z:' "$scratch/env"
grep -Fq 'run' "$scratch/env"
grep -Fq -- '--execute' "$scratch/env"
bash "$run" --print-env --dry-run "$game" > "$scratch/env"
! grep -Fq -- '--execute' "$scratch/env"
bash "$run" --print-env --prepare balanced "$scratch/Title %1" > "$scratch/env"
grep -Fq -- '--prepare-mode balanced' "$scratch/env"
reject 'Do not forward --execute' bash "$run" "$game" -- --execute
reject 'requires full, balanced or fast' bash "$run" --prepare invalid "$game"
reject 'Pass the game' bash "$run"
ok 'run.sh standalone modes'

# Real (fake) launch under Proton: umu-run receives the Windows path of the core and the converted variables.
bash "$run" "$game" -- --console series-s
[[ $(sed -n 1p "$RECORD") == 'Z:'*'\jlvi.exe' ]]
[[ $(sed -n 2p "$RECORD") == run ]]
grep -Fxq -- '--execute' "$RECORD"
grep -Fq "LARP_DATA_DIR=Z:${scratch//\//\\}\\saves" "$RECORD.env"
grep -Fq 'GAMEID=umu-default' "$RECORD.env"
grep -Fq 'WINEDLLOVERRIDES=d3dcompiler_47=n' "$RECORD.env"
grep -Fq 'LARP_LOG_FILE=Z:' "$RECORD.env"
[[ $(cat "$RECORD.pwd") == "$scratch/saves" ]]
ok 'run.sh starts umu-run with Windows paths'

# --exec, as the JLVI launcher uses it: Linux paths in arguments and in any LARP_* variable become Z:\ paths,
# including launcher templates with mixed separators and ';' lists; plain values and Windows paths are kept.
mkdir -p "$scratch/mods" "$scratch/keys" "$scratch/workdir"
touch "$scratch/keys/bindings.ini"
(
    cd "$scratch/workdir"
    LARP_DATA_DIR="$scratch/saves" LARP_CACHE_DIR="$scratch/cache" LARP_FRAME_RATE=60 \
        LARP_MODS_DIR="$scratch/mods" LARP_MNK_BINDINGS="$scratch/keys/bindings.ini" \
        LARP_SCRIPT_HOOKS="$scratch/mods/a.dll;$scratch/mods/b.dll" LARP_DLSS_PATH='C:\dlss' \
        LARP_PRIORITY_BOOST=keep \
        "$run" --exec "$package/jlvi.exe" run "$scratch/Title %1/game\\game_scarlett_master.exe" --execute --console series-s
)
mapfile -t argv < "$RECORD"
[[ ${argv[0]} == "Z:${package//\//\\}\\jlvi.exe" ]]
[[ ${argv[1]} == run ]]
[[ ${argv[2]} == "Z:${scratch//\//\\}\\Title %1\\game\\game_scarlett_master.exe" ]]
[[ ${argv[3]} == --execute && ${argv[4]} == --console && ${argv[5]} == series-s ]]
grep -Fxq 'LARP_FRAME_RATE=60' "$RECORD.env"
grep -Fxq 'LARP_PRIORITY_BOOST=keep' "$RECORD.env"
grep -Fxq "LARP_MODS_DIR=Z:${scratch//\//\\}\\mods" "$RECORD.env"
grep -Fxq "LARP_MNK_BINDINGS=Z:${scratch//\//\\}\\keys\\bindings.ini" "$RECORD.env"
grep -Fxq "LARP_SCRIPT_HOOKS=Z:${scratch//\//\\}\\mods\\a.dll;Z:${scratch//\//\\}\\mods\\b.dll" "$RECORD.env"
grep -Fxq 'LARP_DLSS_PATH=C:\dlss' "$RECORD.env"
grep -Fxq "LARP_DATA_DIR=Z:${scratch//\//\\}\\saves" "$RECORD.env"
! grep -Fq 'LARP_LOG_FILE' "$RECORD.env"
[[ $(cat "$RECORD.pwd") == "$scratch/workdir" ]]
reject 'absolute Linux path' "$run" --exec jlvi.exe run
reject 'requires the path' "$run" --exec
reject 'Missing' "$run" --exec "$scratch/absent.exe" run
ok 'run.sh --exec converts arguments and LARP_* variables'

# Exit status of the runner is returned to the launcher.
set +e
STATUS=7 LARP_DATA_DIR="$scratch/saves" "$run" --exec "$package/jlvi.exe" config
status=$?
set -e
[[ $status == 7 ]]
ok 'run.sh --exec returns the exit status'

# Separate folders: saves, cache and prefix must not overlap.
reject 'separate directories' env LARP_LINUX_CACHE="$scratch/saves/cache" bash "$run" --print-env --config
reject 'Keep the Wine prefix separate' env WINEPREFIX="$scratch/saves/pfx" bash "$run" --print-env --config
reject 'dedicated directory' env LARP_LINUX_DATA=/ bash "$run" --print-env --config
ok 'state folders kept apart'

# Proton discovery: GE-Proton 11-16 or newer, then Proton Experimental.
steam=$HOME/.local/share/Steam
reject 'Install GE-Proton' env -u PROTONPATH bash "$run" --print-env --config
mkdir -p "$steam/compatibilitytools.d/GE-Proton11-17"
cp "$scratch/Proton/proton" "$steam/compatibilitytools.d/GE-Proton11-17/"
env -u PROTONPATH bash "$run" --print-env --config > "$scratch/env"
grep -Fxq "PROTONPATH=$steam/compatibilitytools.d/GE-Proton11-17" "$scratch/env"
ok 'Proton discovery'

# Wine: an uninitialised prefix is refused with a clear message.
reject 'initialized 64-bit Wine prefix' env JLVI_RUNNER=wine WINEPREFIX="$scratch/wine" bash "$run" --print-env --config
ok 'Wine prefix check'

# --deps only reads.
bash "$setup" --deps > "$scratch/deps" || true
grep -Fq 'Found: umu-run' "$scratch/deps"
ok 'setup.sh --deps'
echo 'All script tests passed.'
