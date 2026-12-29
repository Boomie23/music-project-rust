use super::*;

pub(super) const VISIBLE_LANES: usize = 8;

impl Studio {
    pub(super) fn scroll_lanes(&mut self, delta: isize) {
        let next = self
            .first_lane
            .saturating_add_signed(delta)
            .min(LANES - VISIBLE_LANES);
        if next != self.first_lane && self.drag.is_none() {
            self.first_lane = next;
            self.audio_drop = None;
            #[cfg(windows)]
            self.clips.clear_selection();
            self.status = format!(
                "Playlist lanes {} – {} of {LANES}",
                next + 1,
                next + VISIBLE_LANES
            );
        }
    }

    fn paint_clips(&mut self, lane: usize, bar: usize) {
        let Some(Drag::PaintClips {
            erase,
            lane: from,
            last,
            mut changed,
        }) = self.drag
        else {
            return;
        };
        let first = if from == lane { last } else { bar };
        for d in 0..=bar.abs_diff(first) {
            let b = if bar >= first { first + d } else { first - d };
            let (start, clip) = if erase {
                let Some((start, _)) = self.project.clip_at(lane, b) else {
                    continue;
                };
                (start, None)
            } else {
                if !self.project.can_place(lane, b, self.pattern, None) {
                    continue;
                }
                (b, Some(self.pattern))
            };
            if !changed {
                self.before();
                changed = true;
            }
            self.project.arrangement[lane][start] = clip;
            self.touch();
        }
        self.drag = Some(Drag::PaintClips {
            erase,
            lane,
            last: bar,
            changed,
        });
    }

