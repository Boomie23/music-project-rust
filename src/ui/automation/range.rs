//! Playlist commands use the same per-slot SONG curves as Mixer and F11.
use super::*;
use AutomationTarget::*;

pub(crate) struct AutomationCopy {
    pan: bool,
    steps: usize,
    points: Vec<Point>,
}

#[derive(Clone, Copy)]
enum Action {
    Rise,
    Fall,
    Copy,
    Paste,
    Clear,
}

impl Studio {
    pub(super) fn automation_header(&mut self, s: &Surface, r: Rect) {
        let x = r.left();
        let y = r.top();
        let button = |at, w, text| s.small(rect(x + at, y, w, 22.), text, false);
        let track = &self.project.tracks[self.track];
        let built_in = track.chain.len();
        let count = built_in + track.external.len();
        if count > 0 {
            let prev = button(0., 44., "‹ FX");
            let next = button(48., 44., "FX ›");
            if prev || next {
                let i = match self.automation_target {
                    Internal(i) => i,
                    External(i) => built_in + i,
                    Volume | Pan if next => count - 1,
                    Volume | Pan => 0,
                };
                let index = if prev {
                    (i + count - 1) % count
                } else {
                    (i + 1) % count
                };
                self.automation_target = if index < built_in {
                    Internal(index)
                } else {
                    External(index - built_in)
                };
            }
        } else {
            s.text(x + 5., y + 11., "SONG", 12., DIM);
        }
        let name = match self.automation_target {
            Volume => "Volume".into(),
            Pan => "Pan".into(),
            Internal(i) => format!("FX {} wet · {}", i + 1, track.chain[i].kind.name()),
            External(i) => format!(
                "Ext {} wet · {}",
                i + 1,
                short(&track.external[i].effect.name, 12)
            ),
        };
        s.text(x + 99., y + 11., &name, 12., color(self.track));
        if let Some((a, b)) = self.transport.song_loop {
            s.center(
                rect(x + 271., y, 70., 22.),
                &format!("{}–{b}", a + 1),
                12.,
                GREEN,
            );
            for (at, width, text, action) in [
                (344., 50., "Rise", Action::Rise),
                (398., 50., "Fall", Action::Fall),
                (452., 78., "Copy bars", Action::Copy),
                (534., 84., "Paste bars", Action::Paste),
                (622., 82., "Clear bars", Action::Clear),
            ] {
                if button(at, width, text) {
                    self.automation_range(a, b, action);
                    break;
                }
            }
        }
    }

    fn automation_range(&mut self, a: usize, b: usize, action: Action) {
        if a >= b || b > self.project.bars() {
            self.status = "Select bars on the Playlist ruler first.".into();
            return;
        }
        let start = a * STEPS as usize;
        let end = b * STEPS as usize;
        let target = self.automation_target;
        let Some((lane, base)) = target.read(&self.project.tracks[self.track]) else {
            return;
        };
        let pan = target == Pan;
        let sample = |at| lane.at(at, base).round() as i16;
        if matches!(action, Action::Copy) {
            let mut relative = Lane::default();
            for p in &lane.0 {
                if (start..end).contains(&p.step) {
                    relative.0.push(Point {
                        step: p.step - start,
                        value: p.value,
                    });
                }
            }
            relative.edit(0, Some(sample(start)));
            relative.edit(end - start - 1, Some(sample(end - 1)));
            self.automation_copy = Some(AutomationCopy {
                pan,
                steps: end - start,
                points: relative.0,
            });
            self.status = format!(
                "Copied {} bar(s) of automation. Select the same length and use Paste bars.",
                b - a
            );
            return;
        }
        let mut next = lane.clone();
        next.0.retain(|p| !(start..end).contains(&p.step));
        if !matches!(action, Action::Clear) {
            // Pin the neighboring steps so a ramp does not spread across
            // the rest of the song. Stored points have integer precision.
            if start > 0 {
                next.edit(start - 1, Some(sample(start - 1)));
            }
            if end < SONG_STEPS {
                next.edit(end, Some(sample(end)));
            }
        }
        match action {
            Action::Rise | Action::Fall => {
                let low = if pan { -100 } else { 0 };
                let (from, to) = if matches!(action, Action::Rise) {
                    (low, 100)
                } else {
                    (100, low)
                };
                next.edit(start, Some(from));
                next.edit(end - 1, Some(to));
            }
            Action::Paste => {
                let Some(copy) = &self.automation_copy else {
                    self.status = "Use Copy bars on an automation lane first.".into();
                    return;
                };
                if copy.pan != pan || copy.steps != end - start {
                    self.status =
                        "Match the copied bar count. Pan curves paste only to Pan.".into();
                    return;
                }
                for p in &copy.points {
                    next.edit(start + p.step, Some(p.value));
                }
            }
            Action::Clear => {}
            Action::Copy => unreachable!(),
        }
        if &next == lane {
            self.status = "No automation changes in the selected bars.".into();
            return;
        }
        self.before();
        if let Some(lane) = target.write(&mut self.project.tracks[self.track]) {
            *lane = next;
        }
        self.status = format!("Updated automation in bars {}–{b}. Ctrl+Z to undo.", a + 1);
    }
}
