//! Standard MIDI files. Translate note timing at the file boundary, outside the audio thread.
use crate::{engine::Mode, model::*};
use std::collections::{BTreeMap, VecDeque};
use std::io::Write;
use std::path::Path;

const PPQ: u32 = 480;
const MAX_FILE: u64 = 8 * 1024 * 1024;
const MAX_EVENTS: usize = 300_000;
const LIMIT: usize = SONG_STEPS;
const PART: usize = MAX_BARS as usize * STEPS as usize;
type Result<T> = std::result::Result<T, String>;

fn variable(mut value: u32, out: &mut Vec<u8>) {
    let mut bytes = [0u8; 4];
    bytes[3] = (value & 127) as u8;
    let mut pos = 3;
    while value > 127 {
        value >>= 7;
        pos -= 1;
        bytes[pos] = (value & 127) as u8 | 128;
    }
    out.extend_from_slice(&bytes[pos..]);
}

fn chunk(file: &mut Vec<u8>, track: &[u8]) {
    file.extend_from_slice(b"MTrk");
    file.extend_from_slice(&(track.len() as u32).to_be_bytes());
    file.extend_from_slice(track);
}

fn finish(track: &mut Vec<u8>, delta: u32) {
    variable(delta, track);
    track.extend_from_slice(&[0xff, 0x2f, 0]);
}

// Zero-based General MIDI programs for the built-in pitched voices.
const PROGRAMS: [(Sound, u8); 23] = [
    (Sound::Keys, 0),
    (Sound::Bass, 38),
    (Sound::Pluck, 45),
    (Sound::Pad, 89),
    (Sound::Saw, 81),
    (Sound::Bell, 14),
    (Sound::Marimba, 12),
    (Sound::Organ, 16),
    (Sound::Flute, 73),
    (Sound::Strings, 48),
    (Sound::Sub808, 38),
    (Sound::Punch808, 38),
    (Sound::Dirt808, 39),
    (Sound::FingerBass, 33),
    (Sound::TinePiano, 4),
    (Sound::MutedGuitar, 28),
    (Sound::PulseLead, 80),
    (Sound::BrightPiano, 1),
    (Sound::Harp, 46),
    (Sound::Vibraphone, 11),
    (Sound::Clarinet, 71),
    (Sound::SoftBrass, 61),
    (Sound::ReeseBass, 87),
];

fn drum(sound: Sound) -> bool {
    !sound.melodic() && sound != Sound::Sample
}

