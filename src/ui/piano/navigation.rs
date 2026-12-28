use super::*;

impl Studio {
    pub(super) fn roll_navigation(&mut self, s: &Surface, field: Rect, steps: u8) -> (u8, u8) {
        let strip = rect(field.left(), field.top() - 38., field.width(), 8.);
        let area = rect(
            field.left(),
            strip.top(),
            field.width(),
            field.height() + 105.,
        );
        let fraction = ((s.mouse.x - field.left()) / field.width()).clamp(0., 1.);
        let snap = self.roll.snap;
        let window = &mut self.roll.window;
        let (a, b) = window.bounds(steps);
        if self.drag.is_none() && s.over(area) {
            let modifiers = s.p.ctx().input(|i| i.modifiers);
            let wheel = s.p.ctx().input(|i| {
                if s.wheel == 0. && modifiers.shift {
                    i.raw_scroll_delta.x
                } else {
                    s.wheel
                }
            });
            if s.right && (modifiers.command || s.over(strip)) {
                *window = Default::default();
            } else if wheel != 0. && modifiers.command {
                window.zoom(steps, snap, fraction, wheel > 0.);
            } else if wheel != 0. && modifiers.shift {
                window.scroll(steps, snap, -wheel.signum() * 0.25);
            } else if s.over(strip) && s.pressed {
                let at = fraction * steps as f32;
                if b - a == steps {
                    window.zoom(steps, snap, fraction, true);
                }
                let offset = if (a as f32..b as f32).contains(&at) && b - a < steps {
                    at - a as f32
                } else {
                    let (l, r) = window.bounds(steps);
                    (r - l) as f32 * 0.5
                };
                self.drag = Some(Drag::RollPan(offset));
            }
        }
        if let Some(Drag::RollPan(offset)) = self.drag {
            window.pan_to(steps, snap, fraction * steps as f32 - offset);
        }
        let (first, end) = window.bounds(steps);
        if (a, b) != (first, end) {
            self.status = format!(
                "Steps {}–{} of {steps}   /   Shift+wheel to pan   /   Ctrl+right-click to reset",
                first + 1,
                end,
            );
        }
        let unit = field.width() / steps as f32;
        let at = |step: u8| strip.left() + step as f32 * unit;
        s.fill(strip, DARK, 2.);
        for n in self.project.patterns[self.pattern]
            .notes
            .iter()
            .filter(|n| n.track == self.track)
        {
            let y = strip.center().y + (60. - n.key as f32) * 0.055;
            s.line(at(n.step), y, at(n.step + n.len), y, DIM, 1.5);
        }
        let handle = rect(
            at(first),
            strip.top(),
            unit * (end - first) as f32,
            strip.height(),
        );
        let accent = if s.hover(strip) || matches!(self.drag, Some(Drag::RollPan(_))) {
            s.p.ctx().set_cursor_icon(CursorIcon::Grab);
            ORANGE
        } else if steps == end - first {
            DIM
        } else {
            GREEN
        };
        s.fill(handle, accent.gamma_multiply(0.25), 2.);
        s.edge(handle, accent);
        if self.transport.running
            && self.transport.mode == Mode::Pattern(self.pattern)
            && self.step < steps as usize
        {
            let x = at(self.step as u8);
            s.line(x, strip.top(), x, strip.bottom(), ORANGE, 2.);
        }
        (first, end)
    }
}
