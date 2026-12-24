//! Piano Roll gestures and shortcuts. Note indices are scoped to one pattern and track.
use super::*;
use std::collections::BTreeSet;

pub(super) struct Roll {
    pub slides: bool,
    pub selected: BTreeSet<usize>,
    pub snap: u8,
    pub cursor: u8,
    pub originals: Vec<(usize, Note)>,
    clipboard: Vec<Note>,
}
impl Default for Roll {
    fn default() -> Self {
        Self {
            slides: false,
            selected: BTreeSet::new(),
            snap: 1,
            cursor: 0,
            originals: vec![],
            clipboard: vec![],
        }
    }
}
impl Roll {
    pub fn reset_selection(&mut self) {
        self.selected.clear();
        self.originals.clear();
        self.cursor = 0;
    }
    pub fn grid(&self, col: u8) -> u8 {
        col / self.snap * self.snap
    }
}

impl Studio {
    fn selected_notes(&self) -> Vec<(usize, Note)> {
        let pattern = &self.project.patterns[self.pattern];
        self.roll
            .selected
            .iter()
            .filter_map(|&i| {
                let n = *pattern.notes.get(i)?;
                (n.track == self.track).then_some((i, n))
            })
            .collect()
    }
    pub(super) fn select_notes(&mut self, from: (u8, u8), to: (u8, u8)) {
        self.roll.selected.clear();
        for (i, n) in self.project.patterns[self.pattern].notes.iter().enumerate() {
            if n.track == self.track
                && n.step <= from.0.max(to.0)
                && n.step + n.len > from.0.min(to.0)
                && (from.1.min(to.1)..=from.1.max(to.1)).contains(&n.key)
            {
                self.roll.selected.insert(i);
            }
        }
    }
    pub(super) fn delete_notes(&mut self) {
        if self.roll.selected.is_empty() {
            return;
        }
        self.before();
        let mut i = 0;
        self.project.patterns[self.pattern].notes.retain(|n| {
            let keep = n.track != self.track || !self.roll.selected.contains(&i);
            i += 1;
            keep
        });
        self.roll.selected.clear();
    }
    pub(super) fn copy_notes(&mut self, ctx: &egui::Context) {
        let notes = self.selected_notes();
        if notes.is_empty() {
            self.status = "Select notes with Ctrl+drag or Ctrl+A first.".into();
            return;
        }
        self.roll.clipboard = notes.into_iter().map(|(_, n)| n).collect();
        // eframe emits a paste event only if the system clipboard contains text.
        let text = serde_json::to_string(&self.roll.clipboard).unwrap();
        ctx.copy_text(format!("Music Project notes\n{text}"));
        self.status = format!(
            "Copied {} notes. Click the ruler and paste with Ctrl+V.",
            self.roll.clipboard.len()
        );
    }
    pub(super) fn insert_notes(&mut self, duplicate: bool) {
        let notes: Vec<Note> = if duplicate {
            self.selected_notes().into_iter().map(|(_, n)| n).collect()
        } else {
            self.roll.clipboard.clone()
        };
        let Some(first) = notes.iter().map(|n| n.step).min() else {
            self.status = if duplicate {
                "Select notes to duplicate."
            } else {
                "Copy some notes first."
            }
            .into();
            return;
        };
        let end = notes.iter().map(|n| n.step + n.len).max().unwrap();
        let start = if duplicate { end } else { self.roll.cursor };
        let pattern = &self.project.patterns[self.pattern];
        let count = pattern.notes.len();
        if end - first > pattern.steps().saturating_sub(start) || count + notes.len() > MAX_NOTES {
            self.status = "The notes do not fit. Add bars or move the paste marker earlier.".into();
            return;
        }
        let mut occupied = BTreeSet::new();
        for n in &pattern.notes {
            if n.track == self.track {
                occupied.insert((n.step, n.key));
            }
        }
        let mut inserted = vec![];
        for mut n in notes {
            n.tie = None;
            n.step = start + (n.step - first);
            n.track = self.track;
            if !occupied.insert((n.step, n.key)) {
                self.status =
                    "Paste would stack identical note starts. Choose a free position.".into();
                return;
            }
            inserted.push(n);
        }
        self.before();
        self.roll.selected = (count..count + inserted.len()).collect();
        let pattern = &mut self.project.patterns[self.pattern];
        pattern.notes.extend(inserted);
        self.roll.cursor = (start + (end - first)).min(pattern.steps() - 1);
        self.status = format!("Inserted {} notes.", self.roll.selected.len());
    }
    pub(super) fn start_note_drag(
        &mut self,
        index: usize,
        from: (u8, u8),
        resize: bool,
        new: bool,
    ) {
        if !self.roll.selected.contains(&index) {
            self.roll.selected.clear();
            self.roll.selected.insert(index);
        }
        self.roll.originals = self.selected_notes();
        self.drag = Some(Drag::Note {
            index,
            from,
            resize,
            changed: new,
        });
    }
    pub(super) fn move_notes(&mut self, dx: i16, dy: i16, resize: bool, changed: bool) -> bool {
        if self.roll.originals.is_empty() {
            return false;
        }
        let steps = self.project.patterns[self.pattern].steps() as i16;
        let mut x = dx;
        let mut y = dy;
        for &(_, n) in &self.roll.originals {
            let min = if resize {
                1 - n.len as i16
            } else {
                -(n.step as i16)
            };
            x = x.clamp(min, steps - (n.step + n.len) as i16);
            y = y.clamp(12 - n.key as i16, 107 - n.key as i16);
        }
        let moved = |mut n: Note| {
            if resize {
                n.len = (n.len as i16 + x) as u8
            } else {
                n.step = (n.step as i16 + x) as u8;
                n.key = (n.key as i16 + y) as u8;
            }
            n
        };
        if self
            .roll
            .originals
            .iter()
            .all(|&(i, n)| self.project.patterns[self.pattern].notes[i] == moved(n))
        {
            return false;
        }
        if !changed {
            self.before();
        }
        for &(i, n) in &self.roll.originals {
            self.project.patterns[self.pattern].notes[i] = moved(n);
        }
        self.touch();
        true
    }
    pub(super) fn roll_keys(&mut self, ctx: &egui::Context) -> bool {
        use egui::{Event, Key::*};
        if self.drag.is_some() {
            return false;
        }
        let key = |k| ctx.input(|i| i.key_pressed(k));
        let command = |k| press_modifiers(ctx, k).is_some_and(|m| m.command);
        let event =
            |match_event: fn(&Event) -> bool| ctx.input(|i| i.events.iter().any(match_event));
        if command(A) {
            self.select_notes((0, 12), (127, 107));
        } else if event(|e| matches!(e, Event::Copy)) || command(C) {
            self.copy_notes(ctx);
        } else if event(|e| matches!(e, Event::Cut)) || command(X) {
            self.copy_notes(ctx);
            self.delete_notes();
        } else if event(|e| matches!(e, Event::Paste(_))) {
            let notes = ctx.input(|i| {
                i.events.iter().find_map(|e| {
                    let Event::Paste(text) = e else { return None };
                    let data = text.strip_prefix("Music Project notes\n")?;
                    if data.len() > 512 * 1024 {
                        return None;
                    }
                    let notes: Vec<Note> = serde_json::from_str(data).ok()?;
                    ((1..=MAX_NOTES).contains(&notes.len())
                        && notes.iter().all(|n| {
                            (12..=107).contains(&n.key)
                                && (-24..=24).contains(&n.slide)
                                && (1..=127).contains(&n.velocity)
                                && n.len > 0
                                && n.step as usize + n.len as usize <= (MAX_BARS * STEPS) as usize
                        }))
                    .then_some(notes)
                })
            });
            if let Some(notes) = notes {
                self.roll.clipboard = notes;
                self.insert_notes(false);
            } else {
                self.status = "Clipboard does not contain valid Music Project notes.".into();
            }
        } else if command(V) {
            self.insert_notes(false);
        } else if command(B) {
            self.insert_notes(true);
        } else if key(Delete) || key(Backspace) {
            self.delete_notes();
        } else if key(Escape) {
            self.roll.selected.clear();
        } else if key(ArrowUp) || key(ArrowDown) || key(ArrowRight) || key(ArrowLeft) {
            let dx = (key(ArrowRight) as i16 - key(ArrowLeft) as i16) * self.roll.snap as i16;
            let octave = [ArrowUp, ArrowDown]
                .into_iter()
                .any(|k| press_modifiers(ctx, k).is_some_and(|m| m.command || m.shift));
            let dy = (key(ArrowUp) as i16 - key(ArrowDown) as i16) * if octave { 12 } else { 1 };
            self.roll.originals = self.selected_notes();
            if self.move_notes(dx, dy, false, false) {
                let (_, n) = self.roll.originals[0];
                let key = self.project.patterns[self.pattern].notes[self.roll.originals[0].0].key;
                if key != n.key {
                    if key > self.top || key <= self.top - 18 {
                        self.top = (key + 9).clamp(29, 107);
                    }
                    self.preview(key);
                }
            }
        } else {
            return false;
        }
        true
    }
}