pub fn export(project: &Project, mode: Mode, path: &Path) -> Result<()> {
    project.validate()?;
    let bars = mode.bars(project);
    if bars == 0 {
        return Err("Choose a pattern or arrange clips before exporting MIDI.".into());
    }
    // Preserve the swung feel to the nearest MIDI tick, even across a bar boundary.
    let tick = |step: usize| {
        let delay = if step % 2 == 1 {
            project.swing as f64 * 0.0045
        } else {
            0.
        };
        ((step as f64 + delay) * (PPQ / 4) as f64).round() as u32
    };
    let end = tick(bars * STEPS as usize);
    let mut events = vec![Vec::new(); project.tracks.len()];
    let mut total = 0;
    let mut ties = BTreeMap::new();
    let mut append = |id: usize, bar: usize, lane: usize| -> Result<()> {
        for n in &project.patterns[id].notes {
            total += 2 * usize::from(n.hits);
            if total > MAX_EVENTS {
                return Err("Too many MIDI events. Export one pattern at a time.".into());
            }
            let start = bar * STEPS as usize + n.step as usize;
            let stop = start + n.len as usize;
            if let Some(tie) = n.tie {
                let id = (lane, tie, n.track, n.key);
                if let Some(&(last, off)) = ties.get(&id) {
                    if n.step == 0 && last == start {
                        events[n.track][off] = (tick(stop), 0x80, n.key, 0);
                        ties.insert(id, (stop, off));
                        continue;
                    }
                }
                ties.insert(id, (stop, events[n.track].len() + 1));
            }
            let origin = tick(start);
            let span = u64::from(tick(start + 1) - origin);
            let mut pulses = n
                .pulses()
                .map(|sub| origin + Note::tick_offset(span, sub) as u32)
                .peekable();
            while let Some(on) = pulses.next() {
                let off = pulses.peek().copied().unwrap_or_else(|| tick(stop));
                events[n.track].push((on, 0x90u8, n.key, n.velocity));
                events[n.track].push((off, 0x80, n.key, 0));
            }
        }
        Ok(())
    };
    match mode {
        Mode::Pattern(id) => append(id, 0, 0)?,
        Mode::Song => {
            for (lane_id, lane) in project.arrangement.iter().enumerate() {
                for (bar, id) in lane.iter().enumerate() {
                    if let Some(id) = id {
                        append(*id, bar, lane_id)?
                    }
                }
            }
        }
    }
    if total == 0 {
        return Err("There are no notes to export.".into());
    }
    let count = events.iter().filter(|e| !e.is_empty()).count() + 1;
    let mut file = b"MThd\0\0\0\x06\0\x01".to_vec();
    file.extend_from_slice(&(count as u16).to_be_bytes());
    file.extend_from_slice(&(PPQ as u16).to_be_bytes());
    let mut tempo = vec![];
    let mut markers = vec![0];
    if mode == Mode::Song {
        markers.extend(project.tempos.iter().map(|t| t.step));
        markers.extend(project.meters.iter().map(|m| m.step));
        markers.extend(
            project
                .sections
                .iter()
                .filter(|s| s.bar < bars)
                .map(|s| s.bar * STEPS as usize),
        );
        markers.sort_unstable();
        markers.dedup();
    }
    let mut last = 0;
    for step in markers.into_iter().take_while(|&s| tick(s) <= end) {
        let time = tick(step);
        if step == 0
            || project
                .tempos
                .binary_search_by_key(&step, |t| t.step)
                .is_ok()
        {
            let micros = (60_000_000_f64 / project.tempo_at(step) as f64).round() as u32;
            variable(time - last, &mut tempo);
            tempo.extend_from_slice(&[0xff, 0x51, 3]);
            tempo.extend_from_slice(&micros.to_be_bytes()[1..]);
            last = time;
        }
        let meter = if mode == Mode::Song {
            project.meter_at(step)
        } else {
            Meter::default()
        };
        if meter.step == step {
            variable(time - last, &mut tempo);
            tempo.extend_from_slice(&[0xff, 0x58, 4, meter.beats, meter.unit.ilog2() as u8, 24, 8]);
            last = time;
        }
        if mode == Mode::Song && step < bars * STEPS as usize && step.is_multiple_of(STEPS as usize)
        {
            if let Ok(i) = project
                .sections
                .binary_search_by_key(&(step / STEPS as usize), |s| s.bar)
            {
                let name = project.sections[i].name.as_bytes();
                variable(time - last, &mut tempo);
                tempo.extend_from_slice(&[0xff, 0x06]);
                variable(name.len() as u32, &mut tempo);
                tempo.extend_from_slice(name);
                last = time;
            }
        }
    }
    finish(&mut tempo, end - last);
    chunk(&mut file, &tempo);
    let mut melodic = 0;
    for (t, mut line) in project.tracks.iter().zip(events) {
        if line.is_empty() {
            continue;
        }
        let channel = if drum(t.sound) {
            9
        } else {
            if melodic == 9 {
                melodic += 1
            }
            if melodic == 16 {
                return Err("MIDI export supports 15 pitched channels plus drums.".into());
            }
            melodic += 1;
            melodic - 1
        };
        let mut track = vec![0, 0xff, 3];
        variable(t.name.len() as u32, &mut track);
        track.extend_from_slice(t.name.as_bytes());
        if let Some(program) = t.midi_program.or_else(|| {
            PROGRAMS
                .iter()
                .find(|&&(sound, _)| sound == t.sound)
                .map(|&(_, program)| program)
        }) {
            track.extend_from_slice(&[0, 0xc0 | channel, program]);
        }
        if mode == Mode::Song {
            for c in t.controls.iter().take_while(|c| tick(c.step) <= end) {
                let (kind, a, b) = match c.message {
                    ControlMessage::Cc(id, value) => (0xb0, id, value),
                    ControlMessage::Bend(v) => (0xe0, (v & 127) as u8, (v >> 7) as u8),
                };
                line.push((tick(c.step), kind, a, b));
                total += 1;
            }
        }
        // Stable ordering preserves simultaneous controller messages.
        line.sort_by_key(|&(time, status, _, _)| {
            (
                time,
                match status {
                    0x80 => 0,
                    0x90 => 2,
                    _ => 1,
                },
            )
        });
        let mut last = 0;
        for (time, status, key, velocity) in line {
            variable(time - last, &mut track);
            last = time;
            track.extend_from_slice(&[status | channel, key, velocity]);
        }
        finish(&mut track, end - last);
        chunk(&mut file, &track);
    }
    if total + project.tempos.len() + project.meters.len() + project.sections.len() > MAX_EVENTS {
        return Err("Too many MIDI events. Export one pattern at a time.".into());
    }
    atomic_write(path, |out| out.write_all(&file).map_err(err))
}

