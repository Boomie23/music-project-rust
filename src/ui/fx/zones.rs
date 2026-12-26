use super::*;

#[derive(Default)]
pub(super) struct Editor {
    selected: usize,
    playback: bool,
    wave: Wave,
    message: String,
}

#[derive(Default)]
pub(super) struct Change {
    pub changed: bool,
    pub restart: bool,
    pub preview: Option<(u8, u8)>,
}

impl Editor {
    fn import(&mut self, track: &mut Track, paths: &[PathBuf]) -> Result<(), String> {
        if paths.len() + track.zones.len() > MAX_ZONES {
            return Err(format!(
                "Only {} more WAVs fit on this channel.",
                MAX_ZONES - track.zones.len()
            ));
        }
        let mut next = track.clone();
        for path in paths {
            next.add_zone(load_wav(path)?)?;
        }
        track.zones = next.zones;
        self.selected = track.zones.len() - 1;
        self.message = format!(
            "Added {}. Edit its range or click the map to listen.",
            short(&track.zones[self.selected].name, 22)
        );
        Ok(())
    }

    pub(super) fn show(&mut self, ui: &mut egui::Ui, t: &mut Track) -> Change {
        let mut change = Change::default();
        self.selected = self.selected.min(t.zones.len().saturating_sub(1));
        if self.playback && !t.zones.is_empty() {
            let z = &mut t.zones[self.selected];
            ui.horizontal(|ui| {
                if ui.button("Back to map").clicked() {
                    self.playback = false;
                }
                ui.label(format!(
                    "{}    /    {} to {}",
                    short(&z.name, 24),
                    keyname(z.low),
                    keyname(z.high)
                ));
            });
            let before = z.sampler;
            let key = sampler_panel(
                ui,
                &z.sample,
                &mut z.sampler,
                &mut self.wave,
                Some((z.low, z.high)),
            );
            change.changed = before != z.sampler;
            change.preview = key.map(|k| (k, 100.clamp(z.soft, z.hard)));
            return change;
        }
        let mut paths = ui
            .input_mut(|i| std::mem::take(&mut i.raw.dropped_files))
            .into_iter()
            .filter_map(|f| f.path)
            .collect::<Vec<_>>();
        ui.horizontal(|ui| {
            if ui
                .add_enabled(t.zones.len() < MAX_ZONES, egui::Button::new("Add WAV"))
                .clicked()
            {
                if let Some(path) = choose_file("Wave", "wav", false, &mut self.message) {
                    paths.push(path);
                }
            }
            ui.label(format!(
                "Drop WAVs here    /    {}/{} zones    /    Base {}",
                t.zones.len(),
                MAX_ZONES,
                keyname(t.root())
            ));
        });
        if !paths.is_empty() {
            match self.import(t, &paths) {
                Ok(()) => change.changed = true,
                Err(e) => self.message = format!("Nothing added. {e}"),
            }
        }
        ui.label("Click a note to listen. Higher on the map plays harder. First match wins.");
        if let Some((key, velocity)) = map(ui, t, self.selected) {
            let label = if let Some(i) = t.zone_index(key, velocity) {
                self.selected = i;
                format!("{} · {}", i + 1, short(&t.zones[i].name, 28))
            } else if t.sampler.slices > 1 && key.wrapping_sub(t.root()) >= t.sampler.slices {
                "Outside base slices".into()
            } else {
                "Base sample".into()
            };
            self.message = format!("{}   /   velocity {velocity}   /   {label}", keyname(key));
            change.preview = Some((key, velocity));
        }
        ui.colored_label(DIM, short(&self.message, 68));
        if t.zones.is_empty() {
            ui.label("Each added WAV starts on its own key. Expand the range for pitched notes.");
            ui.label("Set a velocity range for softer or harder hits. Other notes use the base.");
            return change;
        }
        egui::ScrollArea::vertical()
            .id_salt("zone list")
            .max_height(80.)
            .show(ui, |ui| {
                for (i, z) in t.zones.iter().enumerate() {
                    ui.horizontal(|ui| {
                        ui.colored_label(color(i), format!("{:02}", i + 1));
                        if ui
                            .selectable_label(
                                i == self.selected,
                                format!(
                                    "{}     {} – {}     vel {} – {}",
                                    short(&z.name, 25),
                                    keyname(z.low),
                                    keyname(z.high),
                                    z.soft,
                                    z.hard
                                ),
                            )
                            .clicked()
                        {
                            self.selected = i;
                            self.message.clear();
                        }
                    });
                }
            });
        let i = self.selected;
        let z = &mut t.zones[i];
        let before = (z.low, z.high, z.soft, z.hard, z.sampler.root);
        ui.separator();
        ui.horizontal(|ui| {
            ui.colored_label(color(i), format!("{:02}  {}", i + 1, short(&z.name, 24)));
            if ui.button("Edit playback").clicked() {
                self.wave = Wave::default();
                self.playback = true;
            }
            if ui.button("Preview map").clicked() {
                change.preview = Some((
                    z.sampler.root.clamp(z.low, z.high),
                    100.clamp(z.soft, z.hard),
                ));
            }
        });
        ui.horizontal(|ui| {
            ui.label("Keys");
            ui.add(egui::DragValue::new(&mut z.low).range(12..=z.high));
            ui.label(keyname(z.low));
            ui.label("to");
            ui.add(egui::DragValue::new(&mut z.high).range(z.low..=107));
            ui.label(keyname(z.high));
            if ui.button("Root only").clicked() {
                z.low = z.sampler.root;
                z.high = z.low;
            }
            if ui.button("All keys").clicked() {
                z.low = 12;
                z.high = 107;
            }
        });
        ui.horizontal(|ui| {
            ui.add(egui::Slider::new(&mut z.sampler.root, 12..=107).text("Root"));
            ui.label(keyname(z.sampler.root));
        });
        ui.horizontal(|ui| {
            ui.label("Velocity");
            ui.add(egui::DragValue::new(&mut z.soft).range(1..=z.hard));
            ui.label("to");
            ui.add(egui::DragValue::new(&mut z.hard).range(z.soft..=127));
            for (label, a, b) in [("Soft", 1, 63), ("Hard", 64, 127), ("All", 1, 127)] {
                if ui.button(label).clicked() {
                    z.soft = a;
                    z.hard = b;
                }
            }
        });
        change.changed |= before != (z.low, z.high, z.soft, z.hard, z.sampler.root);
        let z = &t.zones[i];
        if t.zones[..i].iter().any(|other| {
            other.low <= z.high
                && other.high >= z.low
                && other.soft <= z.hard
                && other.hard >= z.soft
        }) {
            ui.colored_label(
                ORANGE,
                "An earlier zone takes priority where these ranges overlap.",
            );
        }
        ui.horizontal(|ui| {
            if ui
                .add_enabled(i > 0, egui::Button::new("Move up"))
                .clicked()
            {
                t.zones.swap(i, i - 1);
                self.selected -= 1;
                change.restart = true;
            }
            if ui
                .add_enabled(i + 1 < t.zones.len(), egui::Button::new("Move down"))
                .clicked()
            {
                t.zones.swap(i, i + 1);
                self.selected += 1;
                change.restart = true;
            }
            if ui.button("Remove zone").clicked() {
                t.zones.remove(i);
                self.selected = i.min(t.zones.len().saturating_sub(1));
                change.restart = true;
            }
        });
        if change.restart {
            self.message.clear();
            change.changed = true;
        }
        change
    }
}

