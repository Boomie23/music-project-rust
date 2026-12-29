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
        let mut first = part.steps();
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
            first = first.min(n.step);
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
        let changed = mixed || original != Some((self.hits, self.delay));
        if tied {
            ui.colored_label(
                ORANGE,
                "Select notes without ties across pattern boundaries.",
            );
        }
        let playing = app.rhythm_preview.is_some();
        let mut listen = false;
        let mut apply = false;
        let mut cancel = false;
        ui.horizontal(|ui| {
            listen = ui
                .add_enabled(
                    !tied,
                    egui::Button::new(if playing {
                        "Stop preview"
                    } else {
                        "Listen in pattern"
                    }),
                )
                .clicked();
            apply = ui
                .add_enabled(!tied && changed, egui::Button::new("Apply timing"))
                .clicked();
            cancel = ui.button("Cancel   Esc").clicked();
        });
        if cancel {
            return true;
        }
        if listen && playing {
            app.stop_rhythm_preview();
        } else if apply || (playing && *self != before) || (listen && app.ensure_audio()) {
            let mut notes = app.project.patterns[app.pattern].notes.clone();
            for (i, n) in notes.iter_mut().enumerate() {
                if target(app, i, n) {
                    n.hits = self.hits;
                    n.delay_ticks = self.delay;
                }
            }
            if apply {
                app.stop_rhythm_preview();
                app.before();
                app.roll.originals.clear();
                app.project.patterns[app.pattern].notes = notes;
                app.status = format!("Timing applied to {count} notes   /   Ctrl+Z to undo");
                return true;
            }
            app.preview_pattern_notes(notes, first);
        }
        false
    }
}
