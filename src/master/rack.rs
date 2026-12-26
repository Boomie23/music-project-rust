//! Review external channel presets before changing music or connecting code.
use super::*;

pub(super) struct RackReview {
    track: usize,
    preset: RackPreset,
    instrument: bool,
    effects: bool,
}

impl Studio {
    pub(crate) fn review_rack(&mut self, path: &std::path::Path) {
        self.master.selection = None;
        self.master.notice.clear();
        match RackPreset::load(path) {
            Ok(preset) => {
                self.master.rack = Some(RackReview {
                    track: self.track,
                    instrument: preset.instrument.is_some(),
                    effects: !preset.inserts.is_empty(),
                    preset,
                });
            }
            Err(message) => self.master.notice = format!("Cannot open rack • {message}"),
        }
    }

    pub(super) fn rack_actions(&mut self, ui: &mut egui::Ui) {
        if ui.button("Open rack…").clicked() {
            if let Some(path) = choose_file("Channel", "rack", false, &mut self.master.notice) {
                self.review_rack(&path);
            }
        }
        let track = &self.project.tracks[self.track];
        if ui
            .add_enabled(
                track.instrument.is_some() || !track.external.is_empty(),
                egui::Button::new("Save rack…"),
            )
            .on_hover_text(
                "Save this channel’s external instrument and inserts, including wet automation",
            )
            .clicked()
        {
            if let Some(path) = choose_save("Channel", "rack", &mut self.master.notice) {
                self.master.notice = match track.save_rack(&path) {
                    Ok(()) => format!("Saved rack • {}", path.display()),
                    Err(message) => format!("Cannot save rack • {message}"),
                };
            }
        }
    }

    pub(super) fn rack_panel(&mut self, ui: &mut egui::Ui) {
        let Some(review) = self.master.rack.as_mut() else {
            return;
        };
        let i = review.track;
        if i != self.track || i >= self.project.tracks.len() {
            self.master.rack = None;
            self.master.notice = "Channel changed. Please open the rack again.".into();
            return;
        }
        let current = &self.project.tracks[i];
        let preset = &review.preset;
        ui.heading(format!(
            "Load rack on {:02}   {}",
            i + 1,
            ui::abbreviate(&current.name, 28)
        ));
        ui.label("Choose what to replace. Your notes, samples, routing and built-in effects stay in place.");
        ui.separator();
        if let Some(fx) = &preset.instrument {
            ui.checkbox(&mut review.instrument, "Instrument and MIDI output");
            ui.label(format!(
                "{}    /    MIDI {}{}",
                ui::abbreviate(&fx.name, 36),
                preset.note_channel + 1,
                if fx.bypass { "    /    Bypassed" } else { "" }
            ));
            if let Some(old) = &current.instrument {
                ui.small(format!("Replaces {}", ui::abbreviate(&old.name, 36)));
            }
        }
        if !preset.inserts.is_empty() {
            ui.checkbox(&mut review.effects, "External effects and wet automation");
            if !current.external.is_empty() {
                ui.small(format!(
                    "Replaces all {} current inserts",
                    current.external.len()
                ));
            }
            for (j, item) in preset.inserts.iter().enumerate() {
                let mode = if item.active().is_none() {
                    "Bypassed".into()
                } else if item.mix.0.is_empty() {
                    format!("{}% wet", item.effect.wet)
                } else {
                    format!("{} wet points", item.mix.0.len())
                };
                ui.label(format!(
                    "{:02}   {}    /    {mode}",
                    j + 1,
                    ui::abbreviate(&item.effect.name, 36)
                ));
            }
        }
        ui.separator();
        ui.colored_label(
            ui::MASTER_COLOR,
            "Imported slots start disconnected. Review each file in F11 before loading it.",
        );
        if !self.master.notice.is_empty() {
            ui.label(ui::abbreviate(&self.master.notice, 80));
        }
        let (apply, cancel) = ui
            .horizontal(|ui| {
                (
                    ui.add_enabled(
                        review.instrument || review.effects,
                        egui::Button::new("Apply rack"),
                    )
                    .clicked(),
                    ui.button("Cancel").clicked(),
                )
            })
            .inner;
        if apply {
            let slot = if review.instrument {
                Slot::Instrument(i)
            } else {
                Slot::Effect(i, 0)
            };
            match self
                .project
                .with_rack(i, preset, review.instrument, review.effects)
            {
                Ok(next) => {
                    self.before();
                    self.project = next;
                    self.select_slot(slot);
                    self.seek(self.step);
                    self.master.notice =
                        "Rack applied. Reconnect or bypass active slots before export.".into();
                }
                Err(message) => self.master.notice = message,
            }
        } else if cancel {
            self.master.rack = None;
            self.master.notice.clear();
        }
    }
}
