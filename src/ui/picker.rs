use super::*;

#[derive(Default)]
pub(crate) struct Picker {
    #[cfg(windows)]
    kit: Option<[bool; KIT_808.len()]>,
    #[cfg(windows)]
    music: Option<music_tools::Panel>,
    #[cfg(windows)]
    patterns: Option<patterns::Panel>,
    query: String,
    selected: usize,
    #[cfg(windows)]
    files: bool,
}

#[cfg(windows)]
impl Picker {
    pub(super) fn kit_808() -> Self {
        Self {
            kit: Some([true; KIT_808.len()]),
            ..Self::default()
        }
    }

    pub(super) fn music(panel: music_tools::Panel) -> Self {
        Self {
            music: Some(panel),
            ..Self::default()
        }
    }

    pub(super) fn pattern(panel: patterns::Panel) -> Self {
        Self {
            patterns: Some(panel),
            ..Self::default()
        }
    }
}

#[derive(Clone, Copy)]
enum Entry {
    Bank(usize),
    Sample(usize),
    Effects,
    Processor(Processor),
}

impl Entry {
    fn sound(self, project: &Project) -> Option<Track> {
        Some(match self {
            Self::Effects | Self::Processor(_) => return None,
            Self::Bank(i) => Track::new(BANK[i]),
            Self::Sample(i) => {
                let src = &project.tracks[i];
                let mut sound = Track::new(Sound::Sample);
                sound.name.clone_from(&src.name);
                sound.sample.clone_from(&src.sample);
                sound.sampler = src.sampler;
                sound.zones.clone_from(&src.zones);
                sound
            }
        })
    }

    fn preview(self, project: &Project) -> Option<Audition> {
        Some(match self {
            Self::Effects | Self::Processor(_) => return None,
            Self::Bank(i) => Audition::Bank(i),
            Self::Sample(i) => Audition::Channel(i, project.tracks[i].root()),
        })
    }
}

impl Studio {
    #[cfg(windows)]
    fn kit_picker(&mut self, ctx: &egui::Context, selected: &mut [bool; KIT_808.len()]) -> bool {
        let mut keep_open = true;
        egui::Window::new("Load 808 Kit")
            .resizable(false)
            .collapsible(false)
            .anchor(Align2::CENTER_CENTER, vec2(0., 0.))
            .show(ctx, |ui| {
                ui.set_width(390.);
                ui.horizontal(|ui| {
                    ui.label("Select");
                    if ui.button("All nine").clicked() {
                        selected.fill(true);
                    }
                    for (label, melodic) in [("Drums only", false), ("Basses only", true)] {
                        if ui.button(label).clicked() {
                            *selected = KIT_808.map(|i| BANK[i].melodic() == melodic);
                        }
                    }
                    if ui.button("None").clicked() {
                        selected.fill(false);
                    }
                });
                ui.separator();
                egui::Grid::new("808_voices")
                    .spacing(vec2(18., 5.))
                    .show(ui, |ui| {
                        for (include, index) in selected.iter_mut().zip(KIT_808) {
                            let voice = BANK[index];
                            ui.checkbox(include, voice.name());
                            ui.weak(if voice.melodic() {
                                "Pitched bass"
                            } else {
                                "Percussion"
                            });
                            if ui.button("Preview").clicked() {
                                self.preview = Some(Audition::Bank(index));
                            }
                            ui.end_row();
                        }
                    });
                ui.separator();
                let count = selected.iter().filter(|&&b| b).count();
                let free = MAX_TRACKS - self.project.tracks.len();
                ui.label(format!(
                    "{count} selected    /    {free} free channels in this project"
                ));
                if count > free {
                    ui.colored_label(
                        ORANGE,
                        "Select fewer sounds to add, or start a new project.",
                    );
                } else if count == 0 {
                    ui.label("Select at least one sound.");
                } else {
                    ui.label("Add keeps your notes and channels. Ctrl+Z undoes the kit.");
                }
                ui.horizontal(|ui| {
                    if ui
                        .add_enabled(count > 0 && count <= free, egui::Button::new("Add to rack"))
                        .clicked()
                    {
                        let before = self.project.clone();
                        match self.project.add_808(*selected) {
                            Ok(first) => {
                                self.remember(before);
                                self.goto(View::Rack);
                                self.select(first);
                                self.scroll =
                                    first.min(self.project.tracks.len().saturating_sub(8));
                                self.kit_808 = true;
                                self.instrument_scroll = 0;
                                self.status = format!(
                                    "Added {count} sounds from the 808 Kit   /   Ctrl+Z to undo"
                                );
                                keep_open = false;
                            }
                            Err(reason) => self.status = reason.into(),
                        }
                    }
                    if ui
                        .add_enabled(count > 0, egui::Button::new("New 808 project"))
                        .clicked()
                    {
                        self.act(Action::New808(*selected));
                        keep_open = false;
                    }
                    if ui.button("Cancel").clicked() {
                        keep_open = false;
                    }
                });
                ui.weak("Ctrl+Shift+N starts a blank project with all nine sounds.");
            });
        keep_open
    }

