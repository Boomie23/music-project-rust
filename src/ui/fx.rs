use super::*;
mod chain;
mod zones;

#[derive(Clone, Copy, PartialEq)]
pub(crate) enum Page {
    Sound,
    Sampler,
    Zones,
    Effects,
    Chain,
    Level,
    Pan,
}

pub(crate) struct FxEditor {
    chain: chain::Panel,
    apply_error: Option<String>,
    length: u16,
    task: Option<mpsc::Receiver<Result<Sample, String>>>,
    message: String,
    pub draft: Project,
    page: Page,
    bar: usize,
    zones: zones::Editor,
    wave: Wave,
}

#[derive(Default)]
struct Wave {
    peaks: Vec<f32>,
    edge: u8,
    no_hits: bool,
}

impl Studio {
    #[cfg(windows)]
    pub(crate) fn review_chain(&mut self, index: usize, preset: ChainPreset) {
        self.open_fx(index, Page::Chain);
        self.fx.as_mut().unwrap().chain.review = Some(preset);
    }

    pub(crate) fn open_fx(&mut self, index: usize, page: Page) {
        self.select(index);
        self.fx = Some(FxEditor {
            chain: chain::Panel::default(),
            apply_error: None,
            length: 100,
            wave: Wave::default(),
            zones: zones::Editor::default(),
            task: None,
            message: String::new(),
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
        let Some(mut editor) = self.fx.take() else {
            return;
        };
        if apply {
            if let Err(e) = editor
                .draft
                .validate()
                .and_then(|_| editor.draft.check_sample_budget())
            {
                editor.apply_error = Some(e);
                self.fx = Some(editor);
                return;
            }
        }
        self.revision = true;
        let old = &self.project.tracks[self.track];
        let new = &editor.draft.tracks[self.track];
        let changed_sound = old.sound != new.sound
            || old.sample != new.sample
            || old.sampler != new.sampler
            || old.zones != new.zones;
        if apply && old != new {
            self.before();
            self.project = editor.draft;
            if changed_sound {
                self.select(self.track);
                self.seek(self.step);
            }
            self.status = "Mixer changes applied    /    Ctrl Z to undo".into();
        } else if changed_sound {
            self.seek(self.step);
        }
    }

    pub(super) fn fx_panel(&mut self, ui: &mut egui::Ui) {
        let index = self.track;
        let editor = self.fx.as_mut().unwrap();
        if let Some(rx) = &editor.task {
            match rx.try_recv() {
                Ok(Ok(sample)) => {
                    let t = &mut editor.draft.tracks[index];
                    if let Some(old) = &t.sample {
                        t.sampler.rescale(old.pcm.len(), sample.pcm.len());
                    }
                    t.sample = Some(Arc::new(sample));
                    editor.wave = Wave::default();
                    editor.message = "Stretch complete. Preview or apply to keep it.".into();
                    editor.length = 100;
                    editor.task = None;
                    self.revision = true;
                    self.transport.generation += 1;
                    self.transport.start = self.step;
                }
                Err(mpsc::TryRecvError::Empty) => {
                    ui.ctx().request_repaint_after(Duration::from_millis(40))
                }
                result => {
                    editor.message = if let Ok(Err(message)) = result {
                        message
                    } else {
                        "Stretch worker stopped".into()
                    };
                    editor.task = None;
                }
            }
        }
        ui.set_width(480.);
        ui.horizontal(|ui| {
            ui.colored_label(
                color(index),
                format!(
                    "FX {:02}   /   {}",
                    index + 1,
                    short(&editor.draft.tracks[index].name, 24)
                ),
            );
        });
        ui.horizontal(|ui| {
            ui.selectable_value(&mut editor.page, Page::Effects, "EQ & sends");
            ui.selectable_value(&mut editor.page, Page::Chain, "Chain");
            ui.selectable_value(&mut editor.page, Page::Sound, "Sound");
            if editor.draft.tracks[index].sample.is_some() {
                ui.selectable_value(&mut editor.page, Page::Sampler, "Sampler");
                ui.selectable_value(&mut editor.page, Page::Zones, "Zones");
            }
            ui.selectable_value(&mut editor.page, Page::Level, "Volume");
            ui.selectable_value(&mut editor.page, Page::Pan, "Pan");
        });
        ui.separator();
        #[cfg(windows)]
        if editor.page != Page::Chain {
            editor.chain.review = None;
        }
        let track = &mut editor.draft.tracks[index];
        if editor.page == Page::Zones {
            let change = editor.zones.show(ui, track);
            self.revision |= change.changed;
            if change.restart {
                self.transport.generation += 1;
                self.transport.start = self.step;
            }
            if let Some((key, velocity)) = change.preview {
                self.preview = Some(Audition::Mapped(index, key, velocity));
            }
        } else if editor.page == Page::Sampler {
            let before = track.sampler;
            if let Some(key) = sampler_panel(
                ui,
                track.sample.as_deref().unwrap(),
                &mut track.sampler,
                &mut editor.wave,
                None,
            ) {
                self.preview = Some(Audition::Base(index, key));
            }
            self.revision |= before != track.sampler;
        } else if editor.page == Page::Sound {
            let (changed, restart, preview) = sound_panel(ui, index, editor);
            self.revision |= changed;
            if restart {
                self.transport.generation += 1;
                self.transport.start = self.step;
            }
            if preview {
                self.preview = Some(Audition::Channel(index, editor.draft.tracks[index].root()));
            }
        } else if editor.page == Page::Effects {
            self.revision |= effects(ui, index, track, &self.project);
        } else {
            let playhead = (self.transport.mode == Mode::Song).then_some(self.step);
            if editor.page == Page::Chain {
                self.revision |= editor.chain.show(
                    ui,
                    &mut track.chain,
                    &mut editor.bar,
                    playhead,
                    #[cfg(windows)]
                    &mut self.chain_copy,
                );
            } else {
                let (lane, min, base) = if editor.page == Page::Level {
                    (&mut track.level_lane, 0, track.level as i16)
                } else {
                    (&mut track.pan_lane, -100, track.pan as i16)
                };
                self.revision |= automation(ui, lane, min, base, &mut editor.bar, playhead);
            }
        }
        ui.separator();
        if let Some(e) = &editor.apply_error {
            ui.colored_label(ORANGE, e);
        }
        let busy = editor.task.is_some();
        #[cfg(windows)]
        let busy = busy || editor.chain.review.is_some();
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
            if ui
                .add_enabled(!busy, egui::Button::new("Apply changes"))
                .clicked()
            {
                self.close_fx(true);
            }
        });
    }
}

