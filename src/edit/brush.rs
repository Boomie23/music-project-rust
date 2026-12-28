//! A stroke is a single undoable edit, even if the pointer skips columns.
use super::*;

#[derive(Clone, Copy, PartialEq)]
pub(crate) enum Brush {
    Paint,
    Erase,
    Velocity,
    Slide,
}

fn interpolate(from: i16, to: i16, distance: i16, offset: i16) -> i16 {
    if distance == 0 {
        return to;
    }
    let change = (to - from) * offset;
    from + (change + change.signum() * (distance / 2)) / distance
}

impl Studio {
    pub(crate) fn roll_stroke(&mut self, step: u8, value: i16) {
        let Some(Drag::RollBrush {
            brush,
            last: (from, start),
            mut changed,
            reset,
        }) = self.drag
        else {
            return;
        };
        let part = &self.project.patterns[self.pattern];
        let track = self.track;
        let mut notes = part.notes.clone();
        let distance = i16::from(step.abs_diff(from));
        let mut full = false;
        match brush {
            Brush::Paint => {
                let snap = self.roll.snap;
                let mut key = None;
                for d in (0..=distance).step_by(snap as usize) {
                    let at = if step >= from {
                        from + d as u8
                    } else {
                        from - d as u8
                    };
                    let mut pitch = interpolate(start, value, distance, d) as u8;
                    if self.roll.guide.lock && self.roll.guide.mode != 0 {
                        pitch = self.roll.guide.nearest(pitch);
                    }
                    // Visiting a cell again must never cut a sustain or stack two hits.
                    if notes.iter().any(|n| {
                        n.track == track
                            && n.key == pitch
                            && n.step < at + snap
                            && n.step + n.len > at
                    }) {
                        continue;
                    }
                    if notes.len() == MAX_NOTES {
                        full = true;
                        break;
                    }
                    notes.push(Note::new(track, at, pitch, snap));
                    key = Some(pitch);
                }
                if let Some(key) = key {
                    self.preview(key);
                }
            }
            Brush::Erase => {
                // Sample along the longer axis so vertical drags also cross every key.
                let count = distance.max((value - start).abs());
                let path = (0..=count)
                    .map(|d| {
                        (
                            interpolate(from.into(), step.into(), count, d) as u8,
                            interpolate(start, value, count, d) as u8,
                        )
                    })
                    .collect::<Vec<_>>();
                notes.retain(|n| {
                    n.track != track
                        || !path.iter().any(|&(at, pitch)| {
                            n.key == pitch && n.step <= at && at < n.step + n.len
                        })
                });
            }
            Brush::Slide | Brush::Velocity => {
                for (i, n) in notes.iter_mut().enumerate() {
                    if n.track != track
                        || !(from.min(step)..=from.max(step)).contains(&n.step)
                        || (!self.roll.selected.is_empty() && !self.roll.selected.contains(&i))
                    {
                        continue;
                    }
                    let target = interpolate(start, value, distance, n.step.abs_diff(from).into());
                    if brush == Brush::Slide {
                        if n.slide != target as i8 {
                            n.slide = target as i8;
                            n.tie = None;
                        }
                    } else {
                        n.velocity = target as u8;
                    }
                }
            }
        }
        let previous = &self.project.patterns[self.pattern].notes;
        if *previous != notes {
            let first = previous.len();
            if !changed {
                self.before();
                if matches!(brush, Brush::Paint | Brush::Erase) {
                    self.roll.selected.clear();
                    self.roll.originals.clear();
                }
                changed = true;
            } else {
                self.touch();
            }
            self.status = match brush {
                Brush::Paint => {
                    self.roll.selected.extend(first..notes.len());
                    format!(
                        "Painted {} notes   /   Ctrl+Z to undo",
                        self.roll.selected.len()
                    )
                }
                Brush::Erase => "Erasing notes   /   Ctrl+Z to undo".into(),
                Brush::Velocity => format!("Velocity   /   {value}"),
                Brush::Slide => format!("Slide   /   {value:+} semitones"),
            };
            self.project.patterns[self.pattern].notes = notes;
        }
        if full {
            self.status = "Pattern full. Ctrl+Z undoes the painted notes.".into();
        }
        self.drag = Some(Drag::RollBrush {
            brush,
            last: (step, value),
            changed,
            reset,
        });
    }
}
