use super::*;
use crate::harmony::{Arp, Direction, Humanize, Scale, Stamp, SCALES};
mod conductor;
mod rhythm;
mod sections;
mod timing;

const PITCHES: [&str; 12] = [
    "C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B",
];

pub(super) enum Panel {
    Conductor(conductor::Conductor),
    Sections(sections::Editor),
    Rhythm(rhythm::Rhythm),
    Timing(timing::Timing),
    Humanize(Humanize),
    Guide(Scale),
    Arpeggio(Arp),
    Stamp(Stamp),
}

impl Studio {
    pub(super) fn rhythm_panel(&mut self) {
        self.picker = Some(Picker::music(Panel::Rhythm(Default::default())));
    }

    pub(crate) fn harmony_keys(&mut self, ctx: &egui::Context) -> bool {
        let shortcut = ctx.input(|i| {
            i.events.iter().find_map(|e| match e {
                egui::Event::Key {
                    key,
                    modifiers,
                    pressed: true,
                    repeat: false,
                    ..
                } => Some((*key, *modifiers)),
                _ => None,
            })
        });
        let Some((key, modifiers)) = shortcut else {
            return false;
        };
        match (key, modifiers.command, modifiers.alt, modifiers.shift) {
            (egui::Key::L, true, false, true) => self.slide_to_next(),
            (egui::Key::K, true, false, false) => self.scale_panel(),
            (egui::Key::A, false, true, false) => self.arp_panel(),
            (egui::Key::R, false, true, false) => self.timing_panel(),
            (egui::Key::H, false, true, false) => self.humanize_panel(),
            (egui::Key::C, false, true, false) => self.stamp_panel(),
            (egui::Key::Z, false, true, false) => self.focus_notes(),
            (egui::Key::G, false, true, false) => self.roll.guide.ghosts = !self.roll.guide.ghosts,
            _ => return false,
        }
        true
    }

    pub(super) fn slide_to_next(&mut self) {
        self.note_tools = false;
        let channel = &self.project.tracks[self.track];
        if channel.instrument.is_some() || !channel.sound.melodic() {
            self.status = "Choose a built-in pitched instrument such as 808 Sub.".into();
            return;
        }
        let part = &self.project.patterns[self.pattern];
        match harmony::slide_to_next(part, self.track, &self.roll.selected) {
            Ok(notes) => {
                self.roll.slides = true;
                if part.notes == notes {
                    self.status = "These notes already slide to the next pitch.".into();
                    return;
                }
                self.before();
                self.roll.originals.clear();
                self.project.patterns[self.pattern].notes = notes;
                self.status = "Slide to next pitch   /   Ctrl+Z to undo".into();
            }
            Err(reason) => self.status = reason.into(),
        }
    }

    pub(super) fn scale_panel(&mut self) {
        self.note_tools = false;
        self.picker = Some(Picker::music(Panel::Guide(self.roll.guide)));
    }

    pub(super) fn arp_panel(&mut self) {
        self.note_tools = false;
        self.picker = Some(Picker::music(Panel::Arpeggio(Arp::new(self.roll.snap))));
    }

    pub(super) fn stamp_panel(&mut self) {
        self.note_tools = false;
        self.picker = Some(Picker::music(Panel::Stamp(
            self.roll.stamp.unwrap_or_default(),
        )));
    }
}

impl Panel {
    pub(super) fn show(&mut self, app: &mut Studio, ctx: &egui::Context) -> bool {
        let mut close = false;
        let title = match self {
            Self::Conductor(_) => "Playlist tempo and time signature",
            Self::Sections(_) => "Playlist sections",
            Self::Rhythm(_) => "Rhythm fill",
            Self::Timing(_) => "Note timing and rolls",
            Self::Humanize(_) => "Humanize notes",
            Self::Guide(_) => "Scale and ghost notes",
            Self::Arpeggio(_) => "Arpeggiator",
            Self::Stamp(_) => "Chord stamp",
        };
        egui::Window::new(title)
            .resizable(false)
            .collapsible(false)
            .anchor(Align2::CENTER_CENTER, vec2(0., 0.))
            .show(ctx, |ui| {
                ui.set_width(508.);
                close = match self {
                    Self::Conductor(settings) => settings.show(ui, app),
                    Self::Sections(settings) => settings.show(ui, app),
                    Self::Rhythm(settings) => settings.show(ui, app),
                    Self::Timing(settings) => settings.show(ui, app),
                    Self::Humanize(settings) => settings.show(ui, app),
                    Self::Guide(scale) => Self::guide(ui, app, scale),
                    Self::Arpeggio(settings) => Self::arp(ui, app, settings),
                    Self::Stamp(settings) => Self::stamp(ui, app, settings),
                };
            });
        !close
    }

