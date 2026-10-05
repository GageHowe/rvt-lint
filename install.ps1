# Check for Rust
if (!(Get-Command "cargo" -ErrorAction SilentlyContinue)) {
    Write-Host "Error: Rust (cargo) is not installed." -ForegroundColor Red
    Write-Host "Please install Rust from https://rustup.rs/"
    exit 1
}

# Check for npm (needed for grammar)
if (!(Get-Command "npm" -ErrorAction SilentlyContinue)) {
    Write-Host "Warning: npm is not installed. You won't be able to run 'make grammar' equivalents." -ForegroundColor Yellow
}

Write-Host "Building rvt-lint..." -ForegroundColor Cyan
cargo build --release

if ($LASTEXITCODE -eq 0) {
    $binPath = "$PSScriptRoot\target\release\rvt-lint.exe"
    Write-Host "Build successful!" -ForegroundColor Green
    Write-Host "Binary location: $binPath" -ForegroundColor Gray
    
    $destDir = "$HOME\.cargo\bin"
    Write-Host "Installing to $destDir..." -ForegroundColor Cyan
    Copy-Item $binPath $destDir
    
    Write-Host "Installation complete! You can now run 'rvt-lint' from your terminal." -ForegroundColor Green
} else {
    Write-Host "Build failed. Make sure you have the 'C++ build tools' installed for Visual Studio." -ForegroundColor Red
    exit 1
}
