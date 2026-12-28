//! Step properties for the current channel and Rack page. All edits use the
//! existing pattern notes, including chords imported from the Piano Roll.
use super::*;

#[derive(Clone, Copy, Default, PartialEq)]
enum Property {
    #[default]
    Velocity,
    Pitch,
    Length,
    Slide,
}

#[derive(Default)]
pub(crate) struct RackGraph {
    pub(super) open: bool,
    property: Property,
}

impl Property {
    fn range(self, track: &Track) -> (i16, i16) {
        match self {
            Self::Velocity => (1, 127),
            Self::Pitch => {
                let root = i16::from(track.root());
                if track.sound == Sound::Sample && track.sampler.slices > 1 {
                    (root, (root + i16::from(track.sampler.slices) - 1).min(107))
                } else {
                    ((root - 12).max(12), (root + 12).min(107))
                }
            }
            Self::Length => (1, 16),
            Self::Slide => (-24, 24),
        }
    }

    fn value(self, n: &Note) -> i16 {
        match self {
            Self::Velocity => n.velocity.into(),
            Self::Pitch => n.key.into(),
            Self::Length => n.len.into(),
            Self::Slide => n.slide.into(),
        }
    }

    fn label(self, value: i16) -> String {
        match self {
            Self::Pitch => keyname(value as u8),
            Self::Slide => format!("{value:+}"),
            _ => value.to_string(),
        }
    }

    fn reset(self, root: u8) -> i16 {
        match self {
            Self::Velocity => 100,
            Self::Pitch => root.into(),
            Self::Length => 1,
            Self::Slide => 0,
        }
    }

    fn set(self, notes: &mut [Note], track: usize, step: u8, value: i16, end: u8) {
        let column = |n: &&Note| n.track == track && n.step == step;
        // Move pitches as a chord. Clamp the shared displacement to keep
        // every interval intact at both ends of the keyboard.
        let shift = if self == Self::Pitch {
            let mut pitches = notes.iter().filter(column).map(|n| i16::from(n.key));
            let Some(first) = pitches.next() else { return };
            let (low, high) = pitches.fold((first, first), |(a, b), k| (a.min(k), b.max(k)));
            (value - low).clamp(12 - low, 107 - high)
        } else {
            0
        };
        for n in notes
            .iter_mut()
            .filter(|n| n.track == track && n.step == step)
        {
            let old = *n;
            match self {
                Self::Velocity => n.velocity = value as u8,
                Self::Pitch => n.key = (i16::from(n.key) + shift) as u8,
                Self::Length => n.len = (value as u8).min(end - step),
                Self::Slide => n.slide = value as i8,
            }
            if old.key != n.key || old.len != n.len {
                n.tie = None;
            }
        }
    }
}

impl Studio {
    pub(crate) fn graph_keys(&mut self, ctx: &egui::Context) -> bool {
        use egui::Key::*;
        if self.drag.is_some() {
            return false;
        }
        if self.graph.open && ctx.input(|i| i.key_pressed(Escape)) {
            self.graph.open = false;
            return true;
        }
        let key = ctx.input(|i| {
            i.events.iter().find_map(|e| match e {
                egui::Event::Key {
                    key,
                    modifiers,
                    pressed: true,
                    repeat: false,
                    ..
                } if modifiers.command && !modifiers.alt && !modifiers.shift => Some(*key),
                _ => None,
            })
        });
        match key {
            Some(D) => self.rhythm_panel(),
            Some(K) => self.graph.open = !self.graph.open,
            Some(ArrowLeft) => self.rotate_rack(false),
            Some(ArrowRight) => self.rotate_rack(true),
            _ => return false,
        }
        true
    }

    pub(super) fn rack_fill(&mut self, spacing: usize) {
        let track = self.track;
        let offset = self.rack_bar * STEPS;
        let part = &self.project.patterns[self.pattern];
        let empty: Vec<_> = (offset..offset + STEPS)
            .step_by(spacing)
            .filter(|&i| !part.at(track, i))
            .collect();
        if empty.is_empty() {
            self.status = "All the requested steps are already present.".into();
            return;
        }
        if part.notes.len() + empty.len() > MAX_NOTES {
            self.status = "Not enough space for this fill. The limit is 4096 notes.".into();
            return;
        }
        self.before();
        let root = self.project.tracks[track].root();
        let part = &mut self.project.patterns[self.pattern];
        part.notes.extend(
            empty
                .into_iter()
                .map(|step| Note::new(track, step, root, 1)),
        );
        self.status = format!(
            "Filled every {spacing} steps on bar {}. Existing notes kept.",
            self.rack_bar + 1
        );
    }

