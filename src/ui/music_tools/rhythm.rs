//! Distribute hits on the existing sixteen-step grid. Only Apply edits a pattern.
use super::*;

#[derive(Clone, Copy, PartialEq)]
pub(in crate::ui) struct Rhythm {
    hits: u8,
    rotation: u8,
    velocity: u8,
    accent: u8,
    every: u8,
    whole: bool,
    replace: bool,
}

impl Default for Rhythm {
    fn default() -> Self {
        Self {
            hits: 8,
            rotation: 0,
            velocity: 72,
            accent: 108,
            every: 2,
            whole: false,
            replace: false,
        }
    }
}

struct Plan {
    notes: Vec<Note>,
    added: usize,
    removed: usize,
}

impl Studio {
    // Audition through the normal pattern engine. The file, recovery store
    // and undo history always see the untouched project until Apply.
    pub(crate) fn preview_rhythm(&mut self, notes: Vec<Note>) {
        self.preview_pattern_notes(notes, self.rack_bar * STEPS);
    }

    pub(crate) fn preview_pattern_notes(&mut self, notes: Vec<Note>, at: u8) {
        if let Some(preview) = &mut self.rhythm_preview {
            preview.draft.patterns[self.pattern].notes = notes;
        } else {
            let mut draft = self.project.clone();
            draft.patterns[self.pattern].notes = notes;
            self.rhythm_preview = Some(RhythmPreview {
                draft,
                previous_mode: self.transport.mode,
                previous_step: self.step,
                was_running: self.transport.running,
            });
            self.transport.mode = Mode::Pattern(self.pattern);
            self.transport.running = true;
            self.seek(usize::from(at));
        }
        self.revision = true;
    }

    pub(crate) fn stop_rhythm_preview(&mut self) {
        if let Some(preview) = self.rhythm_preview.take() {
            self.transport.mode = preview.previous_mode;
            self.transport.running = preview.was_running;
            self.seek(preview.previous_step);
            self.revision = true;
        }
    }
}

impl Rhythm {
    // A hit occurs when the evenly advancing integer phase wraps. Rotate
    // the accents with their hits, including across the end of the bar.
    fn steps(&self) -> [u8; STEPS as usize] {
        let mut steps = [0; STEPS as usize];
        let mut ordinal = 0u8;
        for i in 0..STEPS {
            if (i * self.hits) % STEPS < self.hits {
                let at = (i + self.rotation) % STEPS;
                steps[at as usize] = if self.every > 0 && ordinal.is_multiple_of(self.every) {
                    self.accent
                } else {
                    self.velocity
                };
                ordinal += 1;
            }
        }
        steps
    }

