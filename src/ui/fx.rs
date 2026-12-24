use super::*;

#[derive(Clone, Copy, PartialEq)]
pub(crate) enum Page {
    Effects,
    Level,
    Pan,
}

pub(crate) struct FxEditor {
    pub draft: Project,
    page: Page,
    bar: usize,
}

impl Studio {
    pub(crate) fn open_fx(&mut self, index: usize, page: Page) {
        self.select(index);
        self.fx = Some(FxEditor {
            draft: self.project.clone(),
            page,
            bar: if self.transport.mode == Mode::Song {
                (self.step / STEPS as usize).min(BARS - 1)
            } else {
                self.first_bar.min(BARS - 1)
            },
        });
    }

    pub(crate) fn close_fx(&mut self, apply: bool) {
        let Some(editor) = self.fx.take() else {
            return;
        };
        self.revision = true;
        if apply && self.project.tracks[self.track] != editor.draft.tracks[self.track] {
            self.before();
            self.project = editor.draft;
            self.status = "Mixer changes applied    /    Ctrl Z to undo".into();
        }
    }

    pub(super) fn fx_panel(&mut self, ui: &mut egui::Ui) {
        let index = self.track;
        let editor = self.fx.as_mut().unwrap();
        ui.set_width(480.);
        ui.horizontal(|ui| {
            ui.colored_label(
                color(index),
                format!(
                    "FX {:02}   /   {}",
                    index + 1,
                    short(&self.project.tracks[index].name, 24)
                ),
            );
        });
        ui.horizontal(|ui| {
            ui.selectable_value(&mut editor.page, Page::Effects, "Inserts & sends");
            ui.selectable_value(&mut editor.page, Page::Level, "Volume lane");
            ui.selectable_value(&mut editor.page, Page::Pan, "Pan lane");
        });
        ui.separator();
        let track = &mut editor.draft.tracks[index];
        if editor.page == Page::Effects {
            self.revision |= effects(ui, index, track, &self.project.tracks);
        } else {
            let playhead = (self.transport.mode == Mode::Song).then_some(self.step);
            self.revision |= automation(ui, track, editor.page, &mut editor.bar, playhead);
        }
        ui.separator();
        ui.horizontal(|ui| {
            if ui
                .button(if self.transport.running {
                    "Pause"
                } else {
                    "Play"
                })
                .clicked()
            {
                self.play();
            }
            if ui
                .selectable_label(self.transport.mode == Mode::Song, "SONG")
                .clicked()
            {
                self.transport.mode = Mode::Song;
                self.seek(0);
            }
            if ui
                .selectable_label(self.transport.mode != Mode::Song, "PAT")
                .clicked()
            {
                self.transport.mode = Mode::Pattern(self.pattern);
                self.seek(0);
            }
            ui.add_space(55.);
            if ui.button("Cancel   Esc").clicked() {
                self.close_fx(false);
            }
            if ui.button("Apply changes").clicked() {
                self.close_fx(true);
            }
        });
    }
}

fn effects(ui: &mut egui::Ui, index: usize, track: &mut Track, tracks: &[Track]) -> bool {
    let old = (track.insert, track.echo);
    let fx = &mut track.insert;
    ui.horizontal(|ui| {
        ui.colored_label(ORANGE, "01    THREE-BAND EQ");
        if ui.small_button("Flat").clicked() {
            fx.eq = [0; 3];
        }
    });
    for (band, name) in fx
        .eq
        .iter_mut()
        .zip(["Low   /   200 Hz", "Mid", "High   /   3.4 kHz"])
    {
        ui.add(egui::Slider::new(band, -12..=12).text(name).suffix(" dB"));
    }
    ui.separator();
    ui.colored_label(ORANGE, "02    COMPRESSOR");
    ui.horizontal(|ui| {
        ui.label("Sidechain from");
        let label = |i: usize| format!("{:02}   {}", i + 1, short(&tracks[i].name, 24));
        egui::ComboBox::from_id_salt("compressor-key")
            .width(260.)
            .selected_text(fx.sidechain.map_or("This channel".into(), label))
            .show_ui(ui, |ui| {
                ui.selectable_value(&mut fx.sidechain, None, "This channel");
                for i in 0..tracks.len() {
                    if i != index {
                        ui.selectable_value(&mut fx.sidechain, Some(i), label(i));
                    }
                }
            });
    });
    ui.add(
        egui::Slider::new(&mut fx.ratio, 1..=20)
            .suffix(":1")
            .text("Ratio    /    1:1 bypasses"),
    );
    ui.add(
        egui::Slider::new(&mut fx.threshold, -60..=0)
            .suffix(" dB")
            .text("Threshold"),
    );
    ui.add(
        egui::Slider::new(&mut fx.attack, 1..=100)
            .suffix(" ms")
            .text("Attack"),
    );
    ui.add(
        egui::Slider::new(&mut fx.release, 10..=1000)
            .suffix(" ms")
            .text("Release"),
    );
    ui.add(
        egui::Slider::new(&mut fx.wet, 0..=100)
            .suffix("%")
            .text("Wet mix"),
    );
    ui.separator();
    ui.colored_label(ORANGE, "03    POST-FADER SENDS");
    ui.add(
        egui::Slider::new(&mut track.echo, 0..=100)
            .suffix("%")
            .text("Echo"),
    );
    for (send, name) in fx.sends.iter_mut().zip(["Room", "Hall"]) {
        ui.add(egui::Slider::new(send, 0..=100).suffix("%").text(name));
    }
    if ui.button("Reset insert and sends").clicked() {
        *fx = Insert::default();
        track.echo = 0;
    }
    old != (*fx, track.echo)
}