    pub(super) fn playlist(&mut self, s: &Surface, bottom: f32) {
        let x = LEFT + 97.;
        let show_sections = cfg!(windows) && !self.project.sections.is_empty();
        let top = NAV + 82. + if show_sections { 16. } else { 0. };
        let width = s.w - x - 20.;
        let y = NAV + 10.;
        if s.small(
            rect(s.w - 446., y, 106., 29.),
            "Automation",
            self.automation_open,
        ) {
            self.automation_open = !self.automation_open;
        }
        let reserve = if self.automation_open { 132. } else { 0. };
        let h = (bottom - top - 20. - reserve) / VISIBLE_LANES as f32;
        let area = rect(x, top, width, h * VISIBLE_LANES as f32);
        let labels = rect(LEFT, top, 95., area.height());
        if s.over(labels) && s.wheel != 0. {
            self.scroll_lanes(if s.wheel > 0. { -1 } else { 1 });
        }
        if cfg!(windows) && self.transport.song_loop.is_some() {
            #[cfg(windows)]
            if s.small(rect(LEFT, top - 30., 92., 26.), "Loop WAV", false) && self.drag.is_none() {
                self.export_loop();
            }
        } else {
            if s.small(rect(LEFT, top - 30., 22., 26.), "↑", false) {
                self.scroll_lanes(-(VISIBLE_LANES as isize));
            }
            if s.small(rect(LEFT + 73., top - 30., 22., 26.), "↓", false) {
                self.scroll_lanes(VISIBLE_LANES as isize);
            }
            s.center(
                rect(LEFT + 22., top - 30., 51., 26.),
                &format!(
                    "{}–{}",
                    self.first_lane + 1,
                    self.first_lane + VISIBLE_LANES
                ),
                12.,
                FG,
            );
        }
        let curves = rect(x, area.bottom() + 10., width, 118.);
        let ruler = rect(x, top - 30., width, 28.);
        let section_row = rect(x, top - 54., width, 22.);
        #[cfg(windows)]
        let group_tools = self.group_tools(s, y);
        #[cfg(not(windows))]
        let group_tools = false;
        let id = self.pattern;
        let bars = self.project.patterns[id].bars;
        if !group_tools {
            s.text(
                LEFT,
                y + 14.,
                &format!(
                    "Pat {:02}   ·   {} bar{}",
                    id + 1,
                    bars,
                    if bars == 1 { "" } else { "s" }
                ),
                15.,
                pattern_color(&self.project, id),
            );
            if self.placing_sample() {
                s.text(
                    LEFT + 135.,
                    y + 14.,
                    &format!(
                        "Place WAV   •   Mixer {:02}   •   Esc to finish",
                        self.track + 1
                    ),
                    14.,
                    GREEN,
                );
            } else if let Some((a, b)) = self.transport.song_loop {
                #[cfg(windows)]
                if s.small(rect(LEFT + 276., y, 98., 29.), "Resample", false) {
                    self.resample();
                }
                let width = if cfg!(windows) { 135. } else { 165. };
                if s.button(
                    rect(LEFT + 135., y, width, 29.),
                    &format!("Loop  {} – {}    ×", a + 1, b),
                    GREEN,
                    DARK,
                ) {
                    self.transport.song_loop = None;
                    self.seek(self.step);
                }
            } else if cfg!(windows) {
                #[cfg(windows)]
                {
                    let meter = self.project.meter_at(self.step);
                    let label = format!(
                        "{} BPM  ·  {}/{}  Alt+T",
                        self.project.tempo_at(self.step),
                        meter.beats,
                        meter.unit
                    );
                    if s.small(rect(LEFT + 130., y, 155., 29.), &label, false) {
                        self.conductor_panel(self.step);
                    }
                    if s.small(rect(LEFT + 290., y, 84., 29.), "Sections", false) {
                        self.section_panel(self.step / STEPS as usize);
                    }
                }
            } else if !self.project.tempos.is_empty() || !self.project.meters.is_empty() {
                let meter = self.project.meter_at(self.step);
                s.text(
                    LEFT + 135.,
                    y + 14.,
                    &format!(
                        "{} BPM   •   {}/{}   /   16 steps",
                        self.project.tempo_at(self.step),
                        meter.beats,
                        meter.unit
                    ),
                    14.,
                    GREEN,
                );
            } else {
                s.text(
                    LEFT + 135.,
                    y + 14.,
                    if self.project.audio_clips.is_empty() {
                        "Drop WAV   /   Drag ruler to loop"
                    } else {
                        "Shift-click split  ·  Ctrl-drag copy"
                    },
                    14.,
                    DIM,
                );
            }
        }
        let wheel = (s.over(area)
            || s.over(ruler)
            || show_sections && s.over(section_row)
            || self.automation_open && s.over(curves)
            || self.placing_sample() && (area.contains(s.mouse) || ruler.contains(s.mouse)))
            && s.wheel != 0.
            && self.drag.is_none();
        let cmd = s.p.ctx().input(|i| i.modifiers.command);
        let zoom_out =
            s.small(rect(s.w - 330., y, 30., 29.), "−", false) || wheel && cmd && s.wheel < 0.;
        let zoom_in =
            s.small(rect(s.w - 296., y, 30., 29.), "+", false) || wheel && cmd && s.wheel > 0.;
        let prev = s.small(rect(s.w - 248., y, 32., 29.), "<", false);
        let next = s.small(rect(s.w - 52., y, 32., 29.), ">", false);
        if zoom_out || zoom_in {
            let old = self.visible_bars;
            self.visible_bars = if zoom_in {
                (old / 2).max(4)
            } else {
                (old * 2).min(32)
            };
            let anchor = if wheel {
                ((s.mouse.x - x) / width).clamp(0., 1.)
            } else {
                0.5
            };
            let b = self.first_bar + (anchor * old as f32) as usize;
            self.first_bar = b.saturating_sub((anchor * self.visible_bars as f32) as usize);
        }
        let count = self.visible_bars;
        if prev {
            self.first_bar = self.first_bar.saturating_sub(count);
        }
        if next {
            self.first_bar += count;
        }
        if wheel && !cmd {
            self.first_bar =
                self.first_bar
                    .saturating_add_signed(if s.wheel > 0. { -1 } else { 1 });
        }
        self.first_bar = self.first_bar.min(BARS - count);
        let first = self.first_bar;
        let end = first + count;
        s.center(
            rect(s.w - 216., y, 164., 29.),
            &format!("Bars {} – {}", first + 1, end),
            14.,
            FG,
        );
        let cw = width / count as f32;
        let px = |b: usize| x + (b as f32 - first as f32) * cw;
        #[cfg(windows)]
        if show_sections {
            self.section_strip(s, section_row);
        }
        let bar = first + ((s.mouse.x - x) / cw).floor().clamp(0., (count - 1) as f32) as usize;
        let local_row = (((s.mouse.y - top) / h) as usize).min(VISIBLE_LANES - 1);
        let lane = self.first_lane + local_row;
        let over = s.over(area);
        let dx = cw / STEPS as f32;
        let step = first * 16 + (((s.mouse.x - x) / dx) as usize).min(count * 16 - 1);
        if over {
            self.audio_drop = Some((lane, step));
        }
        let under = self.project.audio_at(lane, step);
        #[cfg(windows)]
        let double_clip = {
            let hit = if over && !cmd {
                under
                    .map(|i| (lane, self.project.audio_clips[i].start))
                    .or_else(|| {
                        self.project
                            .clip_at(lane, bar)
                            .map(|(start, _)| (lane, start * STEPS as usize))
                    })
            } else {
                None
            };
            self.clips.double_click(s, hit)
        };
        #[cfg(not(windows))]
        let double_clip = s.double;
        #[cfg(windows)]
        let timing = s.over(ruler) && s.p.ctx().input(|i| i.modifiers.alt);
        #[cfg(not(windows))]
        let timing = false;
        if s.hover(ruler) {
            if s.right && timing {
                #[cfg(windows)]
                self.section_panel(bar);
            } else if s.right {
                self.transport.song_loop = None;
                self.seek(self.step);
            } else if s.pressed && timing {
                #[cfg(windows)]
                self.conductor_panel(step);
            } else if s.pressed {
                #[cfg(windows)]
                self.set_clip_marker(bar);
                self.transport.mode = Mode::Song;
                self.transport.song_loop = None;
                self.drag = Some(Drag::Ruler(bar));
                self.seek(bar * 16);
            }
        }
        if let Some(Drag::Ruler(anchor)) = self.drag {
            let a = bar.min(anchor);
            let b = bar.max(anchor) + 1;
            if a < self.project.bars() && (bar != anchor || s.p.ctx().input(|i| i.modifiers.shift))
            {
                let range = Some((a, b.min(self.project.bars())));
                if range != self.transport.song_loop {
                    self.transport.song_loop = range;
                    self.seek(a * 16);
                    self.status = if cfg!(windows) {
                        "Ctrl+R exports the loop. Ctrl+E exports the full song.".into()
                    } else {
                        "Looping for playback. Export WAV renders the full song.".into()
                    };
                }
            }
        }
        let pressed = over && (s.pressed || s.right);
        #[cfg(windows)]
        let pressed = pressed && !self.group_press(s, lane, step);
        if pressed {
            if let Some(index) = under {
                self.clip_press(index, step, s);
            } else {
                self.drag = Some(match (self.project.clip_at(lane, bar), s.right) {
                    (Some((start, id)), false) => Drag::MoveClip {
                        lane,
                        start,
                        offset: bar - start,
                        id,
                    },
                    _ => Drag::PaintClips {
                        erase: s.right,
                        lane,
                        last: bar,
                        changed: false,
                    },
                });
            }
        }
        if over {
            self.paint_clips(lane, bar);
        }
        let mut ghost = None;
        if let Some(Drag::MoveClip {
            lane: source,
            start,
            offset,
            id,
        }) = self.drag
        {
            let target = bar.saturating_sub(offset);
            let fits = over
                && self
                    .project
                    .can_place(lane, target, id, Some((source, start)));
            let moved = source != lane || target != start;
            if s.down {
                s.p.ctx().set_cursor_icon(CursorIcon::Grabbing);
                if moved && over {
                    ghost = Some((target, id, fits));
                }
            } else if !s.blocked && over {
                if fits && moved {
                    self.before();
                    self.project.arrangement[source][start] = None;
                    self.project.arrangement[lane][target] = Some(id);
                    self.touch();
                } else if !fits {
                    self.status =
                        "Move cancelled. Leave enough empty bars for the whole clip.".into();
                } else {
                    self.choose(id);
                    if double_clip {
                        #[cfg(windows)]
                        if let Some(first) = self.project.patterns[id].notes.first() {
                            let channel = first.track;
                            if self.project.patterns[id]
                                .notes
                                .iter()
                                .all(|note| note.track == channel)
                            {
                                self.select(channel);
                            }
                        }
                        self.goto(View::Piano);
                    }
                }
            }
        }
        for b in first..end {
            let r = rect(px(b), top - 30., cw, 26.);
            let looping = self
                .transport
                .song_loop
                .is_some_and(|(a, end)| (a..end).contains(&b));
            if looping {
                s.fill(r, tint(PANEL, GREEN, 0.2), 2.);
            }
            if cw > 29. || b % 2 == 0 || b == bar && s.over(ruler) {
                s.mono(
                    r,
                    &format!("{}", b + 1),
                    12.,
                    if self.step / 16 == b {
                        ORANGE
                    } else if looping {
                        GREEN
                    } else {
                        DIM
                    },
                );
            }
        }
        #[cfg(windows)]
        {
            let visible = first * 16..end * 16;
            let tick = |at: usize, y: f32, color| {
                if visible.contains(&at) {
                    let left = x + (at - visible.start) as f32 * dx;
                    s.fill(rect(left, y, dx.clamp(2., 9.), 4.), color, 1.);
                }
            };
            for t in &self.project.tempos {
                tick(t.step, ruler.top(), ORANGE);
            }
            for m in &self.project.meters {
                tick(m.step, ruler.bottom() - 5., GREEN);
            }
            if timing {
                let left = x + (step - visible.start) as f32 * dx;
                let m = self.project.meter_at(step);
                s.line(left, ruler.top(), left, ruler.bottom(), FG, 1.);
                let detail = rect(left.clamp(x, ruler.right() - 240.), ruler.top(), 240., 26.);
                s.fill(detail, RAISED, 4.);
                s.center(
                    detail,
                    &format!(
                        "Bar {}  /  Step {}    ·    {} BPM    ·    {}/{}",
                        bar + 1,
                        step % 16 + 1,
                        self.project.tempo_at(step),
                        m.beats,
                        m.unit
                    ),
                    13.,
                    FG,
                );
            }
        }
        for offset in 0..VISIBLE_LANES {
            let row = self.first_lane + offset;
            let y = top + offset as f32 * h;
            let label = rect(LEFT, y, 95., h - 2.);
            s.fill(label, RAISED, 3.);
            s.center(label, &short(&self.project.lane_names[row], 11), 14., FG);
            if s.hover(label) && (s.double || s.right) {
                self.title = self.project.lane_names[row].clone();
                self.rename = Some(Name::Lane(row));
            }
            for b in first..end {
                let r = rect(px(b), y, cw - 1., h - 2.);
                s.fill(r, if b % 2 == 0 { PANEL } else { hex(0x202631) }, 2.);
                if cw > 55. {
                    for k in 1..4 {
                        let l = r.left() + k as f32 * cw / 4.;
                        s.line(l, r.top(), l, r.bottom(), RAISED, 0.8);
                    }
                }
            }
            for start in first.saturating_sub(MAX_BARS as usize - 1)..end {
                let Some(pid) = self.project.arrangement[row][start] else {
                    continue;
                };
                let pattern = &self.project.patterns[pid];
                let stop = start + pattern.bars as usize;
                if stop <= first {
                    continue;
                }
                let c = pattern_color(&self.project, pid);
                let r = rect(
                    px(start.max(first)),
                    y,
                    px(stop.min(end)) - px(start.max(first)) - 2.,
                    h - 2.,
                );
                s.fill(r, tint(PANEL, c, 0.16), 4.);
                s.fill(rect(r.left(), y, r.width(), 19.), c, 3.);
                let name = if cfg!(windows) && !pattern.name.is_empty() && r.width() > 54. {
                    short(&pattern.name, ((r.width() - 6.) / 7.5) as usize)
                } else if r.width() > 54. {
                    format!("{} {:02}", if start < first { "<" } else { "Pat" }, pid + 1)
                } else {
                    format!("{}", pid + 1)
                };
                s.p.with_clip_rect(r).text(
                    pos2(r.center().x, y + 9.5),
                    Align2::CENTER_CENTER,
                    &name,
                    FontId::proportional(12.),
                    DARK,
                );
                let dx = cw / STEPS as f32;
                for n in &pattern.notes {
                    let l = px(start) + dx * n.step as f32;
                    let right = (l + (dx * n.len as f32 - 1.).max(1.)).min(r.right());
                    let l = l.max(r.left());
                    if l < right {
                        let yy = y
                            + 23.
                            + (h - 31.) * (n.track as f32 / self.project.tracks.len() as f32);
                        s.fill(rect(l, yy, right - l, 2.), c, 0.);
                    }
                }
                if s.over(r) {
                    s.edge(r, c);
                    if !s.down {
                        s.p.ctx().set_cursor_icon(CursorIcon::Grab);
                    }
                }
            }
        }
        let mut audio_ghost = None;
        if let Some(Drag::AudioClip {
            index,
            offset,
            copy,
        }) = self.drag
        {
            if let Some(&current) = self.project.audio_clips.get(index) {
                let clip = AudioClip {
                    lane,
                    start: step.saturating_sub(offset),
                    ..current
                };
                if s.down {
                    s.p.ctx().set_cursor_icon(CursorIcon::Grabbing);
                    if over && clip != current {
                        let fits = self.project.fits_audio(clip, (!copy).then_some(index));
                        audio_ghost = Some((clip, fits));
                    }
                } else if over {
                    if current != clip {
                        self.place_clip(index, clip, copy);
                    } else if double_clip {
                        self.clip_edit = Some((index, current));
                        #[cfg(windows)]
                        {
                            self.clip_process = Default::default();
                        }
                    } else {
                        self.select(clip.track);
                        self.status =
                            "Double-click to edit fades and routing. Right-click removes the clip."
                                .into();
                    }
                }
            }
        }
        #[cfg(windows)]
        if self.placing_sample() {
            audio_ghost = self.place_browser_sample(s, area.contains(s.mouse), lane, step);
        }
        self.draw_audio(s, area, first, dx, h);
        if let Some((clip, fits)) = audio_ghost {
            let l = (x + (clip.start as f32 - first as f32 * 16.) * dx).max(x);
            let r = (x + (clip.end() as f32 - first as f32 * 16.) * dx).min(area.right());
            let bounds = rect(l, top + local_row as f32 * h, (r - l).max(1.), h - 2.);
            let col = if fits { GREEN } else { hex(0xff586c) };
            s.fill(bounds, col.gamma_multiply(0.35), 3.);
            s.edge(bounds, col);
        }
        if over
            && under.is_none()
            && (ghost.is_some() || self.project.clip_at(lane, bar).is_none() && self.drag.is_none())
        {
            let (b, pid, fits) =
                ghost.unwrap_or_else(|| (bar, id, self.project.can_place(lane, bar, id, None)));
            let start = px(b.max(first));
            let w = px((b + self.project.patterns[pid].bars as usize).min(end)) - start;
            let r = rect(start, top + local_row as f32 * h, w - 1., h - 2.);
            let c = if !fits {
                hex(0xff586c)
            } else {
                pattern_color(&self.project, pid)
            };
            s.fill(r, c.gamma_multiply(0.27), 4.);
            s.edge(r, c);
        }
        #[cfg(windows)]
        self.group_overlay(s, area, first, (lane, step));
        if self.automation_open {
            self.playlist_automation(s, curves);
        }
        if self.transport.mode == Mode::Song && (first..end).contains(&(self.step / 16)) {
            let l = x + (self.step - first * 16) as f32 * cw / 16.;
            s.line(l, top, l, bottom - 20., ORANGE, 2.);
        }
    }
}
