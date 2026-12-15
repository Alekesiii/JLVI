#!/usr/bin/env bash
# Starts the JLVI layer (the Windows jlvi.exe) under Proton (umu-run) or Wine.
#
# Adapted for JLVI from vodka v0.7.5 linux/run.sh (https://github.com/skuza-oss/vodka, GPL-3.0-or-later).
# JLVI adds --exec, used by the JLVI launcher: it runs a given core with the launcher's arguments and environment,
# converting absolute Linux paths in the arguments and in LARP_* variables to Windows paths (Z:\...).
set -euo pipefail
# shellcheck source=linux/common.sh
source "$(dirname -- "${BASH_SOURCE[0]}")/common.sh"

mode=play
prepare_mode=
print_env=0
game=
game_dir=
exec_core=
while (($#)); do
    case $1 in
        --exec)
            [[ $mode == play && -z $game ]] || die '--exec must come first.'
            mode="exec"
            shift
            exec_core=${1:-}
            [[ -n $exec_core ]] || die '--exec requires the path of the core (.exe).'
            shift
            break ;;
        --dry-run|--config|--prepare|--prepare-shaders|--translate)
            [[ $mode == play ]] || die 'Choose only one of --dry-run, --config or --prepare.'
            mode=${1#--}
            if [[ $mode == prepare ]]; then
                shift
                case ${1:-} in
                    full|balanced|fast) prepare_mode=$1 ;;
                    *) die '--prepare requires full, balanced or fast.' ;;
                esac
            fi ;;
        --print-env) print_env=1 ;;
        -h|--help)
            echo 'Usage: bash linux/run.sh [--print-env] [--dry-run] GAME_EXE_OR_DIR [-- jlvi run options...]'
            echo '       bash linux/run.sh [--print-env] --prepare full|balanced|fast GAME_EXE_OR_DIR'
            echo '       bash linux/run.sh [--print-env] --config'
            echo '       bash linux/run.sh [--print-env] --prepare-shaders|--translate GAME_DIR [-- options...]'
            echo '       linux/run.sh --exec /path/to/jlvi.exe ARGUMENTS...   (used by the JLVI launcher)'
            echo 'Preparation scans the game directory without starting gameplay.'
            echo 'Only --print-env skips Wine/Proton. --dry-run loads the title and stops after import binding.'
            echo 'JLVI_RUNNER=proton (default) or wine. JLVI_PRINT_ENV=1 makes --exec print instead of starting.'
            exit 0 ;;
        --)
            [[ $mode != prepare ]] || die '--prepare takes no additional arguments.'
            shift; break ;;
        -*) die "Unknown option $1. Put jlvi run options after --." ;;
        *) [[ -z $game ]] || die 'Pass one game path.'; game=$1 ;;
    esac
    shift
done

