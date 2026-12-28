//! Visible Piano Roll steps. The project always uses absolute step numbers.
use super::*;

#[derive(Clone, Copy, Default)]
pub(crate) struct NoteWindow {
    first: u8,
    // Zero follows the full pattern, including when its length changes.
    span: u8,
}

impl NoteWindow {
    pub fn bounds(self, steps: u8) -> (u8, u8) {
        if self.span == 0 || self.span >= steps {
            return (0, steps);
        }
        let first = self.first.min(steps - self.span);
        (first, first + self.span)
    }

    fn place(&mut self, steps: u8, span: u8, origin: f32, snap: u8) {
        if span >= steps {
            *self = Self::default();
            return;
        }
        let snap = f32::from(snap);
        self.first = (((origin / snap).round() * snap) as u8).min(steps - span);
        self.span = span;
    }

    pub fn zoom(&mut self, steps: u8, snap: u8, anchor: f32, closer: bool) {
        let (first, end) = self.bounds(steps);
        let old = end - first;
        let span = if closer {
            (old.next_power_of_two() / 2).max(8)
        } else {
            old.saturating_mul(2).min(steps)
        };
        let origin = first as f32 + anchor * (old as f32 - span as f32);
        self.place(steps, span, origin, snap);
    }

    pub fn pan_to(&mut self, steps: u8, snap: u8, origin: f32) {
        let (first, end) = self.bounds(steps);
        self.place(steps, end - first, origin, snap);
    }

    pub fn scroll(&mut self, steps: u8, snap: u8, fraction: f32) {
        let (first, end) = self.bounds(steps);
        let distance = ((end - first) as f32 * fraction.abs()).max(snap as f32);
        self.pan_to(steps, snap, first as f32 + distance.copysign(fraction));
    }

    pub fn reveal(&mut self, steps: u8, snap: u8, start: u8) {
        let (first, end) = self.bounds(steps);
        if !(first..end).contains(&start) {
            let origin = start as f32 - (end - first) as f32 * 0.25;
            self.pan_to(steps, snap, origin);
        }
    }
}

impl Studio {
    pub(crate) fn focus_notes(&mut self) {
        let notes = self.selected_notes();
        if notes.is_empty() {
            self.roll.window = NoteWindow::default();
            self.status = "Showing the whole pattern.".into();
            return;
        }
        let mut first = 128;
        let mut end = 0;
        let mut low = 107;
        let mut high = 12;
        for (_, note) in notes {
            first = first.min(note.step);
            end = end.max(note.step + note.len);
            low = low.min(note.key);
            high = high.max(note.key);
        }
        self.top = ((low + high) / 2 + 9).clamp(29, 107);
        let left = self.roll.grid(first);
        let span = (end - left).next_power_of_two().max(8);
        let origin = left as f32 - (span - (end - left)) as f32 * 0.5;
        self.roll.window.place(
            self.project.patterns[self.pattern].steps(),
            span,
            origin,
            self.roll.snap,
        );
        self.status = "Focused on selected notes. Ctrl+right-click the grid to show all.".into();
    }
}
