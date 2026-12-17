param(
    [switch]$Release = $true
)

if (!(Get-Command "cargo" -ErrorAction SilentlyContinue)) {
    Write-Host "Error: Rust (cargo) is not installed." -ForegroundColor Red
    Write-Host "Install Rust from https://rustup.rs/ and reopen your terminal."
    exit 1
}

$vsWhere = "${env:ProgramFiles(x86)}\Microsoft Visual Studio\Installer\vswhere.exe"
if (!(Test-Path $vsWhere)) {
    Write-Host "Warning: Visual Studio Build Tools were not detected (vswhere.exe missing)." -ForegroundColor Yellow
    Write-Host "If the build fails, install Microsoft C++ Build Tools (Desktop development with C++)." -ForegroundColor Yellow
}

$args = @("build")
if ($Release) {
    $args += "--release"
}

Write-Host "Building rvt-lint ($($args -join ' '))..." -ForegroundColor Cyan
& cargo @args

if ($LASTEXITCODE -ne 0) {
    Write-Host "Build failed." -ForegroundColor Red
    Write-Host "Common fix on Windows: install/repair Microsoft C++ Build Tools, then reopen PowerShell." -ForegroundColor Yellow
    exit $LASTEXITCODE
}

Write-Host "Build succeeded." -ForegroundColor Green
if ($Release) {
    Write-Host "Binary: $PSScriptRoot\..\target\release\rvt-lint.exe" -ForegroundColor Gray
} else {
    Write-Host "Binary: $PSScriptRoot\..\target\debug\rvt-lint.exe" -ForegroundColor Gray
}
