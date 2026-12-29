# Music Project changes

## 0.3.0 · In development

- Tap a beat with T in the Windows tempo editor to set the starting BPM or a tempo change. Review the result before applying.

- Jumping beyond the last clip on Windows pauses SONG playback at the chosen bar. This prevents a jump into an unrelated part of the arrangement.

- Jump between Windows Playlist sections with Alt+Left or Alt+Right. Ctrl-click a section to select its complete clips and keep the rests when duplicating or pasting.

- Windows package scripts accept `-NoLaunch` for background builds and file checks without starting the DAW.

- Name Playlist sections on Windows. Click a name to jump, Shift-click to loop it or right-click to rename it. SONG MIDI files carry section markers. Project version 13 stores the labels and opens earlier projects. Use Save As to keep a copy for older builds.

- Edit tempo and time signatures directly in the Windows Playlist with Alt+T or Alt-click on the ruler. Jump between changes and undo a batch in one step.

- F10 on Windows now pairs the longest interval between audio requests with the time spent rendering at its start. Peak work reports the longest render separately.

- Copy and paste built-in mixer effects on Windows. Save them as .chain files and review the order, bypass and wet automation before replacing or appending to another channel.

- Add Soft clipper, Auto pan and Phaser to the built-in mixer chain. Find them in F8 and automate each wet mix in SONG.

- Add Bright Piano, Harp, Vibraphone, Clarinet, Soft Brass and Reese Bass. The 35 built-in sounds include 23 pitched voices and 12 drums.

- Arrange on 32 Playlist lanes. Use Page Up and Page Down on Windows or scroll over the lane names.

- Work with up to 128 patterns. Use F3 on Windows to find unused ideas, patterns in the Playlist or empty patterns. Page Up and Page Down jump eight results.

- Press Alt+H in the Windows Piano Roll to audition variations in velocity and timing. Keep chords together, preserve rolls and apply the result in one undo step.

- Press Alt+R in the Windows Piano Roll to delay attacks and preview rolls up to eight hits per step. MIDI now imports fine note starts and recognizes matching rolls.

- In F10 on Windows, compare the active buffer request with the size supplied by the device and copy the callback readings without device or project names.

- Press Ctrl+D in the Windows Channel Rack to space, rotate and accent hits. Preview the rhythm with the rest of the pattern before applying it to one bar or all bars.
- Let silent mixer filters and echo feedback settle to zero.

- Connect pitches in the Windows Piano Roll with Ctrl+Shift+L. The Slide lane shows each bend across the notes, including when zoomed.

- On Windows, start an 808 rack with Ctrl+Shift+N or use F8 → Load 808 Kit to preview and add several sounds to a project in one undoable edit.

- Add Finger Bass, Tine Piano, Muted Guitar and Pulse Lead with matching MIDI programs.
- Switch to 808 Kit in the Browser or search F8 for 808. Three playable basses and six drum voices use original synthesis. Previewing a sound no longer depends on the number of project channels.

- On Windows, use Alt+C to stamp a chord in the Piano Roll with a visual preview, inversions and optional scale-based triads and sevenths.

- On Windows, press Ctrl+Alt+R to resample a pattern or selected Playlist bars directly to a new stereo sampler channel.

- Automate built-in and external insert wet levels in the Windows Playlist. Select bars to draw ramps, copy, paste or clear automation.

- On Windows, double-click a Playlist waveform to stretch it to a chosen number of steps or reverse its audio independently of other placements.

- On Windows, paint repeated notes with Shift-drag and erase them with right-drag. Velocity and slide strokes now fill skipped columns and respect individual notes selected in a chord.

- On Windows, zoom and pan the Piano Roll with Ctrl+wheel and Shift+wheel, drag the overview strip, or focus on a selection with Alt+Z.

- On Windows, drag the Playlist ruler and press Ctrl+R to export just those bars with earlier sustains and effects.

