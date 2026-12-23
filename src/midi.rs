//! Standard MIDI files. Translate note timing at the file boundary, outside the audio thread.
use crate::{engine::Mode, model::*};
use std::collections::{BTreeMap, VecDeque};
use std::io::Write;
use std::path::Path;

const PPQ: u32 = 480;
const MAX_FILE: u64 = 8 * 1024 * 1024;
const MAX_EVENTS: usize = 300_000;
const LIMIT: usize = BARS * STEPS as usize;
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
const PROGRAMS: [(Sound, u8); 6] = [
    (Sound::Keys, 0),
    (Sound::Bass, 38),
    (Sound::Pluck, 45),
    (Sound::Pad, 89),
    (Sound::Saw, 81),
    (Sound::Bell, 14),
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
    let mut append = |id: usize, bar: usize| -> Result<()> {
        for n in &project.patterns[id].notes {
            total += 2;
            if total > MAX_EVENTS {
                return Err("Too many MIDI events. Export one pattern at a time.".into());
            }
            let start = bar * STEPS as usize + n.step as usize;
            events[n.track].push((tick(start), 0x90u8, n.key, n.velocity));
            events[n.track].push((tick(start + n.len as usize), 0x80, n.key, 0));
        }
        Ok(())
    };
    match mode {
        Mode::Pattern(id) => append(id, 0)?,
        Mode::Song => {
            for lane in &project.arrangement {
                for (bar, id) in lane.iter().enumerate() {
                    if let Some(id) = id {
                        append(*id, bar)?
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
    let mut tempo = vec![0, 0xff, 0x51, 3];
    let micros = (60_000_000_f64 / project.tempo as f64).round() as u32;
    tempo.extend_from_slice(&micros.to_be_bytes()[1..]);
    tempo.extend_from_slice(&[0, 0xff, 0x58, 4, 4, 2, 24, 8]);
    finish(&mut tempo, end);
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
        if let Some(&(_, program)) = PROGRAMS.iter().find(|&&(sound, _)| sound == t.sound) {
            track.extend_from_slice(&[0, 0xc0 | channel, program]);
        }
        line.sort_unstable(); // note-off before a new note at the same tick
        let mut last = 0;
        for (time, status, key, velocity) in line {
            variable(time - last, &mut track);
            last = time;
            track.extend_from_slice(&[status | channel, key, velocity]);
        }
        finish(&mut track, end - last);
        chunk(&mut file, &track);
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

#[derive(Default)]
struct Score {
    tempo: Option<u32>,
    end: usize,
    tracks: Vec<Track>,
    notes: Vec<(usize, usize, usize, u8, u8)>,
    events: usize,
}
fn drum_sound(key: u8) -> Sound {
    match key {
        35 | 36 => Sound::Kick,
        37 => Sound::Rim,
        39 => Sound::Clap,
        42 | 44 => Sound::Hat,
        46 => Sound::OpenHat,
        _ => Sound::Snare,
    }
}
impl Score {
    fn parse_track(&mut self, mut input: Reader<'_>, division: u16) -> Result<()> {
        let mut clock = 0u64;
        let mut running = None;
        let mut slots = BTreeMap::new();
        let mut programs = [0; 16];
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
                    Some(0x51) => {
                        let &[a, b, c] = data else {
                            return Err("Malformed MIDI tempo".into());
                        };
                        let us = u32::from_be_bytes([0, a, b, c]);
                        if us == 0
                            || self.tempo.is_some_and(|old| old != us)
                            || self.tempo.is_none() && clock > 0
                        {
                            return Err("MIDI import requires a constant tempo.".into());
                        }
                        self.tempo = Some(us);
                    }
                    Some(0x58) if !data.starts_with(&[4, 2]) => {
                        return Err("Only 4/4 MIDI files are supported.".into())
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
            if !matches!(kind, 0x80 | 0x90) {
                continue;
            }
            let queue = pending.entry((ch, key)).or_insert_with(VecDeque::new);
            if kind == 0x90 && value > 0 {
                if !(12..=107).contains(&key) {
                    return Err("MIDI note outside C0–B7.".into());
                }
                // A program change while the key is held affects only later attacks.
                queue.push_back((position, value, programs[ch as usize]));
                continue;
            }
            let Some((start, velocity, program)) = queue.pop_front() else {
                continue;
            };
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
            let slot = (ch, if percussion { key as usize } else { voice });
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
            self.notes.push((start, end, track, key, velocity));
        }
        if pending.values().any(|q| !q.is_empty()) {
            return Err("MIDI contains notes without note-offs.".into());
        }
        Ok(())
    }
    fn build(self, title: String) -> Result<Project> {
        if self.notes.is_empty() {
            return Err("No MIDI notes found.".into());
        }
        let mut p = Project::empty();
        p.title = title;
        p.tempo = (60_000_000_f64 / self.tempo.unwrap_or(500000) as f64).round() as u16;
        if !(40..=240).contains(&p.tempo) {
            return Err("MIDI tempo must be 40–240 BPM.".into());
        }
        p.tracks = self.tracks;
        p.patterns.clear();
        let bars = self.end.div_ceil(STEPS as usize);
        for bar in (0..bars).step_by(MAX_BARS as usize) {
            p.arrangement[0][bar] = Some(p.patterns.len());
            p.patterns.push(Pattern {
                bars: (bars - bar).min(MAX_BARS as usize) as u8,
                notes: vec![],
            });
        }
        for (mut start, end, track, key, velocity) in self.notes {
            while start < end {
                let pattern = &mut p.patterns[start / PART];
                let stop = end.min((start / PART + 1) * PART);
                if pattern.notes.len() >= MAX_NOTES {
                    return Err("MIDI exceeds 4096 notes per pattern.".into());
                }
                pattern.notes.push(Note {
                    track,
                    step: (start % PART) as u8,
                    key,
                    len: (stop - start) as u8,
                    velocity,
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