extra_paths=()
if [[ $mode == exec ]]; then
    [[ $exec_core == /* ]] || die '--exec requires an absolute Linux path.'
    export JLVI_CORE=$exec_core
    ((print_env)) || [[ ${JLVI_PRINT_ENV:-} != 1 ]] || print_env=1
    # Arguments: absolute Linux paths become Windows paths; the game directory is exposed to the container.
    args=()
    for arg in "$@"; do
        converted=$(to_windows_value "$arg")
        if [[ $arg == /* ]]; then
            path=$(realpath -m -- "${arg//\\//}")
            if [[ -d $path ]]; then extra_paths+=("$path"); else extra_paths+=("$(dirname -- "$path")"); fi
        fi
        args+=("$converted")
    done
elif [[ $mode == config ]]; then
    [[ -z $game && $# == 0 ]] || die '--config takes no game path or additional arguments.'
    args=(config)
else
    game=${game:-${LARP_GAME_EXE:-}}
    [[ -n $game ]] || die 'Pass the game executable or folder, or set LARP_GAME_EXE.'
    [[ $game != *$'\r'* && $game != *$'\n'* ]] || die 'Invalid game path.'
    if [[ $mode == prepare-shaders || $mode == translate ]]; then
        [[ $game == /* ]] || die 'Use an absolute Linux path for the game.'
    fi
    if [[ -d $game ]]; then
        [[ -f $game/game_scarlett_master.exe ]] || game=$game/game
        game=$game/game_scarlett_master.exe
    fi
    [[ -f $game && -r $game ]] || die "Game executable missing or unreadable: $game"
    [[ ${game,,} == *.exe ]] || die 'Choose the game executable (.exe) or its folder.'
    game=$(linux_path "$game")
    game_dir=$(dirname -- "$game")
    export LARP_GAME_DIR
    LARP_GAME_DIR=$(wine_path "$game_dir")
    if [[ $mode == prepare-shaders || $mode == translate ]]; then
        args=("$mode" "$LARP_GAME_DIR" "$@")
    elif [[ $mode == prepare ]]; then
        # Scan the same directory the Windows launcher uses, including archives
        # alongside the executable, even when passed a parent or the file itself.
        args=(prepare-shaders "$(wine_path "$game_dir")" --prepare-mode "$prepare_mode")
    else
        # Only the wrapper controls execution. The second separator belongs to
        # clap and everything beyond it is a literal argument for the title.
        for arg in "$@"; do
            [[ $arg != -- ]] || break
            [[ $arg != --execute && $arg != --execute=* ]] || die 'Do not forward --execute. Omit --dry-run to play.'
        done
        args=(run "$(wine_path "$game")")
        if [[ $mode == play ]]; then args+=(--execute); fi
        args+=("$@")
    fi
fi

preflight
export LARP_DATA_DIR LARP_CACHE_DIR LARP_SHADER_REPLACE
LARP_DATA_DIR=$(wine_path "$data")
LARP_CACHE_DIR=$(wine_path "$cache")
LARP_SHADER_REPLACE=$(wine_path "$shaders")
# Some Proton builds lose the Windows process's stderr. An explicitly
# empty override disables the extra log, including under Proton. The JLVI launcher
# keeps its own game log from the standard output, so --exec adds no file log by default.
if [[ $runner == proton && $mode != exec ]]; then
    export LARP_LOG_FILE=${LARP_LOG_FILE-"$cache/last-run.log"}
fi
# Check before linux_path resolves links. A redirected log must not
# truncate an unrelated file or block launch on a pipe.
if [[ ${LARP_LOG_FILE:-} == /* && ( -L $LARP_LOG_FILE || ( -e $LARP_LOG_FILE && ! -f $LARP_LOG_FILE ) ) ]]; then
    printf 'Skipping non-regular JLVI log: %s\n' "$LARP_LOG_FILE" >&2
    export LARP_LOG_FILE=
fi
if ((!print_env)) && [[ -n ${LARP_LOG_FILE:-} ]]; then
    printf 'JLVI log: %s\n' "$LARP_LOG_FILE" >&2
fi
# Match the desktop launcher's FSR search order for direct and legacy launches.
# An explicit override (including an empty value) always wins.
if [[ ! -v LARP_FSR_PATH ]]; then
    fsr_loader=amd_fidelityfx_loader_dx12.dll
    if [[ -f $bin/fsr/$fsr_loader ]]; then
        export LARP_FSR_PATH="$bin/fsr"
    elif [[ -n $game_dir && -f $game_dir/bin/fsr/$fsr_loader ]]; then
        export LARP_FSR_PATH="$game_dir/bin/fsr"
    fi
fi
# Every other LARP_* variable holding absolute Linux paths (folders, files, or lists separated by ';') is
# converted to Windows syntax. Windows paths and plain values pass through unchanged.
file_keys=' LARP_MNK_BINDINGS LARP_MFG_UNLOCKER LARP_LOG_FILE LARP_CRASH_LOG LARP_F10_SYNC_PATH LARP_LAUNCHER_SYNC '
while IFS= read -r key; do
    case $key in LARP_DATA_DIR|LARP_CACHE_DIR|LARP_SHADER_REPLACE|LARP_GAME_DIR) continue ;; esac
    value=${!key:-}
    [[ $value == *'/'* ]] || continue
    [[ $value != *$'\n'* && $value != *$'\r'* ]] || die "Invalid path for $key"
    mapped=$(to_windows_value "$value")
    [[ $mapped != "$value" ]] || continue
    IFS=';' read -r -a items <<< "$value"
    for item in "${items[@]}"; do
        [[ $item == /* ]] || continue
        path=$(realpath -m -- "${item//\\//}")
        if [[ $file_keys == *" $key "* || -f $path ]]; then
            extra_paths+=("$(dirname -- "$path")")
        else
            extra_paths+=("$path")
        fi
    done
    export "$key=$mapped"
done < <(compgen -e | grep -E '^LARP_[A-Z0-9_]+$' || true)
export VKD3D_CONFIG=${VKD3D_CONFIG-pipeline_library_app_cache}
if [[ $runner == proton ]]; then
    export STEAM_COMPAT_INSTALL_PATH=${STEAM_COMPAT_INSTALL_PATH:-$bin}
    expose_paths "$bin" "$shaders" "$data" "$cache" "$WINEPREFIX" "${extra_paths[@]}"
    if [[ -n $game_dir ]]; then expose_paths "$game_dir"; fi
else
    export WINEDLLOVERRIDES="${WINEDLLOVERRIDES:+$WINEDLLOVERRIDES;}d3d12,d3d12core,dxgi=n"
fi
export WINEDLLOVERRIDES="${WINEDLLOVERRIDES:+$WINEDLLOVERRIDES;}d3dcompiler_47=n"
# Pass a Windows path to avoid GE-Proton routing the CLI via a GUI shim
# which loses stdout and the process exit status.
cmd=("$command_path" "$(wine_path "$bin/$exe_name")" "${args[@]}")
if ((print_env)); then
    printf 'Runner=%s\nWINEPREFIX=%s\nLARP_DATA_DIR=%s\nLARP_CACHE_DIR=%s\nLARP_SHADER_REPLACE=%s\n' \
        "$runner" "$WINEPREFIX" "$LARP_DATA_DIR" "$LARP_CACHE_DIR" "$LARP_SHADER_REPLACE"
    if [[ $runner == proton ]]; then printf 'PROTONPATH=%s\n' "$PROTONPATH"; fi
    if [[ -n ${LARP_LOG_FILE:-} ]]; then printf 'LARP_LOG_FILE=%s\n' "$LARP_LOG_FILE"; fi
    if [[ -n ${LARP_FSR_PATH:-} ]]; then printf 'LARP_FSR_PATH=%s\n' "$LARP_FSR_PATH"; fi
    printf '%q ' "${cmd[@]}"
    printf '\n'
    exit 0
fi
mkdir -p -- "$data" "$cache" "$WINEPREFIX"
# Standalone use runs from the saves folder; the launcher already chose the working directory for --exec.
if [[ $mode != exec ]]; then cd -- "$data"; fi
exec "${cmd[@]}"