- On Windows, choose scale guides with Ctrl+K in the Piano Roll, switch channels through ghost notes, and preview or apply an arpeggio with Alt+A.

- On Windows, use Ctrl+K in the Channel Rack to draw step properties, fill rhythms and rotate the current bar.

- On Windows, name and color patterns with F2, search with F3 and create with F4. Use Ctrl+U for a Playlist variation or Ctrl+G to split one pattern by channel.

- On Windows, select and rearrange whole Playlist sections with Ctrl-drag, Ctrl+B, cut, copy, paste, arrow keys and Delete.

- On Windows, press Ctrl+Enter in the sample browser to place a WAV directly on the Playlist. Shift-click to reuse the same embedded recording, even with a full Channel Rack.

- On Windows, save a numbered version with Ctrl+Alt+S. Ctrl+Shift+O shows recent projects and unsaved recovery copies.

- On Windows, open Samples with Shift+F8 to search and preview local WAVs, pin folders and add or replace a channel.

- Add a private x86-64 Linux preview with X11 or XWayland, ALSA audio and MIDI, Zenity file dialogs and native CLAP and VST3 hosting. Share the existing project format and preserve Windows VST3 identifiers when reconnecting on Linux.
- Add a Linux build, test and packaging workflow. See [Linux setup](LINUX.md) for requirements and verification limits.

- Save and review portable .rack files from F11. Import the instrument, external effects or both. Copy individual inserts and whole chains across tracks.
- Layer two instruments or split the keyboard in Ctrl+F8. Both tracks capture velocity and sustained note lengths. Enable Route typing keys to play and record the same routes without a controller.
- Use Missing in F11 to find active processors that prevent export. If an insert fails during playback, the other processors keep working.
- Keep overlapping stem exports separate. Skip redundant source playback when bouncing a hosted channel.
- Chain up to ten external stereo effects per channel in F11. Reordering keeps each preset and wet curve together. Version 9 songs open with their saved channel insert in slot 1.

- Draw SONG wet mix automation for external channel effects. Reopened curves follow the same sample timing in playback and export.

- Record sustain-pedal holds as note lengths. Ctrl+H stops playback and clears notes while preserving takes.

- Play a VST3 or CLAP instrument on each channel, chain external stereo processors before the mixer and export aligned WAVs and stems. Reconnect trusted modules in F11 after reopening.
- Route incoming MIDI channels independently to instruments with Ctrl+F8. Set the outgoing note channel for each plug-in in F11.
- Play up to 16 even, automatically detected or manually adjusted slices from one sample channel with labeled audition keys.
- Build chords, strum, quantize, chop, join and mirror notes in Piano Roll Tools.
- Route channels into nested mixer groups. Group mute, solo, inserts and stem export follow those routes.
- Add up to ten built-in effects per channel with per-slot wet automation, bypass, reordering and F8 search.
- Draw volume and pan automation directly below the Playlist, aligned to the visible bars.
- Arrange embedded WAVs directly on Playlist lanes. Move, copy, split and fade placements, route them through the mixer and export stems.
- Map up to 15 additional WAVs per sample channel by key and velocity. Projects and sound presets embed the complete map.
- The Sampler edits playback without changing the source WAV. Version 10 projects introduced the new routing options. Presets save as version 3.
- Four additional synthesized instruments bring the bank to 16 sounds. The Browser scrolls independently of the Rack. The new voices work with MIDI program changes.

- F1 shows the application version and source revision. Windows packages carry the same identifiers and include a checksum for the executable.
- The package script keeps previous builds. See [Version control and rollback](README.md#version-control-and-rollback).

## 0.2.1 · Tested baseline

Local tag `v0.2.1` points to `541839e`. This is the Windows build with searchable F1 help, printable shortcuts, stereo CLAP and VST3 master effects, plug-in controls, crash recovery, MIDI interchange, WAV recording and stems. The separate offline rebuild passed all 76 regular release tests. Physical latency and distribution checks remain open.
