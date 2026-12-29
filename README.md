# Music Project

A native Windows and Linux beat studio and independent Rust rewrite of [LYNX SHARE](https://github.com/Ka1-S/LYNX-SHARE). This development build adds live MIDI and computer-keyboard recording alongside MIDI file exchange, multi-bar editing and automatic recovery. It uses egui for the editors, CPAL for audio, and the same Rust engine for device playback and stereo WAV rendering. The interface follows a familiar pattern-based workflow. The implementation and demo sounds are original.

Press **F1** or click **?** for the searchable offline [user guide](GUIDE.md). Start with [First project](GUIDE.md#first-project), [Shortcuts](GUIDE.md#shortcuts) or [Troubleshooting](GUIDE.md#troubleshooting).

The Windows package includes **User-Guide.html** and **Shortcuts.html**. Open either locally and use Ctrl+P in your browser to print. From a development checkout, run `./scripts/build-guide.ps1` to create both files under target.

## Linux preview

[Linux setup, plug-in paths and test instructions](LINUX.md) cover the private x86-64 preview. Extract the .tar.gz on Linux and run `./music-project`. Use X11 or XWayland, OpenGL, ALSA and Zenity. Start with **Auto** in F10. A fixed value requests a callback period. CPAL 0.15.3 on ALSA requests four periods of hardware buffering. Watch the actual callback size and estimated underruns.

The same editor and file formats run on both platforms. Use native plug-ins for each OS. Select **Missing** in F11 to reconnect after moving a song. A vendor’s plug-in state may be platform specific. Check the mix before continuing.

## First beat

1. On Windows, extract the zip and launch **Music-Project.exe**. On Linux, follow the [preview setup](LINUX.md). No installer is needed. The development build is unsigned.
2. Press **Space** to hear the starter loop. Choose **SONG** or press **F5** for the eight-bar demo. **Home** rewinds. **Click** toggles the metronome.
3. Press **F6** for the Channel Rack. Paint steps with the left mouse button and erase with the right. To hear only one instrument, right-click its green light. A normal click mutes or unmutes it.
4. Double-click an instrument name or click its miniature score for the **Piano Roll**. Drag across a row to draw a note. Drag a note to move it, drag its right edge to resize it, and right-click to erase. Use the wheel to scroll pitches. Edit the bottom lane to set the velocity of notes starting together.
5. Use **Clone** to make a variation, or **+** beside the pattern name for an empty pattern. Use the angle buttons to change which pattern is selected. Press **F5** and paint the pattern onto the Playlist. Right-drag erases whole clips. Every placed clip follows its source pattern.
6. Press **F9** to mix. Drag faders to change levels. Click a channel name to edit its pan, pitch, decay, low-pass cutoff and delay. Drag knobs vertically. Double-click to reset. The master fader affects both playback and export.
7. Click **Save** for an editable .music project. Use **Export WAV** to render the current PAT or SONG. Exports are stereo, 48 kHz, 16-bit, exactly the selected number of bars. Delay tails beyond the final bar are cut.

## Sounds and projects

On Windows, **Ctrl+Shift+N** opens a blank **808 Starter** at 140 BPM with six drum channels and three pitched basses. Scroll the rack to reach 808 Dirt. **Ctrl+N** still creates the standard eight-channel project.

To keep your current beat, open **F8 → Load 808 Kit** or click **Load…** above the Browser drums. Preview individual sounds, select a subset and click **Add to rack**. The entire selection must fit within 16 channels. Ctrl+Z removes the batch in one step. **New 808 project** starts fresh with just your selection and offers to save any unsaved changes first.

The Browser has 35 built-in sounds, with 23 pitched voices and 12 drum sounds. Click **808 Kit** above the drums to switch between drum banks and bring the new basses to the top. F8 searches all sounds in either bank. Click a sound to preview, click + to add a channel, or right-click to replace the selected channel's sound. Projects support up to 16 channels. Use the mouse wheel over the rack or mixer to see additional channels.

Try **Bright Piano** for percussive chords, **Harp** for broken chords and **Vibraphone** for a ringing metal tone. **Clarinet** has a reed tone, **Soft Brass** opens up on sustained notes and **Reese Bass** layers detuned harmonics over a steady low note. All six are synthesized in the engine without external samples.

Search **F8** for **Finger Bass** for a round plucked low end, **Tine Piano** for ringing chords, **Muted Guitar** for short rhythmic stabs or **Pulse Lead** for a sustained synth melody. These synthesized instruments work with the Piano Roll, Slide to next, project saves and stereo export. Use Save As before using these sounds in a project you also need to open in older builds.

**808 Kit** includes 808 Kick, Snare, Clap, Hat, Open Hat and Cowbell. Play 808 Sub for a smooth sustained low end, 808 Punch for a harder pitch drop or 808 Dirt for a saturated bass. They follow Piano Roll pitch and slides. New bass channels share choke group 8 and the two new hats share group 7. Turn Choke off for overlapping parts. Replacing a sound retains existing mixer settings. The original 808 Bass is unchanged.

All nine new sounds use original synthesis. No samples or plug-ins are required. Older builds cannot read projects or presets using these new sound names. Use Save As to keep a compatible original. MIDI exports use approximate bass programs and percussion keys. Export WAV to preserve the sound.

**Windows sample browser** — Press **Shift+F8** or click **Samples** next to Import WAV. Choose a folder, then search WAV filenames and subfolders in any word order. Click or use the arrow keys to preview the original mono or stereo file at quarter gain, outside the project mix. **Stop** ends the audition. **Enter** or double-click adds a channel. **Shift+Enter** replaces the selected channel’s built-in sound, retaining its mixer settings. Bypass an active external instrument first. **Esc** cancels. Adding and replacing each take one undo step. Save the project to keep the embedded audio even if the original moves.

Use **Pin folder** for up to 12 shortcuts in `%LOCALAPPDATA%\Music Project\Sample folders.json`. Pins stay on this PC. Opening a pin or clicking Refresh scans in the background. The scanner skips links, junctions and cloud placeholders. It stops at 10,000 WAVs, 50,000 entries or 16 levels of subfolders. Choose a smaller folder if the list is partial.

Drag a Browser sound or WAV onto a Rack or Mixer channel name or onto the selected waveform to replace the sound. The mixer settings and any custom name stay with the channel. Drop a WAV on the Playlist grid to arrange it directly. Drop elsewhere or use **Import WAV** to add a sample channel. Right-click a channel or Playlist track name to rename it. To cut off an open hi-hat when a closed hat plays, give both channels the same **Choke** number. Left-click cycles forward, right-click cycles back and Off restores overlapping playback.

**Playlist audio** Press F5 and drop one WAV on empty grid space. The left edge snaps to a sixteenth, and the clip takes enough steps to fit the recording. It feeds the selected mixer channel and its effects. Click a clip to select its channel. Drag to move, Ctrl-drag to copy, Shift-click inside to split or right-click to remove. Double-click to set mixer routing, gain, source offset, length and fades. Copies and splits share the embedded WAV. Removing a mixer channel moves its clips to the next surviving channel, or the previous one at the end.

Click **Automation** to draw the selected channel’s volume or pan below the Playlist. The arrows switch channels. Left-drag draws across grid steps. Right-drag erases. Each stroke has one undo step. Mixer and Playlist share the same SONG automation.

**Windows effect automation** Use the FX arrows above the lane to cycle through built-in and external insert wet levels. The Mixer, F11 and Playlist share the same curves. A wet curve can activate a plug-in whose manual wet value is zero. Bypass still takes priority.

**Edit automation by bar** Select bars on the Windows Playlist ruler. Rise or Fall draws a full-range ramp from the first to the last selected step. Copy bars and Paste bars transfer the curve between equal-length selections, including other channels. Volume and wet amounts share a 0–100% range. Pan copies only to Pan. Pasting and ramping pin neighboring steps to the nearest whole percentage. Clear bars removes only points inside the selection, so the surrounding points interpolate across the gap. These operations have one undo step. The automation clipboard clears on project changes.

Audio plays at the original rate in SONG and appears in mixer stems. Changing tempo moves grid boundaries without stretching the recording, so a placement can end early or contain silence. Each lane holds one clip at a time. Use another lane for overlapping recordings. Up to 512 audio placements share the project file limit.

Samples must be mono or stereo, 8–192 kHz, up to 30 seconds. WAV import keeps both stereo channels at 16-bit precision. Older embedded mono samples remain mono. Stereo tracks share one compressor detector. The project embeds the sample so reopening works even after the original is moved. Project files use versioned JSON with a 128 MB size limit. Save copies with Ctrl+Shift+S. The Windows save dialog supplies a default extension. A mismatched extension stops the save so the DAW cannot overwrite another file by changing its name. Click the project name at the upper left to rename it.

## Sound design

Select a channel in the Rack or Mixer and click **Sound**. Turn on the volume envelope to set attack, decay, sustain and release for new notes. A short sample or drum can finish before the envelope ends. **Audition** plays a preview. **Apply changes** keeps your edits as a single undo step.

**Sound → Zones** maps up to 15 extra WAVs over the base sample. Drop files together or click Add WAV. Click the map to test pitch and velocity. Each zone has its own note and velocity ranges, root, trim, direction and playback mode. Earlier rows take priority. Unmatched notes use the base, including its slice map. Stretch and slicing edit the base only.

**Save preset** writes a portable version 3 .sound file with the instrument, all embedded WAVs and mappings, pitch, voice decay, cutoff and envelope. Presets up to 128 MB are supported, including versions 1 and 2. **Open preset** previews it on the selected channel while keeping that channel's mixer, routing and automation. Saving a preset writes the file immediately, even if you later cancel the channel edit.

To stretch a sample, set the new length to 50–200% and choose **Stretch sample**. The worker aligns overlapping waveform segments across both channels to keep pitch approximately constant. Short transients and very large changes can introduce artifacts. The source must be at least 40 ms and the result must fit within 30 seconds. Applying replaces the embedded copy. The original WAV stays untouched.

## Keyboard shortcuts

| Shortcut | Action |
| --- | --- |
| Space / Home | Play or pause / Stop and rewind |
| F5 / F6 / F7 / F9 | Playlist / Channel Rack / Piano Roll / Mixer |
| Ctrl+N / Ctrl+O | New project / Open project |
| Ctrl+Shift+N | Start with all nine 808 channels on Windows |
| Ctrl+Shift+L | Windows Piano Roll · Slide to the next pitch |
| Alt+R | Windows Piano Roll · Delay notes and make rolls |
| Alt+H | Windows Piano Roll · Humanize velocity and timing |
| Ctrl+D | Windows Channel Rack · Open Rhythm fill |
| Ctrl+S / Ctrl+Shift+S | Save / Save a copy |
| Ctrl+Alt+S | Windows · Save a numbered version and continue editing it |
| Ctrl+Shift+O | Windows · Open Project history for recent projects and deferred recovery copies |
| Ctrl+I / Ctrl+E | Import WAV / Export WAV. Open Sound on a WAV channel for the Sampler, including trim, root pitch, reverse, held loops and up to 16 slices mapped to adjacent keys. Use Detect hits or drag individual slice boundaries. |
| Ctrl+R on Windows | Export the Playlist ruler selection to a stereo WAV. Shift-click the ruler for a single bar. |
| Alt+T or Alt+click the ruler | Windows Playlist · Edit tempo and time signature at the playhead or at a specific step |
| T in the tempo editor | Tap a beat to set the draft BPM |
| Alt+M or Alt+right-click the ruler | Windows Playlist · Name a section starting at the current or chosen bar |
| Alt+Left / Right | Windows Playlist · Jump to the previous or next section start |
| Ctrl+click a section name | Windows Playlist · Select the clips inside that section, with rests preserved for copying |
| Ctrl+Alt+R on Windows | Resample the pattern or selected song bars to a new sampler channel. Right-click Export WAV for the same action. |
| Ctrl+Shift+I / Ctrl+Shift+E | Open MIDI / Export MIDI |
| Ctrl+Alt+E | Export stems and a reference mix for PAT or SONG |
| Ctrl+Z / Ctrl+Y | Undo / Redo |
| Z S X D C V G B H N J M , | Audition the selected channel from its root through the next octave |
| F8 / Ctrl+F | Search instruments, drums, project samples and effects. Click or use arrows to audition, Enter to add or open FX, Shift+Enter to replace, Esc to cancel |
| Shift+F8 | Browse and audition WAV files from folders on Windows |
| Ctrl+Enter in the Windows sample browser | Place the WAV on a Playlist lane through the selected mixer channel. Shift-click for repeated copies that share the embedded audio. Click once to finish with a final copy, or press Esc or right-click to stop. |
| Ctrl+F8 | Choose a MIDI input and route, layer or split incoming channels |
| Ctrl+H | Stop playback and release held notes across all channels |
| L | Switch PAT / SONG in the current editor. Right-click PAT or SONG to jump to the Rack or Playlist |
| F10 | Choose audio devices, request an output buffer and adjust input monitoring |
| F11 | Choose a CLAP or VST3 instrument, channel effect or master effect |
| Shift+R | Record a microphone or line input onto a new channel |
| R | Start or finish a pattern take |
| F1 | Search the built-in guide or reload the demo |

## Plug-in discovery and controls

The [dependency and plug-in review](LICENSE-REVIEW.md) records licensing decisions and how to regenerate the Windows and Linux inventories.

Press **F11** to scan standard plug-in folders or pick a folder. Search results by path or format. Scanning checks Windows x64 PE or Linux x86-64 ELF exports without loading any library. **Select** a trusted module, check the path and choose **Load defaults**. This starts a separate process with your account permissions. Process isolation helps with crashes and hangs. It provides no security sandbox.

Use **Instrument** to play Piano Roll, Rack, typing keyboard and MIDI notes through one external instrument per channel. Pick a channel and set **MIDI out** from 1 to 16. This number controls the instrument's first note port. It does not send notes to external hardware. The instrument replaces the built-in voice until bypassed or removed. It needs one mono or stereo output and no audio input. Mono instruments feed both sides of the mixer. The host sends attacks, velocities and releases. Slides, controller messages, pitch bends and sustain are not forwarded to the plug-in.

**Channel effect** supports ten external stereo processors per channel. Select **+ Add**, pick a trusted module and choose **Load defaults**. Select a numbered insert to edit or replace it. **Earlier** and **Later** move the processor, its settings and its wet curve in one undo step. A × marks an inactive slot. The chain processes the channel's own instrument and Playlist audio before its filter, EQ, compressor, internal chain and fader. Signals arriving from other channels join later, so use the built-in effects to process an entire group. **Master** processes the final mix. External effects require one stereo input and output. All slots require 32-bit samples. Additional audio buses and external sidechains are unsupported. **Wet** blends time-aligned dry and processed signals. For a channel effect, choose **Automate wet**, draw a SONG curve by bar and click **Apply automation**. Right-click erases points. The curve interpolates on the sixteenth grid and survives preset edits. Removing the insert removes its curve in the same undo step. PAT uses the fixed Wet value. An insert with a curve stays active even if the slider is at zero. **Bypass** switches to direct playback. Browser auditions and hardware monitoring bypass these plug-ins. Audio take capture skips the external master.

Choose **Editor** for a compatible embedded Win32 or X11 editor. A separate instance opens while playback keeps using the previous settings. Close the editor to capture the preset and validate it in a fresh host. A successful edit is one undo step. **Cancel operation** discards the editor copy. Editors must support embedded windows and save their settings in the processor state. The host accepts plug-in resize requests and supports both shared and separate VST3 controllers. The editor processes silence, so live meters inside it will stay quiet. A plug-in that changes its latency or port layout during playback needs to be reconnected.

Choose **Controls** for a searchable list of up to 512 writable parameters. It works with editorless effects such as the test VST3 Gain processor. Sliders show a percentage of the parameter range. Stepped controls snap to allowed values. **Reset** sets a parameter to its default. **Apply controls** tests the changed settings in a fresh host before replacing the current mix. The changes form one undo step. Cancel or Esc discards the draft.

**Copy instrument** copies settings into an empty instrument slot on another track. It keeps the destination MIDI channel. **Copy insert** or **Copy chain** followed by **Append** adds independent effects, including wet automation. Select a different track in the same F11 panel to copy across channels. Pasting never replaces an existing slot. An entire chain must fit. One undo removes the paste, and switching projects clears the clipboard.

**Save rack** on either F11 channel tab writes a portable `.rack` preset with the instrument, its MIDI output, the ordered external inserts, their settings and SONG wet curves. **Open rack** or drop the file on a channel to review it. Check the sections to replace and choose **Apply rack**. The other sections, notes, samples, internal mixer settings and MIDI input assignments stay intact. The effects option replaces the entire external chain. Undo restores the previous settings. Imported plug-ins start disconnected and require the usual file review. The file contains no host paths or plug-in binaries.

The project stores each plug-in ID, state up to 4 MiB, control overrides, bypass and mix. Module paths are session-only. On reopen, disconnected instruments are silent and disconnected effects pass dry audio. In **F11**, **Missing** cycles through active slots that block export. Orange insert numbers need attention. Select a matching trusted file, check the path and choose **Restore saved plug-in**. When the same plug-in has already been connected in this project, **Review matching file** can show its path again. You still decide whether to load it. A failed insert passes delayed dry audio while the instrument and remaining effects continue. A failed instrument goes silent. **Retry** starts a fresh process with the saved state. Windows closes the helper if the DAW exits unexpectedly. Plug-in console messages are kept separate from audio data. WAV and stem exports require each active plug-in to be connected or explicitly bypassed. WAV and the reference mix compensate reported latency. Individual stems stay pre-master.

Live processing uses 256-frame packets with at least 2,048 frames of buffering plus the combined instrument and insert latency. The total reported delay per channel is limited to 384,000 frames. Late blocks use delayed dry audio. Live channels align to the slowest channel. Master latency is additional. Bypass external processing for lower tracking latency. F11 shows channel delay and late blocks. Hover over the connected master effect for the buffer size, reported latency, completed blocks and module path. Run `./scripts/test-host.ps1` on Windows for opt-in integration checks using local fixtures. Generated test DLLs stay under target.

To check third-party editors on Windows x64, install recent Git for Windows, CMake and the WinLibs GNU C++ tools. Run `./scripts/test-dpf.ps1 -Fetch` once. This downloads pinned [DPF](https://github.com/DISTRHO/DPF) and Pugl sources into the ignored target directory. Repeat with `./scripts/test-dpf.ps1` or `./scripts/test-dpf.ps1 -Release` from the local checkout. The tests click a hidden Meters editor in each format, reload the changed color in a fresh host, check audio and reject mono Latency modules. No system plug-in installation is required.

The scan skips linked paths and stops at 16 directory levels, 50,000 directory entries, 4,096 candidates or 30 seconds. A timeout or cancelled scan leaves the previous list in place. The command-line form `music-project.exe --scan-plugins "folder"` emits JSON on redirected standard output.

## Mixer inserts and automation

Press **F9** and click **FX** above a channel, or search for an effect with **F8**. Playback previews changes while the panel is open. **Apply changes** keeps the whole edit as one undo step. **Esc** cancels. Resetting the insert leaves automation in place.

**Group routing** In F9 → FX → EQ & sends, select an **Output** channel instead of Master. Several sources can feed a single channel, including a channel that already plays notes. The FX button shows the destination. Each source goes through its fader and pan before the destination EQ, compressor, chain and fader. Channel sends still feed their shared returns. Group faders and pan affect the combined level. The menu excludes feedback paths. Muting a group mutes its inputs. Soloing a source keeps its path to Master. Removing a destination reconnects its sources to Master.

The three-band EQ feeds a compressor with adjustable attack, release, threshold and wet mix. Set the ratio above 1:1 to enable compression. Choose **Sidechain from** to let another channel drive the detector. It listens to the source’s own signal after EQ, before compression, fader and routed inputs. Set a source's fader to zero for silent triggering. Muting it also silences its detector signal.

Each track has post-fader sends to shared stereo Echo, Room and Hall buses. Room and Hall have fixed reverb times. Click **Chain** to put up to ten built-in effects between the compressor and fader. Add Drive, High-pass, Low-pass, Stereo width, Bitcrusher, Tremolo, Soft clipper, Auto pan or Phaser here or by name in F8. Select a row to change its amount, bypass it, move it or remove it. **Automate mix** edits SONG wet mix on the same sixteenth grid as the channel automation. A slot keeps its automation when moved. Track effects stay on the mixer channel when you load a sound preset. F11 manages the external instrument, channel processor and master processor separately.

**Soft clipper** increases the input by 0–30 dB and rounds peaks above half scale. At full wet it limits that slot to full scale. Later gain, processing or summing can still overload the mix. **Auto pan** sweeps the stereo balance at 0.1–20 Hz. **Phaser** moves two notches at 0.1–5 Hz. Use Wet mix to control the depth and Automate mix to change it during SONG playback.

**Reuse a built-in chain on Windows.** Open FX → Chain. **Copy chain** keeps an independent copy of the current draft for this session. **Paste chain** reviews it on another channel. **Save chain** writes a portable .chain file with effect order, settings, bypass and SONG wet curves. Use **Open chain** or drop a .chain file onto a channel. **Append effects** keeps existing slots and **Replace chain** swaps them out in the preview. Click **Apply changes** to commit one edit or **Cancel** to discard it. Chains hold up to ten slots. Instruments, EQ, compressor, routing and plug-ins stay with the destination. Use F11 and .rack for external processors.

Right-click a channel fader or the Volume or Pan knob to edit its SONG automation. Choose a bar, click or drag to set points on the sixteenth grid, and right-click to erase. The curve starts at the knob value unless you set a point at the beginning. It interpolates between points and holds the last value. The audio engine ramps stereo gains between step boundaries. Moving clips leaves automation in place. PAT uses the manual controls. Save a .music project to retain automation and inserts.

## Export stems

Click **Stems** in the top bar and choose a parent folder. A background render creates a new set for the selected pattern or full arrangement. Repeated exports use numbered folders. Use **Cancel** to stop and remove the unfinished files.

Each audible channel feeding Master with notes, Playlist audio or grouped inputs gets its own stereo 48 kHz, 32-bit floating-point WAV after insert processing, level and pan. Routed channels are included in their final group stem to avoid double counting. **FX Echo.wav** holds the shared delay return. **FX Room.wav** and **FX Hall.wav** appear when their sends are used. Start all of these files at the same time. They preserve empty bars and share the same end point. **00 Mix.wav** is a separate 16-bit listening reference with master gain and saturation applied. Keep it muted when mixing the stems.

## Audio devices

On Windows, **F10** shows the applied buffer request and the latest delivered callback size side by side. Orange highlights a size change. **Over budget** counts late callbacks out of all completed callbacks since the last reset. Click **Copy stats** to copy the build ID and output measurements without device names or project details. Settings you have yet to apply remain separate from this report.

Press **F10** or click **Audio** at bottom left. Choose the output and request **Auto** or 64–2,048 frames. Choose **Apply devices** to stop playback and start the new streams. If opening a device fails, the previous streams stay active. Refresh rescans the hardware. Close discards unapplied choices. Settings last for this session.

**Load** and **Peak** show current and maximum time spent in the output callback as percentages of the delivered buffer duration. This includes scheduling delays. **Over budget** counts callbacks longer than that duration. Reset counts also clears this count and peak load.

On Windows, **Peak work** is the longest time spent in any output callback. **Longest interval** measures the greatest elapsed time between the starts of two consecutive callbacks. **Prior work** shows the duration of the first callback of that pair. For example, a 24 ms interval with 3 ms of prior work means the callback spent about 3 ms rendering during that interval. Peak work may come from a different part of the song. These observations cannot establish the cause of an audible glitch. Reset counts starts a new measurement and Copy stats includes all three readings.

The active output shows its sample rate and the latest callback size in frames and milliseconds. The driver may adjust the buffer request. The duration shown covers one callback. Total round-trip latency also includes driver, input and monitoring delays. **Estimated underruns** counts gaps between callbacks longer than one block plus 50% or 2 ms of tolerance, whichever is greater. This estimate can miss glitches or count scheduling delays. Reset counts clears the counters.

Input starts off. To listen through headphones, select a microphone or line input and choose a single channel or a mono mix. Apply the devices, check the meter, then gradually raise **Monitor**. **Mute** silences monitoring immediately. To close the input stream, select **Off** and apply. The input is converted to the output rate. Gaps count times the monitor queue ran dry and overflows count incoming blocks that could not fit. Monitoring never enters a project or export.

## Record an audio take

1. Select the destination pattern. In **F10**, choose a microphone or line input and apply it. Check the level and use headphones if you turn on monitoring.
2. Click **Audio take** or press **Shift+R**. Choose whether to count in one bar. Channel plug-in latency is compensated automatically. Measure the device round-trip with plug-ins bypassed and enter up to 500 ms of additional compensation. The recorder skips that much incoming audio at the start and collects the same amount after playback ends.
3. Press **Space** to start a single pass through the pattern. Press **Space** again to stop early. The recorder takes dry mono audio at the output rate, independent of monitor volume. The count-in and backing mix stay out of the recording.
4. Review the waveform and adjust trims and fades. By default trimming the start leaves silence so the rest stays in sync. Enable **Move trimmed audio to the pattern start** to remove that gap. **Preview mix** loops the edit alongside the existing channels.
5. **Keep take** adds a sample channel and one trigger at the pattern start. Each Playlist placement of this pattern plays it. **Ctrl+Z** removes the entire take. Repeat to overdub on another channel, then save the project to embed the audio.

Takes require a free channel and a free pattern note. A pass can span up to eight bars or 30 seconds, whichever comes first. Choose a shorter pattern if it exceeds the limit. Unaccepted takes exist only in the review window. Input stays active until disabled in F10 or the application closes.

## Record a pattern

1. Select the destination channel and pattern. Set **Snap** in the Piano Roll to 1/16, 1/8 or 1/4. Enable **Click** before recording if you want the metronome.
2. Press **Ctrl+F8** to choose a MIDI controller. You can also use **Z S X D C V G B H N J M ,** without a controller. Both inputs require a working audio output.
3. Press **R** or click **Record** at the bottom right. Playback starts immediately from the beginning of the selected pattern. Existing notes keep playing. The editor stays locked to this channel while recording.
4. Press **Space**, **R**, **Home**, **Esc** or **Stop** to keep the take and release held notes. **Ctrl+Z** undoes the entire take. Edit the notes, save the project or export the result as usual.

To test a split without a controller, choose a pitched channel and press **Ctrl+F8**. Choose **Split**, set a second instrument and enable **Route typing keys**. Leave the typing range at C3–C4. Close the panel, then hold **Z** for the lower instrument and **comma** for the upper one. **Layer** sends both notes to both instruments. Press **R** to record or **Space** to finish a take. The optional typing route follows the input channel shown in Ctrl+F8. It clears when opening or starting a project.

By default all MIDI channels play the selected instrument. In Ctrl+F8 assign each input to one track, layer two sounds or split the keyboard between them. The second track starts at the split key, initially C4. Both destinations share note velocity and pedal timing. A held key releases on its original destinations. The recorder accepts notes C0–B7 and preserves velocity. It subtracts channel and master plug-in buffering from the MIDI timestamps on audio block boundaries and rounds starts and releases to the closest grid line, including sixteenth-note swing. Notes last at least one grid unit and at most one pattern. Notes crossing the loop are split and retrigger at the beginning. Replaying a held key on the same input channel ends its previous note. Sustain (CC64) extends monitored and recorded notes independently on each incoming MIDI channel. Pedal release and reset (CC121) release sustained keys. CC120 and CC123 release held keys for that input channel. Live pitch bends and other controllers are ignored. Press **Ctrl+H** to clear held notes and effect tails across the project. This stops playback and preserves a take in progress. Physical controller timing and hot-plug behavior still need hardware testing.

## FL Studio project import

Use **Open** or drop a .flp file to review its contents. **Cancel** leaves the current project in place. **Import muted tracks** creates an unsaved project. Replace each placeholder instrument in the Rack and unmute the channel. Use **Save** for a new .music file. The importer never modifies the source or follows media paths.

This prototype reads whole BPM tempo, quantized pattern notes and whole-bar pattern clips on the first 32 lanes of the first Playlist. It targets 24-byte note records and 32, 60, 80 or 88-byte Playlist items in FL Studio 20, 21 and 24–26. Only independently built test fixtures have been verified. Patterns end at the last note rounded up to a bar. A longer placement repeats the pattern when its length is an exact multiple.

The review shows skipped counts and up to 64 plug-in names. All channels use muted Keys placeholders. Instrument states, samples, effects, automation, slides, mixer settings, non-pattern clips and cropped starts do not transfer. Files over 32 MB and projects beyond the editor's pattern and channel limits are rejected.

## MIDI files

Click **Open MIDI** or drop a .mid or .midi file to start an unsaved project. **Export MIDI** writes the active PAT or SONG as a format 1 file with tempo, names, notes, swing timing and velocities. All parts are included, even muted ones. MIDI carries no samples, mixer processing or instrument audio. Use **Save** for the editable project and **Export WAV** for the mix.

Import accepts format 0 and 1 files up to 8 MB with PPQ timing. Note starts use 96 ticks per quarter. Even, connected hits of the same pitch and velocity within a step can reopen as one editable roll. Other attacks stay separate. Note ends, controllers, tempo, meter and sustained notes tied across pattern boundaries use sixteenths. Swing is written into MIDI event times and the swing knob is not restored on import. Use .music for exact editing.

SONG preserves tempo changes at 40–240 BPM rounded to whole BPM, and meters with denominators 1, 2, 4, 8 or 16. The Playlist reports the current tempo and meter. The metronome follows meter changes while the editor keeps a 16-step grid. The header BPM sets the starting tempo. PAT uses that tempo and 4/4.

Long notes remain editable in pieces of up to eight bars. Contiguous pieces on the same lane stay tied during SONG playback and MIDI export. Each pattern plays independently in PAT. Copied and pasted notes start new attacks.

SONG retains controller changes and pitch bends per imported part at their absolute song positions. Playback applies MIDI volume, expression, pan, sustain and melodic pitch bend (±2 semitones). Other CC numbers pass through to MIDI export. The file limit is 32,768 controller messages after splitting parts. Moving a clip leaves its song-level controls and tempo markers in place. PAT excludes song-level events.

Keys, Bass, Pluck, Pad, Saw and Bell use zero-based General MIDI programs 0, 38, 45, 89, 81 and 14. Marimba, Tonewheel Organ, Reed Flute and Warm Strings use 12, 16, 73 and 48 respectively. Finger Bass, Tine Piano, Muted Guitar and Pulse Lead use 33, 4, 28 and 80. Bright Piano, Harp, Vibraphone, Clarinet, Soft Brass and Reese Bass use 1, 46, 11, 71, 61 and 87. Unmapped programs use Keys for playback and keep their original program number for export until you replace the sound. Program changes create separate parts for new notes within each track and MIDI channel. Channel 10 separates percussion by key.

The project limits apply after separating parts, including 16 channels, pitches C0–B7, 4,096 notes per pattern and 128 bars. Export reserves channel 10 for percussion, leaving 15 pitched channels. Overlapping copies of the same pitch on one channel can have ambiguous durations in MIDI. The importer pairs them in onset order.

## Recover unsaved work

While you edit, the app schedules a recovery snapshot 30 seconds after the first change since the previous snapshot. It writes one complete project per session in the background. Windows stores these files under `%LOCALAPPDATA%\Music Project\Recovery`. Linux uses `$XDG_STATE_HOME/Music Project/Recovery`, defaulting to `~/.local/state/Music Project/Recovery`. Saving or discarding the project retires that session's snapshot. A crash can lose changes made since the last completed write.

After an unexpected shutdown, start the app without a file argument. Choose **Restore copy** to open the snapshot without a save path, then save it somewhere outside the recovery folder. **Later** keeps the snapshot available.

### Windows project history

Press **Ctrl+Shift+O**, right-click **Open**, or choose **Projects** from F1. Search recent files by name or folder. Use the arrow keys to select a project. **Enter** opens it and **Shift+Enter** opens an unsaved copy. **Forget** removes the shortcut and leaves the file alone. The 16 most recent project locations are stored on this PC in `%LOCALAPPDATA%\Music Project\Recent projects.json`. **Recovery** lets you revisit abandoned sessions after choosing **Later**. Close the other editor first if a snapshot is in use.

To try a different mix, press **Ctrl+Alt+S** or right-click **Save**. If your project is called `Song.music`, this writes `Song - v002.music` beside it. Subsequent versions advance the number and skip occupied names. The new version becomes the active file for Ctrl+S. The first save of an untitled project opens Save As. Numbered versions are complete projects with embedded samples, so allow disk space for each copy.

In **Ctrl+F8**, select an incoming MIDI channel from 1 to 16. Route it to a fixed channel or follow the selection. Layer records a separate note on both tracks. Split records each key on its own side. If the two choices coincide the note plays once. The computer keyboard follows the selection by default. Removing the first destination restores Follow selected channel. Removing the second restores Single.

## Piano Roll editing

**Timing and rolls on Windows.** Select notes in the Piano Roll or clear the selection for the whole channel. Press **Alt+R**. Choose 1, 2, 3, 4, 6 or 8 hits in the first sixteenth. Delay shifts the attacks within that step in increments of 1/24 of its swung length. The last hit holds to the original end. Use **Listen in pattern** to audition, **Apply timing** to keep one undoable edit or **Esc** to cancel. **On grid** resets both settings. Quantize clears the delay and keeps the roll. Exclude notes tied across patterns.

**Humanize on Windows.** Press **Alt+H** in the Piano Roll to vary the velocity and add up to 12 ticks of delay to selected notes or the current channel. **New variation** starts from the original performance each time. **Keep chord hits together** adds the same delay to notes starting in one step, preserving their offsets. Rolls stay within their step. Repeated notes on the same key in one step keep their timing. Ties are skipped. **Apply variation** writes the preview to the notes once. Playback, save and export reuse those values.

**Slide to next on Windows.** Draw a single-note bass line on 808 Sub or another pitched built-in instrument. Select the notes you want to bend, or leave the selection empty for the whole channel. Press **Ctrl+Shift+L** or choose **Tools → Slide to next**. Each source note ends at the next start on this channel and bends to that pitch. The target can be unselected and still triggers its own attack. The last note stays unchanged. Use the Slide lane to see and adjust each bend. Ctrl+Z reverses the batch. Chords, delays, rolls, cross-pattern ties or jumps over 24 semitones stop the edit. WAV preserves the bends. MIDI export omits them.

**Windows scale guides.** Click Scale above the piano keys or press Ctrl+K. Choose a root and one of ten scales. The root rows are marked green. Snap affects only newly drawn notes, with ties rounded down. Use Fit selection to scale or Fit channel to scale to change existing notes in one undo step. If two notes would start on the same key, the edit is rejected. Alt+G shows or hides other channels. Alt-click a ghost note to switch channels. These display choices reset when a different project opens.

**Windows arpeggiator.** Draw a sustained chord or select chord notes with the same start, then press Alt+A. Preview the direction, rate, octave span and gate before applying. With no selection, all chords on the current channel are processed. Each chord cycles until its final release or the next chord. Give each chord room for at least two hits. Single-note starts and other channels remain unchanged. The result is a set of ordinary editable notes, including the original notes’ velocities. Ctrl+Z reverses the whole operation.

Click **Tools** or press **Ctrl+T**. The tools affect selected notes, or the whole current channel if nothing is selected. Ctrl+Q moves starts to the nearest available snap grid line without shortening notes. Ctrl+L joins each group to the following start, leaving the final group unchanged. Ctrl+U chops notes into repeats at the snap interval.

**Reverse time** mirrors the selected phrase. **Flip pitch** exchanges high and low pitches. **Strum up** and **Strum down** stagger chord notes one sixteenth at a time and keep their original end times. Eight chord buttons add intervals above each root and preserve velocity. Choose a long root, build a chord and try Strum. Each tool creates one undo step. Conflicting note starts, insufficient length and out-of-range edits cancel the whole operation.

Switch the bottom lane from **Velocity** to **Slide** to draw a pitch glide over a note. The center is zero and the limits are ±24 semitones. Select individual notes to edit part of a chord. With no selection, all notes starting in that column on this channel change together. Right-click a column to clear its slide. Drawing a slide detaches the edited note from a MIDI tie. Slides are stored in the project and rendered to WAV. MIDI export omits them.

Click **Snap** to cycle between 1/16, 1/8 and 1/4. Ctrl-drag a box around notes or press Ctrl+A to select the channel. Shift-click toggles individual notes. Drag a selection to move it, or drag an edge to resize it. Left and right arrows nudge by one snap division. Up and down transpose by a semitone. Hold Ctrl for octaves.

Copy or cut with Ctrl+C or Ctrl+X, click the ruler to set the green marker, then paste with Ctrl+V. Ctrl+B duplicates after the end of the selection. Add bars first if there is too little space. Delete removes selected notes. Escape deselects them.

## Patterns and arrangement

**Tap tempo on Windows.** Open the Playlist timing editor with **Alt+T**. Press **T** or click **Tap tempo** on each beat. The first tap starts the count. The next taps average up to eight intervals and set a draft tempo from 40 to 240 BPM. **Reset taps** clears the count and keeps the last BPM. A pause of about two seconds starts a fresh count. **Apply changes** keeps your edits and Esc discards them.

**Name a section on Windows.** In F5, Alt+right-click a ruler bar, choose a label such as Verse or Chorus or type up to 32 characters, then click **Save section**. **Alt+M** opens the section list at the playhead. Click a colored name above the ruler to jump to its start. Shift-click the name to loop through the bar before the next section, or through the last clip. Press **Ctrl+R** to export that loop. Right-click a name to rename or remove it.

Section labels stay on their bars when clips move. They never extend the song. SONG MIDI export writes section names within the arrangement as marker events. MIDI import reads markers on exact 16-step bar boundaries. At each bar the last nonempty name wins. PAT export leaves out section labels.

On Windows, jumping beyond the last clip pauses SONG playback and leaves the cursor at the chosen bar. Add a clip there or jump back to an earlier bar to play.

**Repeat a section.** Ctrl-click its name above the ruler. Press Ctrl+B to repeat the selected clips a full section length later, or Ctrl+C, click a destination bar on the ruler and press Ctrl+V. Leading and trailing rests count toward the spacing. A clip that crosses either boundary stays unselected. The status bar reports how many clips were skipped. Changing which clips are selected returns to ordinary clip spacing. Section names, tempo changes and automation stay in place.

**Change tempo on Windows.** In F5, hold Alt over the ruler to see the bar, step, BPM and time signature. Alt-click to edit that step, or use **Alt+T** at the playhead. For a half-time section in a 140 BPM song, set bar 5 to 70 BPM and bar 9 back to 140. Click **Apply changes** once. Esc cancels the draft and Ctrl+Z undoes the batch.

Orange ticks above the ruler mark tempo changes. Green ticks below mark time signatures. Use **Previous change** and **Next change** to revisit them. A change continues until the next marker of its kind. **Add tempo** and **Add meter** pin the current values even if they match the previous section. Removing a marker restores the preceding value. A meter marker restarts the SONG metronome accent. The grid stays at 16 steps per bar. Markers do not extend the song or stretch recorded audio.

**Navigate the Playlist on Windows.** Eight of 32 lanes are visible. Use the arrows above the lane names or Page Up and Page Down to move eight lanes. Scroll over the names to move one lane. When looping, the arrows give way to Loop WAV and the keyboard and wheel still work. Manual lane navigation clears the clip selection. Moving selected clips with the arrow keys follows them across pages. Ctrl+A selects clips across all 32 lanes. All lanes play and export together.

**Rhythm fill on Windows.** In F6 select a channel and press Ctrl+D, click **…** beside **Fill every 4**, or right-click **Fill every 4**. Start with **Alternating hats**, **Offbeat** or **3-3-2**. Spread 1–16 hits evenly, rotate the first hit by clicking its column and set the velocity and accents. **This bar** limits the change to the current Rack page. **Whole pattern** repeats it on every page.

**Listen in pattern** plays the proposed pattern from the displayed bar through the normal mixer. Changes remain temporary until **Apply rhythm**. Stopping the preview or closing the window restores the previous transport. **Fill gaps** skips occupied steps, including held notes. **Replace notes** removes the selected channel's notes in the chosen range and refuses to break ties or notes crossing the range boundary. Linked clips follow the pattern. Ctrl+Z reverses the batch.

**Channel Rack graph on Windows.** Press F6 and click Graph or press Ctrl+K. Edit the current channel and bar with the Velocity, Pitch, Length or Slide graph. Drag across existing notes, Shift-drag to add missing steps, or right-drag to reset a property. A continuous stroke is one undo step. Pitch moves a chord by its lowest note and preserves its intervals. The other lanes set the same value for all notes starting on a step. Length edits use 1–16 steps and stop at the pattern end. Slide uses ±24 semitones.

**Build a groove.** Fill 1, 2, 4 or 8 adds missing hits at that interval without changing existing notes. The rotation arrows or Ctrl+Left and Ctrl+Right shift the selected channel by one step within the displayed bar. A tied note or a note crossing a bar boundary blocks rotation. Press Esc to return to the channel controls.

**Find and label patterns on Windows.** F3 or a click on the pattern name opens a list with clip counts and channel names. Search up to 128 patterns by number, name or channel. Filter by In Playlist, Unused ideas (notes without placements) or Empty (no notes). Page Up and Page Down jump eight results. Double-click or press Enter to select a pattern. F2 or a right-click on the current name edits its label and color. F4 starts a new pattern. Esc cancels.

**Change one repeat.** Select the placement in the Playlist and use **Make unique** (Ctrl+U). The new pattern is selected for editing. When several repeats of the same pattern are selected, they share one new variation. Other placements still use the original.

**Separate drums or instruments.** Select one multi-channel pattern clip and click **Split** (Ctrl+G). Each used channel gets its own pattern on an available lane at the same bar. The original stays in the pattern list. Double-click a part to edit that channel in the Piano Roll. Splitting requires enough free lanes and pattern slots. A MIDI tie must stay on its original lane, so a clip with tied notes on multiple channels cannot split.

**Windows Playlist selections.** Press F5 and Ctrl-drag from empty space to select a section across lanes. Ctrl+Shift-drag starts the box anywhere. Ctrl-click clips to add or remove them, or press Ctrl+A for the whole arrangement. Drag the selection to move it. Ctrl-drag an included clip to copy the selection. The preview turns red if any clip is blocked. The edit only applies when everything fits.

**Repeat a section.** Ctrl+B duplicates the selection immediately after its span. Patterns stay linked and WAV copies share their original audio, trims and routing. Use the arrow keys to move between lanes or shift time by a bar, or by one sixteenth for WAVs alone. Ctrl+C and Ctrl+X copy and cut within this project. Click a ruler bar to set the green paste marker and press Ctrl+V. A mixed selection keeps its offsets within the first bar. Delete removes the selected clips. Esc clears the selection. Each edit is one undo step. Automation and tempo markers stay in place.

Use the − and + beside the bar count to change the pattern length. The Rack arrows beside **Bar** select one page of 16 steps. **Fill every 4** acts on that page. The Piano Roll starts with the whole pattern in view. Changes affect every placement. Shortening a pattern is blocked when notes would be lost, and lengthening it requires room in every lane where it appears.

**Navigate the Windows Piano Roll.** Use Ctrl+wheel to zoom around the pointer down to eight visible steps. Shift+wheel pans horizontally. Page Up and Page Down move by a screen. Click or drag the overview strip above the ruler to jump across the pattern. Alt+Z focuses on selected notes, centering the pitch range. With no selection it fits the entire timeline. Ctrl+right-click the grid also resets zoom. The viewport stays out of project files and undo history.

**Paint notes on Windows.** Shift-drag from empty grid space for a run of notes at the snap interval. Painting follows scale lock and skips occupied notes on the same pitch. Shift-click an existing note to toggle its selection. Right-drag across notes to erase on the current channel. Drag in Velocity or Slide to draw a ramp through existing starts. A selection restricts the ramp to those notes. Right-drag the lane to reset velocity to 100 or slide to zero. Undo reverses a whole stroke.

**Stamp chords on Windows.** In F7 press Alt+C or choose Tools, then Stamp. Pick one of eight shapes and an inversion. Choosing a seven-note scale with Ctrl+K also enables scale triads and sevenths. Fixed shapes preserve their intervals even with scale lock. Scale chords always use the nearest scale root. Click a root or drag horizontally for duration. Green outlines show the preview. Orange warns of an overlap or a full pattern. Release inside the grid to commit one editable chord. Esc or right-click stops stamping. Use Alt+A on a selected chord to preview an arpeggio.

In the Playlist, paint on empty space, drag a clip to move it, or double-click to open its pattern. Each lane holds non-overlapping clips. Scroll with the wheel, zoom with Ctrl+wheel or −/+ and page with the arrows. Drag the ruler to rehearse a range, Shift-click for one bar or right-click to clear.

**Export a section on Windows.** Click Loop WAV beside the ruler or press Ctrl+R. The saved WAV starts and ends at the selected bar boundaries. Earlier notes and effect tails carry into the first bar. The file ends exactly at the selection, with no added fade or extra tail. The renderer processes the lead-in and may process the entire song when plug-ins are active. Ctrl+E still exports the whole song in SONG or the current pattern in PAT.

**Resample to the Channel Rack.** On Windows, press Ctrl+Alt+R or right-click Export WAV. PAT captures the current pattern. In SONG, first select bars on the Playlist ruler. You can also click Resample beside the loop range. The new one-shot sampler contains the exported stereo mix at 48 kHz, including active effects. No trigger notes are added. Playback stops when the sampler opens. Use Sound to trim or slice the result. Playing it through the mixer applies effects again. Solo settings still apply.

Resampling needs a free channel and up to 30 seconds of non-silent audio. Esc cancels the worker and Ctrl+Z removes the added channel. The sampler is embedded in the project. Its size counts toward the portable project limit.

**Fit or reverse a Windows audio clip.** Double-click the waveform, set the source offset and choose a length in steps or bars. **Fit to length** stretches the source from that offset, using up to the original placement length as input. It aims to keep pitch while matching the current song grid, including tempo changes. Use 50–200% with at least 40 ms of input and at most 30 seconds of output. **Reverse audio** reverses the available audio inside the chosen length. **Apply clip** edits placement settings without processing the waveform.

Fit and Reverse commit an independent 48 kHz sample to that placement. They also apply the draft gain, routing and fades, which remain editable. Audio outside the processed region is excluded from that copy. Other placements and the original WAV on disk stay intact. Esc cancels pending work. Ctrl+Z reverses one application. Later tempo changes may require another fit. Extreme stretches can soften attacks or introduce artifacts.

## Current scope

Each pattern spans 1–8 bars of 16 sixteenth notes in 4/4. Versions 1–12 migrate on open. The version 9 insert and its automation move to slot 1. Notes from versions 1–10 start on the grid with one hit. The original eight Playlist lanes retain their names and placements. Saves use version 13 for Playlist sections. Use Save As to keep a copy for older builds. Up to 16 channels, 128 patterns and 32 Playlist lanes across 128 bars. FLP import is a read-only prototype. F11 hosts native Windows and Linux CLAP and VST3 plug-ins. See [the roadmap](ROADMAP.md).

The Windows release targets 64-bit Windows 10 and 11 with OpenGL-capable graphics. Use F10 to reconnect after a device failure. The WAV renderer works without an audio device.

## Linux verification

On a Debian 12 x86-64 virtual machine, 128 standard release tests and 17 extra plug-in and control checks passed. The desktop opened at 1280 × 820 and resized to 1050 × 690. A saved Windows VST3 gain test project reopened and rendered identically on Linux. Virtual ALSA playback, output switching and sequencer tests passed. These checks do not establish physical device behavior or sustained low latency. The [Linux workflow](.github/workflows/linux.yml) builds, tests and packages a private preview. See [the roadmap](ROADMAP.md) for open checks.

## Windows preview verification

The F10 timing update passed 204 debug tests, strict Clippy, formatting and three Windows output checks. To repeat the silent real-device editing check, run `cargo test --release --locked --bin music-project windows_output_smoke_sustained_808_edits -- --ignored --nocapture --test-threads=1`. This edits a 13-channel test project for eight seconds per output, switches away and back when a second output is available and leaves the master at zero. Its first pass recorded two late callbacks and three estimated gaps across 2,403 callbacks. The test verifies transport, channel meters, silence at the master and continued operation. It reports timing misses separately.

The Windows chain preset build passed formatting, strict Clippy, 203 tests in debug, release and Nextest, and 31 extra release checks. These include 25 plug-in, three device and three timing checks. Both editor sizes passed. The driver returned 480 frames at 48 kHz on all seven buffer requests. The first output switch run flagged one estimated gap. A repeat flagged none. Both runs reported zero late render blocks.

The demo matched its reference samples at every block size. The separate timing sweep missed 12, 47, 0, 0, 0, 0 and 1 deadlines at 64, 128, 256, 480, 512, 1024 and 2048 frames. The 13-channel rack missed 41 at 64 frames and one at 480. An isolated rerun missed 10 and zero respectively. Offline results do not establish physical latency or glitch-free playback.

### Try the Windows changes

1. Save your current work. Start a new 808 project with **Ctrl+Shift+N**. In the Channel Rack, select **808 Hat** and press **Ctrl+D**. Choose **Alternating hats**, listen and apply the rhythm.
2. Press **F7**, select one hat note and press **Alt+R**. Choose **×3** and listen before applying. Select a few more hats and try **Alt+H**. Apply a variation, then use **Ctrl+Z** to compare it with the original.
3. Use **F8** to add **Reese Bass** or **Bright Piano**. Draw a note in **F7**. In **F5**, place the pattern in the Playlist. Page Down reaches the next eight lanes. Switch to **SONG** to hear the arrangement.
4. Search **F8** for **Soft clipper**. In Chain, try **Save chain** and **Apply changes**. Drop the .chain file onto another channel to review the settings. **Cancel** leaves that channel intact.
5. Press **Ctrl+Shift+S** and save a new .music file. Reopen with **Ctrl+O** and export SONG with **Ctrl+E**. Keep the original file if you still use a build from before project version 13.

### Earlier Windows previews

The 35-sound Windows build passed formatting, strict Clippy and 201 tests in debug, release and Nextest. All 31 additional checks passed, covering 25 plug-in checks, three device checks and three timing checks. Both editor sizes passed. The driver gave 480 frames at 48 kHz on every request and the silent output switches reported no gaps. The demo WAV matched the earlier 29-sound build byte for byte.

The 13-channel rack missed three deadlines at 64 frames and none at 480. Three isolated reruns missed one, zero and one at 64 and none at 480. Every PCM comparison passed. The demo timing sweep had no missed deadlines on this pass. Physical latency, listening and controller checks remain open.

The Windows Rhythm fill and F10 preview passed formatting, strict Clippy, 182 tests in debug, release and Nextest, plus 30 separate plug-in, output and timing checks. Both editor sizes passed. The driver returned 480 frames at 48 kHz on every request. Two estimated gaps appeared in the first silent checks and none on repeat. The 13-channel rack matched its WAV at 64 and 480 frames with no missed deadlines. The demo stress test still showed intermittent late blocks. Physical latency and listening checks remain open.

Run `cargo test --release --locked --test production -- --ignored --nocapture --test-threads=1` for the offline timing checks on Windows. The 808 rack test covers 13 channels at 64 and 480 frames. Per-block measurements use elapsed time. The full-pass figures include the PCM comparison and show time spent on the rendering thread alongside elapsed time. These totals cannot identify the cause of an individual late block.

The mixer now clears residual values below 1e-20 in the channel filter, EQ and echo feedback. Tests cover a routed percussion hit returning to exact silence at 44.1, 48 and 96 kHz. The Windows demo WAV matched the 29-sound preview byte for byte. Render deadlines still varied on this machine.

The 29-sound Windows build passed 174 tests in debug, release and Nextest, plus 24 plug-in and four output and timing checks. Both editor sizes passed. The driver supplied 480 frames at 48 kHz on Auto. Silent switching showed no estimated underruns. Offline audio matched at all seven tested block sizes. Some blocks ran late, especially at 64 frames during concurrent export. A repeat run also missed 16 of 1,392 deadlines at 480 frames. The driver returned that same buffer size for every F10 request. Live listening and physical latency still need verification.

The 808 Kit build passed 167 tests in debug, release and Nextest, 24 plug-in checks, four timing and silent device checks, formatting and strict Clippy. All 25 voices worked through the preview engine. The new sounds reopened and matched offline WAV output. One block ran late during simultaneous export at 64 frames. Use Auto on this PC. Audible playback and physical latency still need verification.

The December 28 Windows build with chord stamps passed formatting, strict Clippy, 164 tests in debug, release and Nextest, 24 plug-in checks and four device and timing checks. Both editor sizes passed. This PC delivered 480 frames at 48 kHz on every buffer request with no estimated underruns during silent switching. The seven offline sizes matched the reference WAV exactly. Four of 10,435 blocks ran late at 64 frames while exporting. Start with Auto. Physical latency, audible quality, hardware MIDI, microphone monitoring, native dialogs, clean installation and signing remain open.

The Windows resampling update passed 162 tests in debug and release, formatting, strict Clippy and 18 local host checks. Captures match exported audio including the VST3 test instrument and CLAP channel and master effects.

Windows Playlist effect automation passed 159 debug tests, formatting and strict Clippy. The range tests include mismatched paste lengths, removed plug-ins and the full 128-bar timeline.

The Windows clip processing update passed 157 debug tests and strict Clippy. A split stereo WAV fitted the tempo grid across a tempo change and rendered sample for sample with playback after reopening.

The December 28 Piano Roll navigation and painting updates passed 154 Windows debug tests, formatting and strict Clippy. The headless tests exercise both 1050 × 690 and 1280 × 820 layouts. Edited velocity and slide data reopened and rendered sample for sample with playback.

The Windows editing and loop export update after Preview 4 passed 150 tests in debug, release and Nextest, plus 24 plug-in checks and four timing and silent output checks. Loop exports matched the same bars of a full render with both native and hosted instruments. Playback samples matched the WAV at all seven buffer sizes. On this PC, Auto delivered 480 frames at 48 kHz. Leave the buffer on Auto and stop playback during export if audio breaks up. Timing varied between runs. Switching outputs produced one estimated underrun in an earlier run and none in the latest check. See the [roadmap](ROADMAP.md) for measurements and pending hardware checks.

Windows Preview 4 added the sample browser and project history. The 136 regular tests passed in debug and release. Another 23 plug-in checks and four timing and silent output checks passed. The PC delivered 480 frames at 48 kHz for every request. Output switching reported no estimated underruns. Playback samples matched the reference WAV at each tested block size. One 64-frame block ran late during simultaneous export.

The third 0.3.0 preview passed 124 regular tests in debug, release and Nextest on Windows. Formatting, strict Clippy and all 23 opt-in host checks passed. Both runs of the four timing and silent device checks completed. Seven render sizes matched the reference WAV sample for sample. Offline runs missed 30 and 22 deadlines respectively. Auto is a sensible starting point on this PC. Every buffer request delivered 480 frames at 48 kHz. A switch between outputs reported one estimated underrun on the first run and none on the repeat. No hosted processor reported a late block. Live loopback latency, microphone monitoring, physical MIDI devices and installation on a clean Windows PC still need verification. See [the roadmap](ROADMAP.md).

## Version control and rollback

F1 shows the application version and Git revision. See the [change log](CHANGELOG.md) for milestones. Run `./scripts/package-windows.ps1` from the repository to build a versioned folder in `target`. The script adds a local suffix for uncommitted changes and numbers repeated builds. Build.txt includes the executable checksum. A source tree without Git metadata shows “source” in F1.

Run `./scripts/package-windows.ps1 -Archive` from PowerShell 7 for a portable Windows x64 ZIP. The script renders a reference, tests the folder, extracts the ZIP, compares all nine files and repeats the render from the extracted copy before writing the ZIP checksum. The reference audio and extraction folder stay in `target` outside the ZIP. Existing packages are preserved.

For a background build, run `./scripts/package-windows.ps1 -Archive -NoLaunch`. This checks the embedded build ID, help pages, file list, executable checksum and extracted files without starting the DAW. Use `-NoLaunch` with `test-package.ps1` for the same file checks on a trusted package. Run the normal package checks before distribution to verify startup and rendered audio.

Check a trusted local build with `./scripts/test-package.ps1 -Folder "target/<package folder>" -Reference target/After-Hours.wav` in PowerShell 7. The script checks the version, checksum, routing and rack help, module and project exclusions, and audio from the actual packaged executable. The Windows workflow runs the same check before saving the artifact. Omit the reference argument to check audio without comparing a second WAV.

To switch back, save your song under a new name, close the current app and run Music-Project.exe from an earlier folder. Keep older copies of songs for older app versions. Copy any builds you want to keep outside target before using cargo clean.

To rebuild a tag without changing your current work, run `git worktree add --detach ../music-project-baseline v0.2.1` with an unused destination. Run `cargo build --release --locked` from that folder. This baseline predates the package script. The executable is under `target/release` in the separate checkout. Local tags stay on the development machine until explicitly shared.

## Development

On x64 Windows with PowerShell 7 and WinGet, run `. .\scripts\restore-tools.ps1` from the repository root to restore the GNU development environment. The leading dot keeps the selected toolchain and WinLibs path in this shell. The script installs missing dependencies, checks the MinGW compiler and binutils, restores rustfmt, Clippy, cargo-nextest, cargo-audit and Flamegraph 0.6.15 and registers Context7 if the Codex CLI is available and the entry is missing. Restart Codex to pick up a new MCP registration. GitHub uses the existing connector.

Run `cargo fmt --check`, `cargo clippy --locked --all-targets -- -D warnings` and `cargo test --locked`. The native Windows sampler requires administrator rights. After `cargo build --locked`, smoke-test profiling from an elevated shell with `flamegraph -o target/demo.svg -- target/debug/music-project.exe --render-demo target/demo.wav`. Use debug profiles to check tool operation. The Windows sampler also completed a release run of `short_block_contention` with administrator rights. The stripped GNU executable yielded raw addresses. Use the paired timing measurements below for scheduling comparisons.

Run `cargo test --release --locked --test production render_budget_and_pcm_parity -- --ignored --nocapture` to compare seven block sizes against the WAV renderer and report timing. Run `cargo test --release --locked --test production short_block_contention -- --ignored --nocapture` for paired 64-frame timings alone and during a second WAV render. It checks both renders against the same PCM reference. Timings include Windows scheduling and exclude device I/O. Run `cargo test --release --locked --bin music-project windows_output_smoke -- --ignored --nocapture` for a silent Windows output check with effects enabled. The latter opens the default output with each buffer request and never opens an input.

For a local instrument test, run `./scripts/test-dpf.ps1 -Fetch -Release` once with Git, CMake and the Windows GNU tools. Subsequent runs can omit `-Fetch`. In F11 select **Instrument**, pick a channel, scan `target/sendnote-build/bin` and select either local SendNote module. Load defaults, close F11, draw notes in F7 and play PAT. Save As, reopen and restore the same module before exporting. The test modules stay outside the package.

To test the F10 output switch with an instrument, channel effect and master effect, run `cargo build --release --locked` and `./scripts/test-host.ps1 -Release`, then `cargo test --release --locked --bin music-project windows_host_switches_outputs -- --ignored --nocapture`. This briefly opens the default output, one named output and the default again with a silent test project. It checks host reconnection and failure handling without changing system defaults.

Run `cargo nextest run --locked` for per-test results and `cargo audit` to check Cargo.lock against RustSec. If Rust reports a missing `dlltool.exe` even though PowerShell finds it, check for stray quotes in PATH entries before WinLibs and reopen your terminal after correcting them. The restore script puts WinLibs first in the current shell.

The Windows workflow uses MSVC. Local Windows builds also work with the GNU setup above. From the repository root run

```sh
cargo test --locked
cargo run --release --locked
cargo run --release --locked -- --render-demo After-Hours.wav
```

To generate a 32-bar example with editable and MIDI versions in a new directory, run `cargo run --release --locked --example arrangement -- glass-harbour`.

The Windows workflow builds on main and can also be started manually. The artifact includes the executable, demo WAV, guide and roadmap. On Linux, development builds use X11, ALSA and Zenity for native file dialogs. The editor tests use egui input events and require no display or speakers.

The project model lives in `src/model.rs`. `src/engine.rs` contains synthesis, the sample clock, mixer and offline renderer. The audio callback in `src/device.rs` takes snapshots of the project without waiting for the UI. `src/main.rs` and `src/ui.rs` implement the desktop application. The LYNX SHARE workflow is a reference. This repository does not include its implementation, FL Studio binaries, factory samples or plug-ins.
