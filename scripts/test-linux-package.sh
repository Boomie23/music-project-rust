#!/usr/bin/env bash
# Exercise the extracted preview, including its executable bit, under a virtual display.
set -euo pipefail
cd "$(dirname "$0")/.."
archive=${1:?Pass the path to the freshly built .tar.gz}
name=$(basename "$archive" .tar.gz)
(cd "$(dirname "$archive")" && sha256sum --check "$name.tar.gz.sha256")
dest=$(mktemp -d target/linux-check.XXXXXXXX)
tar -xzf "$archive" -C "$dest"
cd "$dest/$name"
test -x music-project
test -s GUIDE.md
test -s LINUX.md
./music-project --version
./music-project --render-demo After-Hours.wav
python3 - <<'PY'
import array
import wave
with wave.open("After-Hours.wav", "rb") as wav:
    assert wav.getnchannels() == 2 and wav.getframerate() == 48000
    assert wav.getsampwidth() == 2 and wav.getnframes() == 667826
    data = array.array("h", wav.readframes(wav.getnframes()))
    assert len(data) == 2 * wav.getnframes()
    peaks = [max(map(abs, data[ch::2])) for ch in range(2)]
    assert all(100 < peak < 32767 for peak in peaks)
    print("Stereo demo", wav.getnframes(), "frames, peaks", peaks)
PY
LIBGL_ALWAYS_SOFTWARE=1 xvfb-run -a -s '-screen 0 1280x820x24' bash -euo pipefail <<'SH'
./music-project &
app=$!
trap 'kill "$app" 2>/dev/null || true' EXIT
id=$(timeout 60 xdotool search --sync --limit 1 --onlyvisible --all --pid "$app" --name "Music Project")
xdotool getwindowgeometry "$id"
xdotool windowfocus "$id"
timeout 10 xdotool windowsize --sync "$id" 1050 690
xdotool getwindowgeometry "$id" | grep '1050x690'
xdotool key F1 Escape F10 Escape F11 Escape
sleep 1
kill -0 "$app"
SH
