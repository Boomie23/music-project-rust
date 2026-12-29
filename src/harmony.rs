//! Piano Roll helpers. Scale choices are editor state. Applying a tool
//! commits ordinary editable notes, with no extra processing during playback.
use super::*;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Copy, PartialEq)]
pub(crate) struct Humanize {
    pub velocity: u8,
    pub delay: u8,
    pub together: bool,
    pub variation: u32,
}

impl Default for Humanize {
    fn default() -> Self {
        Self {
            velocity: 9,
            delay: 2,
            together: true,
            variation: 1,
        }
    }
}

impl Humanize {
    /// Make the same variation repeatable while auditioning. Separate
    /// streams keep velocities fixed when only the timing amount changes.
    fn draw(self, stream: u32, max: u8) -> u8 {
        let mut x = self.variation.wrapping_mul(0x9e37_79b9) ^ stream.wrapping_mul(0x85eb_ca6b);
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        (x % (u32::from(max) + 1)) as u8
    }

    pub fn edit(self, notes: &mut [Note], track: usize, selected: &BTreeSet<usize>) {
        const SIZE: usize = STEPS as usize * MAX_BARS as usize;
        let mut room = [self.delay; SIZE];
        let mut keys = [0u128; SIZE];
        let mut repeated = [0u128; SIZE];
        let include = |i: usize, n: &Note| {
            n.track == track && n.tie.is_none() && (selected.is_empty() || selected.contains(&i))
        };
        let remaining = |n: &Note| TICKS_PER_STEP / n.hits - 1 - n.delay_ticks;
        for (i, n) in notes.iter().enumerate().filter(|(_, n)| n.track == track) {
            let step = n.step as usize;
            let key = 1u128 << n.key;
            // Imported, separately accented hits can share a key and step.
            // Do not collapse those attacks or move past an unselected hit.
            repeated[step] |= keys[step] & key;
            keys[step] |= key;
            if include(i, n) {
                room[step] = room[step].min(remaining(n));
            }
        }
        for (i, n) in notes.iter_mut().enumerate() {
            if !include(i, n) {
                continue;
            }
            let step = n.step as usize;
            let low = n.velocity.saturating_sub(self.velocity).max(1);
            let high = n.velocity.saturating_add(self.velocity).min(127);
            n.velocity = low + self.draw(i as u32 * 2, high - low);
            let same_key = 1u128 << n.key;
            let delay = if repeated[step] & same_key != 0 {
                0
            } else if self.together {
                self.draw(step as u32 * 2 + 1, room[step])
            } else {
                self.draw(i as u32 * 2 + 1, self.delay.min(remaining(n)))
            };
            n.delay_ticks += delay;
        }
    }
}

/// Read destinations from the unedited pattern, including unselected notes.
/// A failed edit never leaves a half-connected phrase behind.
pub(crate) fn slide_to_next(
    part: &Pattern,
    track: usize,
    selected: &BTreeSet<usize>,
) -> Result<Vec<Note>, &'static str> {
    let mut starts = BTreeMap::new();
    for n in part.notes.iter().filter(|n| n.track == track) {
        starts
            .entry(n.step)
            .and_modify(|at| *at = None)
            .or_insert(Some(n));
    }
    let mut notes = part.notes.clone();
    let mut has_target = false;
    for (i, n) in notes.iter_mut().enumerate() {
        if n.track != track || !selected.is_empty() && !selected.contains(&i) {
            continue;
        }
        let Some((_, target)) = starts.range(n.step + 1..).next() else {
            continue;
        };
        let (Some(_), Some(next)) = (starts[&n.step], *target) else {
            return Err("Slide needs one pitch at each end. Choose a line without chords.");
        };
        if n.tie.is_some() || next.tie.is_some() {
            return Err("Choose notes without ties across pattern boundaries.");
        }
        if n.timed() || next.timed() {
            return Err("Use On grid in Timing and rolls before connecting these pitches.");
        }
        let interval = next.key as i16 - n.key as i16;
        if !(-24..=24).contains(&interval) {
            return Err("A slide can span up to 24 semitones. Move the pitches closer.");
        }
        n.len = next.step - n.step;
        n.slide = interval as i8;
        has_target = true;
    }
    if !has_target {
        return Err("Choose a note with a later note on this channel in the same pattern.");
    }
    Ok(notes)
}

pub(crate) const SCALES: &[(&str, &[u8])] = &[
    ("Off", &[]),
    ("Major", &[0, 2, 4, 5, 7, 9, 11]),
    ("Natural minor", &[0, 2, 3, 5, 7, 8, 10]),
    ("Harmonic minor", &[0, 2, 3, 5, 7, 8, 11]),
    ("Dorian", &[0, 2, 3, 5, 7, 9, 10]),
    ("Phrygian", &[0, 1, 3, 5, 7, 8, 10]),
    ("Lydian", &[0, 2, 4, 6, 7, 9, 11]),
    ("Mixolydian", &[0, 2, 4, 5, 7, 9, 10]),
    ("Major pentatonic", &[0, 2, 4, 7, 9]),
    ("Minor pentatonic", &[0, 3, 5, 7, 10]),
    ("Blues", &[0, 3, 5, 6, 7, 10]),
];

#[derive(Clone, Copy)]
pub(crate) struct Scale {
    pub root: u8,
    pub mode: usize,
    pub lock: bool,
    pub ghosts: bool,
}

impl Default for Scale {
    fn default() -> Self {
        Self {
            root: 0,
            mode: 0,
            lock: false,
            ghosts: true,
        }
    }
}

impl Scale {
    pub fn contains(self, key: u8) -> bool {
        self.mode == 0 || SCALES[self.mode].1.contains(&((key + 12 - self.root) % 12))
    }

