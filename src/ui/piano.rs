use super::*;
#[cfg(windows)]
mod navigation;
#[cfg(windows)]
mod stamp;

impl Studio {
    pub(super) fn piano(&mut self, s: &Surface, bottom: f32) {
        let color = color(self.track);
        let x = LEFT + 67.;
        let top = NAV + 78.;
        let width = s.w - x - 20.;
        let steps = self.project.patterns[self.pattern].steps();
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
        let y = NAV + 10.;
        if s.small(
            rect(LEFT + 282., y, 94., 29.),
            &format!("Snap  1/{}", 16 / self.roll.snap),
            false,
        ) {
            self.roll.snap = match self.roll.snap {
                1 => 2,
                2 => 4,
                _ => 1,
            };
            self.roll.cursor = self.roll.grid(self.roll.cursor);
            #[cfg(windows)]
            {
                let (first, _) = self.roll.window.bounds(steps);
                self.roll
                    .window
                    .pan_to(steps, self.roll.snap, self.roll.grid(first) as f32);
            }
        }
        let count = self.roll.selected.len();
        #[cfg(windows)]
        let stamping = self.roll.stamp.is_some();
        #[cfg(not(windows))]
        let stamping = false;
        if s.small(
            rect(LEFT + 382., y, 67., 29.),
            if stamping { "Stamp" } else { "Tools" },
            stamping,
        ) {
            self.note_tools = true;
            #[cfg(windows)]
            if stamping {
                self.stamp_panel();
            }
        }
        if s.w > 1210. {
            s.center(
                rect(LEFT + 455., y, s.w - LEFT - 825., 29.),
                &if count == 0 {
                    "Ctrl+drag to select".into()
                } else {
                    format!("{count} selected")
                },
                13.,
                DIM,
            );
        }
        if s.small(rect(s.w - 368., y, 59., 29.), "All", false) {
            self.select_notes((0, 12), (127, 107));
        }
        if s.small(rect(s.w - 304., y, 59., 29.), "Copy", false) {
            self.copy_notes(s.p.ctx())
        }
        if s.small(rect(s.w - 240., y, 59., 29.), "Paste", false) {
            self.insert_notes(false)
        }
        if s.small(rect(s.w - 176., y, 87., 29.), "Duplicate", false) {
            self.insert_notes(true)
        }
        if s.button(
            rect(s.w - 84., y, 64., 29.),
            "Delete",
            RAISED,
            if count > 0 { FG } else { DIM },
        ) {
            self.delete_notes()
        }
        let field = rect(x, top, width, h);
        #[cfg(windows)]
        if s.small(
            rect(LEFT, top - 29., 63., 26.),
            "Scale",
            self.roll.guide.mode != 0,
        ) {
            self.scale_panel();
        }
        #[cfg(windows)]
        let (first, end) = self.roll_navigation(s, field, steps);
        #[cfg(not(windows))]
        let (first, end) = (0, steps);
        let cw = width / (end - first) as f32;
        if s.over(field)
            && s.wheel != 0.
            && (!cfg!(windows)
                || self.drag.is_none()
                    && s.p
                        .ctx()
                        .input(|i| !i.modifiers.command && !i.modifiers.shift))
        {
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
            let bg = if black { hex(0x1c222b) } else { hex(0x252c37) };
            #[cfg(windows)]
            let bg = if self.roll.guide.mode == 0 {
                bg
            } else if note % 12 == self.roll.guide.root {
                s.fill(
                    rect(key.right() - 4., key.top(), 4., key.height()),
                    GREEN,
                    1.,
                );
                tint(bg, GREEN, 0.22)
            } else if self.roll.guide.contains(note) {
                tint(bg, color, 0.08)
            } else {
                tint(bg, DARK, 0.72)
            };
            s.fill(rect(x, y, width, rh - 1.), bg, 0.);
            if note.is_multiple_of(12) {
                s.line(x, y + rh - 1., x + width, y + rh - 1., hex(0x4a5667), 1.)
            }
        }
        let vel = rect(x, top + h + 7., width, 60.);
        for (i, label) in ["Velocity", "Slide"].iter().enumerate() {
            if s.small(
                rect(LEFT, vel.top() + i as f32 * 30., 63., 27.),
                label,
                self.roll.slides == (i == 1),
            ) {
                self.roll.slides = i == 1;
            }
        }
        s.fill(vel, PANEL, 0.);
        if self.roll.slides {
            s.line(x, vel.center().y, x + width, vel.center().y, DIM, 1.);
        }
        let position = |step: u8| x + (step as f32 - first as f32) * cw;
        for col in first as usize..end as usize {
            let l = position(col as u8);
            s.line(
                l,
                top,
                l,
                bottom - 13.,
                if col % 16 == 0 {
                    DIM
                } else if col % 4 == 0 {
                    hex(0x4e5a69)
                } else {
                    EDGE
                },
                1.,
            );
            let r = rect(l, top - 29., cw, 28.);
            let now = self.transport.running
                && self.transport.mode == Mode::Pattern(self.pattern)
                && self.step == col;
            if col % 16 == 0 || cw >= 23. || col % 4 == 0 && cw >= 10. {
                let label = if steps == 16 {
                    format!("{:02}", col + 1)
                } else if end - first < steps && cw >= 42. {
                    format!("{}.{}", col / 16 + 1, col % 16 + 1)
                } else if col % 16 == 0 {
                    format!("{}", col / 16 + 1)
                } else {
                    "·".into()
                };
                s.mono(
                    r,
                    &label,
                    13.,
                    if now {
                        ORANGE
                    } else if col % 16 == 0 {
                        FG
                    } else {
                        DIM
                    },
                );
            }
            if s.hover(r) && s.clicked {
                self.transport.mode = Mode::Pattern(self.pattern);
                self.roll.cursor = self.roll.grid(col as u8);
                self.seek(self.roll.cursor as usize)
            }
            if now {
                s.line(l + 1., top, l + 1., bottom - 13., ORANGE, 2.)
            }
        }
        if (first..end).contains(&self.roll.cursor) {
            let marker = position(self.roll.cursor);
            s.p.add(Shape::convex_polygon(
                vec![
                    pos2(marker - 4., top - 7.),
                    pos2(marker + 4., top - 7.),
                    pos2(marker, top),
                ],
                GREEN,
                Stroke::NONE,
            ));
        }
        let point = |pos: Pos2| {
            (
                first
                    + ((pos.x - x) / cw)
                        .floor()
                        .clamp(0., (end - first - 1) as f32) as u8,
                self.top - ((pos.y - top) / rh).floor().clamp(0., 17.) as u8,
            )
        };
        let mut hover = None;
        #[cfg(windows)]
        let mut ghost = None;
        let (col, key) = point(s.mouse);
        for layer in [false, true] {
            #[cfg(windows)]
            if !layer && !self.roll.guide.ghosts {
                continue;
            }
            for (i, &n) in self.project.patterns[self.pattern].notes.iter().enumerate() {
                if (n.track == self.track) != layer || n.step >= end || n.step + n.len <= first {
                    continue;
                }
                let selected = layer && self.roll.selected.contains(&i);
                let color = if selected { ORANGE } else { color };
                if layer && n.step >= first {
                    let (origin, value) = if self.roll.slides {
                        (
                            vel.center().y,
                            vel.center().y - vel.height() * n.slide as f32 / 48.,
                        )
                    } else {
                        (
                            vel.bottom(),
                            vel.bottom() - vel.height() * n.velocity as f32 / 127.,
                        )
                    };
                    let bar = rect(
                        position(n.step) + 1.,
                        origin.min(value),
                        cw - 3.,
                        (value - origin).abs(),
                    );
                    s.fill(bar, tint(PANEL, color, 0.6), 2.);
                    s.line(bar.left(), value, bar.right(), value, color, 3.);
                }
                if n.key > self.top || n.key <= self.top - 18 {
                    continue;
                }
                let left = position(n.step.max(first));
                let right = position((n.step + n.len).min(end));
                let tail = n.step + n.len <= end;
                let r = rect(
                    left + 1.,
                    top + rh * (self.top - n.key) as f32 + 1.,
                    right - left - 2.,
                    rh - 2.,
                );
                #[cfg(windows)]
                if !layer && s.over(r) {
                    ghost = Some((n.track, n.key));
                }
                if layer && s.over(r) {
                    let resize = tail && s.mouse.x >= r.right() - 10_f32.min(r.width() * 0.32);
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
                if selected {
                    s.p.rect_stroke(r, 3., Stroke::new(1_f32, FG), egui::StrokeKind::Inside);
                }
                #[cfg(windows)]
                if layer && n.timed() && n.step >= first {
                    let left = position(n.step);
                    for tick in n.pulses() {
                        let at = left + cw * f32::from(tick) / f32::from(TICKS_PER_STEP);
                        s.line(at, r.bottom() - 5., at, r.bottom(), FG, 1.5);
                    }
                }
                if layer && r.width() > 36. {
                    s.text(r.left() + 5., r.center().y, &keyname(n.key), 12., DARK);
                    if !tail {
                        continue;
                    }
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
        #[cfg(windows)]
        if self.roll.slides {
            // Clip the full trajectory so zooming or panning never stretches
            // a partially visible slide to the edges of the viewport.
            let painter = s.p.with_clip_rect(field);
            for n in &self.project.patterns[self.pattern].notes {
                if n.track != self.track || n.slide == 0 || n.step >= end || n.step + n.len <= first
                {
                    continue;
                }
                let y = top + rh * (self.top as f32 - n.key as f32 + 0.5);
                let from = pos2(
                    position(n.step) + cw * f32::from(n.delay_ticks) / f32::from(TICKS_PER_STEP),
                    y,
                );
                let to = pos2(position(n.step + n.len), y - rh * n.slide as f32);
                let stride = cw / f32::from(n.hits);
                for i in 0..n.hits {
                    let start = from + vec2(stride * f32::from(i), 0.);
                    let end = if i + 1 == n.hits {
                        to
                    } else {
                        pos2(start.x + stride, to.y)
                    };
                    painter.line_segment([start, end], Stroke::new(3.5_f32, DARK));
                    painter.line_segment([start, end], Stroke::new(1.5_f32, FG));
                    painter.circle_filled(end, 3., FG);
                }
            }
        }
        let cmd = s.p.ctx().input(|i| i.modifiers.command);
        #[cfg(windows)]
        if matches!(self.drag, Some(Drag::RollPan(_))) || cmd && s.right {
            return;
        }
        #[cfg(windows)]
        if s.over(field) && s.p.ctx().input(|i| i.modifiers.alt) && !cmd && self.drag.is_none() {
            if let Some((track, note)) = ghost {
                s.p.ctx().set_cursor_icon(CursorIcon::PointingHand);
                if s.pressed {
                    self.select(track);
                    self.preview(note);
                    self.status = format!(
                        "Editing channel {:02}   /   {}",
                        track + 1,
                        self.project.tracks[track].name
                    );
                }
            }
            return;
        }
        let snap = self.roll.snap;
        let snapped = self.roll.grid(col);
        #[cfg(windows)]
        if self.draw_stamp(s, field, (first, end), (snapped, key)) {
            return;
        }
        #[cfg(windows)]
        if self.piano_brush(s, field, vel, (col, key), hover.is_none()) {
            return;
        }
        if s.over(field) {
            if s.right {
                #[cfg(not(windows))]
                {
                    self.roll.selected.clear();
                    if let Some((i, _, _)) = hover {
                        self.before();
                        self.project.patterns[self.pattern].notes.remove(i);
                    }
                }
            } else if s.pressed && cmd {
                self.drag = Some(Drag::Lasso {
                    from: (col, key),
                    origin: s.mouse,
                });
            } else if s.pressed {
                #[cfg(windows)]
                let key = if hover.is_none() && self.roll.guide.lock && self.roll.guide.mode != 0 {
                    let pitch = self.roll.guide.nearest(key);
                    if self.project.patterns[self.pattern]
                        .notes
                        .iter()
                        .any(|n| n.track == self.track && n.step == snapped && n.key == pitch)
                    {
                        self.status = "A note already starts there on the snapped key.".into();
                        self.preview(pitch);
                        return;
                    }
                    pitch
                } else {
                    key
                };
                if let Some((i, _, resize)) = hover {
                    if s.p.ctx().input(|i| i.modifiers.shift) {
                        if !self.roll.selected.remove(&i) {
                            self.roll.selected.insert(i);
                        }
                    } else {
                        self.start_note_drag(i, (col, key), resize, false);
                    }
                } else if self.project.patterns[self.pattern].notes.len() >= MAX_NOTES {
                    self.status = "Pattern is full (4096 notes).".into();
                    return;
                } else {
                    self.before();
                    let n = Note::new(self.track, snapped, key, snap);
                    let a = &mut self.project.patterns[self.pattern];
                    let index = a.notes.len();
                    a.notes.push(n);
                    self.start_note_drag(index, (col, key), true, true);
                }
                self.preview(key);
            }
        }
        #[cfg(not(windows))]
        if s.over(vel) && s.right && self.roll.slides {
            self.before();
            for (i, n) in self.project.patterns[self.pattern]
                .notes
                .iter_mut()
                .enumerate()
            {
                if n.step == col
                    && n.track == self.track
                    && (self.roll.selected.is_empty() || self.roll.selected.contains(&i))
                {
                    n.slide = 0;
                }
            }
        }
        #[cfg(not(windows))]
        if s.over(vel) && s.pressed {
            self.before();
            self.drag = Some(Drag::Velocity)
        }
        if s.down || s.pressed || s.p.ctx().input(|i| i.pointer.primary_released()) {
            match self.drag {
                Some(Drag::Lasso { from, origin }) => {
                    self.select_notes(from, (col, key));
                    let area = Rect::from_two_pos(origin, s.mouse).intersect(field);
                    s.fill(area, ORANGE.gamma_multiply(0.12), 1.);
                    s.edge(area, ORANGE);
                }
                Some(Drag::Note {
                    index,
                    from,
                    resize,
                    changed,
                }) => {
                    let old = self.project.patterns[self.pattern].notes[index];
                    let dx = snapped as i16 - self.roll.grid(from.0) as i16;
                    if self.move_notes(dx, key as i16 - from.1 as i16, resize, changed) {
                        self.drag = Some(Drag::Note {
                            index,
                            from,
                            resize,
                            changed: true,
                        });
                        let n = self.project.patterns[self.pattern].notes[index];
                        if n.key != old.key {
                            self.preview(n.key);
                        }
                    }
                }
                #[cfg(not(windows))]
                Some(Drag::Velocity) => {
                    for (i, n) in self.project.patterns[self.pattern]
                        .notes
                        .iter_mut()
                        .enumerate()
                    {
                        if n.step == col && n.track == self.track {
                            if self.roll.slides {
                                if self.roll.selected.is_empty() || self.roll.selected.contains(&i)
                                {
                                    n.slide = (((vel.center().y - s.mouse.y) / vel.height() * 48.)
                                        .round()
                                        as i8)
                                        .clamp(-24, 24);
                                    n.tie = None;
                                    self.status = format!("Slide    /    {:+} semitones", n.slide);
                                }
                                continue;
                            }
                            n.velocity = ((vel.bottom() - s.mouse.y) / vel.height() * 127.)
                                .clamp(1., 127.) as u8;
                        }
                    }
                    self.touch()
                }
                _ => {}
            }
        }
    }
}

impl Studio {
    #[cfg(windows)]
    fn piano_brush(
        &mut self,
        s: &Surface,
        field: Rect,
        lane: Rect,
        (col, key): (u8, u8),
        empty: bool,
    ) -> bool {
        use edit::Brush::*;
        let mods = s.p.ctx().input(|i| i.modifiers);
        let begin = if s.over(field) && s.right {
            Some(Erase)
        } else if s.over(field) && s.pressed && empty && mods.shift && !mods.command {
            Some(Paint)
        } else if s.over(lane) && (s.pressed || s.right) {
            Some(if self.roll.slides { Slide } else { Velocity })
        } else {
            None
        };
        let (brush, reset) = match (self.drag, begin) {
            (Some(Drag::RollBrush { brush, reset, .. }), _) => (brush, reset),
            (None, Some(brush)) => (brush, s.right),
            _ => return false,
        };
        let (at, value) = match brush {
            Paint => (self.roll.grid(col), key.into()),
            Erase => (col, key.into()),
            Slide if reset => (col, 0),
            Velocity if reset => (col, 100),
            Slide => (
                col,
                (((lane.center().y - s.mouse.y) / lane.height() * 48.).round() as i16)
                    .clamp(-24, 24),
            ),
            Velocity => (
                col,
                (((lane.bottom() - s.mouse.y) / lane.height() * 127.).round() as i16).clamp(1, 127),
            ),
        };
        if self.drag.is_none() {
            self.drag = Some(Drag::RollBrush {
                brush,
                last: (at, value),
                changed: false,
                reset,
            });
        } else if matches!(self.drag, Some(Drag::RollBrush { last, .. }) if last == (at, value)) {
            return true;
        }
        if !s.blocked && (!matches!(brush, Paint | Erase) || s.over(field)) {
            self.roll_stroke(at, value);
        }
        true
    }

    pub(super) fn note_tools_panel(&mut self, ui: &mut egui::Ui) {
        use crate::edit::Tool::*;
        ui.set_width(425.);
        let scope = if self.roll.selected.is_empty() {
            format!(
                "Whole channel  ·  {}",
                short(&self.project.tracks[self.track].name, 22)
            )
        } else {
            format!("{} selected notes", self.roll.selected.len())
        };
        ui.colored_label(
            ORANGE,
            format!("{}    /    Snap 1/{}", scope, 16 / self.roll.snap),
        );
        ui.separator();
        #[cfg(windows)]
        ui.horizontal(|ui| {
            if ui.button("Scale and ghosts   Ctrl+K").clicked() {
                self.scale_panel();
            }
            if ui.button("Arpeggiate   Alt+A").clicked() {
                self.arp_panel();
            }
            if ui.button("Focus   Alt+Z").clicked() {
                self.note_tools = false;
                self.focus_notes();
            }
        });
        #[cfg(windows)]
        ui.horizontal(|ui| {
            if ui.button("Slide to next   Ctrl+Shift+L").clicked() {
                self.slide_to_next();
            }
            if ui.button("Timing and rolls   Alt+R").clicked() {
                self.timing_panel();
            }
            if ui.button("Humanize   Alt+H").clicked() {
                self.humanize_panel();
            }
        });
        for (tool, name, help) in [
            (
                Quantize,
                "Quantize   Ctrl+Q",
                "Move starts to the nearest snap line.",
            ),
            (
                Legato,
                "Legato   Ctrl+L",
                "Reach the next distinct note start.",
            ),
            (Chop, "Chop   Ctrl+U", "Repeat notes at the snap interval."),
            (Reverse, "Reverse time", "Mirror timing within the phrase."),
            (Mirror, "Flip pitch", "Exchange high and low pitches."),
            (StrumUp, "Strum up", "Delay higher notes by one step each."),
            (
                StrumDown,
                "Strum down",
                "Delay lower notes by one step each.",
            ),
        ] {
            ui.horizontal(|ui| {
                if ui.add_sized([144., 28.], egui::Button::new(name)).clicked() {
                    self.note_tools = false;
                    self.note_tool(tool);
                }
                ui.label(help);
            });
        }
        ui.separator();
        ui.horizontal(|ui| {
            ui.label("Build a chord above each selected root");
            #[cfg(windows)]
            if ui.button("Stamp   Alt+C").clicked() {
                self.stamp_panel();
            }
        });
        for row in edit::CHORDS.chunks(4) {
            ui.horizontal(|ui| {
                for &(name, intervals) in row {
                    if ui.add_sized([98., 25.], egui::Button::new(name)).clicked() {
                        self.note_tools = false;
                        self.note_tool(Chord(intervals));
                    }
                }
            });
        }
        ui.label("Changes affect all linked copies of the pattern. Ctrl+Z undoes one tool.");
        if ui.button("Cancel   Esc").clicked() {
            self.note_tools = false;
        }
    }
}
