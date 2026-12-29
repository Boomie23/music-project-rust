# Music Project roadmap

The first target is a native Windows beat studio that can turn an idea into a saved, editable song. Keep each release usable. Use [LYNX SHARE](https://github.com/Ka1-S/LYNX-SHARE) as the sole upstream reference for the Rust rewrite. Track behavior against its [status](https://github.com/Ka1-S/LYNX-SHARE/blob/main/docs/STATUS.md) and [workflow notes](https://github.com/Ka1-S/LYNX-SHARE/blob/main/docs/WORKFLOW_FL.md). The implementation here is original Rust.

## Version control

The active repository is [Boomie23/music-project-rust](https://github.com/Boomie23/music-project-rust) on the `rust` remote. Its main branch is public. The 12 commits through `47da775` passed the [Windows build](https://github.com/Boomie23/music-project-rust/actions/runs/52364862204) and [Linux preview build](https://github.com/Boomie23/music-project-rust/actions/runs/52364862268). Local Windows previews carry their own commit IDs.

The local baseline tag `v0.2.1` points to `541839e`. Before the 0.3 work, local and remote main matched at `a39065c`. A separate checkout rebuilt offline and passed 76 regular release tests. F1 and the Windows package identify the version and commit. See [rollback instructions](README.md#version-control-and-rollback).

## Feature priorities beyond the original milestones

Use the FL Studio workflow as the feature target and LYNX as the upstream rewrite reference. The percentages below cover only the initial milestones. Track broader coverage by working user tasks and their tests.

1. Instruments and sampling. The bank now includes 23 pitched voices and 12 drum sounds. Sampler playback supports non-destructive trim, root notes, reverse, one shot, gate, loop and ping-pong. Both editor sizes passed trim, cancel, apply and undo tests. Equal slicing maps up to 16 regions to consecutive notes on one channel. A stereo slice test verified project reopening and exact playback-to-WAV agreement. Detect hits and draggable boundaries support uneven slices. Detection uses amplitude rises and can miss overlapping attacks. A base WAV and up to 15 extra WAVs can share one channel with key ranges, velocity layers and independent playback settings. Tests cover multi-file drops, undo, both editor sizes, zone priority, portable presets and exact export playback.
2. Arrangement. Playlist lanes accept WAV drops, moves, copies, splits and clip settings for fades, gain, offset, length and mixer routing. A 44.1 kHz file split across a tempo change matched the unsplit mix at the 48 kHz export rate. The Playlist and Mixer share SONG volume and pan lanes. Headless checks at both editor sizes cover drawing, erasing and one undo per stroke.
3. Mixing and plug-ins. Each mixer channel has ten reorderable internal effect slots with bypass, wet blend and per-slot SONG automation. F11 adds one external instrument and up to ten source effects per channel, plus the master processor. Channels can feed other channels for nested groups. The output menu rejects cycles and the final bus stem includes routed sources once. Channel plug-ins use separate workers and delay compensation for live and offline audio.
4. Production workflow. Piano Roll Tools adds quantize, legato, chop, timing and pitch reflection, eight chord shapes and two strum directions. Windows now has sample browsing, project history, numbered saves and deferred recovery. Verify each feature through playback, save, reopen and export.

## Progress checkpoint · December 26, 2026

23 of 24 local implementation items across 0.1–0.5 are complete (96% rounded). Recording and interchange is at 6 of 6 (100%). Mixing and sound design is at 3 of 3 (100%). Plug-ins and project compatibility is at 4 of 4 for the initial scope (100%). These counts weight each local bullet equally. They do not measure feature parity with upstream. Hardware validation and the release gate remain open.

Windows GNU verification covers 124 regular automated tests including MIDI maps, linked sustains, F8 Quick Add, insert routing, automation, VST3 messages and exact mix reconstruction from stems. Simulated input passes count-in, timing compensation, overdub, trim, fade, undo, reopen and WAV checks. Device panel and take review tests run at 1050 × 690 and 1280 × 820. Twenty-three separate host integration checks passed. Physical loopback latency, microphone monitoring and MIDI hardware still need testing.

The Windows tools restore script checks WinLibs and restores cargo-nextest and cargo-audit alongside Flamegraph. The cached RustSec audit found no reported vulnerabilities in the 373-entry lockfile. Track two unmaintained transitive crates, `paste` via Metal and `ttf-parser` via egui. Neither advisory listed a fixed release.

## Windows development · December 29, 2026

- [x] Tap tempo with T or the Tap tempo button in the Windows Playlist timing editor. Average the last eight intervals. Ignore key repeats and accidental rapid taps. Start a fresh count on a new step or after a pause. Test 40–240 BPM bounds, both editor sizes, cancellation, multiple markers and undo. Formatting, strict Clippy and 218 offline debug tests passed.

The Windows build at `7f2c15a` passed 216 offline release tests. The background package check verified the embedded revision, executable checksum, help, all nine extracted files and the ZIP checksum without launching the DAW. Native playback, package launch and physical device checks are separate.

- [x] Pause SONG playback when a ruler or section jump goes past the last clip. Leave the cursor there for editing. The full demo with four section labels reopened and rendered byte-for-byte identically to the original, with 667,826 stereo frames at 48 kHz and a signal on both channels. Formatting, strict Clippy and 216 offline Windows debug tests passed. Hardware tests and native dialog checks remain open.

- [x] Jump between named sections with Alt+Left or Alt+Right. Ctrl-click a name to select whole placements across all lanes, skipping clips that cross the boundaries. Preserve the rests when duplicating and pasting. Repeated copies, selection changes, overlapping clips, undo, reopening, both window sizes and both ends of the Playlist passed. Formatting, strict Clippy and 214 offline debug tests passed.

- [x] Support Windows package inspection without starting the DAW. Use `-NoLaunch` to check the embedded build ID, help and SHA256. A local fixture passed and copies with a mismatched revision, incorrect checksum or missing shortcut entries failed. Reference WAV comparisons require normal package testing.

- [x] Add named sections to the Windows Playlist with Alt+M, ruler placement, click to jump and Shift-click to loop. Save project version 13 and migrate older files without modifying the source. Check section labels on MIDI import and export, including Unicode, simultaneous meter and tempo changes and off-grid markers. The selected WAV matched the corresponding full-song samples. Both editor sizes, 128 labels, strict Clippy, formatting and 212 offline debug tests passed. Device and opt-in checks remain separate.

- [x] Edit Playlist tempo and time signature at the playhead with Alt+T or at a specific step with Alt-click. Keep the loop and all clips in place. Apply a batch in one undo step. The Windows checks passed at both editor sizes, including loaded MIDI boundary events, draft cancellation, undo and redo. Save, reopen, WAV duration and MIDI round trips passed. Formatting, strict Clippy and 207 offline debug tests passed. The device panel test and opt-in checks were deferred.

Windows verification through `bf84701` passed 203 regular tests in debug, release and Nextest, plus all 31 opt-in release checks. Formatting, strict Clippy and the native Windows release build passed. Every PCM comparison matched. All buffer requests delivered 480 frames at 48 kHz. The first device switch test estimated one gap, then zero on repeat. Neither test reported late render blocks. The 808 rack missed 41 and 1 deadlines at 64 and 480 frames respectively, then 10 and 0 in isolation. Keep live listening, physical input and output latency, controller and native dialog verification open.

Next Windows checks

- [ ] Measure microphone and MIDI alignment using a real controller, sustain pedal and physical loopback. Compare the measured offset with the F10 callback period and separately reported plug-in latency.
- [ ] Check the native Save As and mixer chain dialogs at both window sizes. Test overwrite cancellation, then reopen the project and verify the external modules remain connected.
- [x] Run a silent 13-channel rack on the default output, an alternate output and the default again while editing velocity, delay, pan and clipper mix in the editor. Report the longest callback interval, preceding work and peak work in F10. The first 24-second pass completed 727 updates with all 13 channel meters active and the master at zero. Windows supplied 480 frames at 48 kHz. The three runs had 1, 1 and 0 late callbacks and 3, 0 and 0 estimated gaps. The longest interval was 21.65 ms, with 21.64 ms spent inside the preceding callback. This time includes any scheduling pauses. Formatting, strict Clippy, 204 debug tests and three Windows output checks passed.
- [ ] Compare audible glitches during sustained editing with the F10 readings. The automated test mutes the master and cannot establish whether a gap was audible.

- [x] Copy built-in effect chains in the Windows mixer and save portable .chain presets. Review dropped files, replace or append in the draft and commit with one undo step. Test all ten slots with full wet-mix automation, invalid files, overflow, bypass, selection, cancel and undo. Formatting, strict Clippy and 203 debug tests passed at this milestone.

- [x] Make Windows ZIP packaging repeatable with `./scripts/package-windows.ps1 -Archive`. Test the package and extracted copy, compare all nine files and both stereo renders, and generate a checksum beside the ZIP.

The Windows 35-sound build passed 201 tests in debug, release and Nextest, plus 25 plug-in checks, three device checks and three timing checks. All PCM comparisons passed. Switching between two Windows outputs at 480 frames and 48 kHz reported no gaps. The 13-channel rack missed 3, 1, 0 and 1 deadlines in four 64-frame runs and none at 480. These are elapsed-time measurements. Listening and physical loopback remain open.

- [x] Add Soft clipper, Auto pan and Phaser for nine built-in slot effects. Verify gain and peak limits, stereo power, phaser state reset, automation, order, bypass, reopening and exact WAV playback. F8 and the chain editor passed at both sizes. Formatting, strict Clippy and 201 debug tests passed.

- [x] Add Bright Piano, Harp, Vibraphone, Clarinet, Soft Brass and Reese Bass. All 35 sounds are available from the Browser and F8. Tests cover two octaves, soft and hard strikes, decay, slides, MIDI programs, save, reopen and sample-exact export. Trimmed the detuned piano string after the first upper-register decay test. Formatting, strict Clippy and 197 debug tests passed.

- [x] Raise Playlist capacity to 32 lanes in project version 12. Older projects retain their eight lanes. Page through eight rows or scroll the names one lane at a time. Tests cover editor moves and WAV drops at both sizes, legacy saves, corrupt rows, synthetic FLP import, simultaneous playback on all lanes, and the same mix on the first and last pages. Formatting, strict Clippy, 196 debug tests and 19 local host checks passed, including frame-accurate delayed rolls sent to both CLAP and VST3 on lane 32.

- [x] Raise the project limit from 32 to 128 patterns. Search placed, unplaced and empty patterns in F3 and jump eight results with Page Up and Page Down. Both editor sizes passed. The 128th pattern reopened and produced identical PAT and SONG WAVs. An attempted 129th pattern left the save intact. Formatting, strict Clippy and 192 debug tests passed.

- [x] Add Alt+H Humanize. Change velocity and delay independently, with an option to keep chords together and a repeatable preview. Tests cover 128 variations, separately accented hits, ties, selection, cancel, undo, redo and reopen at both editor sizes. Formatting, strict Clippy and 190 debug tests passed.

- [x] Add per-note timing and rolls in the Windows Piano Roll. Alt+R previews up to eight hits per sixteenth with 24 timing positions. Notes use the swung step boundaries in PAT and SONG. Project version 11 imports earlier notes with one attack and no delay. MIDI imports starts at 96 PPQ, recognizes matching rolls and keeps different velocities separate. End times and cross-pattern ties still use the step grid.

Formatting, strict Clippy and 188 debug tests passed. The two editor sizes cover selection, preview, cancel, apply and undo. Tests check external instrument event order across rate and tempo changes, MIDI round trips, migration, invalid timing data and sample-exact WAV output.

## Windows development · December 28, 2026

- [x] Show the applied request, delivered frame count and completed callback total in F10. A local clipboard report includes build and output timing readings and omits device and project names.

The Windows Rhythm fill and F10 preview passed formatting, strict Clippy, 182 tests in debug, release and Nextest, 24 host checks, three device checks and three timing checks. Copy stats reported the applied Auto setting while 64 was pending and omitted names on both editor sizes. A 64-frame request and one output switch each flagged one possible underrun. The isolated rerun flagged none. Every request delivered 480 frames at 48 kHz.

The 13-channel rack met all deadlines at 64 and 480 frames and matched PCM. The demo stress sweep missed 32, 5, 1, 0, 1, 0 and 0 deadlines at 64, 128, 256, 480, 512, 1024 and 2048 frames. The 64-frame pair missed 11 alone and zero with export. All PCM checks passed. These results vary with scheduling and leave physical latency unverified.

- [x] Add Windows render-thread CPU timing alongside elapsed time for complete benchmark passes. Exercise all nine 808 sounds and four additional instruments in one 13-channel rack. Keep the timing probes in opt-in production tests, outside the audio callback.

- [x] Add Rhythm fill to the Windows Rack. Set hit density, rotation and accents, listen through a temporary pattern, then fill gaps or replace the active channel in one undo step. Tests cover both window sizes, all 256 hit and rotation settings, note limits, tied notes, cancel, transport restoration, save and reopen, and sample-exact preview to WAV.

- [x] Clear subnormal filter tails on channel and bus EQ, the channel low-pass filter and delay feedback. Two regressions first reproduced residual state on silence. All 177 debug tests and strict Clippy passed after the repair. The Windows demo WAV matched the previous preview byte for byte.

Timed the same release workload in alternating order with the previous and revised mixers. All PCM checks passed. In the 64-frame sweep the old mixer missed 74 and 133 deadlines and the revised mixer missed 213 and 18 out of 10,435 per run. At 480 frames the counts were 1 and 6 versus 10 and 2 out of 1,392. The silence fix is verified. These runs show no consistent timing improvement.

The 29-sound build passed formatting, strict Clippy, 174 tests in debug, release and Nextest, the release build and 28 separate host, device and timing checks. Both editor sizes reached all instruments. Project reopening, stereo export, MIDI programs and pitch slides passed. Three silent routes used 480 frames at 48 kHz with no estimated underruns.

All seven offline block sizes matched the reference PCM. The first run missed 24, 2, 8 and 4 deadlines at 64, 128, 256 and 512 frames respectively. It missed none at 480, 1024 or 2048. A separate 64-frame comparison missed 13 of 10,435 blocks alone and 54 during concurrent export. On repeat, the seven block sizes missed 29, 1, 5, 16, 6, 2 and 0 deadlines in ascending order. The 64-frame comparison missed 28 alone and 90 with WAV export. Timing at the driver's 480 frames also varied. Keep driver and physical loopback checks open.

- [x] Add Finger Bass, Tine Piano, Muted Guitar and Pulse Lead with velocity response, pitch slides and General MIDI program mappings. Keep the 16-channel project limit separate from the 29 Browser sounds.

- [x] Add Slide to next for Windows Piano Roll bass lines and other pitched built-ins. Connect selected notes to the next channel start, show pitch changes on the grid and keep the result editable as ordinary lengths and slides. Keep the destination attack and reject ambiguous targets or out-of-range bends in one operation.

- [x] Start a blank 808 rack or preview and add a custom subset to the current project. Both editor sizes passed cancel, undo, redo, channel capacity and unsaved project checks. Reopening the starter and rendering all nine voices matched the original stereo playback sample for sample.

- [x] Add an original synthesized 808 bank with Sub, Punch and Dirt basses plus six drum voices. Keep the existing Bass sound. Prepare independent previews before the audio callback to support more than 16 sounds without changing the project's 16-channel limit.

The Windows 808 build passed formatting, strict Clippy, 167 tests in debug, release and Nextest, the release build, 24 plug-in checks and four device and timing checks. Both editor sizes passed. Preview tests exercised all 25 bank entries. Bass tests covered octave tuning and slides. New voices matched playback after reopening and export. Silent switching showed no estimated underruns. All seven render sizes matched the reference without missed deadlines. Concurrent export missed 1 of 10,435 deadlines at 64 frames. Listening tests remain open.


- [x] Add Piano Roll zoom, panning, an overview strip and selection focus. Keep edits, seek positions and velocity handles on absolute steps. Exercise both editor sizes and all eight pattern lengths at every snap setting.
- [x] Paint and erase Piano Roll notes with continuous strokes, preserve same-key sustains and apply scale lock. Interpolate velocity and slide changes on selected notes in either direction. Verify one undo per stroke and compare playback with an exported WAV after reopening.
- [x] Fit a WAV placement to the current tempo map or reverse a trimmed region on a worker. Separate shared sources only for the processed placement. Verify exact boundaries after a split, stereo alignment, rejected edits, cancellation, undo, reopening and export. Refit manually after changing tempo.
- [x] Edit built-in and external insert wet curves in the Windows Playlist. Ramp, copy, paste and clear selected bars. Cover the first and last step, incompatible paste, a removed insert, project changes, undo, save, reopen and sample-exact loop export.
- [x] Resample PAT or selected SONG bars directly to a new sampler channel. Use WAV export processing, retain stereo, check the project size budget and leave existing notes alone. Limit captures to 30 seconds. Test cancellation, silence, invalid ranges, missing hosts and a full rack.
- [x] Place chords directly on the Piano Roll with Alt+C. Preview eight fixed shapes, seven-note scale triads and sevenths, and inversions. Refuse overlaps and out-of-range keys, keep ordinary editable notes, and test dragging, cancellation, undo and arpeggiating the result at both editor sizes.

Windows navigation passed formatting, strict Clippy and 152 debug tests. The editor tests zoomed into step 128, placed a note, undid the edit and focused on a selection.

Painting brought the Windows debug suite to 154 passing tests. Reverse strokes kept long notes intact and respected scale lock. The selected-note velocity regression test exercised both sizes and confirmed playback matched the WAV after reopening.

The clip processing update passed formatting, strict Clippy and 157 Windows debug tests. A split 44.1 kHz stereo ramp fitted the exact song frame count. A first pitch check missed ramp resets spread over two frames during resampling. Counting rising zero crossings verified the expected period. Both editor sizes passed cancellation, stale result rejection, retry and undo checks.

Playlist effect automation passed formatting, strict Clippy and 159 debug tests. The editor tests included a bypassed external insert and a built-in effect. The saved project rendered the selected bars identically to playback.

Resampling passed 162 Windows tests in debug and release, formatting, strict Clippy, a release build and 18 host checks. A VST3 instrument through CLAP insert and master processors matched Loop WAV sample for sample. The original arrangement rendered identically after adding a sampler and reopening.

The six December 28 updates together passed formatting, strict Clippy, 164 tests in debug, release and Nextest, a Windows release build, 24 plug-in checks and four device and timing checks. The stamp tests covered inversions, all scale roots, drag direction, collisions, Esc, undo and arpeggiation. A shortcut handler initially failed to compile because it read the key before declaring the helper. Moving the helper above the handler fixed the build.

Silent output and switching between two Windows endpoints reported 480 frames at 48 kHz, no late plug-in blocks and no estimated underruns. All seven offline sizes matched the reference PCM. Two 64-frame blocks ran late in the sweep. The separate short-block test missed 3 deadlines alone and 4 during WAV export out of 10,435 blocks in each run. These measurements do not establish physical round-trip latency or audible performance.

## Windows development · December 27, 2026

Feature development has resumed exclusively on Windows. The previous Windows and Linux builds of e4cff2e passed on GitHub.

- [x] Add a local WAV browser with pinned folders, search, dry preview, waveform, background loading and one-step add or replace. Headless checks at 1050 × 690 and 1280 × 820 cover cancellation, invalid files, a full rack and undo. A stereo sample reopened and rendered after removing the source. Check audible previews on a physical output.
- [x] Place WAVs from the browser directly on the Playlist with Ctrl+Enter. Shift-click shares the embedded audio across placements and adjusts the clip length for local tempo. Each placement takes one undo step.
- [x] Arrange mixed sections of pattern and audio clips with box selection, Ctrl-click, Ctrl+A, move, nudge, copy, cut, paste, duplicate and delete. Retain linked patterns and share embedded WAVs. Reject a blocked or out-of-range group as a single operation. Automation and tempo maps remain at their song positions.
- [x] Add pattern naming, color, search, Make unique and Split by channel. Keep the original pattern available and preserve other placements. Preserve the lane for tied parts. Reject splits with competing ties or insufficient lanes or slots. Pattern labels and colors are optional version 10 metadata.
- [x] Add a Windows Rack graph for velocity, pitch, length and slide. Draw or reset across multiple steps with one undo per stroke. Add non-destructive fills and rotate the selected channel within a bar.
- [x] Add Windows Piano Roll scale guides, optional scale snapping and fitting, ghost-channel switching and a chord arpeggiator with a note preview. Keep the results editable and refuse collisions, tied chord notes and out-of-range pitches.
- [x] Export the Windows Playlist ruler selection with Ctrl+R or Loop WAV. Use the same song clock and trim after plug-in delay compensation. Keep Ctrl+E for the full song or pattern.
- [x] Add searchable project history, open as copy, numbered saves and a list of deferred recovery copies. History stays outside the song. Two simultaneous saves kept both versions. Tests at both editor sizes cover unsaved changes, missing projects and busy or damaged recovery files. A failed write during restore retains both drafts and schedules another attempt.

The Windows build with Loop WAV passed formatting, strict Clippy, 150 regular tests in debug, release and Nextest, 24 plug-in checks and four timing and silent device checks. Selected bars matched the full render sample for sample across tempo changes, long notes, automation, a VST3 instrument and CLAP channel and master processing. Bad ranges and missing processors left the existing WAV intact. The buttons and shortcuts were exercised at 1050 × 690 and 1280 × 820.

The PC delivered 480 frames at 48 kHz for every buffer request. Switching between two outputs and back showed no late plug-in blocks or estimated underruns. All seven render sizes matched the reference. Two 64-frame blocks ran late in the sweep. The separate 64-frame test missed 1 deadline alone and 6 of 10,435 while exporting.

Before Loop WAV, the four Windows editing updates passed formatting, strict Clippy, 148 regular tests in debug, release and Nextest, and 23 plug-in checks. The Rack graph and Piano Roll tools were exercised at 1050 × 690 and 1280 × 820. Two silent output checks saw 480 frames at 48 kHz for every buffer request, no late plug-in blocks and one estimated underrun while switching devices.

Both offline timing checks ran twice. PCM matched the reference at all seven sizes on each run. Across the seven sizes, 3 blocks missed their deadlines on the first run and 40 on the repeat. During simultaneous WAV export, 340 and 2 of 10,435 blocks respectively ran late at 64 frames. Keep Auto as the starting point. Check sustained playback and simultaneous export on hardware before drawing conclusions about audible dropouts.

The Windows Playlist and pattern pass brought the debug suite to 143 tests. At both editor sizes it exercised group moves, overlap rejection, undo, search and splitting. The tests compared WAV samples after reopening a split pattern and after cutting and restoring a stereo clip group. A fast click after a dialog used to open the Piano Roll unexpectedly. Clip double-clicks now require the same placement.

Windows Preview 4 verification covered 136 standard tests in debug and release, 23 plug-in tests and four timing and silent output checks. The PC supplied 480 frames at 48 kHz for all seven buffer requests. Switching to a second output and back produced no estimated underruns or late plug-in blocks. All seven render sizes matched the WAV with no missed deadlines in isolation. During a simultaneous export, one of 10,435 blocks at 64 frames exceeded its deadline. Keep Auto as the starting point. Physical latency, monitoring and hardware MIDI still need checking.

## Linux preview · December 26, 2026

Linux x86-64 shares the core Rust engine, editing commands, song format and plug-in data with Windows. The Linux target is a private preview. See [Linux setup and testing](LINUX.md).

- [x] Compile a release for Linux on the Windows development PC and run it inside an isolated Debian 12 virtual machine. Launch under Xvfb with Mesa software rendering at 1280 × 820, resize to 1050 × 690 and exercise shortcuts. The virtual machine has no external network or physical devices.
- [x] Run all 128 standard Linux release tests plus 17 host and control checks. Include isolated CLAP and VST3 instruments and inserts, a CLAP X11 test view, native ELF scanning, orphan cleanup and crash recovery. The Windows GNU build passed 126 standard tests in debug and release, plus 23 plug-in checks. Both targets passed strict Clippy and formatting.
- [x] Test interchange. A Windows test project saved and reopened on Linux restored the native VST3 gain to 25% and produced identical PCM. The stereo demo on both platforms ran for 667,826 frames at 48 kHz. Only 550 sample values differed, each by one 16-bit step.
- [x] Exercise the ALSA sequencer with a virtual source, two channels and sustain. Test silent playback at Auto and 64–2,048 frames and switch outputs with the instrument, insert and master running. The original 64-frame request produced a 16-frame ALSA period and stopped. The new mapping requests four periods of hardware buffering. All sizes advanced on the virtual card at 44.1 kHz. Two additional timing checks matched offline PCM across seven block sizes and during concurrent export. The emulated CPU missed some deadlines, especially with small requests. Use Auto first.
- [x] Provide Linux build, test and private archive scripts and an Ubuntu workflow. Keep this platform checklist separate from the original 24 feature milestones.
- [ ] Verify on a real Linux desktop with Zenity dialogs, sustained playback, loopback latency, microphone capture, physical MIDI and third-party plug-in editors. Test XWayland and the Ubuntu workflow. Native Wayland without XWayland and Windows plug-in bridging are outside this preview.

## Windows preview checkpoint

The third Windows preview adds ten external inserts per channel, slot-level failure recovery, MIDI layers, keyboard splits, routed typing keys, portable racks and a way to locate missing processors before export. It reads .music versions 1–10, .sound versions 1–3 and .rack version 1. New projects save as version 10. Use Save As to preserve older files for rollback.

All 124 regular tests passed on Windows in debug, release and Nextest. All 27 opt-in release checks completed, including 23 plug-in checks. Outputs switched between two distinct endpoints at 48 kHz with 480-frame callbacks. The instrument, channel insert and master reported zero late blocks. The last switch back to the default device had one estimated underrun on the first run and none on a repeat. Actual latency, sustained load and audible quality still need measurement.

### External instruments · Windows integration

F11 offers SONG wet automation on every external channel insert. PAT uses the manual setting. A delayed CLAP effect driven by an instrument matched the exported PCM during a wet ramp. The editor supports drawing, clearing, cancelling and undo at both tested window sizes. Direct automation of arbitrary plug-in parameters remains open.

The four integration tasks below passed. MIDI takes subtract channel and master latency before quantizing. Audio overdubs compensate channel latency separately from the manual device offset. Simulated tests check count-in alignment and both ends of a take. Live CC64 holds are recorded as note lengths. Ctrl+H ends playback and clears notes while preserving takes.

- [x] Run a synthetic instrument in a separate worker with deterministic note and velocity input. The Windows test checks a VST3 module plus CLAP notes and MIDI fallback. Ctrl+F8 now routes MIDI monitoring and recorded notes.
- [x] Deliver sample-timed note starts and releases. Reset sends explicit releases for held notes before processing the next block. Tests cover PAT and SONG loop boundaries, ties, live monitoring, tempo changes and a failed worker alongside a healthy channel.
- [x] Route the instrument through channel effects and groups. VST3 and CLAP test pulses match reference audio through automated level, pan, group effects and master processing. Reopen, missing modules, undo, stem alignment and preservation of existing files after host failure passed on Windows.
- [x] Verify both CLAP and VST3 builds of the unmodified DISTRHO SendNote example on Windows. The mono instrument plays through both speakers and reopens its default state. SendNote handles events at block granularity. Exact sample offsets are checked separately with the stereo probes. Keep all test modules outside the package.

### MIDI layers and splits

Ctrl+F8 routes each hardware input channel to a single destination, a pair of instruments or a pair separated by a split key. Version 10 stores these assignments. Route typing keys optionally plays the selected input across one octave of the computer keyboard. This preference lasts for the current project session. Both layers share the same recorded velocity and pedal release. A note that wraps around the pattern must fit on both tracks or the recorder skips the whole pair. Tests cover track removal, undo, legacy import, both window sizes and exact playback after reopening and export. A Windows integration test played CLAP and VST3 instruments together, on opposite sides of C4 and through release.

### Channel plug-in workflow

F11 copies individual instruments, inserts or complete external chains between tracks. The destination keeps its MIDI channel. Each pasted instance has its own recovery state. Missing visits active slots that prevent export, including slots with a zero wet slider and a nonempty SONG curve. Matching paths are offered for review only within the current project session.

Portable .rack version 1 saves a channel’s external instrument and inserts. Review and apply the sections independently in F11. Reopening requires explicit module selection. Regression checks cover malformed presets, atomic saves, both editor sizes and exact VST3 and CLAP gain, clipping and automation through reopened projects and stems.

### Next integration checks

Live failure recovery is per slot. A Windows test terminates the first of two inserts and checks that the instrument and second processor still play at the expected gain. Restoring the slot recovers the full chain. Export continues to reject unavailable active processors. Stereo stems use separate staging folders for concurrent renders.

- [x] Profile deadline misses at 64 frames, including contention during other Windows tasks. Three paired release runs of 10,435 blocks each averaged 14.17–14.60% alone and 16.73–18.18% alongside another WAV export. The 99.9th percentile reached 44.63% and all three pairs met their budgets. One earlier loaded run missed three deadlines. PCM matched throughout. The mixer skips redundant synthesis during hosted bounces and silent voice slots during playback. These wall-clock measurements include scheduling. A Windows administrator launch of Flamegraph captured 100,908 stack samples. This stripped GNU release shows raw addresses. Attribution of the rare spikes remains open.
- [ ] Test sustained MIDI chords and overdub alignment with a physical controller, a pedal and a measured audio loopback.
- [x] Expand F11 to ten external inserts per channel. Reopened VST3 and CLAP chains produce distinct, sample-exact reference mixes in both gain and clipper orders through two nested groups. The final bus stem begins at the expected frame. Project version 10 migrates the former slot with its wet curve. Incoming bus audio still uses the built-in chain.

## 0.1 · Playable first build

- [x] Generate drums, bass, keys and leads in Rust.
- [x] Play patterns, edit notes and velocities, place clips, and mix channels.
- [x] Save a project with its WAV samples, reopen it and render stereo WAV.
- [x] Cover timing, playback, WAV output and core editing with automated tests.
- [ ] Test live latency, device changes and the native file dialogs on a physical Windows PC.

The native Save As and Open dialogs passed a desktop project round trip on Windows. The test switched to a blank project in between and verified the original title, pattern, tempo and swing after reopening. Ctrl+O and Ctrl+Shift+S also opened the correct native pickers after the shortcut timing fix. A silent F10 route test opened two different Windows output endpoints and switched back, with an active CLAP effect. Both delivered 480 frames at 48 kHz. A failed switch preserved playback. Measure actual round-trip latency with a physical loopback before checking off this item.

## 0.2 · Make editing faster

- [x] Add 1–8 bar patterns with linked multi-bar Playlist clips, Rack pages and full-pattern rendering.
- [x] Add snap choices, note lasso, copy, paste, duplicate and transpose.
- [x] Add drag-to-replace samples, track naming, and drum choke groups.
- [x] Scroll and zoom the Playlist, move whole clips and loop ruler selections during playback.
- [x] Read version 1 projects and validate clip spans before saving version 2.
- [x] Write atomic recovery snapshots off the UI thread and offer abandoned sessions on startup.

F1 or ? opens the searchable [desktop user guide](GUIDE.md) with eight topics. Ctrl+F focuses the guide search while it is open. The guide and its shortcut page are generated as offline HTML for the Windows package. All eight topics fit at 1050 × 690 and 1280 × 820.

F8 and Ctrl+F open a searchable Quick Add panel for built-in sounds and embedded samples. Ctrl+F8 opens MIDI devices. L switches PAT and SONG in place.

Automated acceptance test passes. A four-bar melody and separate drum pattern span 32 bars. The test reopens the project and checks PAT and SONG WAV lengths and note onsets.

## 0.3 · Recording and interchange

- [x] Ship initial MIDI file exchange in 0.2.1. Open formats 0/1 into a fresh quantized project and export PAT or SONG as format 1. Tests cover swung ticks, running status, note lengths, empty bars and invalid input.
- [x] Add live MIDI and keyboard input with quantized pattern overdubs. Split held notes at the loop boundary and undo each take in one step.
- [x] Round-trip the six built-in pitched voices through MIDI program changes. Keep held notes on their original voice.
- [x] Preserve MIDI tempo and meter maps, controllers, program assignments and tied notes across pattern boundaries. Keep the 16-step editing grid and support earlier saves.
- [x] Add an F10 audio panel with buffer requests, an estimated underrun counter and opt-in input monitoring.
- [x] Add pattern-length microphone and line-in recording, count-in, trimming, fades and separate-channel overdubs.

For acceptance, record a vocal over a loop, check timing against a loopback signal, export stems, and reopen without the original source files. Stem export passes automated alignment, recombination, cancellation and repeated-export checks.

## 0.4 · Mixing and sound design

- [x] Add post-fader sends, Room and Hall reverb buses, three-band EQ, compressor, pre-fader sidechain and SONG volume and pan automation lanes. F9 opens the Mixer. Click FX to edit a channel or right-click its fader to draw automation. EQ and compression precede the reorderable channel chain. Reverb times are fixed.
- [x] Add volume envelopes, per-note slides, offline time stretching, stereo WAV sampling and portable sound presets. The Sound panel previews edits. The Slide lane edits a whole column or selected notes. Live audio takes remain mono.
- [x] Measure render parity, CPU budget and dropouts at multiple buffer sizes. A release render of the demo with internal inserts and sends matched the 16-bit WAV exactly at block sizes 64, 128, 256, 480, 512, 1024 and 2048. The first preview 3 sweep missed 29 deadlines at 64 frames and one at 1024. The repeat missed nine at 64, seven at 128 and six at 480. Separate 64-frame checks missed 16 blocks alone and none alongside a WAV render, then 31 alone and 16 alongside the render. Both runs matched the WAV throughout. The variation warrants longer testing before recommending a small buffer.

Two silent Windows runs used the demo with internal effects enabled and master at zero for 1.5 seconds per request. Auto and all six fixed requests delivered 480 frames at 48 kHz. Peaks were 34.9% and 89.3%, with zero estimated underruns or over-budget blocks in this test. Only the offline test exercised seven distinct sizes. Repeat on other drivers and run longer hardware tests before release.

## 0.5 · Plug-ins and project compatibility

- [x] Prototype CLAP and VST3 scanning in a separate process. F11 inspects Windows x64 PE and Linux x86-64 ELF exports without loading a library. Tests cover inert header fixtures, broken files, bundles and cancellation. No bridge is needed for discovery.
- [x] Implement plug-in hosting and test UI opening, preset recall, latency compensation, offline bounces and crash recovery using freely available test plug-ins.

One stereo CLAP or VST3 master processor runs in an isolated worker with bounded queues and a watchdog. F11 connects trusted effects, controls wet mix and bypass, opens compatible embedded Win32 or X11 editors and retries failed hosts. Nine opt-in checks use the vst3-rs gain example and a purpose-built CLAP delay to cover preset recall, live and offline alignment, exact reference mixes, failed export preservation, editorless parameter edits, undo and redo, console output, child exit, timeout and Windows cleanup when the parent exits abruptly. Four more checks use DISTRHO Meters and Latency. They exercise an actual edit in both hidden Win32 views, apply generic parameter overrides, reopen the saved preset, reset processing and reject unsupported mono buses. Test visible editors at different scales and with other plug-ins before distribution. See the external instrument checks above for later work. External sidechains, direct plug-in parameter automation and external processing of incoming group audio remain open.

- [x] Start a read-only FLP importer for tempo, pattern notes and Playlist placement using independently created fixtures. The review shows unsupported plug-ins and omitted material before importing muted placeholders. Test real user-authored files before claiming broad compatibility.
- [x] Review licensing before integrating third-party code or redistributing any plug-in. See the [engineering review](LICENSE-REVIEW.md) and offline inventory script. No SDK or plug-in is bundled. Final notices and package review remain open.

## Release gate

The third Windows preview passed formatting, strict Clippy, 124 debug and 124 release tests, Nextest, 23 separate release hosting tests and four release timing and device checks. See the Linux preview checkpoint above for the latest cross-platform regression totals. The demo WAV measured 48 kHz stereo, 13.913 seconds and a peak of 30,128 on the 16-bit scale. The development executable and WAV are in the ignored target directory.

Before a wider release, test the Windows package on a clean machine, verify keyboard access and display scaling, audit third-party notices and add signing.