    fn stamp(ui: &mut egui::Ui, app: &mut Studio, settings: &mut Stamp) -> bool {
        let guide = app.roll.guide;
        ui.label("Choose a shape, then click a root on the Piano Roll.");
        for (row, group) in edit::CHORDS.chunks(4).enumerate() {
            ui.horizontal(|ui| {
                for (j, (name, _)) in group.iter().enumerate() {
                    let index = row * 4 + j;
                    if ui
                        .add_sized(
                            [118., 27.],
                            egui::SelectableLabel::new(settings.shape == index, *name),
                        )
                        .clicked()
                    {
                        settings.shape = index;
                    }
                }
            });
        }
        let scale_ok = SCALES[guide.mode].1.len() == 7;
        ui.add_enabled_ui(scale_ok, |ui| {
            ui.horizontal(|ui| {
                ui.selectable_value(&mut settings.shape, edit::CHORDS.len(), "Scale triad");
                ui.selectable_value(&mut settings.shape, edit::CHORDS.len() + 1, "Scale seventh");
                ui.colored_label(
                    GREEN,
                    format!("{} {}", PITCHES[guide.root as usize], SCALES[guide.mode].0),
                );
            });
        });
        if !scale_ok {
            ui.small("Use Ctrl+K to choose a seven-note scale for scale chords.");
        }
        ui.separator();
        settings.inversion = settings.inversion.min(settings.size() - 1);
        ui.horizontal(|ui| {
            ui.label("Inversion");
            for (i, label) in ["Root position", "First", "Second", "Third"]
                .iter()
                .enumerate()
                .take(settings.size())
            {
                ui.selectable_value(&mut settings.inversion, i, *label);
            }
        });
        let available = settings.shape < edit::CHORDS.len() || scale_ok;
        ui.label("Drag sideways for duration. Esc or right-click ends stamping.");
        ui.small("Fixed shapes use the exact intervals. Scale lock snaps the root only.");
        ui.separator();
        let mut close = false;
        ui.horizontal(|ui| {
            if ui
                .add_enabled(available, egui::Button::new("Use stamp   Enter"))
                .clicked()
                || available && ui.input(|i| i.key_pressed(egui::Key::Enter))
            {
                app.roll.stamp = Some(*settings);
                app.status = "Click or drag a root. Esc or right-click to finish stamping.".into();
                close = true;
            }
            if app.roll.stamp.is_some() && ui.button("Turn off").clicked() {
                app.roll.stamp = None;
                close = true;
            }
            close |= ui.button("Cancel   Esc").clicked();
        });
        close
    }

    fn guide(ui: &mut egui::Ui, app: &mut Studio, scale: &mut Scale) -> bool {
        ui.label("Root note");
        ui.horizontal(|ui| {
            for (i, key) in PITCHES.iter().enumerate() {
                ui.selectable_value(&mut scale.root, i as u8, *key);
            }
        });
        ui.separator();
        for first in (0..SCALES.len()).step_by(3) {
            ui.horizontal(|ui| {
                for (i, (name, _)) in SCALES.iter().enumerate().skip(first).take(3) {
                    if ui
                        .add_sized(
                            [161., 25.],
                            egui::SelectableLabel::new(i == scale.mode, *name),
                        )
                        .clicked()
                    {
                        scale.mode = i;
                    }
                }
            });
        }
        let tones = SCALES[scale.mode]
            .1
            .iter()
            .map(|k| PITCHES[((scale.root + *k) % 12) as usize])
            .collect::<Vec<_>>()
            .join("   ");
        ui.colored_label(
            GREEN,
            if scale.mode == 0 {
                "All keys".into()
            } else {
                tones
            },
        );
        ui.add_enabled_ui(scale.mode != 0, |ui| {
            ui.checkbox(
                &mut scale.lock,
                "Snap newly drawn notes to the nearest scale tone",
            );
        });
        ui.checkbox(
            &mut scale.ghosts,
            "Show other channels as ghost notes   Alt+G",
        );
        ui.small(
            "Alt-click a ghost note to switch to its channel. These guides are editor settings.",
        );
        ui.separator();
        let mut save = ui.input(|i| i.key_pressed(egui::Key::Enter));
        let mut fit = false;
        let mut cancel = false;
        ui.horizontal(|ui| {
            save |= ui.button("Apply guides   Enter").clicked();
            let target = if app.roll.selected.is_empty() {
                "Fit channel to scale"
            } else {
                "Fit selection to scale"
            };
            fit = ui
                .add_enabled(scale.mode != 0, egui::Button::new(target))
                .clicked();
            cancel = ui.button("Cancel   Esc").clicked();
        });
        if !cancel && (save || fit) {
            app.roll.guide = *scale;
            if fit {
                app.note_tool(edit::Tool::FitScale);
            }
        }
        cancel || save || fit
    }

