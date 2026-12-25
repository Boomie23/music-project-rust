use super::*;

fn lane(t: &Track, pan: bool) -> (&Lane, i16) {
    if pan {
        (&t.pan_lane, t.pan as i16)
    } else {
        (&t.level_lane, t.level as i16)
    }
}

impl Studio {
    /// Interpolate between input events so fast gestures do not skip old points.
    /// Snapshot once, on the first change, even when the stroke starts in empty space.
    fn stroke(&mut self, step: usize, value: i16) {
        let Some(Drag::Automation {
            track,
            pan,
            last,
            value: previous,
            erase,
            mut changed,
        }) = self.drag
        else {
            return;
        };
        if track != self.track || pan != self.automation_pan {
            return;
        }
        let span = step.abs_diff(last);
        let mut edited = false;
        for i in 0..=span {
            let at = if step >= last { last + i } else { last - i };
            let v = if span == 0 {
                value
            } else {
                (previous as f32 + (value - previous) as f32 * i as f32 / span as f32).round()
                    as i16
            };
            let next = (!erase).then_some(v);
            let (curve, _) = lane(&self.project.tracks[track], pan);
            let points = &curve.0;
            let old = points
                .binary_search_by_key(&at, |p| p.step)
                .ok()
                .map(|j| points[j].value);
            if old == next {
                continue;
            }
            if !changed {
                self.before();
                changed = true;
            }
            let t = &mut self.project.tracks[track];
            if pan {
                t.pan_lane.edit(at, next);
            } else {
                t.level_lane.edit(at, next);
            }
            edited = true;
        }
        if edited {
            self.touch();
        }
        self.drag = Some(Drag::Automation {
            track,
            pan,
            last: step,
            value,
            erase,
            changed,
        });
    }

    pub(super) fn playlist_automation(&mut self, s: &Surface, r: Rect) {
        let top = r.top();
        let count = self.project.tracks.len();
        if s.small(rect(LEFT, top, 26., 24.), "<", false) {
            self.select((self.track + count - 1) % count);
        }
        if s.small(rect(LEFT + 67., top, 26., 24.), ">", false) {
            self.select((self.track + 1) % count);
        }
        let accent = color(self.track);
        s.mono(
            rect(LEFT + 26., top, 41., 24.),
            &format!("{:02}", self.track + 1),
            14.,
            accent,
        );
        s.center(
            rect(LEFT, top + 24., 93., 24.),
            &short(&self.project.tracks[self.track].name, 10),
            13.,
            FG,
        );
        if s.small(
            rect(LEFT, top + 50., 93., 28.),
            "Volume",
            !self.automation_pan,
        ) {
            self.automation_pan = false;
        }
        if s.small(rect(LEFT, top + 84., 93., 28.), "Pan", self.automation_pan) {
            self.automation_pan = true;
        }
        let pan = self.automation_pan;
        let min = if pan { -100. } else { 0. };
        let first = self.first_bar * 16;
        let steps = self.visible_bars * 16;
        let end = first + steps;
        let dx = r.width() / steps as f32;
        let grid = rect(r.left(), top + 24., r.width(), r.height() - 30.);
        let x = |step: usize| grid.left() + (step - first) as f32 * dx;
        let y = |v: f32| grid.bottom() - (v - min) / (100. - min) * grid.height();
        s.fill(r, DARK, 4.);
        for step in (first..end).step_by(4) {
            s.line(
                x(step),
                grid.top(),
                x(step),
                grid.bottom(),
                if step % 16 == 0 { EDGE } else { PANEL },
                1.,
            );
        }
        s.line(grid.left(), y(0.), grid.right(), y(0.), DIM, 0.75);
        let mut hint = "SONG   /   Drag to draw   ·   Right-drag to erase".to_owned();
        if s.over(r) {
            let step = first + (((s.mouse.x - grid.left()) / dx).round() as usize).min(steps - 1);
            let v = (min + (grid.bottom() - s.mouse.y) / grid.height() * (100. - min))
                .round()
                .clamp(min, 100.) as i16;
            if s.pressed || s.right {
                self.drag = Some(Drag::Automation {
                    track: self.track,
                    pan,
                    last: step,
                    value: v,
                    erase: s.right,
                    changed: false,
                });
            }
            if matches!(self.drag, Some(Drag::Automation { .. })) {
                self.stroke(step, v);
            }
            s.p.ctx().set_cursor_icon(CursorIcon::Crosshair);
            s.line(x(step), grid.top(), x(step), grid.bottom(), FG, 0.75);
            hint = format!(
                "Bar {}   /   Step {}   /   {v}%    ·    Right-drag to erase",
                step / 16 + 1,
                step % 16 + 1
            );
        }
        let (points, base) = lane(&self.project.tracks[self.track], pan);
        s.text(
            r.left() + 6.,
            top + 10.,
            &format!("{hint}     /     {} points", points.0.len()),
            12.,
            DIM,
        );
        let mut last = pos2(x(first), y(points.at(first, base)));
        for p in points.0.iter().filter(|p| (first..end).contains(&p.step)) {
            let pos = pos2(x(p.step), y(p.value as f32));
            s.p.line_segment([last, pos], (1.7, accent));
            s.p.circle_filled(pos, 2.7, accent);
            last = pos;
        }
        s.p.line_segment([last, pos2(x(end), y(points.at(end, base)))], (1.7, accent));
    }
}
