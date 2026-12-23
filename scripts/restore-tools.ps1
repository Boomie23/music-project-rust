# Dot-source from the repository root in PowerShell on x64 Windows.
$ErrorActionPreference = 'Stop'
$env:Path = "$HOME\.cargo\bin;$env:Path"
if (!(Get-Command rustup -ErrorAction SilentlyContinue)) {
    winget install -e --id Rustlang.Rustup --source winget --override '-y --default-host x86_64-pc-windows-gnu --profile default'
    if ($LASTEXITCODE) { throw 'Rustup installation failed' }
}
$toolchain = 'stable-x86_64-pc-windows-gnu'
if (!(rustup toolchain list | Select-String "^$toolchain ")) {
    rustup toolchain install $toolchain --profile minimal
    if ($LASTEXITCODE) { throw 'Rust toolchain installation failed' }
}
$env:RUSTUP_TOOLCHAIN = $toolchain
rustup component add clippy rustfmt
if ($LASTEXITCODE) { throw 'Rust component installation failed' }
$package = 'BrechtSanders.WinLibs.POSIX.MSVCRT'
function Find-WinLibsBin {
    Get-Item "$HOME\AppData\Local\Microsoft\WinGet\Packages\$package*\mingw64\bin\gcc.exe" -ErrorAction SilentlyContinue |
        Select-Object -First 1 -ExpandProperty DirectoryName
}
$bin = Find-WinLibsBin
if (!$bin) {
    winget install -e --id $package --source winget
    $bin = Find-WinLibsBin
    if (!$bin) { throw 'WinLibs GCC was not found' }
}
$env:Path = "$bin;$env:Path"
if (!(Get-Command flamegraph -ErrorAction SilentlyContinue) -or
    !(Get-Command cargo-flamegraph -ErrorAction SilentlyContinue) -or
    (flamegraph --version) -ne 'flamegraph 0.6.15') {
    cargo install flamegraph --version 0.6.15 --locked
    if ($LASTEXITCODE) { throw 'Flamegraph installation failed' }
}
if (Get-Command codex -ErrorAction SilentlyContinue) {
    codex mcp get context7 2>$null
    if ($LASTEXITCODE) {
        codex mcp add context7 --url https://mcp.context7.com/mcp
        if ($LASTEXITCODE) { throw 'Context7 registration failed' }
    }
}
