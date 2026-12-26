$ErrorActionPreference = "Stop"

# The MinGW linker cannot handle non-ASCII paths, so this machine keeps the
# Rust toolchain, MinGW and Cargo target directory on ASCII paths.
$env:CARGO_HOME = "C:\dsh-rust\cargo"
$env:RUSTUP_HOME = "C:\dsh-rust\rustup"
$env:PATH = "C:\dsh-mingw\mingw64\bin;C:\dsh-rust\cargo\bin;$env:PATH"
$env:TMP = "C:\dsh-target\tmp"
$env:TEMP = "C:\dsh-target\tmp"
$env:CARGO_TARGET_DIR = "C:\dsh-target"

New-Item -ItemType Directory -Force -Path $env:TMP | Out-Null
Set-Location $PSScriptRoot
cargo build --release -p dsh-native

$dist = Join-Path $PSScriptRoot "dist"
New-Item -ItemType Directory -Force -Path $dist | Out-Null
Copy-Item -LiteralPath "C:\dsh-target\release\dsh-native.exe" -Destination (Join-Path $dist "dsh-native.exe") -Force
Write-Host "Built: $(Join-Path $dist 'dsh-native.exe')"
