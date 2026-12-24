//! The Markdown guide doubles as a searchable, offline help panel.
use super::*;
const GUIDE: &str = include_str!("../../GUIDE.md");
fn topics() -> impl Iterator<Item = (&'static str, &'static str)> {
    GUIDE
        .split("\n## ")
        .skip(1)
        .filter_map(|s| s.split_once('\n'))
        .map(|(title, body)| (title.trim(), body))
}
fn entries(body: &str) -> impl Iterator<Item = (&str, &str)> {
    body.lines()
        .filter_map(|line| line.strip_prefix("**")?.split_once("** "))
}
#[derive(Default)]
pub(crate) struct Guide {
    pub(crate) topic: usize,
    pub(crate) search: String,
}
impl Guide {
    fn matches(&self) -> Vec<(&'static str, &'static str, &'static str)> {
        let query = self.search.trim().to_lowercase();
        let mut results = Vec::new();
        for (i, (topic, body)) in topics().enumerate() {
            if query.is_empty() && i != self.topic {
                continue;
            }
            for (key, text) in entries(body) {
                if !query.is_empty() {
                    let haystack = format!("{topic} {key} {text}").to_lowercase();
                    if !query.split_whitespace().all(|word| haystack.contains(word)) {
                        continue;
                    }
                }
                results.push((topic, key, text));
            }
        }
        results
    }
    pub(super) fn show(&mut self, ui: &mut egui::Ui) {
        ui.set_width(720.);
        let style = ui.style_mut();
        style
            .text_styles
            .insert(egui::TextStyle::Body, FontId::proportional(15.));
        style
            .text_styles
            .insert(egui::TextStyle::Button, FontId::proportional(14.));
        style.visuals.override_text_color = Some(FG);
        style.visuals.selection.bg_fill = hex(0x71442b);
        style.spacing.scroll.floating = false;
        style.spacing.button_padding = vec2(7., 4.);
        ui.add_space(5.);
        let mut reset = false;
        ui.horizontal(|ui| {
            ui.colored_label(ORANGE, "Ctrl+F    /    Find");
            let field = ui.add(
                egui::TextEdit::singleline(&mut self.search)
                    .desired_width(460.)
                    .hint_text("Search all topics, shortcuts and controls")
                    .char_limit(90),
            );
            if press_modifiers(ui.ctx(), egui::Key::F).is_some_and(|m| m.command) {
                field.request_focus();
            }
            reset = field.changed();
            if ui
                .add_enabled(!self.search.is_empty(), egui::Button::new("Clear"))
                .clicked()
            {
                self.search.clear();
                reset = true;
            }
        });
        ui.separator();
        ui.horizontal_top(|ui| {
            ui.vertical(|ui| {
                ui.set_width(182.);
                for (i, (title, _)) in topics().enumerate() {
                    if ui
                        .selectable_label(self.topic == i && self.search.trim().is_empty(), title)
                        .clicked()
                    {
                        self.topic = i;
                        self.search.clear();
                        reset = true;
                    }
                    ui.add_space(5.);
                }
            });
            ui.add_space(8.);
            ui.vertical(|ui| {
                ui.set_width(497.);
                let mut scroll = egui::ScrollArea::vertical()
                    .id_salt("guide_results")
                    .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysVisible)
                    .max_height(376.)
                    .auto_shrink([false, false]);
                if reset {
                    scroll = scroll.vertical_scroll_offset(0.);
                }
                scroll.show(ui, |ui| {
                    ui.set_width(465.);
                    let mut heading = "";
                    for (topic, label, text) in self.matches() {
                        if topic != heading {
                            ui.heading(topic);
                            ui.add_space(6.);
                            heading = topic;
                        }
                        ui.colored_label(ORANGE, label);
                        ui.label(text);
                        ui.add_space(9.);
                    }
                    if heading.is_empty() {
                        ui.label("No matches. Try a key such as F10 or a control like Swing.");
                    }
                });
            });
        });
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn embedded_guide_has_searchable_content_on_every_page() {
        assert_eq!(topics().count(), 8);
        for (_, body) in topics() {
            assert_eq!(
                entries(body).count(),
                body.lines().filter(|s| !s.trim().is_empty()).count()
            );
            assert!(entries(body).count() >= 4);
        }
        let mut guide = Guide {
            topic: 0,
            search: "ctrl+alt+e".into(),
        };
        assert!(guide
            .matches()
            .iter()
            .any(|(t, k, _)| *t == "Shortcuts" && *k == "Ctrl+Alt+E"));
        guide.search = "monitor headphones".into();
        assert!(guide
            .matches()
            .iter()
            .any(|(t, _, _)| *t == "Devices and recording"));
    }
}
