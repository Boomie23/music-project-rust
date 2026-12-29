//! Selection, clipboard and drag overlay for the Windows Playlist.
use super::playlist::VISIBLE_LANES;
use super::*;
use music_project::arrange::{Block, Span};

const CLIPBOARD: &str = "Music Project Playlist selection";
const BAR: usize = STEPS as usize;

#[derive(Default)]
pub(crate) struct ClipEditor {
    pub(crate) selected: Block,
    held: Block,
    clipboard: Block,
    marker: usize,
    last_click: Option<(usize, usize)>,
}

impl ClipEditor {
    pub(crate) fn clear_selection(&mut self) {
        self.selected = Block::default();
        self.held = Block::default();
        self.last_click = None;
    }

    // egui counts successive clicks across the entire window. Require both
    // clicks to land on the same placement, even after using a dialog.
    pub(super) fn double_click(&mut self, s: &Surface, hit: Option<(usize, usize)>) -> bool {
        if s.right || s.blocked {
            self.last_click = None;
        }
        if !s.clicked {
            return false;
        }
        let previous = std::mem::replace(&mut self.last_click, hit);
        hit.is_some()
            && hit == previous
            && (s.double
                || s.p.ctx().input(|i| {
                    i.pointer
                        .button_triple_clicked(egui::PointerButton::Primary)
                }))
    }
}

impl Studio {
    fn select_block(&mut self, group: Block) {
        self.clips.selected = group;
        self.status = match self.clips.selected.spans().len() {
            0 => "Ctrl-drag empty space to select clips.".into(),
            n => format!(
                "{n} selected    /    Ctrl B duplicate    /    Ctrl-drag copy    /    Esc clear"
            ),
        };
    }

    fn remove_block(&mut self, cut: bool) {
        match self.clips.selected.removed(&self.project) {
            Ok(next) => {
                let previous = std::mem::replace(&mut self.project, next);
                self.remember(previous);
                self.status = if cut {
                    "Cut clips. Click the ruler and paste with Ctrl V."
                } else {
                    "Removed selected clips. Ctrl Z to undo."
                }
                .into();
            }
            Err(e) => self.status = e,
        }
    }

    fn place_block(&mut self, group: Block, lanes: isize, steps: isize, copy: bool) {
        match group.placed(&self.project, lanes, steps, copy) {
            Ok((next, selected)) => {
                let previous = std::mem::replace(&mut self.project, next);
                self.remember(previous);
                let first = selected.start() / BAR;
                if !(self.first_bar..self.first_bar + self.visible_bars).contains(&first) {
                    self.first_bar = first.min(BARS - self.visible_bars);
                }
                // Follow a moved selection across the edge of the visible rows.
                // Keep the entire selection when it fits in one page.
                let top = selected.spans().map(|s| s.lane).min().unwrap_or(0);
                let end = selected.spans().map(|s| s.lane + 1).max().unwrap_or(top);
                if end - top <= VISIBLE_LANES {
                    self.first_lane = self
                        .first_lane
                        .clamp(end.saturating_sub(VISIBLE_LANES), top);
                }
                self.select_block(selected);
            }
            Err(e) => self.status = e,
        }
    }

    fn duplicate_block(&mut self) {
        let group = self.clips.selected.clone();
        let delta = group.length() as isize;
        self.place_block(group, 0, delta, true);
    }

    fn pattern_variation(&mut self, split: bool) {
        let result = if split {
            self.clips.selected.split_channels(&self.project)
        } else {
            self.clips.selected.unique(&self.project)
        };
        match result {
            Ok((next, selected)) => {
                let first = self.project.patterns.len();
                let count = next.patterns.len() - first;
                let old = std::mem::replace(&mut self.project, next);
                self.remember(old);
                self.choose(first);
                if split {
                    self.select(self.project.patterns[first].notes[0].track);
                }
                self.clips.selected = selected;
                self.status = if split {
                    format!("Split into {count} patterns. Other placements still use the original.")
                } else {
                    format!("Created {count} independent pattern(s). Double-click a clip to edit.")
                };
            }
            Err(message) => self.status = message,
        }
    }

