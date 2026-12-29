use super::*;

#[derive(Default)]
pub(super) struct Panel {
    selected: usize,
    lane: bool,
    #[cfg(windows)]
    pub(super) review: Option<ChainPreset>,
    #[cfg(windows)]
    message: String,
}

impl Studio {
    pub(crate) fn add_effect(&mut self, kind: Processor) {
        self.open_fx(self.track, Page::Chain);
        let editor = self.fx.as_mut().unwrap();
        let chain = &mut editor.draft.tracks[self.track].chain;
        self.revision |= editor.chain.add(chain, kind);
    }
}

impl Panel {
    #[cfg(windows)]
    fn presets(
        &mut self,
        ui: &mut egui::Ui,
        slots: &mut Vec<EffectSlot>,
        copy: &mut Option<ChainPreset>,
    ) -> Option<bool> {
        if let Some(incoming) = &self.review {
            let n = incoming.slots().len();
            let fits = slots.len() + n <= MAX_EFFECTS;
            ui.colored_label(
                ORANGE,
                format!(
                    "Review {n} incoming effects   /   {} current slots",
                    slots.len()
                ),
            );
            ui.label("Choose how to preview, then click Apply changes to keep the chain.");
            for (i, slot) in incoming.slots().iter().enumerate() {
                ui.label(format!(
                    "{:02}   {}   /   {}% wet   /   {} points{}",
                    i + 1,
                    slot.kind.name(),
                    slot.mix,
                    slot.mix_lane.0.len(),
                    if slot.bypass { "   /   bypassed" } else { "" }
                ));
            }
            if !fits {
                ui.colored_label(ORANGE, "Appending would exceed ten slots.");
            }
            let mut action = None;
            let mut back = false;
            ui.horizontal(|ui| {
                if ui.button("Replace chain").clicked() {
                    action = Some(false);
                }
                if ui
                    .add_enabled(fits, egui::Button::new("Append effects"))
                    .clicked()
                {
                    action = Some(true);
                }
                back = ui.button("Back").clicked();
            });
            if let Some(append) = action {
                let first = if append { slots.len() } else { 0 };
                match incoming.install(slots, append) {
                    Ok(()) => {
                        self.selected = first;
                        self.message = "Previewing the new chain. Apply changes to keep it.".into();
                        self.review = None;
                        return Some(true);
                    }
                    Err(error) => {
                        ui.colored_label(ORANGE, error);
                    }
                }
            }
            if back {
                self.review = None;
            }
            return Some(false);
        }
        ui.horizontal(|ui| {
            if ui
                .add_enabled(!slots.is_empty(), egui::Button::new("Copy chain"))
                .clicked()
            {
                match ChainPreset::from_slots(slots) {
                    Ok(preset) => {
                        *copy = Some(preset);
                        self.message =
                            format!("Copied {} effects. Paste on another channel.", slots.len());
                    }
                    Err(error) => self.message = error,
                }
            }
            if ui
                .add_enabled(copy.is_some(), egui::Button::new("Paste chain"))
                .clicked()
            {
                self.review.clone_from(copy);
            }
            if ui
                .add_enabled(!slots.is_empty(), egui::Button::new("Save chain"))
                .clicked()
            {
                if let Some(path) = choose_save("Mixer", "chain", &mut self.message) {
                    self.message = match ChainPreset::from_slots(slots)
                        .and_then(|preset| preset.save(&path))
                    {
                        Ok(()) => "Saved the current effect settings and wet curves.".into(),
                        Err(error) => error,
                    };
                }
            }
            if ui.button("Open chain").clicked() {
                if let Some(path) = choose_file("Mixer", "chain", false, &mut self.message) {
                    match ChainPreset::load(&path) {
                        Ok(preset) => self.review = Some(preset),
                        Err(error) => self.message = error,
                    }
                }
            }
        });
        if !self.message.is_empty() {
            ui.small(short(&self.message, 67));
        }
        None
    }

