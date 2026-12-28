# Figaro on Windows, one command — like `npm run dev`.
#
#   .\scripts\dev.ps1            build and start the window
#   .\scripts\dev.ps1 test       unit tests and the engine self-checks
#   .\scripts\dev.ps1 check      compile only, warnings are errors
#   .\scripts\dev.ps1 pilot      voice pilot (hold the dictation key, speak)
#   .\scripts\dev.ps1 -- ARGS    run the program with ARGS, e.g. -- engine status
#
# CARGO_BUILD_JOBS defaults to 4 (set it yourself to change), CARGO_TARGET_DIR to app\target.
param([Parameter(Position = 0)][string]$Mode = "run", [Parameter(ValueFromRemainingArguments = $true)][string[]]$Rest)
$ErrorActionPreference = "Stop"
$app = Join-Path $PSScriptRoot "..\app" | Resolve-Path
if (-not $env:CARGO_BUILD_JOBS) { $env:CARGO_BUILD_JOBS = "4" }
$target = if ($env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR } else { Join-Path $app "target" }
$exe = Join-Path $target "release\figaro.exe"

function Invoke-Cargo([string[]]$CargoArgs) {
    Push-Location $app
    try {
        & cargo @CargoArgs --release
        if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
    } finally { Pop-Location }
}

switch ($Mode) {
    "check" {
        # RUSTFLAGS replaces the rustflags in app\.cargo\config.toml, so the static runtime goes here too
        $env:RUSTFLAGS = "-D warnings -C target-feature=+crt-static"
        Invoke-Cargo @("build")
    }
    "test" {
        Invoke-Cargo @("test")
        Invoke-Cargo @("build")
        & $exe --engine-selftest
        exit $LASTEXITCODE
    }
    "pilot" {
        Invoke-Cargo @("build")
        & $exe pilot @Rest
        exit $LASTEXITCODE
    }
    "run" {
        Invoke-Cargo @("build")
        & $exe @Rest
        exit $LASTEXITCODE
    }
    "--" {
        Invoke-Cargo @("build")
        & $exe @Rest
        exit $LASTEXITCODE
    }
    default {
        Write-Host "Unknown mode '$Mode'. Use: run, test, check, pilot, or -- ARGS."
        exit 2
    }
}
