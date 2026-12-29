use super::*;

#[derive(Clone, Copy, PartialEq)]
pub(in crate::ui) struct Timing {
    hits: u8,
    delay: u8,
}

fn target(app: &Studio, i: usize, note: &Note) -> bool {
    note.track == app.track && (app.roll.selected.is_empty() || app.roll.selected.contains(&i))
}

impl Studio {
    pub(in crate::ui) fn humanize_panel(&mut self) {
        self.note_tools = false;
        if !self.project.patterns[self.pattern]
            .notes
            .iter()
            .enumerate()
            .any(|(i, n)| target(self, i, n) && n.tie.is_none())
        {
            self.status = "Choose notes without ties across pattern boundaries.".into();
            return;
        }
        self.picker = Some(Picker::music(Panel::Humanize(Humanize::default())));
    }

    pub(in crate::ui) fn timing_panel(&mut self) {
        self.note_tools = false;
        let Some((_, note)) = self.project.patterns[self.pattern]
            .notes
            .iter()
            .enumerate()
            .find(|(i, n)| target(self, *i, n))
        else {
            self.status = "Draw or select a note before editing its timing.".into();
            return;
        };
        self.picker = Some(Picker::music(Panel::Timing(Timing {
            hits: note.hits,
            delay: note.delay_ticks,
        })));
    }
}

impl Timing {
    pub(super) fn show(&mut self, ui: &mut egui::Ui, app: &mut Studio) -> bool {
        let before = *self;
        let part = &app.project.patterns[app.pattern];
        let mut count = 0;
        let mut tied = false;
        let mut mixed = false;
        let mut original = None;
        for (_, n) in part
            .notes
            .iter()
            .enumerate()
            .filter(|(i, n)| target(app, *i, n))
        {
            count += 1;
            tied |= n.tie.is_some();
            let pair = (n.hits, n.delay_ticks);
            mixed |= *original.get_or_insert(pair) != pair;
        }
        let scope = if app.roll.selected.is_empty() {
            "Whole channel"
        } else {
            "Selection"
        };
        ui.colored_label(
            ORANGE,
            format!(
                "{scope}   /   {count} notes   /   {}",
                short(&app.project.tracks[app.track].name, 24)
            ),
        );
        if mixed {
            ui.label("Mixed timing. Apply sets the same timing on every targeted note.");
        }
        ui.separator();
        ui.horizontal(|ui| {
            ui.label("Hits per step");
            for hits in HIT_COUNTS {
                ui.selectable_value(&mut self.hits, hits, format!("×{hits}"));
            }
        });
        let stride = TICKS_PER_STEP / self.hits;
        self.delay = self.delay.min(stride - 1);
        ui.horizontal(|ui| {
            ui.label("Delay");
            ui.add(egui::Slider::new(&mut self.delay, 0..=stride - 1).suffix(" ticks"));
            if ui.button("On grid").clicked() {
                self.delay = 0;
                self.hits = 1;
            }
        });
        let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 60.), egui::Sense::hover());
        let dx = r.width() / f32::from(TICKS_PER_STEP);
        let stride = TICKS_PER_STEP / self.hits;
        for i in 0..TICKS_PER_STEP {
            let at = r.left() + dx * f32::from(i);
            let on = i % stride == self.delay;
            ui.painter().rect_filled(
                rect(at, r.top(), dx - 2., r.height()),
                3.,
                if on {
                    GREEN
                } else if i % 6 == 0 {
                    RAISED
                } else {
                    DARK
                },
            );
        }
        ui.small("One step has 24 ticks. Each hit retriggers the sound. The last hit holds to the original note end.");
        if tied {
            ui.colored_label(
                ORANGE,
                "Select notes without ties across pattern boundaries.",
            );
        }
        let mut notes = part.notes.clone();
        for (i, n) in notes.iter_mut().enumerate() {
            if target(app, i, n) && !tied {
                n.hits = self.hits;
                n.delay_ticks = self.delay;
            }
        }
        app.note_preview_actions(ui, "Apply timing", notes, *self != before, !tied)
    }
}

