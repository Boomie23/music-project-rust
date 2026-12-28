use super::*;

#[cfg(windows)]
mod range;
#[cfg(windows)]
pub(crate) use range::AutomationCopy;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum AutomationTarget {
    Volume,
    Pan,
    #[cfg(windows)]
    Internal(usize),
    #[cfg(windows)]
    External(usize),
}

impl AutomationTarget {
    fn read(self, t: &Track) -> Option<(&Lane, i16)> {
        Some(match self {
            Self::Volume => (&t.level_lane, t.level.into()),
            Self::Pan => (&t.pan_lane, t.pan.into()),
            #[cfg(windows)]
            Self::Internal(i) => {
                let slot = t.chain.get(i)?;
                (&slot.mix_lane, slot.mix.into())
            }
            #[cfg(windows)]
            Self::External(i) => {
                let slot = t.external.get(i)?;
                (&slot.mix, slot.effect.wet.into())
            }
        })
    }

    fn write(self, t: &mut Track) -> Option<&mut Lane> {
        Some(match self {
            Self::Volume => &mut t.level_lane,
            Self::Pan => &mut t.pan_lane,
            #[cfg(windows)]
            Self::Internal(i) => &mut t.chain.get_mut(i)?.mix_lane,
            #[cfg(windows)]
            Self::External(i) => &mut t.external.get_mut(i)?.mix,
        })
    }
}

impl Studio {
    /// Interpolate between input events so fast gestures do not skip old points.
    /// Snapshot once, on the first change, even when the stroke starts in empty space.
    fn stroke(&mut self, step: usize, value: i16) {
        let Some(Drag::Automation {
            track,
            target,
            last,
            value: previous,
            erase,
            mut changed,
        }) = self.drag
        else {
            return;
        };
        if track != self.track || target != self.automation_target {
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
            let Some((curve, _)) = target.read(&self.project.tracks[track]) else {
                return;
            };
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
            if let Some(curve) = target.write(&mut self.project.tracks[track]) {
                curve.edit(at, next);
            }
            edited = true;
        }
        if edited {
            self.touch();
        }
        self.drag = Some(Drag::Automation {
            track,
            target,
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
        if self
            .automation_target
            .read(&self.project.tracks[self.track])
            .is_none()
        {
            self.automation_target = AutomationTarget::Volume;
        }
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
            self.automation_target == AutomationTarget::Volume,
        ) {
            self.automation_target = AutomationTarget::Volume;
        }
        if s.small(
            rect(LEFT, top + 84., 93., 28.),
            "Pan",
            self.automation_target == AutomationTarget::Pan,
        ) {
            self.automation_target = AutomationTarget::Pan;
        }
        s.fill(r, DARK, 4.);
        #[cfg(windows)]
        self.automation_header(s, r);
        let target = self.automation_target;
        let pan = target == AutomationTarget::Pan;
        let min = if pan { -100. } else { 0. };
        let first = self.first_bar * 16;
        let steps = self.visible_bars * 16;
        let end = first + steps;
        let dx = r.width() / steps as f32;
        let grid = rect(r.left(), top + 24., r.width(), r.height() - 30.);
        let x = |step: usize| grid.left() + (step - first) as f32 * dx;
        let y = |v: f32| grid.bottom() - (v - min) / (100. - min) * grid.height();
        #[cfg(windows)]
        if let Some((a, b)) = self.transport.song_loop {
            let left = (a * 16).max(first);
            let right = (b * 16).min(end);
            if left < right {
                s.fill(
                    rect(x(left), grid.top(), x(right) - x(left), grid.height()),
                    GREEN.gamma_multiply(0.10),
                    0.,
                );
            }
        }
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
        let mut hint = if cfg!(windows) {
            "Drag the ruler for ramps and copying".to_owned()
        } else {
            "SONG   /   Drag to draw   ·   Right-drag to erase".to_owned()
        };
        if s.over(if cfg!(windows) { grid } else { r }) {
            let step = first + (((s.mouse.x - grid.left()) / dx).round() as usize).min(steps - 1);
            let v = (min + (grid.bottom() - s.mouse.y) / grid.height() * (100. - min))
                .round()
                .clamp(min, 100.) as i16;
            if s.pressed || s.right {
                self.drag = Some(Drag::Automation {
                    track: self.track,
                    target,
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
        let Some((points, base)) = target.read(&self.project.tracks[self.track]) else {
            return;
        };
        #[cfg(windows)]
        if self.transport.song_loop.is_none() {
            s.text(
                r.left() + 284.,
                top + 11.,
                &format!("{hint}   /   {} points", points.0.len()),
                12.,
                DIM,
            );
        }
        #[cfg(not(windows))]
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