    pub(crate) fn clip_keys(&mut self, ctx: &egui::Context) -> bool {
        use egui::{Event, Key::*};
        if ctx.input(|i| i.key_pressed(Escape))
            && (self.drag.is_none()
                || matches!(
                    self.drag,
                    Some(Drag::ClipBox { .. } | Drag::ClipGroup { .. })
                ))
        {
            self.drag = None;
            self.clips.clear_selection();
            self.status = "Selection cleared".into();
            return true;
        }
        if self.drag.is_some() {
            return false;
        }
        let action = ctx.input(|i| {
            i.events.iter().find_map(|e| match e {
                Event::Copy => Some(C),
                Event::Cut => Some(X),
                Event::Paste(text) if text == CLIPBOARD => Some(V),
                Event::Key {
                    key: key @ (T | M | ArrowLeft | ArrowRight),
                    pressed: true,
                    repeat: false,
                    modifiers: m,
                    ..
                } if m.alt && !m.command && !m.shift => Some(*key),
                Event::Key {
                    key,
                    pressed: true,
                    repeat: false,
                    modifiers: m,
                    ..
                } if m.command
                    && !m.alt
                    && !m.shift
                    && matches!(key, A | B | C | X | V | U | G) =>
                {
                    Some(*key)
                }
                Event::Key {
                    key,
                    pressed: true,
                    modifiers: m,
                    ..
                } if !m.command
                    && !m.alt
                    && !m.shift
                    && matches!(
                        key,
                        Delete
                            | Backspace
                            | ArrowLeft
                            | ArrowRight
                            | ArrowUp
                            | ArrowDown
                            | PageUp
                            | PageDown
                    ) =>
                {
                    Some(*key)
                }
                _ => None,
            })
        });
        let Some(key) = action else { return false };
        match key {
            T => self.conductor_panel(self.step),
            M => self.section_panel(self.step / BAR),
            ArrowLeft | ArrowRight if press_modifiers(ctx, key).is_some_and(|m| m.alt) => {
                self.adjacent_section(key == ArrowRight);
            }
            PageUp => self.scroll_lanes(-(VISIBLE_LANES as isize)),
            PageDown => self.scroll_lanes(VISIBLE_LANES as isize),
            A => self.select_block(Block::region(
                &self.project,
                (0, 0),
                (LANES - 1, SONG_STEPS - 1),
            )),
            V => {
                let group = self.clips.clipboard.clone();
                if group.spans().len() == 0 {
                    self.status = "Copy or cut clips from this project first.".into();
                } else {
                    let start = if group.has_patterns() {
                        group.start() / BAR * BAR
                    } else {
                        group.start()
                    };
                    self.place_block(group, 0, self.clips.marker as isize - start as isize, true);
                }
            }
            _ if self.clips.selected.spans().len() == 0 => {
                self.status = "Ctrl-drag from empty space to select clips.".into();
            }
            B => self.duplicate_block(),
            U => self.pattern_variation(false),
            G => self.pattern_variation(true),
            C | X => {
                self.clips.clipboard = self.clips.selected.clone();
                ctx.copy_text(CLIPBOARD.into());
                self.status = "Copied clips. Click a ruler bar, then Ctrl V to paste.".into();
                if key == X {
                    self.remove_block(true)
                }
            }
            Delete | Backspace => self.remove_block(false),
            ArrowUp | ArrowDown | ArrowLeft | ArrowRight => {
                let group = self.clips.selected.clone();
                let unit = if group.has_patterns() {
                    BAR as isize
                } else {
                    1
                };
                let steps = ((key == ArrowRight) as isize - (key == ArrowLeft) as isize) * unit;
                let lanes = (key == ArrowDown) as isize - (key == ArrowUp) as isize;
                self.place_block(group, lanes, steps, false);
            }
            _ => return false,
        }
        true
    }

    pub(super) fn group_tools(&mut self, s: &Surface, y: f32) -> bool {
        let count = self.clips.selected.spans().len();
        if count == 0 || self.placing_sample() {
            return false;
        }
        let wide = s.w >= 1180.;
        let x = LEFT + if wide { 96. } else { 48. };
        s.text(
            LEFT,
            y + 14.,
            &if wide {
                format!("{count} selected")
            } else {
                format!("× {count}")
            },
            14.,
            ORANGE,
        );
        if s.small(rect(x, y, 78., 29.), "Duplicate", false) {
            self.duplicate_block();
        }
        let offset = if wide { 80. } else { 0. };
        if self.clips.selected.has_patterns() {
            if s.small(
                rect(x + 83., y, 63. + offset * 0.5, 29.),
                if wide { "Make unique" } else { "Unique" },
                false,
            ) {
                self.pattern_variation(false);
            }
            if count == 1
                && s.small(
                    rect(x + 151. + offset * 0.5, y, 58. + offset * 0.5, 29.),
                    if wide { "Split by ch." } else { "Split" },
                    false,
                )
            {
                self.pattern_variation(true);
            }
        }
        if s.small(rect(x + 214. + offset, y, 63., 29.), "Delete", false) {
            self.remove_block(false);
        }
        if s.small(rect(x + 282. + offset, y, 31., 29.), "×", false) {
            self.select_block(Block::default());
        }
        true
    }

