use super::*;

#[derive(Default)]
pub(crate) struct Picker {
    query: String,
    selected: usize,
}

#[derive(Clone, Copy)]
enum Entry {
    Bank(usize),
    Sample(usize),
}

impl Entry {
    fn sound(self, project: &Project) -> Track {
        match self {
            Self::Bank(i) => Track::new(BANK[i]),
            Self::Sample(i) => {
                let src = &project.tracks[i];
                let mut sound = Track::new(Sound::Sample);
                sound.name.clone_from(&src.name);
                sound.sample.clone_from(&src.sample);
                sound
            }
        }
    }

    fn preview(self) -> Audition {
        match self {
            Self::Bank(i) => Audition::Bank(i),
            Self::Sample(i) => Audition::Channel(i, Sound::Sample.root()),
        }
    }
}

impl Studio {
    pub(super) fn quick_add(&mut self, ctx: &egui::Context) {
        use egui::Key::*;
        let mut picker = self.picker.take().unwrap();
        let mut close = false;
        let mut apply = None;
        let can_add = self.project.tracks.len() < MAX_TRACKS;
        egui::Window::new("Quick add")
            .resizable(false)
            .collapsible(false)
            .anchor(Align2::CENTER_CENTER, vec2(0., 0.))
            .show(ctx, |ui| {
                ui.set_width(420.);
                let input = ui.add(
                    egui::TextEdit::singleline(&mut picker.query)
                        .desired_width(410.)
                        .hint_text("Search drums, instruments and project samples"),
                );
                input.request_focus();
                let query = picker.query.to_lowercase();
                let mut results = Vec::new();
                let mut offer = |entry, label: String| {
                    let text = label.to_lowercase();
                    if query.split_whitespace().all(|word| text.contains(word)) {
                        results.push((entry, label));
                    }
                };
                for (i, sound) in BANK.iter().enumerate() {
                    let category = if sound.melodic() {
                        "Instrument"
                    } else {
                        "Drums"
                    };
                    offer(Entry::Bank(i), format!("{category}   /   {}", sound.name()));
                }
                for (i, t) in self.project.tracks.iter().enumerate() {
                    if t.sample.is_some() {
                        offer(
                            Entry::Sample(i),
                            format!("Sample {:02}   /   {}", i + 1, t.name),
                        );
                    }
                }
                let down = ctx.input(|i| i.key_pressed(ArrowDown));
                let up = ctx.input(|i| i.key_pressed(ArrowUp));
                if input.changed() {
                    picker.selected = 0;
                }
                let n = results.len();
                if n != 0 && (up || down) {
                    picker.selected = (picker.selected + if down { 1 } else { n - 1 }) % n;
                    self.preview = Some(results[picker.selected].0.preview());
                }
                ui.separator();
                egui::ScrollArea::vertical()
                    .max_height(240.)
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        if n == 0 {
                            ui.label("No matches. Try a different sound or category.");
                        }
                        for (i, (entry, label)) in results.iter().enumerate() {
                            let row = ui.selectable_label(picker.selected == i, label);
                            if row.clicked() {
                                picker.selected = i;
                                self.preview = Some(entry.preview());
                            }
                            if row.double_clicked() && can_add {
                                apply = Some((*entry, false));
                            }
                            if picker.selected == i && (down || up || input.changed()) {
                                row.scroll_to_me(None);
                            }
                        }
                    });
                ui.separator();
                ui.label("Up / Down to preview     •     Esc to cancel");
                if !can_add {
                    ui.label("All channels in use. Replace a sound to continue.");
                }
                ui.horizontal(|ui| {
                    let enter = ctx.input(|i| i.key_pressed(Enter));
                    let shift = ctx.input(|i| i.modifiers.shift);
                    let add = ui
                        .add_enabled(n > 0 && can_add, egui::Button::new("Add   Enter"))
                        .clicked();
                    let replace = ui
                        .add_enabled(
                            n > 0,
                            egui::Button::new(format!(
                                "Replace {:02}   Shift+Enter",
                                self.track + 1
                            )),
                        )
                        .clicked();
                    close = ui.button("Cancel").clicked();
                    if let Some(&(entry, _)) = results.get(picker.selected) {
                        if replace || enter && shift {
                            apply = Some((entry, true));
                        } else if can_add && (add || enter) {
                            apply = Some((entry, false));
                        }
                    }
                });
            });
        if let Some((entry, replace)) = apply {
            let sound = entry.sound(&self.project);
            if replace {
                self.replace_track(self.track, sound);
            } else {
                self.add_track(sound);
            }
        } else if !close {
            self.picker = Some(picker);
        }
    }
}