    fn rotate_rack(&mut self, right: bool) {
        let start = self.rack_bar * STEPS;
        let end = start + STEPS;
        let mut notes = self.project.patterns[self.pattern].notes.clone();
        let mut any = false;
        for n in notes
            .iter_mut()
            .filter(|n| n.track == self.track && n.step < end && n.step + n.len > start)
        {
            if n.tie.is_some() || n.step < start || n.step + n.len > end {
                self.status = "Rotation would break a tie or a note crossing this bar.".into();
                return;
            }
            let delta = if right { 1 } else { STEPS - 1 };
            n.step = start + (n.step - start + delta) % STEPS;
            if n.step + n.len > end {
                self.status = "Rotation would extend a note into the next bar.".into();
                return;
            }
            any = true;
        }
        if any {
            self.before();
            self.project.patterns[self.pattern].notes = notes;
            self.status = format!(
                "Rotated channel {:02} on bar {}",
                self.track + 1,
                self.rack_bar + 1
            );
        }
    }

    fn graph_stroke(&mut self, step: u8, value: i16) {
        let Some(Drag::RackGraph {
            last: (from, start),
            reset,
            add,
            mut changed,
        }) = self.drag
        else {
            return;
        };
        let prop = self.graph.property;
        let root = self.project.tracks[self.track].root();
        let pattern = &self.project.patterns[self.pattern];
        let end = pattern.steps();
        let mut notes = pattern.notes.clone();
        let distance = from.abs_diff(step);
        // Interpolate across skipped cells, including a fast reverse drag.
        for d in 0..=distance {
            let at = if step >= from { from + d } else { from - d };
            if add && !pattern.at(self.track, at) {
                if notes.len() == MAX_NOTES {
                    self.status = "Pattern full. No room for more steps.".into();
                    return;
                }
                notes.push(Note::new(self.track, at, root, 1));
            }
            let target = if reset {
                prop.reset(root)
            } else if distance == 0 {
                value
            } else {
                start + (value - start) * i16::from(d) / i16::from(distance)
            };
            prop.set(&mut notes, self.track, at, target, end);
        }
        if notes != pattern.notes {
            if !changed {
                self.before();
                changed = true;
            } else {
                self.touch();
            }
            self.project.patterns[self.pattern].notes = notes;
        }
        self.drag = Some(Drag::RackGraph {
            last: (step, value),
            reset,
            add,
            changed,
        });
    }