    pub fn nearest(self, key: u8) -> u8 {
        for d in 0..=12 {
            for k in [key.saturating_sub(d), key.saturating_add(d)] {
                if (12..=107).contains(&k) && self.contains(k) {
                    return k;
                }
            }
        }
        key
    }
}

#[derive(Clone, Copy, Default)]
pub(crate) struct Stamp {
    pub shape: usize,
    pub inversion: usize,
}

impl Stamp {
    pub fn size(self) -> usize {
        edit::CHORDS.get(self.shape).map_or_else(
            || {
                if self.shape == edit::CHORDS.len() {
                    3
                } else {
                    4
                }
            },
            |(_, intervals)| intervals.len() + 1,
        )
    }

    pub fn keys(self, root: u8, guide: Scale) -> Result<Vec<u8>, &'static str> {
        let shape = edit::CHORDS.get(self.shape);
        let root = if guide.lock || shape.is_none() {
            guide.nearest(root)
        } else {
            root
        };
        let mut keys = vec![root];
        if let Some((_, intervals)) = shape {
            keys.extend(intervals.iter().map(|k| root + k));
        } else {
            if SCALES[guide.mode].1.len() != 7 {
                return Err("Choose a seven-note scale with Ctrl+K first.");
            }
            // Stack every other scale degree from the clicked root.
            keys.extend(
                (root + 1..=107)
                    .filter(|&key| guide.contains(key))
                    .skip(1)
                    .step_by(2)
                    .take(self.size() - 1),
            );
        }
        for key in keys.iter_mut().take(self.inversion) {
            *key += 12;
        }
        keys.sort_unstable();
        if keys.len() != self.size() || keys.iter().any(|&key| key > 107) {
            return Err("Choose a lower root or inversion.");
        }
        Ok(keys)
    }
}

#[derive(Clone, Copy, PartialEq)]
pub(crate) enum Direction {
    Up,
    Down,
    UpDown,
    DownUp,
}

pub(crate) struct Arp {
    pub direction: Direction,
    pub step: u8,
    pub octaves: u8,
    pub gate: u8,
}

pub(crate) struct Plan {
    pub notes: Vec<Note>,
    pub first: usize,
}

impl Arp {
    pub fn new(step: u8) -> Self {
        Self {
            direction: Direction::Up,
            step,
            octaves: 1,
            gate: step,
        }
    }

    /// Keep all unselected notes and single-note starts. Each selected chord
    /// runs to its last release or to the next chord, whichever comes first.
    pub fn plan(&self, app: &Studio) -> Result<Plan, &'static str> {
        let part = &app.project.patterns[app.pattern];
        let mut chords: BTreeMap<u8, Vec<Note>> = BTreeMap::new();
        let mut notes = Vec::new();
        for (i, &n) in part.notes.iter().enumerate() {
            if n.track == app.track
                && (app.roll.selected.is_empty() || app.roll.selected.contains(&i))
            {
                chords.entry(n.step).or_default().push(n);
            } else {
                notes.push(n);
            }
        }
        chords.retain(|_, group| {
            if group.len() == 1 {
                notes.push(group[0]);
                false
            } else {
                true
            }
        });
        if chords.is_empty() {
            return Err("Select two or more notes starting together, or draw a chord.");
        }
        let mut occupied = notes
            .iter()
            .filter(|n| n.track == app.track)
            .map(|n| (n.step, n.key))
            .collect::<BTreeSet<_>>();
        let first = notes.len();
        let mut groups = chords.into_iter().peekable();
        while let Some((start, mut group)) = groups.next() {
            if group.iter().any(|n| n.tie.is_some()) {
                return Err("Choose a chord without notes tied across pattern boundaries.");
            }
            group.sort_by_key(|n| n.key);
            let stop = group
                .iter()
                .map(|n| n.step + n.len)
                .max()
                .unwrap()
                .min(groups.peek().map_or(part.steps(), |(step, _)| *step));
            let mut keys = Vec::new();
            for octave in 0..self.octaves {
                for &n in &group {
                    let key = n.key + octave * 12;
                    if key > 107 {
                        return Err("Lower the chord or use fewer octaves.");
                    }
                    keys.push(Note { key, ..n });
                }
            }
            keys.sort_by_key(|n| n.key);
            keys.dedup_by_key(|n| n.key);
            if matches!(self.direction, Direction::Down | Direction::DownUp) {
                keys.reverse();
            }
            if matches!(self.direction, Direction::UpDown | Direction::DownUp) && keys.len() > 2 {
                for i in (1..keys.len() - 1).rev() {
                    keys.push(keys[i]);
                }
            }
            if stop - start <= self.step {
                return Err("Lengthen the chord or choose a faster rate for at least two hits.");
            }
            for (i, step) in (start..stop).step_by(self.step as usize).enumerate() {
                if notes.len() >= MAX_NOTES {
                    return Err("The result would exceed 4096 notes.");
                }
                let mut n = keys[i % keys.len()];
                n.step = step;
                n.len = self.gate.min(stop - step);
                if !occupied.insert((n.step, n.key)) {
                    return Err(
                        "A generated note would overlap an existing start on the same key.",
                    );
                }
                notes.push(n);
            }
        }
        Ok(Plan { notes, first })
    }
}

impl Studio {
    pub(crate) fn apply_arp(&mut self, plan: Plan) {
        self.before();
        self.roll.originals.clear();
        self.roll.selected = (plan.first..plan.notes.len()).collect();
        self.project.patterns[self.pattern].notes = plan.notes;
        self.status = format!(
            "Arpeggiated {} notes. Ctrl Z to undo.",
            self.roll.selected.len()
        );
    }
}