fn effects(ui: &mut egui::Ui, index: usize, track: &mut Track, project: &Project) -> bool {
    let tracks = &project.tracks;
    let old = (track.insert, track.echo, track.output);
    ui.horizontal(|ui| {
        ui.label("Output");
        let label = |i: usize| format!("To {:02}   {}", i + 1, short(&tracks[i].name, 22));
        egui::ComboBox::from_id_salt("mixer-output")
            .width(260.)
            .selected_text(track.output.map_or("Master".into(), label))
            .show_ui(ui, |ui| {
                ui.selectable_value(&mut track.output, None, "Master");
                for i in 0..tracks.len() {
                    if project.can_route(index, i) {
                        ui.selectable_value(&mut track.output, Some(i), label(i));
                    }
                }
            });
    });
    ui.label("Route several channels to one output for group processing.");
    ui.separator();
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
    ui.colored_label(ORANGE, "04    POST-FADER SENDS");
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
    old != (*fx, track.echo, track.output)
}

pub(crate) fn automation(
    ui: &mut egui::Ui,
    lane: &mut Lane,
    min: i16,
    base: i16,
    bar: &mut usize,
    playhead: Option<usize>,
) -> bool {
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

fn sound_panel(ui: &mut egui::Ui, index: usize, editor: &mut FxEditor) -> (bool, bool, bool) {
    let mut changed = false;
    let mut preview = false;
    let mut restart = false;
    let busy = editor.task.is_some();
    ui.horizontal(|ui| {
        if ui
            .add_enabled(!busy, egui::Button::new("Open preset"))
            .clicked()
        {
            if let Some(path) = choose_file("Sound", "sound", false, &mut editor.message) {
                match editor.draft.load_preset(index, &path) {
                    Ok(()) => {
                        changed = true;
                        restart = true;
                        editor.length = 100;
                        editor.wave = Wave::default();
                        editor.zones = zones::Editor::default();
                        editor.message = "Preset loaded. Apply to keep the sound.".into();
                    }
                    Err(e) => editor.message = e,
                }
            }
        }
        let track = &editor.draft.tracks[index];
        if ui
            .add_enabled(!busy, egui::Button::new("Save preset"))
            .clicked()
        {
            if let Some(path) = choose_save("Sound", "sound", &mut editor.message) {
                editor.message = match track.save_preset(&path) {
                    Ok(()) => "Saved a portable sound preset.".into(),
                    Err(e) => e,
                };
            }
        }
        preview = ui.button("Audition").clicked();
    });
    let t = &mut editor.draft.tracks[index];
    ui.label(format!(
        "{}    /    Settings apply to new notes",
        t.sound.name()
    ));
    let before = (t.envelope, t.decay, t.tune, t.cutoff);
    ui.add(egui::Slider::new(&mut t.tune, -24..=24).text("Pitch in semitones"));
    ui.add(egui::Slider::new(&mut t.cutoff, 0..=100).text("Low-pass cutoff"));
    ui.add(egui::Slider::new(&mut t.decay, 0..=100).text("Voice decay"));
    ui.separator();
    let env = &mut t.envelope;
    ui.checkbox(&mut env.enabled, "Volume envelope");
    ui.add_enabled_ui(env.enabled, |ui| {
        ui.add(
            egui::Slider::new(&mut env.attack, 0..=4000)
                .text("Attack")
                .suffix(" ms"),
        );
        ui.add(
            egui::Slider::new(&mut env.decay, 0..=4000)
                .text("Decay")
                .suffix(" ms"),
        );
        ui.add(
            egui::Slider::new(&mut env.sustain, 0..=100)
                .text("Sustain")
                .suffix("%"),
        );
        ui.add(
            egui::Slider::new(&mut env.release, 1..=6000)
                .text("Release")
                .suffix(" ms"),
        );
    });
    changed |= before != (t.envelope, t.decay, t.tune, t.cutoff);
    if let Some(sample) = &t.sample {
        ui.separator();
        let seconds = sample.pcm.len() as f32 / sample.rate as f32;
        ui.label(format!(
            "{}    /    {} Hz    /    {seconds:.3} s",
            if sample.right.is_empty() {
                "Mono"
            } else {
                "Stereo"
            },
            sample.rate
        ));
        ui.add_enabled(
            !busy,
            egui::Slider::new(&mut editor.length, 50..=200)
                .suffix("%")
                .text("New length"),
        );
        ui.horizontal(|ui| {
            if ui
                .add_enabled(
                    !busy && editor.length != 100,
                    egui::Button::new("Stretch sample"),
                )
                .clicked()
            {
                let (sender, receiver) = mpsc::channel();
                let source = Arc::clone(sample);
                let length = editor.length;
                std::thread::spawn(move || {
                    let _ = sender.send(engine::stretch(&source, length));
                });
                editor.task = Some(receiver);
                editor.message = "Stretching sample…".into();
            }
            ui.label(format!(
                "{:.3} s at the original pitch",
                seconds * editor.length as f32 * 0.01
            ));
        });
    }
    if !editor.message.is_empty() {
        ui.label(short(&editor.message, 65));
    }
    (changed, restart, preview)
}

fn sampler_panel(
    ui: &mut egui::Ui,
    sample: &Sample,
    s: &mut Sampler,
    wave: &mut Wave,
    zone: Option<(u8, u8)>,
) -> Option<u8> {
    let Wave {
        peaks,
        edge,
        no_hits,
    } = wave;
    let n = sample.pcm.len();
    let mut end = s.stop(n) as u32;
    let original = (s.start, end, s.slices);
    if peaks.is_empty() {
        for k in 0..440 {
            let a = k * n / 440;
            let b = ((k + 1) * n / 440).max(a + 1);
            let peak = sample.pcm[a..b]
                .iter()
                .chain(sample.right.get(a..b).unwrap_or_default())
                .map(|x| x.unsigned_abs())
                .max()
                .unwrap_or_default();
            peaks.push(peak as f32 / 32768.);
        }
    }
    ui.label(if zone.is_some() {
        "Drag the orange edges to trim this zone."
    } else {
        "Drag orange edges to trim or white lines to move slice boundaries."
    });
    let (r, response) =
        ui.allocate_exact_size(egui::vec2(440., 96.), egui::Sense::click_and_drag());
    if let Some(pos) = response.interact_pointer_pos() {
        let frame = (((pos.x - r.left()) / r.width()).clamp(0., 1.) * n as f32).round() as u32;
        if response.drag_started() || response.clicked() {
            let origin = ui.input(|i| i.pointer.press_origin()).unwrap_or(pos);
            let at = ((origin.x - r.left()) / r.width() * n as f32) as usize;
            *edge = (0..=s.slices)
                .min_by_key(|&i| s.slice_boundary(n, i).abs_diff(at))
                .unwrap_or(0);
        }
        if response.dragged() || response.clicked() {
            if *edge == 0 {
                s.start = frame.min(end - 1)
            } else {
                if *edge >= s.slices {
                    end = frame.clamp(s.start + 1, n as u32)
                } else {
                    s.move_cut(n, *edge, frame)
                }
            }
        }
    }
    let painter = ui.painter();
    painter.rect_filled(r, 3., egui::Color32::from_gray(23));
    let x = |i: u32| r.left() + r.width() * i as f32 / n as f32;
    let (a, b) = (x(s.start), x(end));
    for (k, v) in peaks.iter().enumerate() {
        let px = r.left() + k as f32 + 0.5;
        let h = (v * 46.).max(0.5);
        painter.line_segment(
            [
                egui::pos2(px, r.center().y - h),
                egui::pos2(px, r.center().y + h),
            ],
            (1., if (a..b).contains(&px) { ORANGE } else { DIM }),
        );
    }
    for px in [a, b] {
        painter.vline(px, r.y_range(), (2., ORANGE));
    }
    ui.add(egui::Slider::new(&mut s.start, 0..=end - 1).text("Start frame"));
    ui.add(egui::Slider::new(&mut end, s.start + 1..=n as u32).text("End frame (exclusive)"));
    ui.horizontal(|ui| {
        if ui.button("Full sample").clicked() {
            s.start = 0;
            end = n as u32;
        }
        ui.label(format!(
            "{:.3} s at root",
            (end - s.start) as f64 / sample.rate as f64
        ));
        ui.checkbox(&mut s.reverse, "Reverse");
    });
    s.end = (end != n as u32).then_some(end);
    ui.horizontal(|ui| {
        ui.add(egui::Slider::new(&mut s.root, 12..=107).text("Root"));
        ui.label(keyname(s.root));
    });
    ui.horizontal(|ui| {
        for (mode, label) in [
            (Playback::OneShot, "One shot"),
            (Playback::Gate, "Gate"),
            (Playback::Loop, "Loop"),
            (Playback::PingPong, "Ping-pong"),
        ] {
            ui.selectable_value(&mut s.mode, mode, label);
        }
    });
    ui.label(match s.mode {
        Playback::OneShot => "Play through the region unless decay or the envelope ends it.",
        Playback::Gate => "Stop on key release or at the end of the region.",
        Playback::Loop => "Repeat the region while the note is held.",
        Playback::PingPong => "Alternate direction while the note is held.",
    });
    if let Some((low, high)) = zone {
        let key = s.root.clamp(low, high);
        return ui
            .button(format!("Preview map at {}", keyname(key)))
            .clicked()
            .then_some(key);
    }
    let limit = s.slice_limit(n);
    s.slices = s.slices.min(limit);
    ui.horizontal(|ui| {
        ui.add(egui::Slider::new(&mut s.slices, 1..=limit).text("Slices"));
        if s.slices == 1 {
            ui.label("Pitched playback");
        } else {
            ui.label(format!(
                "{} to {}",
                keyname(s.root),
                keyname(s.root + s.slices - 1)
            ));
        }
    });
    if original != (s.start, end, s.slices) {
        s.cuts = None;
        *no_hits = false;
    }
    ui.horizontal(|ui| {
        if ui
            .add_enabled(limit > 1, egui::Button::new("Detect hits"))
            .clicked()
        {
            *no_hits = !engine::detect_hits(sample, s);
        }
        if ui
            .add_enabled(s.cuts.is_some(), egui::Button::new("Space evenly"))
            .clicked()
        {
            s.cuts = None;
            *no_hits = false;
        }
        if *no_hits {
            ui.label("No separate hits found.");
        } else if s.cuts.is_some() {
            ui.label("Changing trim or count resets cuts.");
        }
    });
    if s.slices == 1 {
        return ui.button("Preview at root").clicked().then_some(s.root);
    }
    for i in 1..s.slices {
        ui.painter().vline(
            x(s.slice_boundary(n, i) as u32),
            r.y_range(),
            (1., egui::Color32::WHITE),
        );
    }
    let mut preview = None;
    for row in (0..s.slices).step_by(8) {
        ui.horizontal(|ui| {
            for i in row..(row + 8).min(s.slices) {
                let key = s.root + i;
                if ui
                    .add_sized([45., 22.], egui::Button::new(keyname(key)))
                    .clicked()
                {
                    preview = Some(key);
                }
            }
        });
    }
    preview
}
