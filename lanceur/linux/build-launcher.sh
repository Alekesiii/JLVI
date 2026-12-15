#!/usr/bin/env bash
# Builds the JLVI launcher for Linux x86-64 from a source copy: the window (jlvi-lanceur, Tauri 2 / WebKitGTK) and
# the command line (jlvi-launcher). Release build, neutral source paths, stripped binaries.
#
# Usage: bash linux/build-launcher.sh OUTPUT_DIR [--tests]
# Environment: CARGO_TARGET_DIR (default: ../target beside the source), JLVI_IDENTIFIANT_VERSION (build id),
# JLVI_DEPOT_PUBLIC (public repository address, for the releases button), JLVI_COMMIT (full commit of the sources).
# Needs: rustup with the toolchain of rust-toolchain.toml, Node.js 22 with corepack (pnpm), and the GTK 3 /
# WebKitGTK 4.1 development packages (Ubuntu 22.04: libwebkit2gtk-4.1-dev libgtk-3-dev librsvg2-dev libssl-dev
# libayatana-appindicator3-dev libxdo-dev build-essential pkg-config). Build on the oldest supported distribution:
# the binaries need the glibc of the build machine or newer.
set -euo pipefail

die() { printf 'build-launcher: %s\n' "$*" >&2; exit 1; }

[[ $# -ge 1 ]] || die 'usage: bash linux/build-launcher.sh OUTPUT_DIR [--tests]'
out=$1
tests=0
[[ ${2:-} != --tests ]] || tests=1
src=$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/.." && pwd -P)
[[ -f $src/Cargo.toml && -d $src/jlvi-ui ]] || die "not a JLVI launcher source tree: $src"
[[ $(uname -m) == x86_64 ]] || die 'x86-64 Linux only'
export CARGO_TARGET_DIR=${CARGO_TARGET_DIR:-$src/../target}
mkdir -p -- "$out" "$CARGO_TARGET_DIR"
out=$(cd -- "$out" && pwd -P)
cargo_home=${CARGO_HOME:-$HOME/.cargo}

echo "== interface (ui/dist)"
(
    cd -- "$src/ui"
    corepack pnpm install --frozen-lockfile
    corepack pnpm run build
)
grep -q 'page de remplacement' "$src/ui/dist/main.js" && die 'ui/dist/main.js is the placeholder page'

# Neutral paths in panics and debug info: no build machine path, no user name.
export CARGO_ENCODED_RUSTFLAGS
CARGO_ENCODED_RUSTFLAGS=$(printf '%s\x1f%s\x1f%s' \
    "--remap-path-prefix=$src=jlvi" "--remap-path-prefix=$cargo_home=cargo" "--remap-path-prefix=$CARGO_TARGET_DIR=cible")

if ((tests)); then
    echo "== cargo test (debug)"
    cargo test --locked -p jlvi-core -p jlvi-cli -p jlvi-faux-larp -p jlvi-ui -- --test-threads=4
fi

echo "== cargo build --release"
cargo build --release --locked -p jlvi-cli -p jlvi-ui
rel=$CARGO_TARGET_DIR/release
for bin in jlvi-lanceur jlvi-launcher; do
    install -m 755 -- "$rel/$bin" "$out/$bin"
    strip --strip-all -- "$out/$bin"
done

echo "== checks"
for bin in jlvi-lanceur jlvi-launcher; do
    file -- "$out/$bin" | grep -q 'ELF 64-bit LSB pie executable, x86-64' || file -- "$out/$bin" | grep -q 'ELF 64-bit LSB executable, x86-64' ||
        die "$bin is not an x86-64 ELF"
    for leak in "$src" "$cargo_home" "$CARGO_TARGET_DIR" "${HOME:-/nonexistent}/" "/home/"; do
        if grep -aqF -- "$leak" "$out/$bin"; then die "$bin contains a build path: $leak"; fi
    done
    glibc=$(objdump -T -- "$out/$bin" | grep -o 'GLIBC_[0-9.]*' | sort -uV | tail -1)
    printf '%s: %s, needs %s\n' "$bin" "$(sha256sum < "$out/$bin" | cut -d' ' -f1)" "$glibc"
done
"$out/jlvi-launcher" --version
