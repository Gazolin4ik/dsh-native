$ErrorActionPreference = "Stop"
$exe = Join-Path $PSScriptRoot "dist\dsh-native.exe"
if (-not (Test-Path -LiteralPath $exe)) {
    & (Join-Path $PSScriptRoot "build.ps1")
}
Unblock-File -LiteralPath $exe -ErrorAction SilentlyContinue
Start-Process -FilePath $exe -WorkingDirectory (Split-Path -Parent $exe)
