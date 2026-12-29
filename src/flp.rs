//! Read-only structural FLP import. No media paths are followed and no
//! instrument state is executed. All fixed record reads use checked slices.
use crate::model::*;
use std::collections::{BTreeMap, BTreeSet};
use std::io::Read;
use std::path::Path;

const LIMIT: usize = 32 * 1024 * 1024;
const BASE: u16 = 20480;
pub struct Import {
    pub project: Project,
    pub notes: usize,
    pub clips: usize,
    pub omitted_notes: usize,
    pub omitted_clips: usize,
    pub unsupported: BTreeSet<String>,
    pub extra_arrangements: usize,
}

fn take<'a>(input: &mut &'a [u8], count: usize) -> Result<&'a [u8], String> {
    let (a, b) = input.split_at_checked(count).ok_or("Truncated FLP event")?;
    *input = b;
    Ok(a)
}
fn word(data: &[u8], at: usize) -> u16 {
    u16::from_le_bytes([data[at], data[at + 1]])
}
fn dword(data: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(data[at..at + 4].try_into().unwrap())
}
fn size(input: &mut &[u8]) -> Result<usize, String> {
    let mut length = 0usize;
    for shift in [0, 7, 14, 21] {
        let v = take(input, 1)?[0];
        length |= ((v & 127) as usize) << shift;
        if v < 128 {
            return Ok(length);
        }
    }
    Err("Invalid FLP event length".into())
}

