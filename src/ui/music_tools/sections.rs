use super::*;
use music_project::arrange::Block;

pub(in crate::ui) struct Editor {
    bar: usize,
    text: String,
}

impl Studio {
    pub(in crate::ui) fn section_panel(&mut self, bar: usize) {
        if self.drag.is_some() || self.placing_sample() || self.live.recording() || bar >= BARS {
            return;
        }
        let text = self
            .project
            .sections
            .iter()
            .find(|m| m.bar == bar)
            .map(|m| m.name.clone())
            .unwrap_or_default();
        self.picker = Some(Picker::music(Panel::Sections(Editor { bar, text })));
    }

    pub(in crate::ui) fn adjacent_section(&mut self, forward: bool) {
        if self.placing_sample() {
            return;
        }
        let sections = &self.project.sections;
        let at = |s: &Section| s.bar * STEPS as usize;
        let next = if forward {
            sections.iter().find(|s| at(s) > self.step)
        } else {
            sections.iter().rev().find(|s| at(s) < self.step)
        };
        if let Some(s) = next {
            self.visit_section(s.bar, false);
        } else {
            self.status = "No section in that direction. Press Alt+M to add one.".into();
        }
    }

    fn select_section(&mut self, bar: usize) {
        let (group, skipped) = Block::section(&self.project, bar);
        let n = group.spans().len();
        self.clips.selected = group;
        self.status = if skipped > 0 {
            format!("{n} selected   /   {skipped} skipped across section boundaries")
        } else if n == 0 {
            "No clips inside this section.".into()
        } else {
            format!("{n} selected   /   Ctrl+B repeats the section’s clips and rests")
        };
    }

    fn visit_section(&mut self, bar: usize, looped: bool) {
        let range = self.project.section_range(bar);
        if looped && range.is_none() {
            self.status = "Add clips in this section before looping it.".into();
            return;
        }
        self.transport.mode = Mode::Song;
        self.transport.song_loop = if looped { range } else { None };
        self.set_clip_marker(bar);
        self.seek(bar * STEPS as usize);
        if !(self.first_bar..self.first_bar + self.visible_bars).contains(&bar) {
            self.first_bar = bar.min(BARS - self.visible_bars);
        }
        self.status = if range.is_none() {
            "Beyond the last clip. Choose an earlier section or add a clip.".into()
        } else if looped {
            "Section loop   /   Ctrl+R to export WAV   /   Right-click ruler to clear".into()
        } else {
            "Ctrl-click a name to select clips. Shift-click to loop.".into()
        };
    }

    pub(in crate::ui) fn section_strip(&mut self, s: &Surface, row: Rect) {
        let first = self.first_bar;
        let end = first + self.visible_bars;
        let width = row.width() / self.visible_bars as f32;
        let x = |bar: usize| row.left() + (bar - first) as f32 * width;
        let sections = &self.project.sections;
        let mut action = None;
        for (i, section) in sections.iter().enumerate() {
            let bar = section.bar;
            let stop = sections.get(i + 1).map_or(BARS, |s| s.bar);
            if stop <= first || bar >= end {
                continue;
            }
            let left = x(bar.max(first));
            let r = rect(left, row.top(), x(stop.min(end)) - left - 1., row.height());
            let hover = s.hover(r) && self.drag.is_none() && !self.placing_sample();
            let shade = color(i);
            s.fill(r, tint(PANEL, shade, if hover { 0.42 } else { 0.18 }), 3.);
            if bar >= first {
                s.fill(rect(left, row.top(), 3., r.height()), shade, 1.);
            }
            s.p.with_clip_rect(r).text(
                pos2(left + 6., r.center().y),
                Align2::LEFT_CENTER,
                &section.name,
                FontId::proportional(13.),
                shade,
            );
            if hover && (s.clicked || s.right) {
                action = Some(bar);
            }
        }
        if let Some(bar) = action {
            if s.right {
                self.section_panel(bar);
            } else if s.p.ctx().input(|i| i.modifiers.command) {
                self.select_section(bar);
            } else {
                self.visit_section(bar, s.p.ctx().input(|i| i.modifiers.shift));
            }
        }
    }
}

impl Editor {
    pub(super) fn show(&mut self, ui: &mut egui::Ui, app: &mut Studio) -> bool {
        ui.colored_label(
            ORANGE,
            format!(
                "Bar {}   /   Alt-right-click the ruler to choose another bar",
                self.bar + 1
            ),
        );
        let field = ui.add(
            egui::TextEdit::singleline(&mut self.text)
                .desired_width(f32::INFINITY)
                .char_limit(SECTION_NAME_LIMIT)
                .hint_text("Name this section"),
        );
        field.request_focus();
        ui.horizontal(|ui| {
            for label in [
                "Intro", "Verse", "Hook", "Chorus", "Drop", "Bridge", "Outro",
            ] {
                if ui.button(label).clicked() {
                    self.text = label.into();
                }
            }
        });
        let current = app.project.sections.iter().find(|m| m.bar == self.bar);
        let text = self.text.trim();
        let changed = !text.is_empty()
            && !text.chars().any(char::is_control)
            && current.is_none_or(|m| m.name != text);
        let mut save = changed && ui.input(|i| i.key_pressed(egui::Key::Enter));
        let mut remove = false;
        let mut cancel = false;
        ui.horizontal(|ui| {
            save |= ui
                .add_enabled(changed, egui::Button::new("Save section"))
                .clicked();
            remove = ui
                .add_enabled(current.is_some(), egui::Button::new("Remove section"))
                .clicked();
            cancel = ui.button("Cancel   Esc").clicked();
        });
        if save || remove {
            app.before();
            app.project.edit_section(self.bar, save.then_some(text));
            app.status =
                "Sections   /   Click to jump   /   Shift-click to loop   /   Right-click to edit"
                    .into();
            return true;
        }
        if cancel {
            return true;
        }
        ui.separator();
        ui.label("Alt+Left / Right jumps between sections. Ctrl-click a label above the ruler");
        ui.label("to select whole clips. Shift-click to loop up to the next section or song end.");
        let mut visit = None;
        let end = app.project.bars();
        egui::ScrollArea::vertical()
            .max_height(210.)
            .show(ui, |ui| {
                for (i, marker) in app.project.sections.iter().enumerate() {
                    ui.horizontal(|ui| {
                        ui.colored_label(color(i), format!("Bar {:03}", marker.bar + 1));
                        if ui
                            .add_sized(
                                [248., 24.],
                                egui::SelectableLabel::new(
                                    self.bar == marker.bar,
                                    short(&marker.name, 22),
                                ),
                            )
                            .on_hover_text(&marker.name)
                            .clicked()
                        {
                            self.bar = marker.bar;
                            self.text.clone_from(&marker.name);
                        }
                        if ui.button("Jump").clicked() {
                            visit = Some((marker.bar, false));
                        }
                        if ui
                            .add_enabled(marker.bar < end, egui::Button::new("Loop"))
                            .clicked()
                        {
                            visit = Some((marker.bar, true));
                        }
                    });
                }
            });
        if let Some((bar, looped)) = visit {
            app.visit_section(bar, looped);
            return true;
        }
        false
    }
}
