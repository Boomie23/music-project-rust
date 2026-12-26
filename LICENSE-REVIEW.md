# Desktop dependency and plug-in review

Reviewed on December 24, 2026 for the private Rust development build. This inventory supports engineering decisions. Public distribution still requires a review of the final package and its notices.

## What this build includes

The Windows target uses the following direct dependencies from Cargo.lock. The expressions come from the installed package manifests.

| Dependency | Version | Declared license |
| --- | --- | --- |
| cpal | 0.15.3 | Apache-2.0 |
| eframe | 0.31.1 | MIT OR Apache-2.0 |
| hound | 3.5.1 | Apache-2.0 |
| midir | 0.10.4 | MIT |
| rfd | 0.15.4 | MIT |
| serde | 1.0.230 | MIT OR Apache-2.0 |
| serde_json | 1.0.157 | MIT OR Apache-2.0 |
| clap-sys | 0.6.0 | MIT / Apache-2.0 |
| vst3 | 0.3.0 | MIT OR Apache-2.0 |
| libloading | 0.8.9 | ISC |
| windows-sys | 0.61.2 | MIT OR Apache-2.0 |

The Windows child host uses [clap-sys](https://github.com/micahrj/clap-sys), [vst3-rs](https://github.com/coupler-rs/vst3-rs) with com-scrape-types 0.1.1 (MIT OR Apache-2.0) and [libloading](https://github.com/nagisa/rust_libloading). These declarations were checked against the installed manifests. Include applicable notices and check the provenance of the generated VST3 bindings before distribution. The opt-in test script builds the upstream gain example locally from Cargo's cache. Its code and the resulting binary are excluded from the package.

The separate `test-dpf.ps1` integration check builds Meters, Latency and SendNote from [DPF at 4238e1c](https://github.com/DISTRHO/DPF/tree/4238e1c7f0351bbe488d79f0899c540543ac7583) with [Pugl at 5e2621d](https://github.com/DISTRHO/pugl/tree/5e2621d714ddf1cb0f86e852f8ba5dffe04aa3a3). The upstream projects use ISC-style licenses. Retain the original notices in the local test checkout. Exclude these sources, embedded resources and binaries from distributions.

Run `powershell -NoProfile -File .\scripts\review-licenses.ps1` from the repository after restoring Cargo dependencies. This offline script filters the resolved graph for Windows GNU and writes `target/windows-license-review.csv`. The output includes build dependencies and candidate notice files. It does not determine which objects ship in the executable.

This run found declarations for all 191 resolved dependencies. The filename search found no matching notice files for 23 packages. Check their exact upstream releases before packaging. The CSV lists the exceptions. Check multiple-license expressions individually, particularly dpi, unicode-ident and epaint_default_fonts. The font crate includes separate texts for the emoji icon font, Hack, Noto Emoji and Ubuntu. Preserve the relevant copyright, permission and font notices when preparing a package. Review compiler runtime files separately.

## Linux preview · December 26, 2026

The Linux target shares the engine, GUI and host dependencies above, excluding rfd and windows-sys as direct dependencies. It adds libc 0.2.192 (MIT OR Apache-2.0) and x11-dl 2.21.0 (MIT) directly. These two crates already existed in the lockfile. Checked the resolved local manifests. ALSA, X11, graphics drivers and Zenity are supplied by the system. The private archive includes the application and documentation only.

After restoring the Linux target dependencies run `./scripts/review-licenses.ps1 -Linux` in PowerShell. The filtered inventory in target/linux-license-review.csv found declarations for all 206 resolved dependencies. Review the 21 entries without notice filename matches, font licenses, native runtime and applicable notices before distribution. The test modules, Debian test environment and build tools are excluded from the archive.

## Reference and scanner decisions

- [LYNX SHARE](https://github.com/Ka1-S/LYNX-SHARE/blob/main/LICENSE) publishes the GNU Affero General Public License version 3. Its documented behavior guides this original Rust implementation. No LYNX source, factory media, bundled plug-in or JUCE component was incorporated. Review the applicable licenses before reusing any upstream implementation or asset.
- The [CLAP interface repository](https://github.com/free-audio/clap/blob/main/LICENSE) and [current VST3 SDK](https://github.com/steinbergmedia/vst3sdk/blob/master/LICENSE.txt) publish MIT licenses. Retain the relevant copyright and permission notices if incorporating those materials. [Steinberg's licensing page](https://steinbergmedia.github.io/vst3_dev_portal/pages/VST+3+Licensing/Index.html) separately describes trademark use and exceptions for VSTGUI and mda. Check the exact SDK version and included files before adding a host.
- The current scanner uses Rust file reads only. It follows the documented [Windows VST3 bundle layout](https://steinbergmedia.github.io/vst3_dev_portal/pages/Technical%2BDocumentation/Locations%2BFormat/Plugin%2BFormat.html) and [PE export structure](https://learn.microsoft.com/en-us/windows/win32/debug/pe-format). The scanner and the separate opt-in host do not bundle a plug-in or the C++ SDK. Scanner tests use inert PE and ELF headers. Host tests build temporary native modules locally.
- Each third-party plug-in has its own license. A plug-in's availability for free download does not establish redistribution terms. Keep all test modules outside the repository and release package.
- The structural importer uses public file-layout descriptions for [FLP events](https://fileformats.org/audio/music-project/flp/fl24/events/), [notes](https://fileformats.org/audio/music-project/flp/fl24/notes/) and [Playlist items](https://fileformats.org/audio/music-project/flp/fl24/playlist-items/). The tests construct their own data. No third-party project, recording, plug-in state or library content is included.

## Still open before distribution

Check every distributed file against the final dependency graph, choose applicable license alternatives, gather missing notices, review attribution and trademarks, and confirm the project owner's distribution terms. The repository remains private.