struct Reader<'a>(&'a [u8]);
impl<'a> Reader<'a> {
    fn take(&mut self, n: usize) -> Result<&'a [u8]> {
        let (data, rest) = self.0.split_at_checked(n).ok_or("Truncated MIDI file")?;
        self.0 = rest;
        Ok(data)
    }
    fn byte(&mut self) -> Result<u8> {
        Ok(self.take(1)?[0])
    }
    fn word(&mut self) -> Result<u16> {
        Ok(u16::from_be_bytes(self.take(2)?.try_into().unwrap()))
    }
    fn number(&mut self) -> Result<u32> {
        let mut value = 0;
        for _ in 0..4 {
            let b = self.byte()?;
            value = (value << 7) | (b & 127) as u32;
            if b < 128 {
                return Ok(value);
            }
        }
        Err("Invalid MIDI variable length".into())
    }
    fn chunk(&mut self, tag: &[u8; 4]) -> Result<Reader<'a>> {
        if self.take(4)? != tag {
            return Err("Missing MIDI header or track".into());
        }
        let len = u32::from_be_bytes(self.take(4)?.try_into().unwrap()) as usize;
        Ok(Reader(self.take(len)?))
    }
    fn data(&mut self) -> Result<u8> {
        let b = self.byte()?;
        if b > 127 {
            return Err("Invalid MIDI data byte".into());
        }
        Ok(b)
    }
}

#[derive(Clone, Copy)]
struct MidiNote {
    step: usize,
    delay: u8,
    end: usize,
    release_ticks: usize,
    track: usize,
    key: u8,
    velocity: u8,
}

impl MidiNote {
    fn onset(self) -> usize {
        self.step * usize::from(TICKS_PER_STEP) + usize::from(self.delay)
    }
}

// Keep MIDI note-ons at 96 PPQ, independently of the step-resolution
// conductor. Only combine runs that can be represented by one roll
// without losing individual velocities or an intervening release.
fn collapse_rolls(notes: &[MidiNote]) -> Vec<Option<(MidiNote, u8)>> {
    let mut groups = BTreeMap::<_, Vec<usize>>::new();
    for (i, n) in notes.iter().enumerate() {
        groups.entry((n.track, n.step, n.key)).or_default().push(i);
    }
    let mut result = notes.iter().map(|&n| Some((n, 1))).collect::<Vec<_>>();
    for group in groups.values_mut() {
        if group.len() < 2 || group.len() > 8 {
            continue;
        }
        let hits = group.len() as u8;
        if !HIT_COUNTS.contains(&hits) {
            continue;
        }
        group.sort_by_key(|&i| notes[i].delay);
        let mut first = notes[group[0]];
        let last = notes[*group.last().unwrap()];
        let stride = TICKS_PER_STEP / hits;
        if first.delay >= stride
            || first.step / PART != (last.end - 1) / PART
            || last.release_ticks != last.end * usize::from(TICKS_PER_STEP)
            || !group.iter().enumerate().all(|(ordinal, &i)| {
                let n = notes[i];
                n.velocity == first.velocity
                    && n.delay == first.delay + ordinal as u8 * stride
                    && (ordinal == 0 || notes[group[ordinal - 1]].release_ticks == n.onset())
            })
        {
            continue;
        }
        first.end = last.end;
        result[group[0]] = Some((first, hits));
        for &i in &group[1..] {
            result[i] = None;
        }
    }
    result
}

