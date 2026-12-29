//! Pattern selector and name/color editor on Windows.
use super::*;

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Filter {
    All,
    Placed,
    Ideas,
    Empty,
}

pub(super) enum Panel {
    List {
        search: String,
        filter: Filter,
        row: usize,
        reveal: bool,
    },
    Label {
        id: Option<usize>,
        text: String,
        shade: Option<u8>,
    },
}

impl Studio {
    pub(crate) fn open_patterns(&mut self) {
        self.picker = Some(Picker::pattern(Panel::List {
            search: String::new(),
            filter: Filter::All,
            row: self.pattern,
            reveal: true,
        }));
    }

    pub(crate) fn name_pattern(&mut self, create: bool) {
        if create && self.project.patterns.len() == MAX_PATTERNS {
            self.status = format!("All {MAX_PATTERNS} pattern slots are in use.");
            return;
        }
        let current = &self.project.patterns[self.pattern];
        self.picker = Some(Picker::pattern(Panel::Label {
            id: (!create).then_some(self.pattern),
            text: if create {
                String::new()
            } else {
                current.name.clone()
            },
            shade: if create { None } else { current.color },
        }));
    }
}

impl Panel {
    pub(super) fn show(&mut self, app: &mut Studio, ctx: &egui::Context) -> bool {
        let title = match self {
            Self::List { .. } => "Patterns",
            Self::Label { id: Some(_), .. } => "Pattern name and color",
            Self::Label { id: None, .. } => "New pattern",
        };
        let mut close = false;
        egui::Window::new(title)
            .collapsible(false)
            .resizable(false)
            .anchor(Align2::CENTER_CENTER, vec2(0., 0.))
            .show(ctx, |ui| {
                close = match self {
                    Self::List {
                        search,
                        filter,
                        row,
                        reveal,
                    } => Self::list(ui, app, search, filter, row, reveal),
                    Self::Label { id, text, shade } => Self::label(ui, app, *id, text, shade),
                };
            });
        !close
    }

    fn label(
        ui: &mut egui::Ui,
        app: &mut Studio,
        id: Option<usize>,
        text: &mut String,
        shade: &mut Option<u8>,
    ) -> bool {
        ui.set_width(394.);
        let number = id.unwrap_or(app.project.patterns.len());
        let response = ui.add(
            egui::TextEdit::singleline(text)
                .desired_width(f32::INFINITY)
                .char_limit(PATTERN_NAME_LIMIT)
                .hint_text(format!("Pattern {:02}", number + 1)),
        );
        response.request_focus();
        ui.horizontal(|ui| {
            ui.selectable_value(shade, None, "Auto");
            for (i, &col) in COLORS.iter().enumerate() {
                let active = *shade == Some(i as u8);
                let swatch = egui::Button::new(
                    egui::RichText::new(if active { "✓" } else { "" }).color(DARK),
                )
                .fill(col);
                let response = ui.add_sized([31., 27.], swatch).on_hover_text(
                    [
                        "Orange", "Gold", "Coral", "Green", "Mint", "Blue", "Purple", "Pink",
                    ][i],
                );
                if response.clicked() {
                    *shade = Some(i as u8);
                }
            }
        });
        ui.separator();
        let name = text
            .trim()
            .chars()
            .filter(|c| !c.is_control())
            .collect::<String>();
        let preview = if name.is_empty() {
            format!("Pattern {:02}", number + 1)
        } else {
            name.clone()
        };
        ui.colored_label(
            color(shade.map(usize::from).unwrap_or(number)),
            short(&preview, 40),
        );
        ui.small(if id.is_some() {
            "Applies to all linked clips. Clear the name to use the number."
        } else {
            "Create an empty one-bar pattern and select it."
        });
        let mut apply = ui.input(|i| i.key_pressed(egui::Key::Enter));
        let mut cancel = false;
        ui.horizontal(|ui| {
            apply |= ui
                .button(if id.is_some() {
                    "Apply   Enter"
                } else {
                    "Create   Enter"
                })
                .clicked();
            if ui.button("Clear name").clicked() {
                text.clear();
            }
            cancel = ui.button("Cancel   Esc").clicked();
        });
        if apply && !cancel {
            if let Some(i) = id {
                let current = &app.project.patterns[i];
                if current.name != name || current.color != *shade {
                    app.before();
                    let p = &mut app.project.patterns[i];
                    p.name = name;
                    p.color = *shade;
                }
            } else if app.project.patterns.len() < MAX_PATTERNS {
                app.before();
                app.project.patterns.push(Pattern {
                    name,
                    color: *shade,
                    ..Default::default()
                });
                app.choose(number);
            }
        }
        apply || cancel
    }