pub fn import(path: &Path) -> Result<Import, String> {
    let mut bytes = Vec::new();
    std::fs::File::open(path)
        .map_err(err)?
        .take(LIMIT as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(err)?;
    let mut report = parse(&bytes)?;
    report.project.title = path
        .file_stem()
        .unwrap_or_default()
        .to_string_lossy()
        .chars()
        .take(80)
        .collect();
    report.project.validate()?;
    Ok(report)
}

pub fn parse(mut input: &[u8]) -> Result<Import, String> {
    if input.len() > LIMIT {
        return Err("FLP exceeds 32 MB".into());
    }
    let header = take(&mut input, 22)?;
    if &header[..4] != b"FLhd"
        || dword(header, 4) != 6
        || word(header, 8) != 0
        || &header[14..18] != b"FLdt"
        || dword(header, 18) as usize != input.len()
    {
        return Err("Expected an FL Studio project with one data chunk.".into());
    }
    let ppq = word(header, 12) as u64;
    if !(1..=9600).contains(&ppq) {
        return Err("Invalid FLP timing resolution".into());
    }
    let grid = |ticks: u64| (ticks * 4 + ppq / 2) / ppq;
    let mut project = Project::empty();
    project.tracks.clear();
    project.patterns.clear();
    let mut report = Import {
        project,
        notes: 0,
        clips: 0,
        omitted_notes: 0,
        omitted_clips: 0,
        unsupported: BTreeSet::new(),
        extra_arrangements: 0,
    };
    let p = &mut report.project;
    let mut version = None;
    let mut bpm = None;
    let mut patterns = BTreeMap::<u16, Pattern>::new();
    let mut channels = BTreeMap::<u16, usize>::new();
    let mut selected = 1;
    let mut playlist = None;
    let mut events = 0;
    while !input.is_empty() {
        events += 1;
        if events > 500000 {
            return Err("Too many FLP events".into());
        }
        let id = take(&mut input, 1)?[0];
        let class = if id == 172 {
            (dword(take(&mut input, 4)?, 0) >> 28) as u8
        } else {
            id >> 4
        };
        let n = match class {
            0..=3 => 1,
            4..=7 => 2,
            8..=11 => 4,
            _ => size(&mut input)?,
        };
        let data = take(&mut input, n)?;
        match id {
            199 => {
                let major = std::str::from_utf8(data)
                    .map_err(err)?
                    .trim_end_matches('\0')
                    .split('.')
                    .next()
                    .and_then(|s| s.parse::<u8>().ok())
                    .ok_or("Invalid FL Studio version")?;
                version = Some(major);
            }
            156 => bpm = Some((dword(data, 0) as u64 + 500) / 1000),
            65 => selected = word(data, 0),
            201 | 203 if report.unsupported.len() < 64 => {
                let units: Vec<_> = data
                    .as_chunks::<2>()
                    .0
                    .iter()
                    .take(100)
                    .map(|p| word(p, 0))
                    .take_while(|x| *x != 0)
                    .collect();
                let name: String = String::from_utf16_lossy(&units)
                    .chars()
                    .filter(|c| !c.is_control())
                    .collect();
                if !name.trim().is_empty() {
                    report.unsupported.insert(name);
                }
            }
            224 => {
                let (rows, tail) = data.as_chunks::<24>();
                if !tail.is_empty() {
                    return Err("Incomplete FLP note record".into());
                }
                for row in rows {
                    let channel = word(row, 6);
                    let key = word(row, 12);
                    let pos = dword(row, 0) as u64;
                    let len = dword(row, 8) as u64;
                    let start = grid(pos);
                    let end = grid(pos + len).max(start + 1);
                    if word(row, 4) & 8 != 0
                        || !(12..=107).contains(&key)
                        || row[21] == 0
                        || len == 0
                        || selected == 0
                    {
                        report.omitted_notes += 1;
                        continue;
                    }
                    if end > MAX_BARS as u64 * STEPS as u64 {
                        return Err("FLP pattern exceeds eight bars".into());
                    }
                    let index = channels.len();
                    let track = *channels.entry(channel).or_insert_with(|| {
                        let mut t = Track::new(Sound::Keys);
                        t.name = format!("FL {} (muted)", channel as usize + 1);
                        t.mute = true;
                        t.echo = 0;
                        p.tracks.push(t);
                        index
                    });
                    if p.tracks.len() > MAX_TRACKS
                        || (!patterns.contains_key(&selected) && patterns.len() >= MAX_PATTERNS)
                    {
                        return Err(format!(
                            "FLP exceeds {MAX_TRACKS} note channels or {MAX_PATTERNS} patterns"
                        ));
                    }
                    let part = patterns.entry(selected).or_default();
                    if part.notes.len() >= MAX_NOTES {
                        return Err("FLP exceeds 4,096 notes per pattern".into());
                    }
                    part.bars = part.bars.max(end.div_ceil(STEPS as u64) as u8);
                    let mut note = Note::new(track, start as u8, key as u8, (end - start) as u8);
                    note.velocity = row[21].min(127);
                    part.notes.push(note);
                    report.notes += 1;
                }
            }
            233 => {
                if playlist.is_none() {
                    playlist = Some(data);
                } else {
                    report.extra_arrangements += 1;
                }
            }
            _ => {}
        }
    }
    let stride = match version {
        Some(20) => 32,
        Some(21) => 60,
        Some(24 | 25) => 80,
        Some(26) => 88,
        _ => return Err("Expected an FL Studio 20, 21 or 24–26 project.".into()),
    };
    let bpm = bpm.ok_or("Missing FLP tempo")?;
    if !(40..=240).contains(&bpm) {
        return Err("FLP tempo must be 40–240 BPM".into());
    }
    p.tempo = bpm as u16;
    if report.notes == 0 {
        return Err("No supported pattern notes found in this FLP.".into());
    }
    let mut ids = BTreeMap::new();
    for (number, part) in patterns {
        ids.insert(number, p.patterns.len());
        p.patterns.push(part);
    }
    let data = playlist.unwrap_or_default();
    if !data.len().is_multiple_of(stride) {
        return Err("Unsupported FLP Playlist record size".into());
    }
    for item in data.chunks_exact(stride) {
        if word(item, 4) != BASE {
            return Err("Unsupported FLP Playlist layout".into());
        }
        let index = word(item, 6).saturating_sub(BASE);
        let Some(&id) = ids.get(&index) else {
            report.omitted_clips += 1;
            continue;
        };
        let start = dword(item, 0) as u64;
        let length = dword(item, 8) as u64;
        let beats = ppq * 4;
        let lane = 499usize.wrapping_sub(word(item, 12) as usize);
        let bar = (start / beats) as usize;
        let bars = p.patterns[id].bars as usize;
        if lane >= LANES
            || word(item, 18) & 0x2000 != 0
            || !matches!(dword(item, 24), 0 | 0xffffffff | 0xbf800000)
            || !start.is_multiple_of(beats)
            || length == 0
            || !length.is_multiple_of(beats * bars as u64)
            || start + length > BARS as u64 * beats
        {
            report.omitted_clips += 1;
            continue;
        }
        let count = (length / beats) as usize;
        if !(bar..bar + count)
            .step_by(bars)
            .all(|b| p.can_place(lane, b, id, None))
        {
            report.omitted_clips += 1;
            continue;
        }
        for b in (bar..bar + count).step_by(bars) {
            p.arrangement[lane][b] = Some(id);
            report.clips += 1;
        }
    }
    p.validate()?;
    Ok(report)
}