#[derive(Default)]
struct Score {
    sections: BTreeMap<usize, String>,
    tempos: BTreeMap<usize, u16>,
    meters: BTreeMap<usize, Meter>,
    controls: usize,
    end: usize,
    tracks: Vec<Track>,
    notes: Vec<MidiNote>,
    events: usize,
}
fn drum_sound(key: u8) -> Sound {
    match key {
        35 | 36 => Sound::Kick,
        37 => Sound::Rim,
        39 => Sound::Clap,
        42 | 44 => Sound::Hat,
        46 => Sound::OpenHat,
        56 => Sound::Cowbell808,
        _ => Sound::Snare,
    }
}
impl Score {
    fn parse_track(&mut self, mut input: Reader<'_>, division: u16) -> Result<()> {
        let mut clock = 0u64;
        let mut running = None;
        let mut slots = BTreeMap::new();
        let mut programs = [0; 16];
        let mut controls: [Vec<Control>; 16] = std::array::from_fn(|_| vec![]);
        let mut pending = BTreeMap::new();
        let mut name = String::new();
        loop {
            self.events += 1;
            if self.events > MAX_EVENTS + 1024 {
                return Err("MIDI event limit exceeded".into());
            }
            clock += input.number()? as u64;
            let position = ((clock * 4 + division as u64 / 2) / division as u64) as usize;
            if position > LIMIT {
                return Err("MIDI exceeds the 128-bar Playlist.".into());
            }
            self.end = self.end.max(position);
            let first = input.byte()?;
            if first == 0xff || first == 0xf0 || first == 0xf7 {
                running = None;
                let kind = if first == 0xff {
                    Some(input.byte()?)
                } else {
                    None
                };
                let len = input.number()? as usize;
                let data = input.take(len)?;
                match kind {
                    Some(0x2f) => {
                        if !data.is_empty() || !input.0.is_empty() {
                            return Err("Invalid MIDI end marker".into());
                        }
                        break;
                    }
                    Some(3) => {
                        name = String::from_utf8_lossy(data)
                            .chars()
                            .filter(|c| !c.is_control())
                            .take(36)
                            .collect()
                    }
                    Some(0x06)
                        if clock.is_multiple_of(4 * u64::from(division)) && position < LIMIT =>
                    {
                        let label: String = String::from_utf8_lossy(data)
                            .chars()
                            .filter(|c| !c.is_control())
                            .skip_while(|c| c.is_whitespace())
                            .take(SECTION_NAME_LIMIT)
                            .collect();
                        if !label.trim_end().is_empty() {
                            self.sections
                                .insert(position / STEPS as usize, label.trim_end().to_owned());
                        }
                    }
                    Some(0x51) => {
                        let &[a, b, c] = data else {
                            return Err("Malformed MIDI tempo".into());
                        };
                        let us = u32::from_be_bytes([0, a, b, c]);
                        let bpm = (60_000_000_f64 / us as f64).round() as u16;
                        if !(40..=240).contains(&bpm) {
                            return Err("MIDI tempo must be 40–240 BPM.".into());
                        }
                        self.tempos.insert(position, bpm);
                    }
                    Some(0x58) => {
                        let &[beats, exp, _, _] = data else {
                            return Err("Malformed MIDI meter".into());
                        };
                        if beats == 0 || exp > 4 {
                            return Err(
                                "Use a MIDI meter with a denominator of 1, 2, 4, 8 or 16.".into()
                            );
                        }
                        self.meters.insert(
                            position,
                            Meter {
                                step: position,
                                beats,
                                unit: 1 << exp,
                            },
                        );
                    }
                    _ => {}
                }
                continue;
            }
            let (status, key) = if first < 128 {
                (running.ok_or("Missing MIDI running status")?, first)
            } else if first < 0xf0 {
                running = Some(first);
                (first, input.data()?)
            } else {
                return Err("Unsupported MIDI status".into());
            };
            let kind = status & 0xf0;
            let ch = status & 15;
            if kind == 0xc0 {
                programs[ch as usize] = key;
                continue;
            }
            if kind == 0xd0 {
                continue;
            }
            let value = input.data()?;
            if matches!(kind, 0xb0 | 0xe0) {
                let message = if kind == 0xb0 {
                    ControlMessage::Cc(key, value)
                } else {
                    ControlMessage::Bend(key as u16 | ((value as u16) << 7))
                };
                controls[ch as usize].push(Control {
                    step: position,
                    message,
                });
                continue;
            }
            if !matches!(kind, 0x80 | 0x90) {
                continue;
            }
            let queue = pending.entry((ch, key)).or_insert_with(VecDeque::new);
            let ticks = ((clock * 4 * u64::from(TICKS_PER_STEP) + u64::from(division) / 2)
                / u64::from(division)) as usize;
            if kind == 0x90 && value > 0 {
                if !(12..=107).contains(&key) {
                    return Err("MIDI note outside C0–B7.".into());
                }
                // A program change while the key is held affects only later attacks.
                queue.push_back((ticks, value, programs[ch as usize]));
                continue;
            }
            let Some((onset, velocity, program)) = queue.pop_front() else {
                continue;
            };
            let start = onset / usize::from(TICKS_PER_STEP);
            let end = position.max(start + 1);
            if end > LIMIT {
                return Err("Note exceeds the 128-bar Playlist.".into());
            }
            self.end = self.end.max(end);
            let percussion = ch == 9;
            let voice = PROGRAMS
                .iter()
                .position(|&(_, p)| p == program)
                .unwrap_or(0);
            let slot = (ch, if percussion { key } else { program });
            let track = if let Some(&id) = slots.get(&slot) {
                id
            } else {
                if self.tracks.len() >= MAX_TRACKS {
                    return Err("More than 16 MIDI parts after separating sounds.".into());
                }
                let mut t = Track::new(if percussion {
                    drum_sound(key)
                } else {
                    PROGRAMS[voice].0
                });
                t.echo = 0;
                if !percussion {
                    t.midi_program = Some(program);
                }
                if !name.is_empty() {
                    t.name = if percussion {
                        format!("{name} {key}")
                    } else {
                        name.clone()
                    };
                    t.custom_name = true;
                }
                let id = self.tracks.len();
                slots.insert(slot, id);
                self.tracks.push(t);
                id
            };
            self.notes.push(MidiNote {
                step: start,
                delay: (onset % usize::from(TICKS_PER_STEP)) as u8,
                end,
                release_ticks: ticks,
                track,
                key,
                velocity,
            });
        }
        if pending.values().any(|q| !q.is_empty()) {
            return Err("MIDI contains notes without note-offs.".into());
        }
        for ((channel, _), track) in slots {
            let events = &controls[channel as usize];
            self.controls += events.len();
            if self.controls > MAX_CONTROLS {
                return Err("Too many MIDI controller events.".into());
            }
            self.tracks[track].controls.clone_from(events);
        }
        Ok(())
    }
    fn build(self, title: String) -> Result<Project> {
        if self.notes.is_empty() {
            return Err("No MIDI notes found.".into());
        }
        let mut p = Project::empty();
        p.title = title;
        p.tempo = self.tempos.get(&0).copied().unwrap_or(120);
        p.tempos = self
            .tempos
            .into_iter()
            .filter(|(step, _)| *step != 0)
            .map(|(step, bpm)| Tempo { step, bpm })
            .collect();
        p.meters = self.meters.into_values().collect();
        p.sections = self
            .sections
            .into_iter()
            .map(|(bar, name)| Section { bar, name })
            .collect();
        p.tracks = self.tracks;
        p.patterns.clear();
        let bars = self.end.div_ceil(STEPS as usize);
        for bar in (0..bars).step_by(MAX_BARS as usize) {
            p.arrangement[0][bar] = Some(p.patterns.len());
            p.patterns.push(Pattern {
                bars: (bars - bar).min(MAX_BARS as usize) as u8,
                ..Pattern::default()
            });
        }
        for (i, (note, hits)) in collapse_rolls(&self.notes)
            .into_iter()
            .flatten()
            .enumerate()
        {
            let MidiNote {
                step: mut start,
                end,
                track,
                key,
                velocity,
                delay,
                ..
            } = note;
            let tie = (start / PART != (end - 1) / PART).then_some(i as u32);
            while start < end {
                let pattern = &mut p.patterns[start / PART];
                let stop = end.min((start / PART + 1) * PART);
                if pattern.notes.len() >= MAX_NOTES {
                    return Err("MIDI exceeds 4096 notes per pattern.".into());
                }
                pattern.notes.push(Note {
                    delay_ticks: if tie.is_some() { 0 } else { delay },
                    hits,
                    tie,
                    velocity,
                    ..Note::new(track, (start % PART) as u8, key, (stop - start) as u8)
                });
                start = stop;
            }
        }
        p.validate()?;
        Ok(p)
    }
}

pub fn import(path: &Path) -> Result<Project> {
    if path.metadata().map_err(err)?.len() > MAX_FILE {
        return Err("MIDI file exceeds 8 MB.".into());
    }
    let bytes = std::fs::read(path).map_err(err)?;
    let mut stream = Reader(&bytes);
    let mut header = stream.chunk(b"MThd")?;
    let format = header.word()?;
    let count = header.word()?;
    let division = header.word()?;
    if format > 1
        || count == 0
        || count > 256
        || format == 0 && count != 1
        || !(1..=0x7fff).contains(&division)
    {
        return Err("Use format 0 or 1 MIDI with PPQ timing and up to 256 tracks.".into());
    }
    let mut score = Score::default();
    for _ in 0..count {
        score.parse_track(stream.chunk(b"MTrk")?, division)?;
    }
    if !stream.0.is_empty() {
        return Err("Unexpected data after MIDI tracks.".into());
    }
    score.build(
        path.file_stem()
            .unwrap_or_default()
            .to_string_lossy()
            .chars()
            .take(48)
            .collect(),
    )
}
