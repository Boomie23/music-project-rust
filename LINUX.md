# Music Project on Linux

This private preview runs natively on **x86-64 Linux** with an X11 desktop or XWayland. The Windows application and project format are unchanged. Keep your original .music file and use Save As for the first Linux copy.

## Try the preview

1. Copy the .tar.gz archive and its .sha256 file to a Linux computer. Keep both in the same folder. You can check the archive there with `sha256sum --check <filename>.tar.gz.sha256`, replacing the filename with your own.
2. Extract the archive on a Linux filesystem. Open a terminal in the extracted folder.
3. Run `./music-project`. Press **Space** to play. Press **F1** for the guide, **F10** for audio, **Ctrl+F8** for MIDI and **F11** for plug-ins. You can also launch a saved song with `./music-project "My Song.music"`.

The desktop needs OpenGL, X11 libraries and an ALSA output. Install [Zenity](https://manpages.debian.org/bookworm/zenity/zenity.1.en.html) for Open, Save As, export and folder dialogs. Keep the filename extension when saving. On a Debian 12 desktop, install missing runtime packages with

```sh
sudo apt update
sudo apt install libasound2 libx11-6 libx11-xcb1 libxi6 libxcursor1 libxrandr2 \
  libxkbcommon-x11-0 libgl1 libgl1-mesa-dri zenity
```

On Ubuntu 24.04 substitute `libasound2t64` for `libasound2`. On Wayland, enable XWayland. A native Wayland session without XWayland is outside this preview. For graphics troubleshooting try `LIBGL_ALWAYS_SOFTWARE=1 GALLIUM_DRIVER=softpipe ./music-project` on Mesa.

To test rendering without a desktop or sound device, run `./music-project --render-demo After-Hours.wav` in a writable folder. Use a fresh filename. Expect a stereo 48 kHz WAV lasting about 13.91 seconds.

## Sound, MIDI and recovery

- Start with **F10 → System default → Auto → Apply devices**. With PipeWire or PulseAudio, use the distribution's ALSA integration. A raw device can be exclusive. Try the system default if the device is busy.
- A fixed setting requests the frames per audio callback. The ALSA backend requests a buffer of four periods. Check the delivered size and load in F10. A small setting can produce dropouts. Return to Auto or try a larger value. Monitoring starts muted. Use headphones when testing a live input.
- For MIDI input the ALSA sequencer must be available. Connect the controller, open Ctrl+F8, refresh the list and choose the input. The typing keyboard and MIDI file import work independently of an external controller.
- Recovery snapshots use `$XDG_STATE_HOME/Music Project/Recovery` when the state directory is absolute. The default is `~/.local/state/Music Project/Recovery`.

## Moving a song between Windows and Linux

Projects use the same format, including embedded samples. Opening a song never automatically loads a plug-in. Install the matching **native Linux x86-64** build for each external instrument or effect. Windows DLLs and Windows VST3 binaries cannot be loaded by this host. Plug-in state compatibility depends on the vendor.

Use **F11 → Scan standard folders**. Put user plug-ins in `~/.clap` and `~/.vst3`. The scanner also checks the clap and vst3 directories under /usr/lib and /usr/local/lib, plus absolute entries in CLAP_PATH and VST3_PATH. Use a .clap shared library or a bundle such as `Example.vst3/Contents/x86_64-linux/Example.so`. Scans skip links. Scan a real folder directly if needed.

Use **Missing** to reconnect trusted modules before exporting. A helper process isolates crashes and runs with your permissions. It can access your files. For an incompatible X11 editor try **Controls**. Editors that need host timers or a VST3 Linux run loop may fail to open or update. No plug-ins or sound libraries ship in the archive.

## Build from a checkout

Install current stable Rust with Cargo, rustfmt and Clippy. In addition to the desktop packages, install the build and test dependencies on Debian or Ubuntu with

```sh
sudo apt install build-essential pkg-config libasound2-dev libx11-dev python3 xauth xvfb xdotool
cargo run --release --locked
```

From the repository root, `bash scripts/test-linux.sh` runs formatting, Clippy, debug and release tests, local CLAP and VST3 fixtures and control history. To include silent device switching and the virtual MIDI port test on a suitable system, run `MUSIC_TEST_AUDIO=1 MUSIC_TEST_MIDI=1 bash scripts/test-linux.sh`. These options are independent. The audio checks open the default output and a named output and request several buffer sizes.

Run `bash scripts/package-linux.sh` for a private archive under target. Pass the resulting archive path to `bash scripts/test-linux-package.sh` to check its checksum, demo audio, launch and resize under Xvfb. The Linux workflow performs these steps on Ubuntu. A package built on a newer distribution can require a newer system runtime.

## Verification limits

The local preview ran inside an isolated Debian 12 virtual machine on Windows. The desktop opened at 1280 × 820 and resized to 1050 × 690. Tests exercised the engine, file handling, a virtual MIDI source, virtual ALSA playback, plug-in helpers, an embedded CLAP test editor and crash recovery. Virtual devices cannot establish physical latency, microphone quality or real-time performance. Real hardware, native file dialogs, third-party Linux editor compatibility and distribution review remain open.
