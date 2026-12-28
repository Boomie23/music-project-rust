use super::*;

impl Studio {
    /// Preview only until release. A chord either fits as a whole or leaves
    /// the song and undo history untouched.
    pub(super) fn draw_stamp(
        &mut self,
        s: &Surface,
        field: Rect,
        (first, end): (u8, u8),
        (at, key): (u8, u8),
    ) -> bool {
        let Some(stamp) = self.roll.stamp else {
            return false;
        };
        let (start, root) = match self.drag {
            Some(Drag::Stamp { start, root }) => (start, root),
            None if s.over(field) && !s.p.ctx().input(|i| i.modifiers.command) => (at, key),
            _ => return false,
        };
        if s.right {
            self.roll.stamp = None;
            self.drag = None;
            self.status = "Stamp off.".into();
            return true;
        }
        if !s.over(field) {
            return true;
        }
        if s.pressed {
            self.drag = Some(Drag::Stamp { start, root });
        }
        let commit = matches!(self.drag, Some(Drag::Stamp { .. }))
            && s.p.ctx().input(|i| i.pointer.primary_released());
        let keys = match stamp.keys(root, self.roll.guide) {
            Ok(keys) => keys,
            Err(error) => {
                s.p.ctx().set_cursor_icon(CursorIcon::NotAllowed);
                if commit {
                    self.status = error.into();
                }
                return true;
            }
        };
        let step = start.min(at);
        let stop = start.max(at) + self.roll.snap;
        let notes = &self.project.patterns[self.pattern].notes;
        let error = if notes.len() + keys.len() > MAX_NOTES {
            Some("The chord would exceed the 4096-note limit.")
        } else if notes.iter().any(|n| {
            n.track == self.track && n.step < stop && n.step + n.len > step && keys.contains(&n.key)
        }) {
            Some("A chord tone overlaps an existing note. Choose another root or length.")
        } else {
            None
        };
        let accent = if error.is_some() { ORANGE } else { GREEN };
        s.p.ctx().set_cursor_icon(if error.is_some() {
            CursorIcon::NotAllowed
        } else {
            CursorIcon::Crosshair
        });
        let cw = field.width() / (end - first) as f32;
        let rh = field.height() / 18.;
        let mut labels = Vec::new();
        for &pitch in &keys {
            labels.push(keyname(pitch));
            if pitch > self.top || pitch <= self.top - 18 {
                continue;
            }
            let r = rect(
                field.left() + (step - first) as f32 * cw + 1.,
                field.top() + f32::from(self.top - pitch) * rh + 1.,
                (stop - step) as f32 * cw - 2.,
                rh - 2.,
            );
            s.fill(r, accent.gamma_multiply(0.35), 2.);
            s.edge(r, accent);
        }
        let hint = format!("{}  ·  {} steps", labels.join("  "), stop - step);
        let banner = rect(
            (s.mouse.x + 12.).min(field.right() - 223.),
            field.top() + 4.,
            220.,
            22.,
        );
        s.fill(banner, DARK, 3.);
        s.center(banner, &hint, 12., accent);
        if commit {
            if let Some(error) = error {
                self.status = error.into();
                return true;
            }
            self.before();
            let notes = &mut self.project.patterns[self.pattern].notes;
            let first = notes.len();
            notes.extend(
                keys.into_iter()
                    .map(|pitch| Note::new(self.track, step, pitch, stop - step)),
            );
            self.roll.selected = (first..notes.len()).collect();
            self.roll.originals.clear();
            self.status = format!("Stamped {}. Esc ends stamping.", labels.join("  "));
        }
        true
    }
}
