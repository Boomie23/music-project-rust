# Build disposable local test modules into target only. Run after cargo build.
param([switch]$Release)
$ErrorActionPreference = 'Stop'
Push-Location (Split-Path -Parent $PSScriptRoot)
try {
    $metadata = (cargo metadata --offline --locked --filter-platform x86_64-pc-windows-gnu --format-version 1 | ConvertFrom-Json)
    if ($LASTEXITCODE) {throw 'Restore Cargo dependencies first.'}
    $vst = $metadata.packages | Where-Object { $_.name -eq 'vst3' -and $_.version -eq '0.3.0' } | Select-Object -First 1
    if (!$vst) { throw 'VST3 bindings unavailable' }
    $target = Join-Path $PWD 'target\host-fixtures'
    cargo build --offline --locked --manifest-path $vst.manifest_path --example gain --target-dir $target
    if ($LASTEXITCODE) { throw 'Failed to build VST3 test module.' }
    cargo build --offline --locked --manifest-path tests/fixtures/clap/Cargo.toml --target-dir $target
    if ($LASTEXITCODE) { throw 'Failed to build CLAP test module.' }
    Copy-Item -LiteralPath (Join-Path $target 'debug\examples\gain.dll') -Destination (Join-Path $target 'gain.vst3')
    foreach ($file in 'probe.clap','exit.clap','stall.clap','noisy.clap','hold.clap','notes.clap','midi.clap','notes.vst3') {
        Copy-Item -LiteralPath (Join-Path $target 'debug\probe_effect.dll') -Destination (Join-Path $target $file)
    }
    $profile = @()
    if ($Release) { $profile = @('--release') }
    cargo test --locked @profile --test hosting -- --ignored --nocapture
    if ($LASTEXITCODE) {throw 'Host tests failed.'}
    cargo build --locked @profile
    if ($LASTEXITCODE) {throw 'Could not build the helper executable.'}
    cargo test --locked @profile --bin music-project master_control_history -- --ignored --nocapture
    if ($LASTEXITCODE) {throw 'Host control history test failed.'}
} finally {
    Pop-Location
}
