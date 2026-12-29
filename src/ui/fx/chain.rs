use super::*;

#[derive(Default)]
pub(super) struct Panel {
    selected: usize,
    lane: bool,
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
            .max_height(142.)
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
