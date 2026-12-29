use super::*;

const BAR: usize = STEPS as usize;

pub(in crate::ui) struct Conductor {
    draft: Box<Project>,
    step: usize,
}

impl Studio {
    pub(in crate::ui) fn conductor_panel(&mut self, step: usize) {
        if self.drag.is_some() || self.placing_sample() || self.live.recording() {
            return;
        }
        self.picker = Some(Picker::music(Panel::Conductor(Conductor {
            draft: Box::new(self.project.clone()),
            step: step.min(SONG_STEPS - 1),
        })));
    }
}

impl Conductor {
    fn position(&mut self, ui: &mut egui::Ui) {
        let markers = || {
            std::iter::once(0)
                .chain(self.draft.tempos.iter().map(|t| t.step))
                .chain(self.draft.meters.iter().map(|m| m.step))
        };
        let prev = markers().filter(|&s| s < self.step).max();
        let next = markers().filter(|&s| s > self.step).min();
        ui.horizontal(|ui| {
            if ui
                .add_enabled(prev.is_some(), egui::Button::new("Previous change"))
                .clicked()
            {
                self.step = prev.unwrap();
            }
            if ui
                .add_enabled(next.is_some(), egui::Button::new("Next change"))
                .clicked()
            {
                self.step = next.unwrap();
            }
            ui.separator();
            if self.step == SONG_STEPS {
                ui.label("End of bar 128  ·  MIDI boundary");
            } else {
                let mut bar = self.step / BAR + 1;
                let mut step = self.step % BAR + 1;
                ui.label("Bar");
                ui.add(egui::DragValue::new(&mut bar).range(1..=BARS));
                ui.label("Step");
                ui.add(egui::DragValue::new(&mut step).range(1..=BAR));
                self.step = (bar - 1) * BAR + step - 1;
            }
        });
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 2.;
            ui.spacing_mut().button_padding.x = 4.;
            if ui
                .add_enabled(self.step >= BAR, egui::Button::new("− Bar"))
                .clicked()
            {
                self.step -= BAR;
            }
            for i in 0..BAR {
                let at = self.step / BAR * BAR + i;
                let marked = at == 0
                    || self
                        .draft
                        .tempos
                        .binary_search_by_key(&at, |t| t.step)
                        .is_ok()
                    || self
                        .draft
                        .meters
                        .binary_search_by_key(&at, |m| m.step)
                        .is_ok();
                let mut label = egui::RichText::new((i + 1).to_string());
                if marked {
                    label = label.color(ORANGE);
                }
                if ui
                    .add_enabled(
                        at < SONG_STEPS,
                        egui::SelectableLabel::new(self.step == at, label),
                    )
                    .clicked()
                {
                    self.step = at;
                }
            }
            if ui
                .add_enabled(self.step + BAR < SONG_STEPS, egui::Button::new("+ Bar"))
                .clicked()
            {
                self.step += BAR;
            }
        });
    }

    fn tempo(&mut self, ui: &mut egui::Ui) {
        let step = self.step;
        let mut bpm = self.draft.tempo_at(step);
        let explicit = self
            .draft
            .tempos
            .binary_search_by_key(&step, |t| t.step)
            .is_ok();
        let title = if step == 0 {
            "Base tempo · PAT and SONG"
        } else if explicit {
            "Tempo change"
        } else {
            "Inherited tempo"
        };
        ui.colored_label(ORANGE, title);
        ui.horizontal(|ui| {
            ui.add_enabled_ui(step < SONG_STEPS, |ui| {
                ui.add(egui::Slider::new(&mut bpm, 40..=240).suffix(" BPM"));
                if ui.button("−1 BPM").clicked() {
                    bpm = (bpm - 1).max(40);
                }
                if ui.button("+1 BPM").clicked() {
                    bpm = (bpm + 1).min(240);
                }
            });
            if explicit && ui.button("Remove tempo").clicked() {
                self.draft.edit_tempo(step, None);
            } else if bpm != self.draft.tempo_at(step)
                || (!explicit && step > 0 && step < SONG_STEPS && ui.button("Add tempo").clicked())
            {
                self.draft.edit_tempo(step, Some(bpm));
            }
        });
    }

    fn signature(&mut self, ui: &mut egui::Ui) {
        let step = self.step;
        let meter = self.draft.meter_at(step);
        let mut signature = (meter.beats, meter.unit);
        let explicit = self
            .draft
            .meters
            .binary_search_by_key(&step, |m| m.step)
            .is_ok();
        let source = if explicit {
            "Time signature change"
        } else {
            "Inherited time signature"
        };
        ui.colored_label(
            GREEN,
            format!("{source}   ·   {}/{}", meter.beats, meter.unit),
        );
        ui.horizontal(|ui| {
            ui.add_enabled_ui(step < SONG_STEPS, |ui| {
                ui.label("Beats");
                ui.add(egui::DragValue::new(&mut signature.0).range(1..=u8::MAX));
                ui.label("Unit");
                for unit in [1, 2, 4, 8, 16] {
                    ui.selectable_value(&mut signature.1, unit, format!("/{unit}"));
                }
            });
            if explicit && ui.button("Remove meter").clicked() {
                self.draft.edit_meter(step, None);
            } else if !explicit && step < SONG_STEPS && ui.button("Add meter").clicked() {
                self.draft.edit_meter(step, Some(signature));
            }
        });
        ui.add_enabled_ui(step < SONG_STEPS, |ui| {
            ui.horizontal(|ui| {
                for (n, d) in [(3, 4), (4, 4), (5, 4), (6, 8), (7, 8), (12, 8)] {
                    ui.selectable_value(&mut signature, (n, d), format!("{n}/{d}"));
                }
            });
        });
        if signature != (meter.beats, meter.unit) {
            self.draft.edit_meter(step, Some(signature));
        }
    }

    pub(super) fn show(&mut self, ui: &mut egui::Ui, app: &mut Studio) -> bool {
        ui.label("Alt-click the ruler to start at a step. Orange numbers mark changes.");
        self.position(ui);
        ui.separator();
        self.tempo(ui);
        ui.separator();
        self.signature(ui);
        ui.label("The SONG metronome follows the signature. Each grid bar keeps 16 steps.");
        ui.separator();
        let p = &mut self.draft;
        let changed = p.tempo != app.project.tempo
            || p.tempos != app.project.tempos
            || p.meters != app.project.meters;
        ui.horizontal(|ui| {
            if ui.button("Cancel   Esc").clicked() {
                return true;
            }
            if ui
                .add_enabled(changed, egui::Button::new("Apply changes"))
                .clicked()
            {
                app.before();
                app.project.tempo = p.tempo;
                app.project.tempos = std::mem::take(&mut p.tempos);
                app.project.meters = std::mem::take(&mut p.meters);
                app.status = "Song timing updated   /   Ctrl+Z to undo".into();
                return true;
            }
            if self.step >= p.bars() * BAR {
                ui.label("Markers alone do not extend the song.");
            }
            false
        })
        .inner
    }
}