    pub(super) fn group_press(&mut self, s: &Surface, lane: usize, step: usize) -> bool {
        let from = (lane, step);
        let m = s.p.ctx().input(|i| i.modifiers);
        if s.right {
            self.clips.clear_selection();
            return false;
        }
        let hit = Block::region(&self.project, from, from);
        if m.command && (m.shift || hit.spans().len() == 0) {
            self.drag = Some(Drag::ClipBox { from });
            return true;
        }
        let selected = self.clips.selected.contains(lane, step);
        if m.command || (selected && !m.shift && self.clips.selected.spans().len() > 1) {
            self.clips.held = if selected {
                self.clips.selected.clone()
            } else {
                hit
            };
            self.drag = Some(Drag::ClipGroup {
                from,
                copy: m.command,
            });
            return true;
        }
        self.clips.selected = hit;
        false
    }

    pub(super) fn group_overlay(
        &mut self,
        s: &Surface,
        area: Rect,
        first: usize,
        at: (usize, usize),
    ) {
        let h = area.height() / VISIBLE_LANES as f32;
        let dx = area.width() / (self.visible_bars * BAR) as f32;
        let x = |step: usize| area.left() + (step as f32 - (first * BAR) as f32) * dx;
        let first_lane = self.first_lane;
        let y = |lane: usize| area.top() + (lane as f32 - first_lane as f32) * h;
        let bounds = |span: Span| {
            Rect::from_min_max(
                pos2(x(span.start), y(span.lane)),
                pos2(x(span.end), y(span.lane + 1) - 2.),
            )
            .intersect(area)
        };
        let draw = |span: Span, color: Col, strength: f32| {
            let r = bounds(span);
            if r.is_positive() {
                s.fill(r, color.gamma_multiply(strength), 3.);
                s.edge(r, color);
            }
        };
        if !s.blocked {
            match self.drag {
                Some(Drag::ClipBox { from }) => {
                    let r = Rect::from_min_max(
                        pos2(x(from.1.min(at.1)), y(from.0.min(at.0))),
                        pos2(x(from.1.max(at.1) + 1), y(from.0.max(at.0) + 1)),
                    );
                    s.fill(r, ORANGE.gamma_multiply(0.13), 1.);
                    s.edge(r, ORANGE);
                    if !s.down {
                        self.select_block(Block::region(&self.project, from, at));
                    }
                }
                Some(Drag::ClipGroup { from, copy }) => {
                    let lanes = at.0 as isize - from.0 as isize;
                    let group = &self.clips.held;
                    let steps = if group.has_patterns() {
                        (at.1 as isize / BAR as isize - from.1 as isize / BAR as isize)
                            * BAR as isize
                    } else {
                        at.1 as isize - from.1 as isize
                    };
                    let moved = lanes != 0 || steps != 0;
                    if s.down {
                        s.p.ctx().set_cursor_icon(CursorIcon::Grabbing);
                        if moved && s.over(area) {
                            let fits = group.fits(&self.project, lanes, steps, copy);
                            let color = if fits { GREEN } else { hex(0xff586c) };
                            for span in group.spans().filter_map(|s| s.shifted(lanes, steps)) {
                                draw(span, color, 0.32);
                            }
                            if !fits {
                                s.p.ctx().set_cursor_icon(CursorIcon::NotAllowed);
                            }
                        }
                    } else {
                        let group = std::mem::take(&mut self.clips.held);
                        if s.over(area) && moved {
                            self.place_block(group, lanes, steps, copy);
                        } else if s.over(area) && copy {
                            let mut selected = std::mem::take(&mut self.clips.selected);
                            selected.toggle(Block::region(&self.project, from, from));
                            self.select_block(selected);
                        } else if s.over(area) {
                            self.select_block(Block::region(&self.project, from, from));
                        }
                    }
                }
                _ => {}
            }
        }
        for span in self.clips.selected.spans() {
            draw(span, ORANGE, 0.12);
        }
        let marker = self.clips.marker;
        if !self.placing_sample()
            && self.clips.clipboard.spans().len() > 0
            && marker >= first * BAR
            && marker < (first + self.visible_bars) * BAR
        {
            s.line(
                x(marker),
                area.top() - 28.,
                x(marker),
                area.bottom(),
                GREEN,
                1.5,
            );
        }
    }

    pub(super) fn set_clip_marker(&mut self, bar: usize) {
        self.clips.marker = bar * BAR;
    }
}