    fn arp(ui: &mut egui::Ui, app: &mut Studio, arp: &mut Arp) -> bool {
        use Direction::*;
        let scope = if app.roll.selected.is_empty() {
            "All chords on this channel".into()
        } else {
            format!("{} selected notes", app.roll.selected.len())
        };
        ui.colored_label(
            ORANGE,
            format!(
                "{}    /    {scope}",
                short(&app.project.tracks[app.track].name, 22)
            ),
        );
        ui.horizontal(|ui| {
            ui.label("Direction");
            for (mode, label) in [
                (Up, "Up"),
                (Down, "Down"),
                (UpDown, "Up-down"),
                (DownUp, "Down-up"),
            ] {
                ui.selectable_value(&mut arp.direction, mode, label);
            }
        });
        ui.horizontal(|ui| {
            ui.label("Rate");
            for (step, label) in [(1, "1/16"), (2, "1/8"), (4, "1/4"), (8, "1/2")] {
                if ui.selectable_value(&mut arp.step, step, label).changed() {
                    arp.gate = step;
                }
            }
            ui.separator();
            ui.label("Octaves");
            for n in 1..=3 {
                ui.selectable_value(&mut arp.octaves, n, n.to_string());
            }
        });
        ui.horizontal(|ui| {
            ui.label("Gate in steps");
            for n in 1..=arp.step {
                ui.selectable_value(&mut arp.gate, n, n.to_string());
            }
        });
        let result = arp.plan(app);
        if let Ok(plan) = &result {
            let notes = &plan.notes[plan.first..];
            let start = notes[0].step;
            let end = notes.last().unwrap().step + notes.last().unwrap().len;
            let low = notes.iter().map(|n| n.key).min().unwrap();
            let high = notes.iter().map(|n| n.key).max().unwrap();
            let (r, _) =
                ui.allocate_exact_size(vec2(ui.available_width(), 118.), egui::Sense::hover());
            let p = ui.painter();
            p.rect_filled(r, 5., DARK);
            let area = r.shrink(8.);
            let dx = area.width() / f32::from(end - start);
            let dy = area.height() / f32::from(high - low + 1);
            for n in notes {
                let x = area.left() + f32::from(n.step - start) * dx;
                let y = area.top() + (f32::from(high - n.key) + 0.5) * dy;
                p.rect_filled(
                    Rect::from_center_size(
                        pos2(x + dx * f32::from(n.len) * 0.5, y),
                        vec2((dx * f32::from(n.len) - 2.).max(1.), dy.clamp(1., 8.)),
                    ),
                    1.,
                    GREEN,
                );
            }
            ui.label(format!(
                "{} notes    /    {} to {}    /    one undo step",
                notes.len(),
                keyname(low),
                keyname(high)
            ));
        } else if let Err(message) = &result {
            ui.colored_label(ORANGE, *message);
        }
        ui.small("Notes that start together cycle until the last release or next chord. Single notes stay unchanged.");
        ui.separator();
        let mut apply = ui.input(|i| i.key_pressed(egui::Key::Enter));
        let mut cancel = false;
        ui.horizontal(|ui| {
            apply |= ui
                .add_enabled(result.is_ok(), egui::Button::new("Apply arpeggio   Enter"))
                .clicked();
            cancel = ui.button("Cancel   Esc").clicked();
        });
        if !cancel && apply {
            if let Ok(plan) = result {
                app.apply_arp(plan);
                return true;
            }
        }
        cancel
    }
}