    pub(super) fn rack_graph(&mut self, s: &Surface, y: f32) {
        let accent = color(self.track);
        let x = LEFT + 220.;
        let area = rect(x, y + 27., s.w - 20. - x, 106.);
        let cw = area.width() / 16.;
        s.fill(rect(SIDEBAR + 1., y, s.w - SIDEBAR, 164.), PANEL, 0.);
        s.line(SIDEBAR, y, s.w, y, EDGE, 1.);
        s.text(
            LEFT,
            y + 17.,
            &short(&self.project.tracks[self.track].name, 19),
            15.,
            accent,
        );
        if s.small(rect(LEFT + 172., y + 5., 32., 23.), "×", false) {
            self.graph.open = false;
            return;
        }
        for (i, (name, property)) in [
            ("Velocity", Property::Velocity),
            ("Pitch", Property::Pitch),
            ("Length", Property::Length),
            ("Slide", Property::Slide),
        ]
        .into_iter()
        .enumerate()
        {
            if s.small(
                rect(
                    LEFT + 104. * (i % 2) as f32,
                    y + 35. + 30. * (i / 2) as f32,
                    99.,
                    26.,
                ),
                name,
                self.graph.property == property,
            ) {
                self.graph.property = property;
            }
        }
        s.text(LEFT, y + 110., "Fill", 13., DIM);
        for (i, n) in [1, 2, 4, 8].into_iter().enumerate() {
            if s.small(
                rect(LEFT + 36. + 43. * i as f32, y + 97., 38., 25.),
                &n.to_string(),
                false,
            ) {
                self.rack_fill(n);
            }
        }
        s.text(
            LEFT,
            y + 141.,
            &format!("Rotate bar {}", self.rack_bar + 1),
            13.,
            DIM,
        );
        for (i, arrow) in ["←", "→"].into_iter().enumerate() {
            if s.small(
                rect(LEFT + 109. + 49. * i as f32, y + 128., 46., 26.),
                arrow,
                false,
            ) {
                self.rotate_rack(i == 1);
            }
        }
        let prop = self.graph.property;
        let (low, high) = prop.range(&self.project.tracks[self.track]);
        let offset = self.rack_bar * STEPS;
        let inside = s.over(area);
        let col = (((s.mouse.x - x) / cw) as u8).min(STEPS - 1);
        let val = low
            + ((area.bottom() - s.mouse.y) / area.height() * f32::from(high - low))
                .round()
                .clamp(0., f32::from(high - low)) as i16;
        if inside {
            s.p.ctx().set_cursor_icon(CursorIcon::Crosshair);
            if s.pressed || s.right {
                self.drag = Some(Drag::RackGraph {
                    last: (offset + col, val),
                    reset: s.right,
                    add: !s.right && s.p.ctx().input(|i| i.modifiers.shift),
                    changed: false,
                });
            }
            if matches!(self.drag, Some(Drag::RackGraph {last,..}) if s.pressed || s.right || last!=(offset+col,val))
            {
                self.graph_stroke(offset + col, val);
            }
        }
        let point = |v: i16| {
            area.bottom()
                - area.height() * f32::from(v.clamp(low, high) - low)
                    / f32::from((high - low).max(1))
        };
        let base = match prop {
            Property::Pitch => point(i16::from(self.project.tracks[self.track].root())),
            Property::Slide => point(0),
            _ => area.bottom(),
        };
        let mut values = [None::<i16>; 16];
        for n in &self.project.patterns[self.pattern].notes {
            if n.track == self.track && (offset..offset + STEPS).contains(&n.step) {
                let v = &mut values[usize::from(n.step - offset)];
                *v = Some(v.map_or(prop.value(n), |old| old.min(prop.value(n))));
            }
        }
        for (j, cell) in values.iter().enumerate() {
            let col_rect = rect(x + j as f32 * cw + 2., area.top(), cw - 4., area.height());
            let hot = inside && col as usize == j;
            s.fill(
                col_rect,
                if hot {
                    tint(DARK, accent, 0.12)
                } else if j / 4 % 2 == 0 {
                    DARK
                } else {
                    BG
                },
                3.,
            );
            let mid = col_rect.center().x;
            for k in 1..4 {
                let yy = area.top() + area.height() * k as f32 / 4.;
                s.line(col_rect.left(), yy, col_rect.right(), yy, EDGE, 0.7);
            }
            s.line(col_rect.left(), base, col_rect.right(), base, DIM, 1.);
            if let Some(value) = *cell {
                let level = point(value);
                s.fill(
                    rect(
                        mid - cw * 0.23,
                        level.min(base),
                        cw * 0.46,
                        (level - base).abs().max(1.),
                    ),
                    tint(DARK, accent, 0.65),
                    2.,
                );
                s.line(mid - cw * 0.32, level, mid + cw * 0.32, level, accent, 3.);
            }
            let label = if hot {
                prop.label(val)
            } else {
                cell.map(|v| prop.label(v)).unwrap_or_else(|| "·".into())
            };
            s.mono(
                rect(col_rect.left(), y + 3., col_rect.width(), 22.),
                &label,
                12.,
                if hot {
                    FG
                } else if cell.is_some() {
                    accent
                } else {
                    DIM
                },
            );
        }
        s.text(
            x,
            y + 149.,
            "Drag to edit   /   Shift-drag adds steps   /   Right-drag resets   /   Esc closes",
            13.,
            DIM,
        );
    }
}
