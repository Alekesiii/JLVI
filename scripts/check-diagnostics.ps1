<#
.SYNOPSIS
Type-checks the layer's diagnostics build, which no test and no release build compiles.
.DESCRIPTION
`cargo test` and the release build leave the `diagnostics` feature off, so the code under
`#[cfg(feature = "diagnostics")]` (well over a thousand places) can stop compiling without
anyone noticing until the next `cargo build --profile diag -p larp --features diagnostics`.
JLVI 0.1 went that way: a block of crates/larp-gpu/src/draw.rs had stopped compiling (E0502).
This script runs `cargo check` on that configuration: every crate of the workspace with its
`diagnostics` feature, tests included. It generates no code (it is not a release build).
Run it beside `cargo test` before a merge. It fails with cargo's exit code.
Extra arguments go to cargo (for example `--offline -j 2`). CARGO_TARGET_DIR is honoured.
.EXAMPLE
powershell -NoProfile -ExecutionPolicy Bypass -File scripts\check-diagnostics.ps1 --offline -j 2
#>
Set-Location -LiteralPath (Split-Path -Parent $PSScriptRoot)
# cargo reports progress on stderr; with output redirected, Windows PowerShell turns each
# line into an error record, so failure is judged by the exit code alone.
$ErrorActionPreference = 'Continue'
& cargo check --workspace --all-targets --features diagnostics @args
$code = $LASTEXITCODE
if ($code -ne 0) {
    Write-Host "check-diagnostics: FAIL (cargo exit code $code)"
    exit $code
}
Write-Host 'check-diagnostics: PASS'
exit 0
