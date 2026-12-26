#!/usr/bin/env bash
# Package the private x86-64 preview. A cross-build can supply an already tested ELF.
set -euo pipefail
cd "$(dirname "$0")/.."
if (( $# == 0 )); then
    cargo build --release --locked
    binary=target/release/music-project
    "$binary" --version
elif (( $# == 1 )); then
    binary=$1
else
    echo "Usage: bash scripts/package-linux.sh [path-to-linux-binary]" >&2
    exit 2
fi
# ELF64 little endian, x86-64. Reject the wrong target before staging files.
if [[ $(od -An -tx1 -N7 "$binary" | tr -d '[:space:]') != 7f454c46020101 ||
      $(od -An -tx1 -j18 -N2 "$binary" | tr -d '[:space:]') != 3e00 ]]; then
    echo "Expected a Linux x86-64 executable" >&2
    exit 1
fi
version=$(sed -n 's/^version = "\([^"]*\)"/\1/p' Cargo.toml | head -1)
tag=$(git rev-parse --short=10 HEAD 2>/dev/null || echo source)
name="music-project-$version-$tag-linux-x86_64"
mkdir -p target
stage=$(mktemp -d target/linux-package.XXXXXXXX)
mkdir "$stage/$name"
cp "$binary" "$stage/$name/music-project"
cp LINUX.md GUIDE.md LICENSE-REVIEW.md "$stage/$name/"
(
    cd "$stage"
    # Set POSIX modes explicitly, including on an NTFS cross-build host.
    tar --owner=0 --group=0 --numeric-owner --mode=0755 -cf "$name.tar" "$name/music-project"
    tar --owner=0 --group=0 --numeric-owner --mode=0644 -rf "$name.tar" \
        "$name/LINUX.md" "$name/GUIDE.md" "$name/LICENSE-REVIEW.md"
    gzip -n "$name.tar"
    sha256sum "$name.tar.gz" > "$name.tar.gz.sha256"
    sha256sum --check "$name.tar.gz.sha256"
)
cp "$stage/$name.tar.gz" "$stage/$name.tar.gz.sha256" target/
echo "Created target/$name.tar.gz"
if [[ -n ${GITHUB_OUTPUT:-} ]]; then
    echo "label=$name" >> "$GITHUB_OUTPUT"
fi