fn automation(
    ui: &mut egui::Ui,
    track: &mut Track,
    page: Page,
    bar: &mut usize,
    playhead: Option<usize>,
) -> bool {
    let (lane, min, base) = match page {
        Page::Level => (&mut track.level_lane, 0, track.level as i16),
        _ => (&mut track.pan_lane, -100, track.pan as i16),
    };
    let mut changed = false;
    ui.horizontal(|ui| {
        let mut number = *bar + 1;
        if ui.small_button("<").clicked() {
            number = number.saturating_sub(1).max(1);
        }
        ui.add(egui::Slider::new(&mut number, 1..=BARS).text("Bar"));
        if ui.small_button(">").clicked() {
            number = (number + 1).min(BARS);
        }
        *bar = number - 1;
        if ui.button("Clear lane").clicked() && !lane.0.is_empty() {
            lane.0.clear();
            changed = true;
        }
    });
    ui.label("SONG only   /   Click or drag to draw   /   Right-click to erase");
    let (area, response) = ui.allocate_exact_size(vec2(480., 192.), egui::Sense::click_and_drag());
    let grid = area.shrink2(vec2(0., 8.));
    let start = *bar * STEPS as usize;
    let dx = grid.width() / STEPS as f32;
    let x = |i: usize| grid.left() + dx * (i as f32 + 0.5);
    let y = |v: f32| grid.bottom() - grid.height() * (v - min as f32) / (100 - min) as f32;
    let painter = ui.painter_at(area);
    painter.rect_filled(area, 4., DARK);
    let mut hint = format!("{} points    /    Starting value {}%", lane.0.len(), base);
    if let Some(pos) = response.interact_pointer_pos().or(response.hover_pos()) {
        let i = (((pos.x - grid.left()) / dx).max(0.) as usize).min(STEPS as usize - 1);
        let v = (min as f32 + (grid.bottom() - pos.y) / grid.height() * (100 - min) as f32)
            .round()
            .clamp(min as f32, 100.) as i16;
        hint = format!("Bar {}    /    Step {}    /    {}%", *bar + 1, i + 1, v);
        if response.secondary_clicked() || response.dragged_by(egui::PointerButton::Secondary) {
            lane.edit(start + i, None);
            changed = true;
        } else if response.clicked() || response.dragged_by(egui::PointerButton::Primary) {
            lane.edit(start + i, Some(v));
            changed = true;
        }
    }
    painter.line_segment(
        [pos2(grid.left(), y(0.)), pos2(grid.right(), y(0.))],
        Stroke::new(1.0_f32, DIM),
    );
    let mut previous = pos2(x(0) - dx, y(lane.at(start.saturating_sub(1), base)));
    for i in 0..=STEPS as usize {
        let s = start + i;
        let a = x(i) - dx * 0.5;
        painter.line_segment(
            [pos2(a, grid.top()), pos2(a, grid.bottom())],
            Stroke::new(1.0_f32, if i % 4 == 0 { DIM } else { EDGE }),
        );
        if playhead == Some(s) {
            painter.rect_filled(
                rect(a, grid.top(), dx, grid.height()),
                0.,
                GREEN.gamma_multiply(0.20),
            );
        }
        let pos = pos2(x(i), y(lane.at(s, base)));
        painter.line_segment([previous, pos], Stroke::new(2.0_f32, ORANGE));
        if lane.0.binary_search_by_key(&s, |p| p.step).is_ok() {
            painter.circle_filled(pos, 4., FG);
        }
        previous = pos;
    }
    ui.monospace(hint);
    changed
}
