use super::*;
use egui::{
    pos2, vec2, Align2, Color32 as Col, CursorIcon, FontId, Painter, Pos2, Rect, Shape, Stroke,
};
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
const COLORS: [Col; 8] = [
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
    COLORS[i % 8]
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
        format!("{}…", s.chars().take(n - 1).collect::<String>())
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
    pub(super) fn paint(&mut self, ctx: &egui::Context) {
        egui::CentralPanel::default()
            .frame(egui::Frame::NONE.fill(BG))
            .show(ctx, |ui| {
                let s = Surface::new(ui, self.confirm.is_some() || self.help || self.edit_title);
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
                    Some(d) => format!("{:.1} kHz   /   STEREO", d.rate as f32 / 1000.),
                    None => "NO AUDIO DEVICE".into(),
                };
                s.light(20., bottom + 15., self.device.is_some(), false);
                s.text(36., bottom + 15., &info, 12., DIM);
                s.text(
                    LEFT,
                    bottom + 15.,
                    &short(&self.status, ((w - LEFT - 145.) / 7.6) as usize),
                    13.,
                    DIM,
                );
                s.mono(rect(w - 134., bottom, 120., 30.), "v0.1.0   RUST", 12., DIM);
                if !s.down && !s.erase {
                    self.drag = None
                }
                if s.blocked {
                    s.fill(rect(0., 0., w, s.h), Col::from_black_alpha(155), 0.)
                }
            });
        self.modal(ctx);
    }
    fn modal(&mut self, ctx: &egui::Context) {
        let pop = |name| {
            egui::Window::new(name)
                .resizable(false)
                .collapsible(false)
                .anchor(Align2::CENTER_CENTER, vec2(0., 0.))
        };
        if let Some(action) = self.confirm {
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
                        }
                    }
                });
            });
        } else if self.edit_title {
            pop("Project name").show(ctx, |ui| {
                let response = ui.add(egui::TextEdit::singleline(&mut self.title).char_limit(48));
                response.request_focus();
                if ui.button("Apply").clicked() || ctx.input(|i| i.key_pressed(egui::Key::Enter)) {
                    self.before();
                    self.project.title = self.title.trim().to_owned();
                    if self.project.title.is_empty() {
                        self.project.title = "Untitled".into()
                    }
                    self.edit_title = false;
                }
                if ui.button("Cancel").clicked() || ctx.input(|i| i.key_pressed(egui::Key::Escape))
                {
                    self.edit_title = false
                }
            });
        } else if self.help {
            pop("Music Project     /     Quick guide").show(ctx, |ui| {
                ui.set_width(455.);
                for (key, help) in [
                    ("Space / Home", "Play or pause / Stop and rewind"),
                    ("F5 / F6 / F7 / F9", "Playlist / Rack / Piano Roll / Mixer"),
                    ("Ctrl S / Ctrl Shift S", "Save / Save As"),
                    ("Ctrl O / N / E", "Open / New / Export PAT or SONG"),
                    ("Ctrl Z / Y", "Undo / Redo"),
                    ("Z S X D C V G B H N J M", "Play the selected channel"),
                    (
                        "Browser",
                        "Preview with a click, add with +, replace with right-click.",
                    ),
                    ("Rack", "Paint steps. Right-click to erase or solo a light."),
                    (
                        "Piano Roll",
                        "Drag to draw. Move notes or drag their right edge.",
                    ),
                    (
                        "Playlist",
                        "Click or drag to paint bars. Right-click to erase.",
                    ),
                    ("Knobs", "Drag up or down. Double-click to reset."),
                    ("WAV", "Drop a sample up to 30 seconds to add a track."),
                ] {
                    ui.add_space(6.);
                    ui.colored_label(ORANGE, key);
                    ui.label(help);
                }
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
            self.edit_title = true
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
            if s.button(rect(LEFT + 54. * i as f32, 20., 52., 33.), name, PANEL, FG) {
                self.act(*a)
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
        let max = w - 164.;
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
        if s.small(
            rect(w - 138., 18., 118., 36.),
            if self.exporting.is_some() {
                "Rendering…"
            } else {
                "Export WAV"
            },
            true,
        ) {
            self.act(Action::Export)
        }
        s.line(0., HEADER - 1., w, HEADER - 1., EDGE, 1.);
    }
    fn library(&mut self, s: &Surface, bottom: f32) {
        s.fill(rect(0., HEADER, SIDEBAR, bottom - HEADER), PANEL, 0.);
        s.text(20., 101., "Browser", 18., FG);
        if s.button(rect(152., 87., 34., 29.), "?", RAISED, DIM) {
            self.help = true
        }
        let dy = ((bottom - 258.) / 12.).clamp(28., 45.);
        for (i, sound) in BANK.iter().copied().enumerate() {
            let y = NAV + 29. + dy * i as f32 + if i >= 6 { 37. } else { 0. };
            if i == 0 || i == 6 {
                s.text(
                    20.,
                    y - 16.,
                    if i == 0 { "DRUMS" } else { "INSTRUMENTS" },
                    12.,
                    DIM,
                )
            }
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
            if s.button(
                rect(163., y + 2., 27., dy - 4.),
                "+",
                if s.over(row) { EDGE } else { PANEL },
                DIM,
            ) {
                self.add_track(Track::new(sound))
            } else if s.over(row) && s.right {
                self.before();
                self.project.set_sound(self.track, Track::new(sound));
                self.select(self.track);
                self.seek(self.step);
                self.preview(sound.root());
                self.status = format!("Changed sound to {}   /   Ctrl Z to undo", sound.name());
            } else if s.over(row) && s.clicked {
                self.preview = Some(Audition::Bank(i));
                self.status = format!(
                    "{} • Use + to add or right-click a sound to replace the selected channel",
                    sound.name()
                )
            }
        }
        if s.button(rect(16., bottom - 53., 172., 36.), "Import WAV", RAISED, FG) {
            self.act(Action::Import)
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
        if s.w > 1140. {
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
        if s.small(rect(x, 85., 30., 32.), "<", false) {
            self.choose(
                (self.pattern + self.project.patterns.len() - 1) % self.project.patterns.len(),
            )
        }
        s.center(
            rect(x + 30., 85., 110., 32.),
            &format!("Pattern {:02}", self.pattern + 1),
            15.,
            FG,
        );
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
    fn rack(&mut self, s: &Surface, bottom: f32) {
        let x = LEFT + 220.;
        let width = s.w - 20. - x;
        let cw = width / 16.;
        let top = NAV + 37.;
        let rows_height = bottom - top - 48.;
        let count = self.project.tracks.len().min(8);
        self.mixer_scroll(s, rect(LEFT, top, s.w - LEFT, rows_height), count);
        let h = rows_height / count as f32;
        for (dx, label) in [(0., "ON"), (32., "VOL"), (84., "CHANNEL")] {
            s.text(LEFT + dx, NAV + 20., label, 12., DIM)
        }
        for j in 0..16 {
            let r = rect(x + cw * j as f32, NAV + 4., cw, 30.);
            let active = self.transport.running && self.step % 16 == j;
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
                self.seek(j)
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
                &short(&self.project.tracks[i].name, 16),
                if selected {
                    tint(RAISED, c, 0.2)
                } else {
                    RAISED
                },
                if selected { c } else { FG },
            ) {
                self.select(i);
                self.preview(self.project.tracks[i].sound.root());
                if s.double {
                    self.goto(View::Piano);
                    return;
                }
            }
            s.fill(rect(button.min.x, button.min.y + 2., 3.5, hh - 4.), c, 2.);
            // Once the part contains pitched or sustained notes, show its score instead
            // of mapping an entire chord to a single destructive toggle.
            let notes = &self.project.patterns[self.pattern].notes;
            let root = self.project.tracks[i].sound.root();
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
                    let ratio = if high == low {
                        0.5
                    } else {
                        (high - n.key) as f32 / (high - low) as f32
                    };
                    let yy = clip.top() + 4. + (clip.height() - 11.) * ratio;
                    s.fill(
                        rect(x + cw * n.step as f32 + 4., yy, cw * n.len as f32 - 8., 3.4),
                        tint(DARK, c, if on { 0.96 } else { 0.38 }),
                        1.,
                    );
                }
                if self.transport.running {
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
                let active = self.project.patterns[self.pattern].at(i, j);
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
                            let root = self.project.tracks[i].sound.root();
                            self.project.patterns[self.pattern].pad(i, j, root, paint);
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
                if self.transport.running && self.step % 16 == j as usize {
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
        if s.button(rect(s.w - 422., y, 110., 31.), "Clear channel", BG, DIM) {
            self.before();
            self.project.patterns[self.pattern]
                .notes
                .retain(|n| n.track != self.track);
        }
        if s.button(rect(s.w - 307., y, 109., 31.), "Fill every 4", RAISED, FG) {
            self.before();
            let key = self.project.tracks[self.track].sound.root();
            for step in (0..STEPS).step_by(4) {
                self.project.patterns[self.pattern].pad(self.track, step, key, true)
            }
        }
        let r = rect(s.w - 181., y, 161., 31.);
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
        let index = self.track;
        let c = color(index);
        let w = s.w - LEFT - 20.;
        s.fill(rect(SIDEBAR + 1., y, s.w - SIDEBAR, 164.), PANEL, 0.);
        s.line(SIDEBAR, y, s.w, y, EDGE, 1.);
        let name = short(&self.project.tracks[index].name, 20);
        s.fill(rect(LEFT, y + 17., 4., 17.), c, 2.);
        s.text(LEFT + 14., y + 25., &name, 16., FG);
        let sw = w * 0.34;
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
            self.preview(t.sound.root())
        }
        if s.small(rect(LEFT + sw - 81., y + 12., 81., 28.), "Preview", false) {
            self.preview(self.project.tracks[index].sound.root())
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
        s.text(x + 6., y + 25., "CHANNEL CONTROLS", 12., DIM);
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
            self.select(index.min(self.project.tracks.len() - 1));
            self.status = "Removed channel across all patterns   /   Ctrl Z to undo".into();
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
    fn piano(&mut self, s: &Surface, bottom: f32) {
        let color = color(self.track);
        let x = LEFT + 67.;
        let top = NAV + 78.;
        let width = s.w - x - 20.;
        let cw = width / 16.;
        let vh = 80.;
        let h = bottom - top - vh;
        let rh = h / 18.;
        s.text(
            LEFT,
            NAV + 24.,
            &short(&self.project.tracks[self.track].name, 18),
            17.,
            color,
        );
        for (i, label) in ["− Oct", "+ Oct"].iter().enumerate() {
            if s.small(
                rect(LEFT + 154. + i as f32 * 62., NAV + 10., 56., 29.),
                label,
                false,
            ) {
                self.top = (self.top as i32 + if i == 0 { -12 } else { 12 }).clamp(29, 107) as u8
            }
        }
        s.text(
            LEFT + 300.,
            NAV + 25.,
            "Draw or drag notes    /    Right-click to erase",
            14.,
            DIM,
        );
        if s.button(
            rect(s.w - 134., NAV + 10., 114., 29.),
            "Clear notes",
            RAISED,
            FG,
        ) {
            self.before();
            self.project.patterns[self.pattern]
                .notes
                .retain(|n| n.track != self.track)
        }
        let field = rect(x, top, width, h);
        if s.over(field) && s.wheel != 0. {
            self.top = (self.top as i32 + if s.wheel > 0. { 3 } else { -3 }).clamp(29, 107) as u8;
        }
        for row in 0..18 {
            let note = self.top - row;
            let y = top + row as f32 * rh;
            let name = keyname(note);
            let black = name.contains('#');
            let key = rect(LEFT, y, x - LEFT - 2., rh - 1.);
            s.fill(
                key,
                if s.hover(key) {
                    color
                } else if black {
                    hex(0x303847)
                } else {
                    hex(0xd5dce7)
                },
                1.,
            );
            s.mono(key, &name, 12., if black { FG } else { DARK });
            if s.over(key) && s.pressed {
                self.preview(note)
            }
            s.fill(
                rect(x, y, width, rh - 1.),
                if black { hex(0x1c222b) } else { hex(0x252c37) },
                0.,
            );
            if note % 12 == 0 {
                s.line(x, y + rh - 1., x + width, y + rh - 1., hex(0x4a5667), 1.)
            }
        }
        let vel = rect(x, top + h + 7., width, 60.);
        s.text(LEFT, vel.center().y, "Velocity", 13., DIM);
        s.fill(vel, PANEL, 0.);
        for col in 0..16 {
            let l = x + col as f32 * cw;
            s.line(
                l,
                top,
                l,
                bottom - 13.,
                if col % 4 == 0 { hex(0x4e5a69) } else { EDGE },
                1.,
            );
            let r = rect(l, top - 29., cw, 28.);
            let now = self.transport.running && self.step % 16 == col;
            s.mono(
                r,
                &format!("{:02}", col + 1),
                13.,
                if now { ORANGE } else { DIM },
            );
            if s.hover(r) && s.clicked {
                self.transport.mode = Mode::Pattern(self.pattern);
                self.seek(col)
            }
            if now {
                s.line(l + 1., top, l + 1., bottom - 13., ORANGE, 2.)
            }
        }
        let point = |pos: Pos2| {
            (
                ((pos.x - x) / cw).floor().clamp(0., 15.) as u8,
                self.top - ((pos.y - top) / rh).floor().clamp(0., 17.) as u8,
            )
        };
        let mut hover = None;
        let (col, key) = point(s.mouse);
        for layer in [false, true] {
            for (i, &n) in self.project.patterns[self.pattern].notes.iter().enumerate() {
                if (n.track == self.track) != layer {
                    continue;
                }
                if layer {
                    let bar = rect(
                        x + cw * n.step as f32 + 1.,
                        vel.bottom() - vel.height() * n.velocity as f32 / 127.,
                        cw - 3.,
                        vel.height() * n.velocity as f32 / 127.,
                    );
                    s.fill(bar, tint(PANEL, color, 0.6), 2.);
                    s.line(bar.left(), bar.top(), bar.right(), bar.top(), color, 3.);
                }
                if n.key > self.top || n.key <= self.top - 18 {
                    continue;
                }
                let r = rect(
                    x + cw * n.step as f32 + 1.,
                    top + rh * (self.top - n.key) as f32 + 1.,
                    cw * n.len as f32 - 2.,
                    rh - 2.,
                );
                if layer && s.over(r) {
                    let resize = s.mouse.x >= r.right() - 10.;
                    hover = Some((i, n, resize));
                    s.p.ctx().set_cursor_icon(if resize {
                        CursorIcon::ResizeHorizontal
                    } else {
                        CursorIcon::Grab
                    })
                }
                s.fill(
                    r,
                    if layer {
                        tint(PANEL, color, 0.54 + 0.46 * n.velocity as f32 / 127.)
                    } else {
                        hex(0x394251)
                    },
                    3.,
                );
                if layer {
                    s.text(r.left() + 5., r.center().y, &keyname(n.key), 12., DARK);
                    s.line(
                        r.right() - 4.,
                        r.top() + 3.,
                        r.right() - 4.,
                        r.bottom() - 3.,
                        Col::from_black_alpha(65),
                        2.,
                    )
                }
            }
        }
        if s.over(field) {
            if s.right {
                if let Some((i, _, _)) = hover {
                    self.before();
                    self.project.patterns[self.pattern].notes.remove(i);
                }
            } else if s.pressed {
                self.before();
                let (index, base, resize) = if let Some(v) = hover {
                    v
                } else {
                    let n = Note::new(self.track, col, key, 1);
                    let a = &mut self.project.patterns[self.pattern];
                    a.notes.push(n);
                    (a.notes.len() - 1, n, true)
                };
                self.drag = Some(Drag::Note {
                    index,
                    base,
                    from: (col, key),
                    resize,
                });
                self.preview(key);
            }
        }
        if s.over(vel) && s.pressed {
            self.before();
            self.drag = Some(Drag::Velocity)
        }
        if s.down || s.pressed {
            match self.drag {
                Some(Drag::Note {
                    index,
                    base,
                    from,
                    resize,
                }) => {
                    if let Some(n) = self.project.patterns[self.pattern].notes.get_mut(index) {
                        let old = *n;
                        if resize {
                            n.len = col.saturating_sub(n.step) + 1
                        } else {
                            n.step = (base.step as i32 + col as i32 - from.0 as i32)
                                .clamp(0, 16 - base.len as i32)
                                as u8;
                            n.key =
                                (base.key as i32 + key as i32 - from.1 as i32).clamp(12, 107) as u8;
                        }
                        let k = n.key;
                        if old != *n {
                            self.touch();
                            if old.key != k {
                                self.preview(k)
                            }
                        }
                    }
                }
                Some(Drag::Velocity) => {
                    for n in &mut self.project.patterns[self.pattern].notes {
                        if n.step == col && n.track == self.track {
                            n.velocity = ((vel.bottom() - s.mouse.y) / vel.height() * 127.)
                                .clamp(1., 127.) as u8
                        }
                    }
                    self.touch()
                }
                _ => {}
            }
        }
    }

    fn playlist(&mut self, s: &Surface, bottom: f32) {
        let x = LEFT + 97.;
        let width = s.w - x - 20.;
        let cw = width / 8.;
        let top = NAV + 82.;
        let h = (bottom - top - 20.) / LANES as f32;
        let id = self.pattern;
        s.text(
            LEFT,
            NAV + 24.,
            &format!("Pattern {:02}", id + 1),
            16.,
            color(id),
        );
        s.text(
            LEFT + 120.,
            NAV + 24.,
            "Paint bars with left drag    /    Erase with right drag",
            14.,
            DIM,
        );
        let area = rect(x, top, width, h * 8.);
        let back = s.small(rect(s.w - 236., NAV + 10., 32., 29.), "<", false);
        let forward = s.small(rect(s.w - 52., NAV + 10., 32., 29.), ">", false);
        if back || s.over(area) && s.wheel > 0. {
            self.first_bar = self.first_bar.saturating_sub(8)
        }
        if forward || s.over(area) && s.wheel < 0. {
            self.first_bar = (self.first_bar + 8).min(BARS - 8)
        }
        s.center(
            rect(s.w - 204., NAV + 10., 152., 29.),
            &format!("Bars {} – {}", self.first_bar + 1, self.first_bar + 8),
            14.,
            FG,
        );
        for j in 0..8 {
            let b = self.first_bar + j;
            let r = rect(x + cw * j as f32, top - 29., cw, 26.);
            s.mono(
                r,
                &format!("{:02}", b + 1),
                13.,
                if self.step / 16 == b { ORANGE } else { DIM },
            );
            if s.hover(r) && s.clicked {
                self.transport.mode = Mode::Song;
                self.seek(b * 16)
            }
        }
        for lane in 0..LANES {
            let y = top + lane as f32 * h;
            let label = rect(LEFT, y, 95., h - 2.);
            s.fill(label, RAISED, 3.);
            s.center(label, &format!("Track {}", lane + 1), 14., FG);
            for j in 0..8 {
                let b = self.first_bar + j;
                let r = rect(x + cw * j as f32, y, cw - 2., h - 2.);
                s.fill(r, if j % 2 == 0 { PANEL } else { hex(0x202631) }, 2.);
                for k in 1..4 {
                    let l = r.left() + k as f32 * cw / 4.;
                    s.line(l, r.top(), l, r.bottom(), RAISED, 0.8)
                }
                let clip = self.project.arrangement[lane][b];
                if let Some(i) = clip {
                    let col = color(i);
                    s.fill(r, tint(PANEL, col, 0.16), 4.);
                    s.fill(rect(r.left(), y, r.width(), 20.), col, 3.);
                    s.text(
                        r.left() + 6.,
                        y + 10.,
                        &format!("Pat {:02}", i + 1),
                        13.,
                        DARK,
                    );
                    for n in &self.project.patterns[i].notes {
                        let dx = (r.width() - 6.) / 16.;
                        let l = r.left() + 3. + dx * n.step as f32;
                        let y = y
                            + 24.
                            + (h - 34.) * (n.track as f32 / self.project.tracks.len() as f32);
                        s.fill(rect(l, y, (dx * n.len as f32 - 1.).max(1.), 2.), col, 0.)
                    }
                }
                if s.hover(r) {
                    s.edge(r, color(id));
                    if s.pressed || s.right {
                        self.before();
                        self.drag = Some(Drag::Clip(!s.right));
                    }
                    if let Some(Drag::Clip(on)) = self.drag {
                        if s.down || s.pressed || s.right || s.erase {
                            self.project.arrangement[lane][b] = if on { Some(id) } else { None };
                            self.touch()
                        }
                    }
                }
            }
        }
        if self.transport.running
            && self.transport.mode == Mode::Song
            && (self.first_bar..self.first_bar + 8).contains(&(self.step / 16))
        {
            let l = x + (self.step - self.first_bar * 16) as f32 * cw / 16.;
            s.line(l, top, l, bottom - 20., ORANGE, 2.);
        }
    }
    fn mixer(&mut self, s: &Surface, bottom: f32) {
        s.text(LEFT, NAV + 24., "Mixer inserts", 16., FG);
        s.text(
            LEFT + 142.,
            NAV + 24.,
            "Drag faders to mix    /    Click a channel to edit its sound",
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
            s.mono(
                rect(x, y + 5., cw, 22.),
                &if master {
                    "MAIN".into()
                } else {
                    format!("FX {:02}", i + 1)
                },
                12.,
                DIM,
            );
            let name = if master {
                "Master".to_string()
            } else {
                short(&self.project.tracks[i].name, ((cw - 10.) / 7.8) as usize)
            };
            let nr = rect(x, y + 28., cw, 25.);
            s.center(nr, &name, 14., c);
            if s.hover(nr) && s.clicked && !master {
                self.select(i)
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
            if s.over(fader) && s.pressed {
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