fn map(ui: &mut egui::Ui, t: &Track, selected: usize) -> Option<(u8, u8)> {
    let (r, response) = ui.allocate_exact_size(vec2(464., 110.), egui::Sense::click());
    let p = ui.painter();
    let x = |key: u8| r.left() + r.width() * (key - 12) as f32 / 96.;
    let y = |v: u8| r.bottom() - 18. - (r.height() - 18.) * v as f32 / 127.;
    p.rect_filled(r, 3., DARK);
    for key in 12..108 {
        if matches!(key % 12, 1 | 3 | 6 | 8 | 10) {
            p.rect_filled(
                Rect::from_min_max(pos2(x(key), r.top()), pos2(x(key + 1), y(0))),
                0.,
                PANEL,
            );
        }
        if key % 12 == 0 {
            p.vline(x(key), r.y_range(), (1., EDGE));
            p.text(
                pos2(x(key) + 2., r.bottom() - 2.),
                Align2::LEFT_BOTTOM,
                keyname(key),
                FontId::monospace(11.),
                DIM,
            );
        }
    }
    for (i, z) in t.zones.iter().enumerate().rev() {
        let area = Rect::from_min_max(
            pos2(x(z.low), y(z.hard)),
            pos2(x(z.high + 1), y(z.soft - 1)),
        );
        p.rect_filled(
            area,
            0.,
            tint(PANEL, color(i), if i == selected { 0.95 } else { 0.58 }),
        );
        if area.width() > 21. && area.height() > 15. {
            p.text(
                area.center(),
                Align2::CENTER_CENTER,
                (i + 1).to_string(),
                FontId::monospace(12.),
                DARK,
            );
        }
    }
    let pos = response
        .hover_pos()
        .or_else(|| response.interact_pointer_pos())?;
    let key = 12 + (((pos.x - r.left()) / r.width() * 96.) as u8).min(95);
    let vel = 1 + (((y(0) - pos.y) / (y(0) - r.top()) * 127.) as u8).min(126);
    p.vline(x(key) + 2., r.y_range(), (1., FG));
    p.hline(r.x_range(), y(vel), (1., FG));
    response.clicked().then_some((key, vel))
}