    fn add(&mut self, slots: &mut Vec<EffectSlot>, kind: Processor) -> bool {
        if slots.len() >= MAX_EFFECTS {
            return false;
        }
        self.selected = slots.len();
        slots.push(EffectSlot::new(kind));
        true
    }
    pub fn show(
        &mut self,
        ui: &mut egui::Ui,
        slots: &mut Vec<EffectSlot>,
        bar: &mut usize,
        playhead: Option<usize>,
        #[cfg(windows)] copy: &mut Option<ChainPreset>,
    ) -> bool {
        let mut changed = false;
        self.selected = self.selected.min(slots.len().saturating_sub(1));
        if self.lane && !slots.is_empty() {
            let slot = &mut slots[self.selected];
            ui.horizontal(|ui| {
                if ui.button("Back to chain").clicked() {
                    self.lane = false;
                }
                ui.colored_label(
                    ORANGE,
                    format!(
                        "{:02}   {}    /    Wet mix",
                        self.selected + 1,
                        slot.kind.name()
                    ),
                );
            });
            return automation(ui, &mut slot.mix_lane, 0, slot.mix as i16, bar, playhead);
        }
        #[cfg(windows)]
        if let Some(changed) = self.presets(ui, slots, copy) {
            return changed;
        }
        ui.colored_label(
            ORANGE,
            format!(
                "03    CHANNEL CHAIN    /    {} of {} slots",
                slots.len(),
                MAX_EFFECTS
            ),
        );
        ui.label("After compression, before the channel fader. Click an effect to add it.");
        for row in Processor::ALL.chunks(3) {
            ui.horizontal(|ui| {
                for &kind in row {
                    if ui
                        .add_enabled(
                            slots.len() < MAX_EFFECTS,
                            egui::Button::new(kind.name()).min_size(vec2(145., 22.)),
                        )
                        .clicked()
                    {
                        changed |= self.add(slots, kind);
                    }
                }
            });
        }
        if slots.is_empty() {
            ui.label("No effects added. You can also search by name with F8.");
            return false;
        }
        if slots.len() == MAX_EFFECTS {
            ui.label("Chain full. Remove a slot to add another effect.");
        }
        ui.separator();
        egui::ScrollArea::vertical()
            .id_salt("channel-effects")
            .max_height(if cfg!(windows) { 108. } else { 142. })
            .show(ui, |ui| {
                for (i, slot) in slots.iter_mut().enumerate() {
                    ui.push_id(i, |ui| {
                        ui.horizontal(|ui| {
                            ui.colored_label(
                                if slot.bypass { DIM } else { GREEN },
                                format!("{:02}", i + 1),
                            );
                            if ui
                                .selectable_label(self.selected == i, slot.kind.name())
                                .clicked()
                            {
                                self.selected = i;
                            }
                            ui.label(format!("{}% wet", slot.mix));
                            if !slot.mix_lane.0.is_empty() {
                                ui.colored_label(ORANGE, "AUTO");
                            }
                            changed |= ui.checkbox(&mut slot.bypass, "Bypass").changed();
                        })
                    });
                }
            });
        ui.separator();
        let i = self.selected;
        let slot = &mut slots[i];
        ui.colored_label(ORANGE, format!("{:02}   {}", i + 1, slot.kind.name()));
        let (title, suffix, help) = match slot.kind {
            Processor::Drive => (
                "Input gain",
                " dB",
                "Soft clipping adds harmonics and raises quieter sounds.",
            ),
            Processor::HighPass => ("Cutoff", " Hz", "Reduce bass below the cutoff."),
            Processor::LowPass => ("Cutoff", " Hz", "Reduce treble above the cutoff."),
            Processor::Width => (
                "Width",
                "%",
                "0% sums to mono. Above 100% boosts the stereo difference.",
            ),
            Processor::Crusher => (
                "Resolution",
                " bits",
                "Fewer bits produce a grainier sound.",
            ),
            Processor::Tremolo => (
                "Speed",
                " Hz",
                "Modulate the volume. Wet mix controls depth.",
            ),
            Processor::SoftClip => (
                "Input gain",
                " dB",
                "Round loud peaks. Start low on drums and bass.",
            ),
            Processor::AutoPan => (
                "Speed",
                " Hz",
                "Move the balance left and right. Wet mix controls depth.",
            ),
            Processor::Phaser => ("Speed", " Hz", "Sweep two notches through sustained notes."),
        };
        let mut slider = egui::Slider::new(&mut slot.amount, slot.kind.range())
            .text(title)
            .suffix(suffix);
        match slot.kind {
            Processor::HighPass | Processor::LowPass => slider = slider.logarithmic(true),
            Processor::Tremolo | Processor::AutoPan | Processor::Phaser => {
                slider = slider
                    .custom_formatter(|value, _| format!("{:.1}", value / 10.))
                    .custom_parser(|s| s.parse::<f64>().ok().map(|n| n * 10.))
            }
            _ => {}
        }
        changed |= ui.add(slider).changed();
        ui.label(help);
        ui.horizontal(|ui| {
            changed |= ui
                .add(
                    egui::Slider::new(&mut slot.mix, 0..=100)
                        .text("Wet mix")
                        .suffix("%"),
                )
                .changed();
            if ui.button("Automate mix").clicked() {
                self.lane = true;
            }
        });
        ui.horizontal(|ui| {
            if ui
                .add_enabled(i > 0, egui::Button::new("Move up"))
                .clicked()
            {
                slots.swap(i, i - 1);
                self.selected -= 1;
                changed = true;
            }
            if ui
                .add_enabled(i + 1 < slots.len(), egui::Button::new("Move down"))
                .clicked()
            {
                slots.swap(i, i + 1);
                self.selected += 1;
                changed = true;
            }
            if ui.button("Remove slot").clicked() {
                slots.remove(i);
                changed = true;
            }
        });
        changed
    }
}