    fn plan(&self, part: &Pattern, track: usize, root: u8, bar: u8) -> Result<Plan, &'static str> {
        if bar >= part.bars {
            return Err("Choose an existing bar.");
        }
        let (start, end) = if self.whole {
            (0, part.steps())
        } else {
            (bar * STEPS, (bar + 1) * STEPS)
        };
        let mut occupied = [false; MAX_BARS as usize * STEPS as usize];
        let mut notes = Vec::with_capacity(part.notes.len());
        for &n in &part.notes {
            let stop = n.step + n.len;
            if n.track == track && n.step < end && stop > start {
                if self.replace {
                    if n.tie.is_some() || n.step < start || stop > end {
                        return Err("A note is tied or crosses the edit boundary. Use Fill gaps.");
                    }
                    continue;
                }
                occupied[n.step as usize..stop as usize].fill(true);
            }
            notes.push(n);
        }
        let kept = notes.len();
        let steps = self.steps();
        for step in start..end {
            let velocity = steps[(step % STEPS) as usize];
            if velocity == 0 || occupied[step as usize] {
                continue;
            }
            if notes.len() >= MAX_NOTES {
                return Err("This fill would exceed the 4096-note limit.");
            }
            notes.push(Note {
                velocity,
                ..Note::new(track, step, root, 1)
            });
        }
        let added = notes.len() - kept;
        let removed = part.notes.len() - kept;
        if added == 0 {
            return Err("Every requested step is occupied. No changes.");
        }
        if added == removed && notes[kept..].iter().all(|n| part.notes.contains(n)) {
            return Err("The channel already has this rhythm.");
        }
        Ok(Plan {
            notes,
            added,
            removed,
        })
    }

    pub(super) fn show(&mut self, ui: &mut egui::Ui, app: &mut Studio) -> bool {
        let before = *self;
        let track = &app.project.tracks[app.track];
        let part = &app.project.patterns[app.pattern];
        ui.colored_label(
            ORANGE,
            format!(
                "{}   /   {}   /   Bar {} of {}",
                short(&track.name, 18),
                short(&part.label(app.pattern), 22),
                app.rack_bar + 1,
                part.bars
            ),
        );
        ui.separator();
        ui.horizontal(|ui| {
            for (name, hits, rotation, every) in [
                ("Four kicks", 4, 0, 0),
                ("Offbeat", 4, 2, 0),
                ("3-3-2", 6, 0, 3),
                ("Alternating hats", 8, 0, 2),
                ("Sixteenths", 16, 0, 4),
            ] {
                if ui.button(name).clicked() {
                    self.hits = hits;
                    self.rotation = rotation;
                    self.every = every;
                }
            }
        });
        ui.add(egui::Slider::new(&mut self.hits, 1..=STEPS).text("Hits per bar"));
        ui.add(egui::Slider::new(&mut self.rotation, 0..=STEPS - 1).text("Rotate right"));
        ui.add(egui::Slider::new(&mut self.velocity, 1..=127).text("Velocity"));
        ui.horizontal(|ui| {
            ui.label("Accent every");
            for (n, name) in [(0, "Off"), (2, "2 hits"), (3, "3 hits"), (4, "4 hits")] {
                ui.selectable_value(&mut self.every, n, name);
            }
        });
        ui.add_enabled(
            self.every != 0,
            egui::Slider::new(&mut self.accent, 1..=127).text("Accent velocity"),
        );
        ui.separator();
        ui.weak("Generated steps   /   Click a column to put the first hit there.");
        let (r, response) =
            ui.allocate_exact_size(vec2(ui.available_width(), 70.), egui::Sense::click());
        let dx = r.width() / f32::from(STEPS);
        if response.clicked() {
            if let Some(pos) = response.interact_pointer_pos() {
                self.rotation = (((pos.x - r.left()) / dx) as u8).min(STEPS - 1);
            }
        }
        for (i, velocity) in self.steps().into_iter().enumerate() {
            let cell = rect(r.left() + dx * i as f32 + 1., r.top(), dx - 2., r.height());
            ui.painter()
                .rect_filled(cell, 3., if i / 4 % 2 == 0 { DARK } else { PANEL });
            let height = 46. * f32::from(velocity) / 127.;
            if velocity > 0 {
                let color = if velocity == self.accent && self.every != 0 {
                    ORANGE
                } else {
                    GREEN
                };
                ui.painter().rect_filled(
                    rect(
                        cell.left() + 3.,
                        cell.bottom() - 20. - height,
                        cell.width() - 6.,
                        height,
                    ),
                    2.,
                    color,
                );
            }
            ui.painter().text(
                pos2(cell.center().x, cell.bottom() - 10.),
                Align2::CENTER_CENTER,
                (i + 1).to_string(),
                FontId::monospace(12.),
                if velocity == 0 { DIM } else { FG },
            );
        }
        ui.horizontal(|ui| {
            ui.selectable_value(&mut self.whole, false, "This bar");
            ui.selectable_value(&mut self.whole, true, "Whole pattern");
            ui.separator();
            ui.selectable_value(&mut self.replace, false, "Fill gaps");
            ui.selectable_value(&mut self.replace, true, "Replace notes");
        });
        let plan = self.plan(part, app.track, track.root(), app.rack_bar);
        match &plan {
            Ok(p) => {
                ui.label(format!(
                    "{} new hits   /   {} notes removed   /   one undo step",
                    p.added, p.removed
                ));
            }
            Err(message) => {
                ui.colored_label(ORANGE, *message);
            }
        }
        ui.weak("Only this channel changes. Linked Playlist clips follow the pattern.");
        ui.separator();
        let mut apply = false;
        let mut cancel = false;
        let playing = app.rhythm_preview.is_some();
        let mut listen = false;
        ui.horizontal(|ui| {
            let label = if playing {
                "Stop preview"
            } else {
                "Listen in pattern"
            };
            listen = ui
                .add_enabled(playing || plan.is_ok(), egui::Button::new(label))
                .clicked();
            apply = ui
                .add_enabled(plan.is_ok(), egui::Button::new("Apply rhythm"))
                .clicked();
            cancel = ui.button("Cancel   Esc").clicked();
        });
        if cancel {
            return true;
        }
        let Ok(plan) = plan else {
            app.stop_rhythm_preview();
            return false;
        };
        if apply {
            app.stop_rhythm_preview();
            app.before();
            app.roll.reset_selection();
            app.project.patterns[app.pattern].notes = plan.notes;
            app.status = format!(
                "Rhythm fill   /   {} hits added   /   Ctrl+Z to undo",
                plan.added
            );
            return true;
        }
        if listen && playing {
            app.stop_rhythm_preview();
        } else if (listen && app.ensure_audio()) || (playing && *self != before) {
            app.preview_rhythm(plan.notes);
        }
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rhythm_fill_wraps_evenly_at_every_density_and_rotation() {
        for hits in 1..=STEPS {
            let base = Rhythm {
                hits,
                ..Default::default()
            }
            .steps();
            let active = (0..STEPS)
                .filter(|&i| base[i as usize] != 0)
                .collect::<Vec<_>>();
            assert_eq!(active.len(), usize::from(hits));
            let gaps = active
                .iter()
                .copied()
                .zip(active.iter().copied().skip(1).chain([STEPS]))
                .map(|(i, j)| j - i);
            assert!(gaps.clone().max().unwrap() - gaps.min().unwrap() <= 1);
            for rotation in 0..STEPS {
                let mut expected = base;
                expected.rotate_right(rotation as usize);
                assert_eq!(
                    Rhythm {
                        hits,
                        rotation,
                        ..Default::default()
                    }
                    .steps(),
                    expected
                );
            }
        }
    }

    #[test]
    fn rhythm_fill_refuses_ties_boundaries_no_ops_and_overflow() {
        let settings = Rhythm {
            replace: true,
            ..Default::default()
        };
        let mut p = Pattern {
            bars: MAX_BARS,
            notes: vec![Note::new(0, 15, 60, 2)],
            ..Default::default()
        };
        for bar in [0, 1, MAX_BARS] {
            assert!(settings.plan(&p, 0, 60, bar).is_err());
        }
        p.notes[0].len = 1;
        p.notes[0].tie = Some(5);
        assert!(settings.plan(&p, 0, 60, 0).is_err());
        p.notes.clear();
        let full = Rhythm {
            hits: STEPS,
            whole: true,
            ..settings
        };
        p.notes = full.plan(&p, 0, 60, 7).unwrap().notes;
        assert_eq!(p.notes.len(), 128);
        assert_eq!(p.notes.last().unwrap().step, 127);
        assert!(full.plan(&p, 0, 60, 7).is_err());
        p.notes = vec![Note::new(1, 0, 36, 1); MAX_NOTES - 7];
        assert!(settings.plan(&p, 0, 60, 7).is_err());
        p.notes.pop();
        assert_eq!(settings.plan(&p, 0, 60, 7).unwrap().notes.len(), MAX_NOTES);
    }
}
