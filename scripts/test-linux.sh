#!/usr/bin/env bash
# Run from a native x86-64 Linux checkout. Only disposable test modules are loaded.
set -euo pipefail
cd "$(dirname "$0")/.."
if [[ $(uname -sm) != "Linux x86_64" ]]; then
    echo "Use a Linux x86-64 machine." >&2
    exit 1
fi
export CARGO_TARGET_DIR="$PWD/target"
cargo fmt --check
cargo fmt --check --manifest-path tests/fixtures/clap/Cargo.toml
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
cargo test --locked --release
cargo build --locked --release
export MUSIC_TEST_EXE="$PWD/target/release/music-project"
export MUSIC_TEST_FIXTURES="$PWD/target/linux-host-fixtures"
build="$PWD/target/linux-fixtures"
vst=$(cargo metadata --format-version 1 --locked --filter-platform x86_64-unknown-linux-gnu |
    python3 -c 'import json, sys
print(next(p["manifest_path"] for p in json.load(sys.stdin)["packages"]
           if p["name"] == "vst3" and p["version"] == "0.3.0"))')
cargo build --release --locked --manifest-path "$vst" --example gain --target-dir "$build"
cargo build --release --locked --manifest-path tests/fixtures/clap/Cargo.toml --target-dir "$build"
for name in gain notes; do
    mkdir -p "$MUSIC_TEST_FIXTURES/$name.vst3/Contents/x86_64-linux"
done
cp "$build/release/examples/libgain.so" "$MUSIC_TEST_FIXTURES/gain.vst3/Contents/x86_64-linux/gain.so"
probe="$build/release/libprobe_effect.so"
cp "$probe" "$MUSIC_TEST_FIXTURES/notes.vst3/Contents/x86_64-linux/notes.so"
for name in probe exit stall noisy hold notes midi; do
    cp "$probe" "$MUSIC_TEST_FIXTURES/$name.clap"
done
xvfb-run -a cargo test --release --locked --test hosting -- --ignored --test-threads=1
cargo test --release --locked --bin music-project control_history -- --ignored --test-threads=1
if [[ ${MUSIC_TEST_AUDIO:-0} == 1 ]]; then
    cargo test --release --locked --bin music-project linux_output_smoke -- --ignored --nocapture
    cargo test --release --locked --bin music-project linux_host_switches -- --ignored --nocapture
fi
if [[ ${MUSIC_TEST_MIDI:-0} == 1 ]]; then
    cargo test --release --locked --bin music-project linux_midi_loopback -- --ignored --nocapture
fi
