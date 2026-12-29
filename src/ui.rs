mod audio;
mod guide;
pub(super) use guide::Guide;
mod fx;
pub(super) use fx::automation;
pub(super) use fx::FxEditor;
use fx::Page;
#[cfg(windows)]
mod graph;
#[cfg(windows)]
mod music_tools;
#[cfg(windows)]
mod patterns;
mod piano;
#[cfg(windows)]
mod resample;
#[cfg(windows)]
pub(super) use graph::RackGraph;
#[cfg(windows)]
pub(crate) use resample::Resampling;
mod picker;
pub(super) use picker::Picker;
#[cfg(windows)]
mod samples;
#[cfg(windows)]
pub(super) use samples::SampleBrowser;
#[cfg(windows)]
mod projects;
#[cfg(windows)]
pub(super) use projects::ProjectHistory;
mod takes;
pub(super) use audio::AudioPanel;
mod audio_clips;
mod automation;
#[cfg(windows)]
pub(crate) use automation::AutomationCopy;
pub(crate) use automation::AutomationTarget;
#[cfg(windows)]
mod group;
mod playlist;
#[cfg(windows)]
pub(super) use audio_clips::ClipProcess;
pub(super) use audio_clips::ClipWaves;
#[cfg(windows)]
pub(super) use group::ClipEditor;
mod plugins;
pub(crate) const MASTER_COLOR: Col = ORANGE;
pub(crate) fn abbreviate(name: &str, n: usize) -> String {
    short(name, n)
}
use super::*;
use egui::{
    pos2, vec2, Align2, Color32 as Col, CursorIcon, FontId, Painter, Pos2, Rect, Shape, Stroke,
};
pub(super) use plugins::Plugins;
use std::f32::consts::PI;

const fn hex(v: u32) -> Col {
    Col::from_rgb((v >> 16) as u8, (v >> 8) as u8, v as u8)
}
const BG: Col = hex(0x12161d);
const PANEL: Col = hex(0x1b2029);
const RAISED: Col = hex(0x2a313e);
const EDGE: Col = hex(0x333b47);
const FG: Col = hex(0xebeff6);
const DIM: Col = hex(0xa6b1c2);
const ORANGE: Col = hex(0xffaa67);
const GREEN: Col = hex(0x86db9e);
const DARK: Col = hex(0x10141b);
const COLORS: [Col; PATTERN_COLORS] = [
    hex(0xff9568),
    hex(0xffc662),
    hex(0xf58c9e),
    hex(0xafdf83),
    hex(0x65d6bc),
    hex(0x64bef5),
    hex(0xb09bfc),
    hex(0xf59acb),
];
const SIDEBAR: f32 = 204.;
const LEFT: f32 = SIDEBAR + 20.;
const HEADER: f32 = 73.;
const NAV: f32 = 130.;
fn color(i: usize) -> Col {
    COLORS[i % COLORS.len()]
}
fn pattern_color(p: &Project, id: usize) -> Col {
    if cfg!(windows) {
        if let Some(c) = p.patterns[id].color {
            return color(c as usize);
        }
    }
    color(id)
}
fn tint(bg: Col, c: Col, f: f32) -> Col {
    let v = |a: u8, b: u8| (a as f32 * (1. - f) + b as f32 * f) as u8;
    Col::from_rgb(v(bg.r(), c.r()), v(bg.g(), c.g()), v(bg.b(), c.b()))
}
fn rect(x: f32, y: f32, w: f32, h: f32) -> Rect {
    Rect::from_min_size(pos2(x, y), vec2(w, h))
}
fn short(s: &str, n: usize) -> String {
    if s.chars().count() > n {
        format!(
            "{}…",
            s.chars().take(n.saturating_sub(1)).collect::<String>()
        )
    } else {
        s.into()
    }
}
fn keyname(key: u8) -> String {
    format!(
        "{}{}",
        ["C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B"][(key % 12) as usize],
        key as i32 / 12 - 1
    )
}
fn logo(x: f32, y: f32, i: usize) -> (f32, f32, f32) {
    (x + 6. + i as f32 * 6., y + 16., [4., 9., 13., 8., 4.][i])
}
pub fn icon() -> egui::IconData {
    let mut rgba = vec![];
    for y in 0..64 {
        for x in 0..64 {
            let lit = (0..5).any(|i| {
                let (l, m, h) = logo(-2., 0., i);
                (x as f32 / 2. - l).abs() < 2. && (y as f32 / 2. - m).abs() <= h
            });
            rgba.extend_from_slice(&if lit { ORANGE } else { PANEL }.to_array())
        }
    }
    egui::IconData {
        rgba,
        width: 64,
        height: 64,
    }
}
struct Surface {
    p: Painter,
    w: f32,
    h: f32,
    mouse: Pos2,
    pressed: bool,
    right: bool,
    down: bool,
    erase: bool,
    clicked: bool,
    double: bool,
    wheel: f32,
    blocked: bool,
}
impl Surface {
    fn new(ui: &egui::Ui, blocked: bool) -> Self {
        let size = ui.max_rect().size();
        ui.input(|i| {
            let a = &i.pointer;
            Self {
                p: ui.painter().clone(),
                w: size.x,
                h: size.y,
                mouse: a.interact_pos().or(a.hover_pos()).unwrap_or(pos2(-1., -1.)),
                pressed: a.primary_pressed(),
                right: a.secondary_pressed(),
                down: a.primary_down(),
                erase: a.secondary_down(),
                clicked: a.primary_clicked(),
                double: a.button_double_clicked(egui::PointerButton::Primary),
                wheel: i.raw_scroll_delta.y,
                blocked,
            }
        })
    }
    fn over(&self, r: Rect) -> bool {
        !self.blocked && r.contains(self.mouse)
    }
    fn fill(&self, r: Rect, c: Col, radius: f32) {
        self.p.rect_filled(r, radius, c);
    }
    fn edge(&self, r: Rect, c: Col) {
        self.p
            .rect_stroke(r, 5., Stroke::new(1.0_f32, c), egui::StrokeKind::Inside);
    }
    fn line(&self, x: f32, y: f32, end: f32, to: f32, c: Col, width: f32) {
        self.p
            .line_segment([pos2(x, y), pos2(end, to)], Stroke::new(width, c));
    }
    fn text(&self, x: f32, y: f32, s: &str, size: f32, c: Col) {
        self.p.text(
            pos2(x, y),
            Align2::LEFT_CENTER,
            s,
            FontId::proportional(size),
            c,
        );
    }
    fn center(&self, r: Rect, s: &str, size: f32, c: Col) {
        self.p.text(
            r.center(),
            Align2::CENTER_CENTER,
            s,
            FontId::proportional(size),
            c,
        );
    }
    fn mono(&self, r: Rect, s: &str, size: f32, c: Col) {
        self.p.text(
            r.center(),
            Align2::CENTER_CENTER,
            s,
            FontId::monospace(size),
            c,
        );
    }
    fn hover(&self, r: Rect) -> bool {
        let hover = self.over(r);
        if hover {
            self.p.ctx().set_cursor_icon(CursorIcon::PointingHand)
        }
        hover
    }
    fn button(&self, r: Rect, name: &str, bg: Col, ink: Col) -> bool {
        let hover = self.hover(r);
        self.fill(r, if hover { tint(bg, FG, 0.10) } else { bg }, 5.);
        self.center(r, name, 14., ink);
        hover && self.clicked
    }
    fn small(&self, r: Rect, name: &str, active: bool) -> bool {
        self.button(
            r,
            name,
            if active { ORANGE } else { RAISED },
            if active { DARK } else { FG },
        )
    }
    fn wave(&self, r: Rect, data: &[f32], c: Col) {
        let width = r.width() as usize;
        for x in (0..width).step_by(2) {
            let a = data[x * data.len() / width];
            let y = (a * r.height() * 0.49).clamp(0.7, r.height() * 0.5);
            self.line(
                r.left() + x as f32,
                r.center().y - y,
                r.left() + x as f32,
                r.center().y + y,
                c,
                1.3,
            );
        }
    }
    fn light(&self, x: f32, y: f32, on: bool, solo: bool) {
        let c = if !on {
            hex(0x515e6e)
        } else if solo {
            ORANGE
        } else {
            GREEN
        };
        self.p.circle_filled(pos2(x, y), 8., tint(DARK, c, 0.12));
        self.p.circle_filled(pos2(x, y), 4.4, c);
    }
    fn dial(&self, point: Pos2, r: f32, f: f32, c: Col) {
        let arc = |len: f32, col: Col| {
            let pts = (0..=36)
                .map(|i| {
                    let a = PI * (0.75 + 1.5 * len * i as f32 / 36.);
                    point + vec2(a.cos(), a.sin()) * r
                })
                .collect();
            self.p
                .add(Shape::line(pts, Stroke::new((r * 0.15).max(1.6), col)));
        };
        arc(1., hex(0x445063));
        if f > 0. {
            arc(f, c)
        }
        self.p.circle_filled(point, r * 0.79, hex(0x343e4c));
        let a = PI * (0.75 + 1.5 * f);
        let v = vec2(a.cos(), a.sin()) * r;
        self.p.line_segment(
            [point + v * 0.33, point + v * 0.71],
            Stroke::new(2.0_f32, FG),
        );
    }
}
impl Studio {
    fn placing_sample(&self) -> bool {
        #[cfg(windows)]
        {
            self.samples.placing()
        }
        #[cfg(not(windows))]
        {
            false
        }
    }

