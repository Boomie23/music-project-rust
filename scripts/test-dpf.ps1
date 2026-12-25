# Windows GNU only. Build independent, pinned test modules outside the package.
param([switch]$Fetch, [switch]$Release)
$ErrorActionPreference = 'Stop'
Push-Location (Split-Path -Parent $PSScriptRoot)
try {
    $source = 'target/dpf-dev'
    $build = 'target/dpf-build'
    $dpf = '4238e1c7f0351bbe488d79f0899c540543ac7583'
    $pugl = '5e2621d714ddf1cb0f86e852f8ba5dffe04aa3a3'
    if (!(Test-Path -LiteralPath $source)) {
        if (!$Fetch) { throw 'Run this script with -Fetch once to download DPF and Pugl.' }
        git clone "--revision=$dpf" --depth 1 --recurse-submodules --shallow-submodules https://github.com/DISTRHO/DPF.git $source
        if ($LASTEXITCODE) { throw 'Could not clone the pinned DPF source with recent Git for Windows.' }
    }
    foreach ($item in @(@($source, $dpf), @("$source/dgl/src/pugl-upstream", $pugl))) {
        $path = $item[0]
        $actual = git -C $path rev-parse HEAD
        if ($LASTEXITCODE -or $actual -ne $item[1]) { throw "Unexpected source revision in $path" }
        $changes = git -C $path status --porcelain --ignore-submodules=all
        if ($LASTEXITCODE -or $changes) { throw "Expected a clean test checkout in $path" }
    }
    cmake -G 'MinGW Makefiles' -S $source -B $build -DCMAKE_BUILD_TYPE=Release '-DCMAKE_SHARED_LINKER_FLAGS=-static -static-libstdc++ -static-libgcc' '-DCMAKE_MODULE_LINKER_FLAGS=-static -static-libstdc++ -static-libgcc' *> target/dpf-config.log
    if ($LASTEXITCODE) { throw 'DPF configuration failed. See target/dpf-config.log.' }
    cmake --build $build --target d_meters-clap d_meters-vst3 d_latency-clap d_latency-vst3 --parallel 4 *> target/dpf-build.log
    if ($LASTEXITCODE) { throw 'DPF build failed. See target/dpf-build.log.' }
    cmake -G 'MinGW Makefiles' -S tests/fixtures/sendnote -B target/sendnote-build -DCMAKE_BUILD_TYPE=Release '-DCMAKE_SHARED_LINKER_FLAGS=-static -static-libstdc++ -static-libgcc' '-DCMAKE_MODULE_LINKER_FLAGS=-static -static-libgcc -static-libstdc++' *> target/sendnote-config.log
    if ($LASTEXITCODE) { throw 'SendNote configuration failed. See target/sendnote-config.log.' }
    cmake --build target/sendnote-build --target d_sendnote-clap d_sendnote-vst3 --parallel 4 *> target/sendnote-build.log
    if ($LASTEXITCODE) { throw 'SendNote build failed. See target/sendnote-build.log.' }
    $profile = @()
    if ($Release) { $profile = @('--release') }
    cargo test --locked @profile --test external_host -- --ignored --nocapture --test-threads=1
    if ($LASTEXITCODE) {throw 'DPF host tests failed.'}
} finally {
    Pop-Location
}
