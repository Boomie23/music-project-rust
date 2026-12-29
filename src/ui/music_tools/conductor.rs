use super::*;

const BAR: usize = STEPS as usize;

pub(in crate::ui) struct Conductor {
    draft: Box<Project>,
    step: usize,
    taps: TapTempo,
}

/// Keep the last eight intervals. Averaging the elapsed time avoids
/// over-weighting a single short beat when a tap lands early.
#[derive(Default)]
struct TapTempo {
    times: [f64; 9],
    count: usize,
}

impl TapTempo {
    fn tap(&mut self, now: f64) -> Option<u16> {
        if self.count > 0 {
            let gap = now - self.times[self.count - 1];
            // Allow some jitter around both ends of the 40–240 BPM range.
            if gap < 0.20 {
                return None;
            }
            if gap > 1.65 {
                self.count = 0;
            }
        }
        if self.count == self.times.len() {
            self.times.rotate_left(1);
            self.count -= 1;
        }
        self.times[self.count] = now;
        self.count += 1;
        if self.count == 1 {
            return None;
        }
        let bpm = 60. * (self.count - 1) as f64 / (now - self.times[0]);
        Some(bpm.round().clamp(40., 240.) as u16)
    }
}

impl Studio {
    pub(in crate::ui) fn conductor_panel(&mut self, step: usize) {
        if self.drag.is_some() || self.placing_sample() || self.live.recording() {
            return;
        }
        self.picker = Some(Picker::music(Panel::Conductor(Conductor {
            draft: Box::new(self.project.clone()),
            step: step.min(SONG_STEPS - 1),
            taps: TapTempo::default(),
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
                self.taps.count = 0;
            } else if bpm != self.draft.tempo_at(step)
                || (!explicit && step > 0 && step < SONG_STEPS && ui.button("Add tempo").clicked())
            {
                self.draft.edit_tempo(step, Some(bpm));
                self.taps.count = 0;
            }
        });
        if step < SONG_STEPS {
            self.tap_controls(ui);
        }
    }

    fn tap_controls(&mut self, ui: &mut egui::Ui) {
        let (now, pressed) = ui.input(|i| {
            (
                i.time,
                i.events.iter().any(|e| {
                    matches!(e,
                        egui::Event::Key {
                            key: egui::Key::T,
                            pressed: true,
                            repeat: false,
                            modifiers,
                            ..
                        } if *modifiers == egui::Modifiers::NONE
                    )
                }),
            )
        });
        ui.horizontal(|ui| {
            if ui.button("Tap tempo   T").clicked() || (pressed && !ui.ctx().wants_keyboard_input())
            {
                if let Some(bpm) = self.taps.tap(now) {
                    self.draft.edit_tempo(self.step, Some(bpm));
                }
            }
            if ui
                .add_enabled(self.taps.count > 0, egui::Button::new("Reset taps"))
                .clicked()
            {
                self.taps.count = 0;
            }
            match self.taps.count {
                0 => ui.label("Tap a steady beat at least twice."),
                1 => ui.label("Tap again on the next beat."),
                n => ui.colored_label(
                    ORANGE,
                    format!(
                        "{} BPM   /   last {} taps",
                        self.draft.tempo_at(self.step),
                        n
                    ),
                ),
            };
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
        let previous = self.step;
        self.position(ui);
        if self.step != previous {
            self.taps.count = 0;
        }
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

#[test]
fn tap_tempo_rejects_bounce_resets_after_pauses_and_follows_a_new_beat() {
    let mut taps = TapTempo::default();
    assert_eq!(taps.tap(1.), None);
    assert_eq!(taps.tap(1.05), None);
    assert_eq!(taps.tap(1.5), Some(120));
    assert_eq!(taps.tap(2.03), Some(117));
    assert_eq!(taps.tap(2.5), Some(120));
    for i in 1..=8 {
        taps.tap(2.5 + 0.75 * i as f64);
    }
    assert_eq!(taps.tap(9.25), Some(80));
    assert_eq!(taps.tap(12.), None);
    assert_eq!(taps.tap(13.55), Some(40));
    assert_eq!(taps.tap(16.), None);
    assert_eq!(taps.tap(16.24), Some(240));
}