impl Humanize {
    pub(super) fn show(&mut self, ui: &mut egui::Ui, app: &mut Studio) -> bool {
        let before = *self;
        let part = &app.project.patterns[app.pattern];
        let scope = if app.roll.selected.is_empty() {
            "Whole channel"
        } else {
            "Selection"
        };
        ui.colored_label(
            ORANGE,
            format!(
                "{scope}   /   {}   /   Variation {}",
                short(&app.project.tracks[app.track].name, 24),
                self.variation
            ),
        );
        ui.horizontal(|ui| {
            ui.label("Velocity range");
            ui.add(egui::Slider::new(&mut self.velocity, 0..=48).prefix("±"));
            if ui.button("Keep velocities").clicked() {
                self.velocity = 0;
            }
        });
        ui.horizontal(|ui| {
            ui.label("Extra delay");
            ui.add(egui::Slider::new(&mut self.delay, 0..=12).suffix(" ticks"));
            if ui.button("Keep timing").clicked() {
                self.delay = 0;
            }
        });
        ui.horizontal(|ui| {
            ui.checkbox(&mut self.together, "Keep chord hits together");
            if ui.button("New variation").clicked() {
                self.variation = self.variation.wrapping_add(1).max(1);
            }
            if ui.button("Reset").clicked() {
                *self = Self::default();
            }
        });
        let mut notes = part.notes.clone();
        self.edit(&mut notes, app.track, &app.roll.selected);
        let mut changed = 0;
        let mut delayed = 0;
        let mut skipped = 0;
        for (i, (n, original)) in notes.iter().zip(&part.notes).enumerate() {
            if target(app, i, n) {
                changed += usize::from(n != original);
                delayed += usize::from(n.delay_ticks != original.delay_ticks);
                skipped += usize::from(n.tie.is_some());
            }
        }
        ui.separator();
        ui.colored_label(GREEN, format!("{changed} notes changed   /   {delayed} delayed   /   {skipped} tied notes skipped"));
        ui.small("Delays stay inside the step. Separate hits on the same key in one step keep their timing. Each variation starts from your original notes.");
        app.note_preview_actions(ui, "Apply variation", notes, *self != before, true)
    }
}

impl Studio {
    fn note_preview_actions(
        &mut self,
        ui: &mut egui::Ui,
        label: &str,
        notes: Vec<Note>,
        adjusted: bool,
        enabled: bool,
    ) -> bool {
        let playing = self.rhythm_preview.is_some();
        let original = &self.project.patterns[self.pattern].notes;
        let changed = notes != *original;
        let mut listen = false;
        let mut apply = false;
        let mut cancel = false;
        ui.horizontal(|ui| {
            listen = ui
                .add_enabled(
                    enabled,
                    egui::Button::new(if playing {
                        "Stop preview"
                    } else {
                        "Listen in pattern"
                    }),
                )
                .clicked();
            apply = ui
                .add_enabled(enabled && changed, egui::Button::new(label))
                .clicked();
            cancel = ui.button("Cancel   Esc").clicked();
        });
        if cancel {
            return true;
        }
        if listen && playing {
            self.stop_rhythm_preview();
        } else if apply {
            let count = notes
                .iter()
                .zip(original)
                .filter(|(n, old)| n != old)
                .count();
            self.stop_rhythm_preview();
            self.before();
            self.roll.originals.clear();
            self.project.patterns[self.pattern].notes = notes;
            self.status = format!("Updated {count} notes   /   Ctrl+Z to undo");
            return true;
        } else if (playing && adjusted) || (listen && self.ensure_audio()) {
            let first = notes
                .iter()
                .enumerate()
                .filter(|(i, n)| target(self, *i, n) && n.tie.is_none())
                .map(|(_, n)| n.step)
                .min()
                .unwrap_or_default();
            self.preview_pattern_notes(notes, first);
        }
        false
    }
}