    #[cfg(windows)]
    pub(crate) fn open_sample_browser(&mut self) {
        self.picker = Some(Picker {
            files: true,
            ..Default::default()
        });
    }

    pub(super) fn quick_add(&mut self, ctx: &egui::Context) {
        use egui::Key::*;
        let mut picker = self.picker.take().unwrap();
        #[cfg(windows)]
        if let Some(selected) = &mut picker.kit {
            if self.kit_picker(ctx, selected) {
                self.picker = Some(picker);
            }
            return;
        }
        #[cfg(windows)]
        if let Some(panel) = &mut picker.music {
            if panel.show(self, ctx) {
                self.picker = Some(picker);
            }
            return;
        }
        #[cfg(windows)]
        if let Some(panel) = &mut picker.patterns {
            if panel.show(self, ctx) {
                self.picker = Some(picker);
            }
            return;
        }
        #[cfg(windows)]
        if picker.files {
            if self.sample_browser(ctx) {
                self.picker = Some(picker);
            }
            return;
        }
        let mut close = false;
        let mut apply = None;
        let can_add = self.project.tracks.len() < MAX_TRACKS;
        egui::Window::new("Quick add")
            .resizable(false)
            .collapsible(false)
            .anchor(Align2::CENTER_CENTER, vec2(0., 0.))
            .show(ctx, |ui| {
                ui.set_width(420.);
                #[cfg(windows)]
                ui.horizontal(|ui| {
                    if ui.button("Browse WAV folders    Shift+F8").clicked() {
                        picker.files = true;
                    }
                    if ui.button("Load 808 Kit").clicked() {
                        picker = Picker::kit_808();
                    }
                });
                let input = ui.add(
                    egui::TextEdit::singleline(&mut picker.query)
                        .desired_width(410.)
                        .hint_text("Search drums, instruments, samples and effects"),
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
                offer(
                    Entry::Effects,
                    "FX   /   EQ, compressor, sidechain, echo and reverb".into(),
                );
                for kind in Processor::ALL {
                    offer(
                        Entry::Processor(kind),
                        format!("FX chain   /   {}", kind.name()),
                    );
                }
                let down = ctx.input(|i| i.key_pressed(ArrowDown));
                let up = ctx.input(|i| i.key_pressed(ArrowUp));
                if input.changed() {
                    picker.selected = 0;
                }
                let n = results.len();
                if n != 0 && (up || down) {
                    picker.selected = (picker.selected + if down { 1 } else { n - 1 }) % n;
                    self.preview = results[picker.selected].0.preview(&self.project);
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
                                self.preview = entry.preview(&self.project);
                            }
                            if row.double_clicked()
                                && (can_add
                                    || matches!(entry, Entry::Effects | Entry::Processor(_)))
                            {
                                apply = Some((*entry, false));
                            }
                            if picker.selected == i && (down || up || input.changed()) {
                                row.scroll_to_me(None);
                            }
                        }
                    });
                ui.separator();
                ui.label("Up / Down to preview     •     Esc to cancel");
                let fx = matches!(
                    results.get(picker.selected),
                    Some((Entry::Effects | Entry::Processor(_), _))
                );
                if !can_add && !fx {
                    ui.label("All channels in use. Replace a sound to continue.");
                }
                ui.horizontal(|ui| {
                    let enter = ctx.input(|i| i.key_pressed(Enter));
                    let shift = ctx.input(|i| i.modifiers.shift);
                    let add = ui
                        .add_enabled(
                            n > 0 && (can_add || fx),
                            egui::Button::new(if fx { "Edit FX   Enter" } else { "Add   Enter" }),
                        )
                        .clicked();
                    let replace = ui
                        .add_enabled(
                            n > 0 && !fx,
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
                        } else if (can_add || fx) && (add || enter) {
                            apply = Some((entry, false));
                        }
                    }
                });
            });
        if let Some((entry, replace)) = apply {
            if let Entry::Processor(kind) = entry {
                self.add_effect(kind);
                return;
            }
            let Some(sound) = entry.sound(&self.project) else {
                self.open_fx(self.track, Page::Effects);
                return;
            };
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