    fn list(
        ui: &mut egui::Ui,
        app: &mut Studio,
        search: &mut String,
        filter: &mut Filter,
        row: &mut usize,
        reveal: &mut bool,
    ) -> bool {
        ui.set_width(556.);
        let input = ui.add(
            egui::TextEdit::singleline(search)
                .desired_width(f32::INFINITY)
                .hint_text("Search patterns by name, number or channel"),
        );
        input.request_focus();
        let previous = *filter;
        ui.horizontal(|ui| {
            ui.selectable_value(filter, Filter::All, "All patterns");
            ui.selectable_value(filter, Filter::Placed, "In Playlist");
            ui.selectable_value(filter, Filter::Ideas, "Unused ideas")
                .on_hover_text("Patterns with notes and no Playlist clips");
            ui.selectable_value(filter, Filter::Empty, "Empty");
        });
        if input.changed() || *filter != previous {
            *row = 0;
            *reveal = true;
        }
        let query = search.to_lowercase();
        let mut counts = [0usize; MAX_PATTERNS];
        for &id in app.project.arrangement.iter().flatten().flatten() {
            counts[id] += 1;
        }
        let mut results = Vec::new();
        for (i, pat) in app.project.patterns.iter().enumerate() {
            let include = match filter {
                Filter::All => true,
                Filter::Placed => counts[i] > 0,
                Filter::Ideas => counts[i] == 0 && !pat.notes.is_empty(),
                Filter::Empty => pat.notes.is_empty(),
            };
            if !include {
                continue;
            }
            let mut active = [false; MAX_TRACKS];
            for n in &pat.notes {
                active[n.track] = true;
            }
            let channels = app
                .project
                .tracks
                .iter()
                .enumerate()
                .filter(|(track, _)| active[*track])
                .map(|(_, track)| track.name.as_str())
                .collect::<Vec<_>>()
                .join(", ");
            let name = pat.label(i);
            let keywords = format!("{:02} {name} {channels}", i + 1).to_lowercase();
            if query.split_whitespace().all(|word| keywords.contains(word)) {
                let label = format!(
                    "{}     ·     {} bar{}    /    {} clip{}    /    {}",
                    if pat.name.is_empty() {
                        name
                    } else {
                        format!("{:02}    {}", i + 1, short(&name, 20))
                    },
                    pat.bars,
                    if pat.bars == 1 { "" } else { "s" },
                    counts[i],
                    if counts[i] == 1 { "" } else { "s" },
                    if channels.is_empty() {
                        "Empty"
                    } else {
                        &channels
                    }
                );
                results.push((i, label));
            }
        }
        let n = results.len();
        *row = (*row).min(n.saturating_sub(1));
        let (up, down, prev, next) = ui.input(|i| {
            (
                i.key_pressed(egui::Key::ArrowUp),
                i.key_pressed(egui::Key::ArrowDown),
                i.key_pressed(egui::Key::PageUp),
                i.key_pressed(egui::Key::PageDown),
            )
        });
        if n > 0 && (prev || next) {
            *row = if prev {
                row.saturating_sub(8)
            } else {
                (*row + 8).min(n - 1)
            };
            *reveal = true;
        }
        if n > 0 && (up || down) {
            *row = (*row + if down { 1 } else { n - 1 }) % n;
            *reveal = true;
        }
        let mut choose = ui.input(|i| i.key_pressed(egui::Key::Enter));
        egui::ScrollArea::vertical()
            .max_height(276.)
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Truncate);
                if n == 0 {
                    ui.label("No matching patterns.");
                }
                for (j, (id, label)) in results.iter().enumerate() {
                    let text = egui::RichText::new(label).color(pattern_color(&app.project, *id));
                    let response = ui
                        .add_sized(
                            [ui.available_width(), 27.],
                            egui::SelectableLabel::new(*row == j, text),
                        )
                        .on_hover_text(format!(
                            "{}\n{label}",
                            app.project.patterns[*id].label(*id)
                        ));
                    if response.clicked() {
                        *row = j;
                        choose = response.double_clicked();
                    }
                    if *reveal && *row == j {
                        response.scroll_to_me(None);
                    }
                }
            });
        *reveal = false;
        ui.separator();
        let mut edit = false;
        let mut cancel = false;
        ui.horizontal(|ui| {
            choose |= ui
                .add_enabled(n > 0, egui::Button::new("Select   Enter"))
                .clicked();
            edit = ui
                .add_enabled(n > 0, egui::Button::new("Piano Roll"))
                .clicked();
            cancel = ui.button("Cancel   Esc").clicked();
            ui.small(format!(
                "{n} shown   /   {} of {MAX_PATTERNS} slots",
                app.project.patterns.len()
            ));
        });
        ui.small(
            "Page Up / Down jumps 8 rows. F2 renames the current pattern. F4 starts a new one.",
        );
        if cancel {
            return true;
        }
        if let Some((id, _)) = results.get(*row).filter(|_| choose || edit) {
            app.choose(*id);
            if edit {
                let notes = &app.project.patterns[*id].notes;
                if !notes.iter().any(|n| n.track == app.track) {
                    if let Some(first) = notes.first() {
                        app.select(first.track);
                    }
                }
                app.goto(View::Piano);
            }
            return true;
        }
        false
    }
}