    pub(super) fn paint(&mut self, ctx: &egui::Context) {
        egui::CentralPanel::default()
            .frame(egui::Frame::NONE.fill(BG))
            .show(ctx, |ui| {
                let mut s = Surface::new(
                    ui,
                    self.confirm.is_some()
                        || self.history_open()
                        || self.is_resampling()
                        || self.help
                        || self.live.dialog
                        || self.audio.open
                        || self.picker.is_some()
                        || self.fx.is_some()
                        || self.clip_edit.is_some()
                        || self.note_tools
                        || self.plugins.open
                        || self.flp.is_some()
                        || self.recorder.open
                        || self.rename.is_some()
                        || !self.recoverable.is_empty(),
                );
                let modal = s.blocked;
                let recording = self.live.recording();
                s.blocked |= recording;
                let w = s.w;
                let bottom = s.h - 30.;
                self.header(&s);
                self.library(&s, bottom);
                self.nav(&s);
                match self.view {
                    View::Rack => {
                        self.rack(&s, bottom - 164.);
                        self.inspector(&s, bottom - 164.)
                    }
                    View::Mixer => {
                        self.mixer(&s, bottom - 164.);
                        self.inspector(&s, bottom - 164.)
                    }
                    View::Piano => self.piano(&s, bottom),
                    View::Playlist => self.playlist(&s, bottom),
                }
                s.fill(rect(0., bottom, w, 30.), DARK, 0.);
                let info = match &self.device {
                    Some(d) if d.io.source.is_some() => "Input active    /    F10".into(),
                    Some(d) => format!("Audio  F10   /   {:.1} kHz", d.rate as f32 / 1000.),
                    None => "Audio offline    F10".into(),
                };
                if s.button(
                    rect(8., bottom + 3., SIDEBAR - 12., 24.),
                    &info,
                    RAISED,
                    if self.device.is_some() { GREEN } else { ORANGE },
                ) {
                    self.audio.show();
                }
                s.blocked = modal;
                let status = if recording {
                    format!(
                        "REC    Pattern {}   /   {}   /   Snap 1/{}   /   Space to keep",
                        self.pattern + 1,
                        short(&self.project.tracks[self.track].name, 20),
                        16 / self.roll.snap
                    )
                } else {
                    short(&self.status, ((w - LEFT - 306.) / 7.6) as usize)
                };
                s.text(
                    LEFT,
                    bottom + 15.,
                    &status,
                    13.,
                    if recording { ORANGE } else { DIM },
                );
                if !recording
                    && s.button(
                        rect(w - 294., bottom + 3., 102., 24.),
                        "Audio take",
                        RAISED,
                        FG,
                    )
                {
                    self.show_recorder();
                }
                if !recording
                    && s.small(
                        rect(w - 186., bottom + 3., 80., 24.),
                        if self.live.connected.is_some() {
                            "MIDI on"
                        } else {
                            "MIDI"
                        },
                        self.live.connected.is_some(),
                    )
                {
                    self.live.scan();
                }
                if s.button(
                    rect(w - 100., bottom + 3., 90., 24.),
                    if recording { "Stop" } else { "Record  R" },
                    if recording { COLORS[2] } else { RAISED },
                    if recording { DARK } else { COLORS[2] },
                ) {
                    self.record();
                }
                if let Some(Drag::Sound(i)) = self.drag {
                    if s.down && s.mouse.x > SIDEBAR {
                        s.p.ctx().set_cursor_icon(CursorIcon::Grabbing);
                        let card =
                            rect((s.mouse.x + 12.).min(w - 125.), s.mouse.y + 10., 120., 26.);
                        s.fill(card, ORANGE, 4.);
                        s.center(card, BANK[i].name(), 13., DARK);
                    } else if !s.down && !s.blocked {
                        if let Some(target) = self.drop_target {
                            self.replace_track(target, Track::new(BANK[i]));
                        }
                    }
                }
                if !s.down && !s.erase {
                    self.drag = None
                }
                if s.blocked && !self.placing_sample() {
                    s.fill(rect(0., 0., w, s.h), Col::from_black_alpha(155), 0.)
                }
            });
        self.modal(ctx);
    }
    fn midi_routing(&mut self, ui: &mut egui::Ui) {
        ui.label("MIDI routing for monitoring and pattern recording");
        let mut ch = self.live.route_channel + 1;
        ui.add(egui::Slider::new(&mut ch, 1..=16).text("Incoming MIDI channel"));
        if self.live.typing_octave.is_some() && self.live.route_channel != ch - 1 {
            self.stop();
        }
        self.live.route_channel = ch - 1;
        let i = self.live.route_channel as usize;
        let mut dest = self.project.midi_routes[i];
        let mut second = self.project.midi_layers[i];
        let tracks = &self.project.tracks;
        let label = |j: usize| format!("{:02}   {}", j + 1, short(&tracks[j].name, 22));
        ui.horizontal(|ui| {
            ui.label("First");
            egui::ComboBox::from_id_salt("midi-routing")
                .width(265.)
                .selected_text(dest.map_or("Follow selected channel".into(), label))
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut dest, None, "Follow selected channel");
                    for j in 0..tracks.len() {
                        ui.selectable_value(&mut dest, Some(j), label(j));
                    }
                });
        });
        let first = dest.unwrap_or(self.track);
        ui.horizontal(|ui| {
            if ui.selectable_label(second.is_none(), "Single").clicked() {
                second = None;
            }
            ui.add_enabled_ui(tracks.len() > 1, |ui| {
                for (title, split) in [("Layer", false), ("Split", true)] {
                    let active = second.is_some_and(|s| s.split.is_some() == split);
                    if ui.selectable_label(active, title).clicked() && !active {
                        second = Some(MidiLayer {
                            track: second.map_or((first + 1) % tracks.len(), |s| s.track),
                            split: split.then_some(60),
                        });
                    }
                }
            });
        });
        if let Some(extra) = &mut second {
            ui.horizontal(|ui| {
                ui.label("Second");
                egui::ComboBox::from_id_salt("midi-second")
                    .width(265.)
                    .selected_text(label(extra.track))
                    .show_ui(ui, |ui| {
                        for j in 0..tracks.len() {
                            ui.selectable_value(&mut extra.track, j, label(j));
                        }
                    });
            });
            if let Some(at) = &mut extra.split {
                ui.horizontal(|ui| {
                    ui.label("Second starts at");
                    egui::ComboBox::from_id_salt("midi-split")
                        .selected_text(keyname(*at))
                        .show_ui(ui, |ui| {
                            for key in 13..=107 {
                                ui.selectable_value(at, key, keyname(key));
                            }
                        });
                    ui.label(format!("First ends at {}", keyname(*at - 1)));
                });
            }
            if extra.track == first {
                ui.colored_label(ORANGE, "Same destination. Each key plays once.");
            }
        }
        if dest != self.project.midi_routes[i] || second != self.project.midi_layers[i] {
            self.before();
            self.project.midi_routes[i] = dest;
            self.project.midi_layers[i] = second;
            self.stop();
        }
        ui.horizontal(|ui| {
            let mut route = self.live.typing_octave.is_some();
            let mut octave = self.live.typing_octave.unwrap_or(3);
            ui.checkbox(&mut route, "Route typing keys")
                .on_hover_text("Use this incoming channel’s destinations for Z through comma");
            if route {
                let range = |o: u8| format!("C{o} – C{}", o + 1);
                egui::ComboBox::from_id_salt("typing-octave")
                    .selected_text(range(octave))
                    .show_ui(ui, |ui| {
                        for o in 0..=6 {
                            ui.selectable_value(&mut octave, o, range(o));
                        }
                    });
                ui.label(format!("MIDI {ch}"));
            }
            if self.live.typing_octave != route.then_some(octave) {
                self.live.typing_octave = route.then_some(octave);
                self.stop();
            }
        });
    }

    fn modal(&mut self, ctx: &egui::Context) {
        #[cfg(windows)]
        if self.resampling.is_some() {
            self.resample_panel(ctx);
            return;
        }
        #[cfg(windows)]
        if self.projects.open {
            self.project_history_panel(ctx);
            return;
        }
        let pop = |name| {
            egui::Window::new(name)
                .resizable(false)
                .collapsible(false)
                .anchor(Align2::CENTER_CENTER, vec2(0., 0.))
        };
        if let Some(path) = self.recoverable.last().cloned() {
            pop("Recover unsaved work").show(ctx, |ui| {
                ui.set_width(405.);
                ui.label("Restore an unsaved snapshot as a new project or keep it for later.");
                ui.add_space(8.);
                ui.monospace(path.file_name().unwrap().to_string_lossy());
                ui.add_space(10.);
                ui.horizontal(|ui| {
                    if ui.button("Restore copy").clicked() {
                        self.recoverable.pop();
                        self.restore_snapshot(path);
                    }
                    if self.recoverable.len() > 1 && ui.button("Next older").clicked() {
                        self.recoverable.pop();
                    }
                    if ui.button("Later").clicked() {
                        self.recoverable.clear();
                    }
                });
            });
        } else if let Some(action) = self.confirm {
            pop("Unsaved changes").show(ctx, |ui| {
                ui.add_space(6.);
                ui.label("Save this project before continuing?");
                ui.add_space(10.);
                ui.horizontal(|ui| {
                    if ui.button("Cancel").clicked() {
                        self.confirm = None;
                        self.pending_drop = None
                    }
                    if ui.button("Discard changes").clicked() {
                        self.run(action)
                    }
                    if ui.button("Save and continue").clicked() {
                        self.run(Action::Save);
                        if !self.dirty {
                            self.run(action)
                        } else {
                            self.confirm = Some(action);
                        }
                    }
                });
            });
        } else if let Some(target) = self.rename {
            let name = match target {
                Name::Project => "Project name",
                Name::Track(_) => "Channel name",
                Name::Lane(_) => "Playlist track name",
            };
            pop(name).show(ctx, |ui| {
                let response = ui.add(egui::TextEdit::singleline(&mut self.title).char_limit(48));
                response.request_focus();
                if ui.button("Apply").clicked() || ctx.input(|i| i.key_pressed(egui::Key::Enter)) {
                    self.before();
                    let value = self.title.trim().to_owned();
                    match target {
                        Name::Project => {
                            self.project.title = if value.is_empty() {
                                "Untitled".into()
                            } else {
                                value
                            }
                        }
                        Name::Track(i) => {
                            let track = &mut self.project.tracks[i];
                            track.custom_name = !value.is_empty();
                            track.name = if track.custom_name {
                                value
                            } else {
                                track.sound.name().into()
                            };
                        }
                        Name::Lane(i) => {
                            self.project.lane_names[i] = if value.is_empty() {
                                format!("Track {}", i + 1)
                            } else {
                                value
                            }
                        }
                    }
                    self.rename = None;
                }
                if ui.button("Cancel").clicked() || ctx.input(|i| i.key_pressed(egui::Key::Escape))
                {
                    self.rename = None
                }
            });
        } else if self.recorder.open {
            pop("Audio take").show(ctx, |ui| self.take_panel(ui));
        } else if let Some(report) = &self.flp {
            let mut accept = false;
            let mut cancel = false;
            pop("Review FL Studio import").show(ctx,|ui|{
                ui.set_width(490.);
                let p=&report.project;
                ui.colored_label(ORANGE,short(&p.title,56));
                ui.monospace(format!("{} BPM    /    {} channels    /    {} patterns",p.tempo,p.tracks.len(),p.patterns.len()));
                ui.label(format!("{} notes and {} linked clips on a 1/16 grid",report.notes,report.clips));
                ui.label(format!("Skipped {} notes, {} clips and {} additional arrangements.",report.omitted_notes,report.omitted_clips,report.extra_arrangements));
                ui.separator();
                ui.colored_label(ORANGE,"All channels start muted with Keys as a placeholder.");
                ui.label("Replace each sound in the Rack and unmute to hear it. Instruments, samples, effects, automation and mixer settings stay in the original file.");
                if !report.unsupported.is_empty(){
                    ui.label("Unsupported plug-in names found");
                    egui::ScrollArea::vertical().max_height(130.).show(ui,|ui|{
                        for name in &report.unsupported {ui.monospace(short(name,54));}
                    });
                }
                ui.label(format!("Only whole-bar pattern clips on the first {LANES} lanes are placed. Save the imported copy as .music."));
                ui.separator();
                ui.horizontal(|ui|{
                    cancel=ui.button("Cancel   Esc").clicked();
                    accept=ui.button("Import muted tracks").clicked();
                });
            });
            if cancel {
                self.flp = None;
            } else if accept {
                self.accept_flp();
            }
        } else if self.plugins.open {
            pop("Plug-in browser").show(ctx, |ui| self.master_panel(ui));
        } else if self.note_tools {
            pop("Piano Roll tools").show(ctx, |ui| self.note_tools_panel(ui));
        } else if self.clip_edit.is_some() {
            pop("Playlist audio").show(ctx, |ui| self.clip_panel(ui));
        } else if self.fx.is_some() {
            pop("Mixer insert").show(ctx, |ui| self.fx_panel(ui));
        } else if self.picker.is_some() {
            self.quick_add(ctx);
        } else if self.audio.open {
            pop("Audio devices").show(ctx, |ui| self.audio_panel(ui));
        } else if self.live.dialog {
            pop("MIDI input").show(ctx, |ui| {
                ui.set_width(390.);
                if let Some((name, _)) = &self.live.connected {
                    ui.colored_label(GREEN, format!("Connected to {name}"));
                    if ui.button("Disconnect").clicked() {
                        self.live.connected = None;
                        self.live.input.lock().unwrap().clear_pending();
                        self.stop();
                    }
                }
                ui.label(&self.live.message);
                egui::ScrollArea::vertical().max_height(135.).show(ui, |ui| {
                    for index in 0..self.live.ports.len() {
                        if ui.button(&self.live.ports[index].0).clicked() {
                            if !self.ensure_audio() {
                                self.live.message.clone_from(&self.status);
                            } else if let Err(e) = self.live.connect(index) {
                                self.live.message = format!("Cannot open input • {e}");
                            } else {
                                self.stop();
                                self.status = "MIDI connected. Select a channel and press R to record.".into();
                            }
                        }
                    }
                });
                ui.add_space(8.);
                ui.separator();
                self.midi_routing(ui);
                ui.label("R records notes and pedal holds. Space keeps the take. Ctrl+H silences stuck notes.");
                ui.horizontal(|ui| {
                    if ui.button("Silence notes").clicked(){self.silence_notes();}
                    if ui.button("Refresh").clicked() { self.live.scan(); }
                    if ui.button("Close").clicked() { self.live.dialog = false; }
                });
            });
        } else if self.help {
            pop("Music Project     /     User guide").show(ctx, |ui| {
                self.guide.show(ui);
                ui.separator();
                ui.add_space(12.);
                ui.horizontal(|ui| {
                    if ui.button("Close").clicked() {
                        self.help = false
                    }
                    if ui.button("Reload demo").clicked() {
                        self.help = false;
                        self.act(Action::Demo)
                    }
                    if ui.button("Save as…").clicked() {
                        self.help = false;
                        self.act(Action::SaveAs)
                    }
                    #[cfg(windows)]
                    if ui.button("Projects…").clicked() {
                        self.help = false;
                        self.open_project_history();
                    }
                    ui.add_space(16.);
                    ui.monospace(crate::BUILD);
                });
            });
        }
    }
    fn header(&mut self, s: &Surface) {
        let w = s.w;
        s.fill(rect(0., 0., w, HEADER), PANEL, 0.);
        for i in 0..5 {
            let (x, y, h) = logo(15., 20., i);
            s.line(x, y - h, x, y + h, ORANGE, 3.8)
        }
        s.text(59., 28., "Music Project", 18., FG);
        s.text(
            59.,
            48.,
            &format!(
                "{}{}",
                short(&self.project.title, 19),
                if self.dirty { "  *" } else { "" }
            ),
            13.,
            DIM,
        );
        if s.hover(rect(10., 10., 182., 50.)) && s.clicked {
            self.title = self.project.title.clone();
            self.rename = Some(Name::Project)
        }
        s.line(SIDEBAR, 16., SIDEBAR, 56., EDGE, 1.);
        for (i, (a, name)) in [
            (Action::New, "New"),
            (Action::Load, "Open"),
            (Action::Save, "Save"),
        ]
        .iter()
        .enumerate()
        {
            let button = rect(LEFT + 54. * i as f32, 20., 52., 33.);
            if s.button(button, name, PANEL, FG) {
                self.act(*a)
            }
            #[cfg(windows)]
            if s.over(button) && s.right && self.drag.is_none() {
                match a {
                    Action::New => self.picker = Some(Picker::kit_808()),
                    Action::Load => self.open_project_history(),
                    Action::Save => self.act(Action::SaveVersion),
                    _ => {}
                }
            }
        }
        let x = LEFT + 175. + (w - 1050.) * 0.24;
        let pat = self.transport.mode != Mode::Song;
        for (i, word) in ["PAT", "SONG"].iter().enumerate() {
            let active = pat == (i == 0);
            let r = rect(x, 16. + 21. * i as f32, 50., 19.);
            if s.button(
                r,
                word,
                if !active {
                    DARK
                } else if i == 0 {
                    ORANGE
                } else {
                    GREEN
                },
                if active { DARK } else { DIM },
            ) {
                self.transport.mode = if i == 0 {
                    Mode::Pattern(self.pattern)
                } else {
                    Mode::Song
                };
                self.seek(0)
            } else if s.over(r) && s.right {
                self.goto(if i == 0 { View::Rack } else { View::Playlist });
            }
        }
        let play = rect(x + 58., 16., 43., 40.);
        let stop = rect(x + 104., 16., 43., 40.);
        if s.button(
            play,
            "",
            if self.transport.running {
                GREEN
            } else {
                RAISED
            },
            FG,
        ) {
            self.play()
        }
        if self.transport.running {
            for ix in [74., 82.] {
                s.fill(rect(x + ix, 29., 4., 15.), DARK, 1.)
            }
        } else {
            s.p.add(Shape::convex_polygon(
                vec![pos2(x + 74., 28.), pos2(x + 74., 45.), pos2(x + 88., 36.5)],
                GREEN,
                Stroke::NONE,
            ));
        }
        if s.small(stop, "", false) {
            self.stop()
        }
        s.fill(rect(x + 119., 30., 13., 13.), FG, 2.);
        s.fill(rect(x + 158., 16., 101., 40.), DARK, 5.);
        s.mono(
            rect(x + 174., 17., 46., 38.),
            &self.project.tempo.to_string(),
            19.,
            FG,
        );
        s.text(x + 217., 37., "BPM", 11., DIM);
        let bpm_area = rect(x + 158., 16., 101., 40.);
        let delta = if s.button(rect(x + 158., 17., 18., 38.), "−", DARK, DIM) {
            -1
        } else if s.button(rect(x + 241., 17., 18., 38.), "+", DARK, DIM) {
            1
        } else if s.over(bpm_area) {
            s.wheel.signum() as i32 * (s.wheel != 0.) as i32
        } else {
            0
        };
        if delta != 0 {
            self.before();
            self.project.tempo = (self.project.tempo as i32 + delta).clamp(40, 240) as u16
        }
        let clock = rect(x + 269., 16., 116., 40.);
        s.fill(clock, DARK, 5.);
        s.mono(
            clock,
            &format!(
                "{:03}:{:02}:{:02}",
                self.step / 16 + 1,
                self.step % 16 / 4 + 1,
                self.step % 4 + 1
            ),
            17.,
            FG,
        );
        if s.small(rect(x + 394., 18., 48., 36.), "Click", self.transport.metro) {
            self.transport.metro = !self.transport.metro
        }
        let m = x + 465.;
        let max = w - 211.;
        if max - m > 50. {
            for j in 0..20 {
                let f = j as f32 / 20.;
                let cw = (max - m) / 20.;
                let col = if f < self.levels[MAX_TRACKS].sqrt() {
                    if j > 16 {
                        ORANGE
                    } else {
                        GREEN
                    }
                } else {
                    EDGE
                };
                s.fill(rect(m + cw * j as f32, 31., cw - 1.5, 11.), col, 1.)
            }
        }
        if let Some(progress) = &self.stem_progress {
            let pct = progress.load(Relaxed);
            s.center(
                rect(w - 194., 18., 78., 36.),
                &format!("{}%", pct.min(100)),
                14.,
                ORANGE,
            );
            if s.small(rect(w - 112., 18., 96., 36.), "Cancel", false) {
                progress.store(u8::MAX, Relaxed);
            }
        } else {
            if s.small(rect(w - 194., 18., 68., 36.), "Stems", false) {
                self.act(Action::Stems);
            }
            if s.small(
                rect(w - 120., 18., 104., 36.),
                if self.exporting.is_some() {
                    "Rendering…"
                } else {
                    "Export WAV"
                },
                true,
            ) {
                self.act(Action::Export)
            }
            #[cfg(windows)]
            if s.right && s.over(rect(w - 120., 18., 104., 36.)) && self.drag.is_none() {
                self.resample();
            }
        }
        s.line(0., HEADER - 1., w, HEADER - 1., EDGE, 1.);
    }
    fn library(&mut self, s: &Surface, bottom: f32) {
        s.fill(rect(0., HEADER, SIDEBAR, bottom - HEADER), PANEL, 0.);
        s.text(20., 101., "Browser", 18., FG);
        if s.button(rect(96., 87., 30., 29.), "F8", RAISED, FG) {
            self.picker = Some(Picker::default());
        }
        if s.button(rect(129., 87., 36., 29.), "F11", RAISED, FG) {
            self.plugins.open = true;
        }
        if s.button(rect(168., 87., 24., 29.), "?", RAISED, DIM) {
            self.help = true
        }
        let dy = ((bottom - 300.) / 12.).clamp(28., 45.);
        let heading = NAV + 50. + dy * 6.;
        let last = BANK
            .iter()
            .filter(|voice| voice.melodic())
            .count()
            .saturating_sub(6);
        s.text(20., NAV + 13., "DRUMS", 12., DIM);
        let left = if cfg!(windows) { 73. } else { 100. };
        let width = if cfg!(windows) { 65. } else { 92. };
        if s.small(rect(left, NAV + 1., width, 24.), "808 Kit", self.kit_808) {
            self.kit_808 = !self.kit_808;
            self.instrument_scroll = 0;
        }
        #[cfg(windows)]
        if s.small(rect(141., NAV + 1., 51., 24.), "Load…", false) {
            self.picker = Some(Picker::kit_808());
        }
        s.text(20., heading, "INSTRUMENTS", 12., DIM);
        if s.over(rect(0., heading - 12., SIDEBAR, dy * 6. + 28.))
            && s.wheel != 0.
            && self.drag.is_none()
        {
            self.instrument_scroll = self
                .instrument_scroll
                .saturating_add_signed(if s.wheel > 0. { -1 } else { 1 })
                .min(last);
        }
        if s.button(rect(132., heading - 12., 27., 24.), "<", RAISED, DIM) {
            self.instrument_scroll = self.instrument_scroll.saturating_sub(4);
        }
        if s.button(rect(165., heading - 12., 27., 24.), ">", RAISED, DIM) {
            self.instrument_scroll = (self.instrument_scroll + 4).min(last);
        }
        let drums = if self.kit_808 {
            &KIT_808[..6]
        } else {
            &[0, 1, 2, 3, 4, 5]
        };
        let basses = if self.kit_808 { &KIT_808[6..] } else { &[] };
        let instruments = basses
            .iter()
            .copied()
            .chain((0..BANK.len()).filter(|&i| BANK[i].melodic() && !basses.contains(&i)))
            .skip(self.instrument_scroll)
            .take(6);
        for (row_index, i) in drums.iter().copied().chain(instruments).enumerate() {
            let sound = BANK[i];
            let y = NAV + 29. + dy * row_index as f32 + if row_index >= 6 { 37. } else { 0. };
            let row = rect(10., y, 182., dy - 1.);
            let c = color(if i > 4 { i - 1 } else { i });
            if s.hover(row) {
                s.fill(row, RAISED, 5.)
            }
            s.wave(
                rect(19., y + dy * 0.19, 32., dy * 0.62),
                &self.waveforms[i],
                c,
            );
            s.text(60., y + dy * 0.5, sound.name(), 14., FG);
            if s.over(row) && s.pressed && s.mouse.x < 163. {
                self.drag = Some(Drag::Sound(i));
            }
            if s.button(
                rect(163., y + 2., 27., dy - 4.),
                "+",
                if s.over(row) { EDGE } else { PANEL },
                DIM,
            ) {
                self.add_track(Track::new(sound))
            } else if s.over(row) && s.right {
                self.replace_track(self.track, Track::new(sound));
            } else if s.over(row) && s.clicked {
                self.preview = Some(Audition::Bank(i));
                self.status = format!(
                    "{} • Use + to add or right-click a sound to replace the selected channel",
                    sound.name()
                )
            }
        }
        #[cfg(windows)]
        if s.button(
            rect(102., bottom - 94., 86., 36.),
            "Samples",
            RAISED,
            ORANGE,
        ) {
            self.open_sample_browser();
        }
        let import_width = if cfg!(windows) { 82. } else { 172. };
        if s.button(
            rect(16., bottom - 94., import_width, 36.),
            "Import WAV",
            RAISED,
            FG,
        ) {
            self.act(Action::Import)
        }
        if s.button(rect(16., bottom - 53., 82., 36.), "Open MIDI", RAISED, FG) {
            self.act(Action::OpenMidi)
        }
        if s.button(
            rect(102., bottom - 53., 86., 36.),
            "Export MIDI",
            RAISED,
            FG,
        ) {
            self.act(Action::ExportMidi)
        }
        s.line(SIDEBAR, HEADER, SIDEBAR, bottom, EDGE, 1.);
    }
    fn nav(&mut self, s: &Surface) {
        s.fill(
            rect(SIDEBAR + 1., HEADER, s.w - SIDEBAR - 1., NAV - HEADER),
            PANEL,
            0.,
        );
        let mut x = LEFT;
        for (v, name, w) in [
            (View::Rack, "Channel Rack", 120.),
            (View::Piano, "Piano Roll", 99.),
            (View::Playlist, "Playlist", 84.),
            (View::Mixer, "Mixer", 70.),
        ] {
            let active = self.view == v;
            let r = rect(x, HEADER + 6., w, 45.);
            if s.button(r, name, PANEL, if active { ORANGE } else { DIM }) {
                self.goto(v)
            }
            if active {
                s.fill(rect(x + 5., NAV - 3., w - 10., 3.), ORANGE, 1.)
            }
            x += w + 5.
        }
        if s.w > 1170. {
            if s.button(
                rect(x + 8., 85., 54., 32.),
                "Undo",
                PANEL,
                if self.undo.is_empty() { EDGE } else { DIM },
            ) {
                self.travel(false)
            }
            if s.button(
                rect(x + 62., 85., 54., 32.),
                "Redo",
                PANEL,
                if self.redo.is_empty() { EDGE } else { DIM },
            ) {
                self.travel(true)
            }
        }
        let x = s.w - 293.;
        let bars = self.project.patterns[self.pattern].bars;
        if s.small(rect(x - 134., 85., 28., 32.), "−", false) && bars > 1 {
            self.resize(bars - 1)
        }
        s.center(
            rect(x - 106., 85., 66., 32.),
            &format!("{bars} bar{}", if bars == 1 { "" } else { "s" }),
            14.,
            FG,
        );
        if s.small(rect(x - 40., 85., 28., 32.), "+", false) && bars < MAX_BARS {
            self.resize(bars + 1)
        }
        if s.small(rect(x, 85., 30., 32.), "<", false) {
            self.choose(
                (self.pattern + self.project.patterns.len() - 1) % self.project.patterns.len(),
            )
        }
        let label = rect(x + 30., 85., 110., 32.);
        #[cfg(windows)]
        {
            let accent = pattern_color(&self.project, self.pattern);
            let name = self.project.patterns[self.pattern].label(self.pattern);
            let hot = s.hover(label);
            let chip = label.shrink2(vec2(4., 0.));
            s.fill(chip, tint(PANEL, accent, if hot { 0.24 } else { 0.09 }), 4.);
            s.fill(rect(chip.left(), chip.top() + 3., 3., 26.), accent, 2.);
            s.p.with_clip_rect(chip).text(
                chip.center(),
                Align2::CENTER_CENTER,
                short(&name, 13),
                FontId::proportional(14.),
                accent,
            );
            if hot && s.clicked {
                self.open_patterns();
            }
            if hot && s.right {
                self.name_pattern(false);
            }
        }
        #[cfg(not(windows))]
        s.center(label, &format!("Pattern {:02}", self.pattern + 1), 15., FG);
        if s.small(rect(x + 140., 85., 30., 32.), ">", false) {
            self.choose((self.pattern + 1) % self.project.patterns.len())
        }
        if s.small(rect(x + 178., 85., 34., 32.), "+", false) {
            self.add_pattern(false)
        }
        if s.small(rect(x + 218., 85., 55., 32.), "Clone", false) {
            self.add_pattern(true)
        }
        s.line(SIDEBAR, NAV, s.w, NAV, EDGE, 1.);
    }

    fn mixer_scroll(&mut self, s: &Surface, area: Rect, visible: usize) {
        if s.over(area) && s.wheel != 0. {
            self.scroll = self
                .scroll
                .saturating_add_signed(if s.wheel > 0. { -1 } else { 1 })
        }
        self.scroll = self
            .scroll
            .min(self.project.tracks.len().saturating_sub(visible))
    }
    fn sample_target(&mut self, s: &Surface, r: Rect, index: usize) {
        if !s.over(r) {
            return;
        }
        let dragging = matches!(self.drag, Some(Drag::Sound(_)))
            || s.p
                .ctx()
                .input(|i| !i.raw.hovered_files.is_empty() || !i.raw.dropped_files.is_empty());
        if dragging {
            self.drop_target = Some(index);
            s.edge(r, GREEN);
        }
    }
    fn rename_channel(&mut self, index: usize) {
        self.title = self.project.tracks[index].name.clone();
        self.rename = Some(Name::Track(index));
    }
    fn rack(&mut self, s: &Surface, bottom: f32) {
        let x = LEFT + 220.;
        let width = s.w - 20. - x;
        let cw = width / 16.;
        let top = NAV + 37.;
        let rows_height = bottom - top - 48.;
        let count = self.project.tracks.len().min(8);
        self.mixer_scroll(s, rect(LEFT, top, s.w - LEFT, rows_height), count);
        let h = rows_height / count as f32;
        for (dx, label) in [(0., "ON"), (32., "VOL")] {
            s.text(LEFT + dx, NAV + 20., label, 12., DIM)
        }
        let bars = self.project.patterns[self.pattern].bars;
        if bars > 1 {
            if s.small(rect(LEFT + 69., NAV + 6., 27., 26.), "<", false) {
                self.rack_bar = self.rack_bar.saturating_sub(1);
            }
            if s.small(rect(LEFT + 177., NAV + 6., 27., 26.), ">", false) {
                self.rack_bar = (self.rack_bar + 1).min(bars - 1);
            }
            s.center(
                rect(LEFT + 96., NAV + 6., 81., 26.),
                &format!("Bar {} / {}", self.rack_bar + 1, bars),
                13.,
                FG,
            );
        } else {
            s.text(LEFT + 84., NAV + 20., "CHANNEL", 12., DIM);
        }
        let offset = self.rack_bar * STEPS;
        let playing = self.transport.running
            && self.transport.mode == Mode::Pattern(self.pattern)
            && self.step / 16 == self.rack_bar as usize;
        for j in 0..16 {
            let r = rect(x + cw * j as f32, NAV + 4., cw, 30.);
            let active = playing && self.step % 16 == j;
            s.mono(
                r,
                &format!("{:02}", j + 1),
                13.,
                if active {
                    ORANGE
                } else if j % 4 == 0 {
                    FG
                } else {
                    DIM
                },
            );
            if s.hover(r) && s.clicked {
                self.transport.mode = Mode::Pattern(self.pattern);
                self.seek(offset as usize + j)
            }
        }
        for row in 0..count {
            let i = self.scroll + row;
            let c = color(i);
            let y = top + row as f32 * h;
            let mid = y + h * 0.5;
            let on = self.project.audible(i);
            if self.track == i {
                s.fill(
                    rect(SIDEBAR + 1., y, s.w - SIDEBAR - 1., h),
                    tint(BG, c, 0.07),
                    0.,
                );
                s.fill(rect(SIDEBAR + 1., y, 3., h), c, 0.)
            }
            s.light(LEFT + 10., mid, on, self.project.tracks[i].solo);
            if s.hover(rect(LEFT - 1., y, 23., h)) && (s.clicked || s.right) {
                self.before();
                let t = &mut self.project.tracks[i];
                if s.right {
                    t.solo = !t.solo;
                    t.mute = false
                } else {
                    t.mute = !t.mute
                }
            }
            let level = self.project.tracks[i].level as f32 / 100.;
            s.dial(pos2(LEFT + 44., mid), 11., level, DIM);
            if s.over(rect(LEFT + 26., y, 34., h)) {
                s.p.ctx().set_cursor_icon(CursorIcon::ResizeVertical);
                if s.pressed {
                    self.select(i);
                    self.begin_dial(0, s.mouse.y)
                }
                if s.double {
                    self.select(i);
                    self.set_value(0, 78)
                }
            }
            let hh = (h * 0.7).min(46.);
            let button = rect(LEFT + 69., mid - hh * 0.5, 135., hh);
            let selected = self.track == i;
            if s.button(
                button,
                &short(channel_name(&self.project.tracks[i]), 16),
                if selected {
                    tint(RAISED, c, 0.2)
                } else {
                    RAISED
                },
                if selected { c } else { FG },
            ) {
                self.select(i);
                self.preview(self.project.tracks[i].root());
                if s.double {
                    self.goto(View::Piano);
                    return;
                }
            }
            s.fill(rect(button.min.x, button.min.y + 2., 3.5, hh - 4.), c, 2.);
            self.sample_target(s, button, i);
            if s.over(button) && s.right {
                self.rename_channel(i);
            }
            // Once the part contains pitched or sustained notes, show its score instead
            // of mapping an entire chord to a single destructive toggle.
            let notes = &self.project.patterns[self.pattern].notes;
            let root = self.project.tracks[i].root();
            if notes
                .iter()
                .any(|n| n.track == i && (n.key != root || n.len > 1))
            {
                let clip = rect(x + 3., mid - hh / 2., width - 6., hh);
                let hot = s.hover(clip);
                s.fill(clip, if hot { tint(DARK, c, 0.12) } else { DARK }, 5.);
                s.edge(clip, EDGE);
                for k in 1..16 {
                    let dx = x + k as f32 * cw;
                    s.line(
                        dx,
                        clip.top() + 1.,
                        dx,
                        clip.bottom() - 1.,
                        if k % 4 == 0 { EDGE } else { PANEL },
                        1.,
                    );
                }
                let line = notes.iter().filter(|n| n.track == i);
                let low = line.clone().map(|n| n.key).min().unwrap_or(root);
                let high = line.clone().map(|n| n.key).max().unwrap_or(root);
                for n in line {
                    let start = n.step.max(offset);
                    let end = (n.step + n.len).min(offset + STEPS);
                    if start >= end {
                        continue;
                    }
                    let ratio = if high == low {
                        0.5
                    } else {
                        (high - n.key) as f32 / (high - low) as f32
                    };
                    let yy = clip.top() + 4. + (clip.height() - 11.) * ratio;
                    s.fill(
                        rect(
                            x + cw * (start - offset) as f32 + 4.,
                            yy,
                            cw * (end - start) as f32 - 8.,
                            3.4,
                        ),
                        tint(DARK, c, if on { 0.96 } else { 0.38 }),
                        1.,
                    );
                }
                if playing {
                    let l = x + (self.step % 16) as f32 * cw + 4.;
                    s.line(l, clip.top(), l, clip.bottom(), FG, 1.5)
                }
                if hot && s.clicked {
                    self.select(i);
                    self.goto(View::Piano);
                    return;
                }
                continue;
            }
            for j in 0..16 {
                let cell = rect(x + j as f32 * cw, y, cw, h);
                let active = self.project.patterns[self.pattern].at(i, offset + j);
                let r = rect(cell.left() + 3., mid - hh * 0.5, cw - 6., hh);
                let mut col = if active {
                    c
                } else if j / 4 % 2 == 0 {
                    hex(0x374150)
                } else {
                    hex(0x48424e)
                };
                if !on {
                    col = tint(BG, col, 0.4)
                }
                if s.hover(cell) {
                    col = tint(col, FG, 0.13);
                    if s.pressed || s.right {
                        self.before();
                        self.drag = Some(Drag::Steps(!s.right && !active));
                        self.select(i)
                    }
                    if let Some(Drag::Steps(paint)) = self.drag {
                        if (s.down || s.erase || s.pressed || s.right) && paint != active {
                            let root = self.project.tracks[i].root();
                            self.project.patterns[self.pattern].pad(i, offset + j, root, paint);
                            self.touch();
                            if !self.transport.running && paint {
                                self.preview = Some(Audition::Channel(i, root))
                            }
                        }
                    }
                }
                s.fill(r, col, 4.);
                s.fill(
                    rect(r.left() + 1., r.bottom() - 4., r.width() - 2., 3.),
                    Col::from_black_alpha(35),
                    2.,
                );
                s.fill(
                    rect(
                        r.center().x - r.width() * 0.16,
                        r.top() + hh * 0.2,
                        r.width() * 0.32,
                        2.4,
                    ),
                    tint(col, FG, if active { 0.59 } else { 0.12 }),
                    2.,
                );
                if playing && self.step % 16 == j as usize {
                    s.edge(r.expand(1.), FG)
                }
            }
        }
        let y = bottom - 40.;
        if s.button(rect(LEFT, y, 115., 31.), "+   Channel", PANEL, FG) {
            self.add_track(Track::new(Sound::Keys))
        }
        if s.small(rect(LEFT + 122., y, 95., 31.), "Piano Roll", false) {
            self.goto(View::Piano)
        }
        if self.project.tracks.len() > 8 {
            if s.small(rect(LEFT + 226., y, 29., 31.), "<", false) {
                self.scroll = self.scroll.saturating_sub(1)
            }
            s.center(
                rect(LEFT + 256., y, 76., 31.),
                &format!("{} – {}", self.scroll + 1, self.scroll + 8),
                13.,
                DIM,
            );
            if s.small(rect(LEFT + 332., y, 29., 31.), ">", false) {
                self.scroll += 1
            }
        }
        #[cfg(windows)]
        if s.small(rect(s.w - 235., y, 72., 31.), "Graph", self.graph.open) {
            self.graph.open = !self.graph.open;
        }
        let shift = if cfg!(windows) { 38. } else { 0. };
        if s.button(
            rect(s.w - 422. - shift, y, 110., 31.),
            "Clear channel",
            BG,
            DIM,
        ) && self.project.patterns[self.pattern]
            .notes
            .iter()
            .any(|n| n.track == self.track)
        {
            self.before();
            self.project.patterns[self.pattern]
                .notes
                .retain(|n| n.track != self.track);
        }
        let fill = rect(
            s.w - 307. - shift,
            y,
            if cfg!(windows) { 82. } else { 109. },
            31.,
        );
        #[cfg(windows)]
        if s.small(rect(fill.right() + 2., y, 25., 31.), "…", false)
            || (s.over(fill) && s.right && self.drag.is_none())
        {
            self.rhythm_panel();
        }
        if s.button(fill, "Fill every 4", RAISED, FG) {
            #[cfg(windows)]
            self.rack_fill(4);
            #[cfg(not(windows))]
            {
                self.before();
                let key = self.project.tracks[self.track].root();
                for step in (offset..offset + STEPS).step_by(4) {
                    self.project.patterns[self.pattern].pad(self.track, step, key, true)
                }
            }
        }
        let r = if cfg!(windows) {
            rect(s.w - 157., y, 137., 31.)
        } else {
            rect(s.w - 181., y, 161., 31.)
        };
        if s.button(r, &format!("Swing   {}%", self.project.swing), PANEL, DIM) && s.double {
            self.set_value(6, 0)
        }
        if s.over(r) {
            s.p.ctx().set_cursor_icon(CursorIcon::ResizeVertical);
            if s.pressed {
                self.begin_dial(6, s.mouse.y)
            }
        }
    }
    fn get_value(&self, index: usize) -> i32 {
        let t = &self.project.tracks[self.track];
        match index {
            0 => t.level as i32,
            1 => t.pan as i32,
            2 => t.tune as i32,
            3 => t.decay as i32,
            4 => t.cutoff as i32,
            5 => t.echo as i32,
            _ => self.project.swing as i32,
        }
    }
    fn set_value(&mut self, index: usize, v: i32) {
        let t = &mut self.project.tracks[self.track];
        match index {
            0 => t.level = v as u8,
            1 => t.pan = v as i8,
            2 => t.tune = v as i8,
            3 => t.decay = v as u8,
            4 => t.cutoff = v as u8,
            5 => t.echo = v as u8,
            _ => self.project.swing = v as u8,
        };
        self.touch()
    }
    fn begin_dial(&mut self, index: usize, y: f32) {
        self.before();
        self.drag = Some(Drag::Dial {
            control: index,
            y,
            start: self.get_value(index),
        })
    }
    fn inspector(&mut self, s: &Surface, y: f32) {
        #[cfg(windows)]
        if self.view == View::Rack && self.graph.open {
            self.rack_graph(s, y);
            return;
        }
        let index = self.track;
        let c = color(index);
        let w = s.w - LEFT - 20.;
        s.fill(rect(SIDEBAR + 1., y, s.w - SIDEBAR, 164.), PANEL, 0.);
        s.line(SIDEBAR, y, s.w, y, EDGE, 1.);
        let name = short(&self.project.tracks[index].name, 20);
        s.fill(rect(LEFT, y + 17., 4., 17.), c, 2.);
        s.text(LEFT + 14., y + 25., &name, 16., FG);
        let sw = w * 0.34;
        if s.hover(rect(LEFT, y + 5., sw - 87., 36.)) && s.clicked {
            self.rename_channel(index);
        }
        let sample = rect(LEFT, y + 49., sw, 96.);
        s.fill(sample, DARK, 5.);
        s.edge(sample, EDGE);
        for x in 1..16 {
            let off = LEFT + x as f32 * sw / 16.;
            s.line(off, y + 50., off, y + 144., hex(0x222836), 0.8)
        }
        let t = &self.project.tracks[index];
        let waveform = if let Some(i) = BANK.iter().position(|a| *a == t.sound) {
            &self.waveforms[i]
        } else {
            &self.custom
        };
        if !waveform.is_empty() {
            s.wave(sample.shrink(5.), waveform, c)
        }
        if s.hover(sample) && s.clicked {
            self.preview(t.root())
        }
        if s.small(rect(LEFT + sw - 81., y + 12., 81., 28.), "Preview", false) {
            self.preview(self.project.tracks[index].root())
        }
        let x = LEFT + sw + 20.;
        let cw = (w - sw - 20.) / 6.;
        let labels = [
            "Volume", "Pan", "Pitch", "Decay", "Cutoff", "Delay", "Swing",
        ];
        let limits = |i| match i {
            1 => (-100, 100, 0),
            2 => (-24, 24, 0),
            4 => (0, 100, 100),
            0 => (0, 100, 78),
            3 => (0, 100, 50),
            _ => (0, 100, 0),
        };
        self.sample_target(s, sample, index);
        let group = self.project.tracks[index].choke;
        let label = if group == 0 {
            "Choke   Off".into()
        } else {
            format!("Choke   {group}")
        };
        let group_button = rect(x + 3., y + 11., 92., 28.);
        if s.small(group_button, &label, group != 0) || s.over(group_button) && s.right {
            self.before();
            self.project.tracks[index].choke = (group + if s.right { 8 } else { 1 }) % 9;
            self.status =
                "Channels in the same choke group cut each other off. Right-click to step back."
                    .into();
        }
        if s.button(rect(x + 97., y + 11., 65., 28.), "Rename", PANEL, DIM) {
            self.rename_channel(index);
        }
        if s.small(rect(x + 164., y + 11., 57., 28.), "Sound", false) {
            self.open_fx(
                index,
                if self.project.tracks[index].sample.is_some() {
                    Page::Sampler
                } else {
                    Page::Sound
                },
            );
        }
        if self.project.tracks.len() > 1
            && s.button(
                rect(s.w - 307., y + 11., 132., 28.),
                "Remove channel",
                PANEL,
                DIM,
            )
        {
            self.before();
            self.stop();
            self.project.remove_track(index);
            #[cfg(windows)]
            {
                self.clips = Default::default();
            }
            self.select(index.min(self.project.tracks.len() - 1));
            self.status = "Removed channel. Any linked audio was rerouted. Ctrl Z to undo.".into();
            return;
        }
        if s.button(
            rect(s.w - 175., y + 11., 155., 28.),
            "Reset controls",
            PANEL,
            DIM,
        ) {
            self.before();
            for k in 0..6 {
                self.set_value(k, limits(k).2)
            }
        }
        for (i, label) in labels[..6].iter().enumerate() {
            let r = rect(x + i as f32 * cw, y + 40., cw, 117.);
            let v = self.get_value(i);
            let (lo, hi, def) = limits(i);
            if s.over(r) {
                if s.right && i < 2 {
                    self.open_fx(index, if i == 0 { Page::Level } else { Page::Pan });
                }
                s.p.ctx().set_cursor_icon(CursorIcon::ResizeVertical);
                if s.pressed {
                    self.begin_dial(i, s.mouse.y)
                }
                if s.double {
                    self.set_value(i, def)
                }
            }
            s.center(rect(r.left(), r.top() + 2., cw, 25.), label, 14., DIM);
            s.dial(r.center(), 21., (v - lo) as f32 / (hi - lo) as f32, c);
            let value = match i {
                1 if v == 0 => "C".into(),
                1 => format!("{} {}", v.abs(), if v < 0 { "L" } else { "R" }),
                2 => format!("{v:+} st"),
                _ => format!("{v}%"),
            };
            s.mono(rect(r.left(), r.bottom() - 31., cw, 23.), &value, 14., FG);
        }
        if let Some(Drag::Dial { control, y, start }) = self.drag {
            if s.down {
                let (lo, hi, _) = limits(control);
                let v = (start + ((y - s.mouse.y) * (hi - lo) as f32 / 141.).round() as i32)
                    .clamp(lo, hi);
                self.set_value(control, v)
            }
        }
    }
    fn mixer(&mut self, s: &Surface, bottom: f32) {
        s.text(LEFT, NAV + 24., "Mixer inserts", 16., FG);
        s.text(
            LEFT + 142.,
            NAV + 24.,
            "Click FX to edit    /    Right-click a fader to automate",
            14.,
            DIM,
        );
        let area = rect(LEFT, NAV + 48., s.w - LEFT - 20., bottom - NAV - 62.);
        let count = self.project.tracks.len().min(8);
        self.mixer_scroll(s, area, count);
        if self.project.tracks.len() > 8 {
            if s.small(rect(s.w - 98., NAV + 9., 32., 30.), "<", false) {
                self.scroll = self.scroll.saturating_sub(1)
            }
            if s.small(rect(s.w - 57., NAV + 9., 32., 30.), ">", false) {
                self.scroll = (self.scroll + 1).min(self.project.tracks.len() - 8)
            }
        }
        let cw = area.width() / (count + 1) as f32;
        for j in 0..=count {
            let master = j == 0;
            let i = if master {
                MAX_TRACKS
            } else {
                self.scroll + j - 1
            };
            let c = if master { ORANGE } else { color(i) };
            let x = LEFT + cw * j as f32;
            let y = area.top();
            let r = rect(x + 2., y, cw - 4., area.height());
            s.fill(
                r,
                if self.track == i {
                    tint(PANEL, c, 0.12)
                } else {
                    PANEL
                },
                5.,
            );
            s.fill(rect(x + 3., y, cw - 6., 3.), c, 2.);
            let slot = rect(x + 7., y + 6., cw - 14., 22.);
            if master {
                s.mono(slot, "MAIN", 12., DIM);
            } else {
                let t = &self.project.tracks[i];
                let active = t.insert != Insert::default()
                    || !t.external.is_empty()
                    || t.instrument.is_some()
                    || t.output.is_some()
                    || !t.chain.is_empty()
                    || !t.level_lane.0.is_empty()
                    || !t.pan_lane.0.is_empty()
                    || t.echo > 0;
                let label = if let Some(bus) = t.output {
                    format!("FX {:02}→{:02}", i + 1, bus + 1)
                } else {
                    format!("FX {:02}", i + 1)
                };
                if s.small(slot, &label, active) {
                    self.open_fx(i, Page::Effects);
                }
            }
            let name = if master {
                "Master".to_string()
            } else {
                short(
                    channel_name(&self.project.tracks[i]),
                    ((cw - 10.) / 7.8) as usize,
                )
            };
            let nr = rect(x, y + 28., cw, 25.);
            s.center(nr, &name, 14., c);
            if s.hover(nr) && s.clicked && !master {
                self.select(i)
            }
            if !master {
                self.sample_target(s, nr, i);
                if s.over(nr) && s.right {
                    self.rename_channel(i);
                }
            }
            let bar = rect(x + cw * 0.42, y + 66., 6., (r.height() - 144.).max(28.));
            let fader = rect(x + 6., bar.top() - 6., cw - 12., bar.height() + 12.);
            let val = if master {
                self.project.master
            } else {
                self.project.tracks[i].level
            };
            s.fill(bar, DARK, 3.);
            let l = bar.bottom() - bar.height() * val as f32 / 100.;
            s.fill(rect(bar.left(), l, 6., bar.bottom() - l), c, 3.);
            for k in 0..=10 {
                let ty = bar.top() + bar.height() * k as f32 / 10.;
                s.line(
                    bar.left() - 17.,
                    ty,
                    bar.left() - if k % 5 == 0 { 6. } else { 11. },
                    ty,
                    EDGE,
                    1.,
                )
            }
            let meter = rect(bar.left() + 19., bar.top(), 6., bar.height());
            s.fill(meter, DARK, 2.);
            let peak = self.levels[i].sqrt().min(1.0) * bar.height();
            s.fill(
                rect(meter.left(), meter.bottom() - peak, 6., peak),
                GREEN,
                1.,
            );
            s.fill(rect(bar.center().x - 12., l - 6., 24., 12.), c, 2.);
            s.line(bar.left() - 6., l, bar.left() + 12., l, DARK, 1.);
            if !master && s.over(fader) && s.right {
                self.open_fx(i, Page::Level);
            } else if s.over(fader) && s.pressed {
                self.before();
                self.drag = Some(Drag::Level(i));
                if !master {
                    self.select(i)
                }
            }
            if matches!(self.drag,Some(Drag::Level(index)) if index==i) && (s.down || s.pressed) {
                let v = ((bar.bottom() - s.mouse.y) / bar.height() * 100.)
                    .clamp(0., 100.)
                    .round() as u8;
                if master {
                    self.project.master = v
                } else {
                    self.project.tracks[i].level = v
                }
                self.touch();
            }
            s.mono(
                rect(x, bar.bottom() + 10., cw, 23.),
                &format!("{val}%"),
                14.,
                FG,
            );
            if !master {
                for (k, name) in ["M", "S"].iter().enumerate() {
                    let t = &self.project.tracks[i];
                    if s.small(
                        rect(
                            x + cw * 0.5 - 31. + 33. * k as f32,
                            r.bottom() - 36.,
                            29.,
                            25.,
                        ),
                        name,
                        if k == 0 { t.mute } else { t.solo },
                    ) {
                        self.before();
                        let t = &mut self.project.tracks[i];
                        if k == 0 {
                            t.mute = !t.mute
                        } else {
                            t.solo = !t.solo;
                            t.mute = false
                        }
                    }
                }
            }
        }
    }
}

fn channel_name(track: &Track) -> &str {
    if !track.custom_name {
        if let Some(instrument) = track.active_instrument() {
            return &instrument.name;
        }
    }
    &track.name
}
