//! Windows project history. Only locations are stored, outside the .music file.
use super::*;
use std::fs;
use std::path::Path;
use std::time::SystemTime;

const LIMIT: usize = 16;

#[derive(Default)]
pub(crate) struct ProjectHistory {
    pub(crate) open: bool,
    storage: Option<PathBuf>,
    recent: Vec<PathBuf>,
    snapshots: Vec<(PathBuf, String)>,
    recovery: bool,
    search: String,
    row: usize,
    notice: String,
}

fn valid(path: &Path) -> bool {
    path.is_absolute()
        && path
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("music"))
}

fn read(file: &Path) -> Result<Vec<PathBuf>, String> {
    let file = match fs::File::open(file) {
        Ok(f) => f,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(err(e)),
    };
    if file.metadata().map_err(err)?.len() > 1024 * 1024 {
        return Err("Recent projects list is too large.".into());
    }
    let entries: Vec<PathBuf> = serde_json::from_reader(file).map_err(err)?;
    if entries.len() > LIMIT || !entries.iter().all(|path| valid(path)) {
        return Err("Invalid recent project list.".into());
    }
    Ok(entries)
}

fn snapshot_description(path: &Path) -> String {
    let Ok(meta) = path.metadata() else {
        return "Snapshot unavailable".into();
    };
    let seconds = meta
        .modified()
        .ok()
        .and_then(|t| SystemTime::now().duration_since(t).ok())
        .map_or(0, |time| time.as_secs());
    let age = match seconds {
        0..60 => "Just now".into(),
        60..3600 => format!("{} min ago", seconds / 60),
        3600..86400 => format!("{} h ago", seconds / 3600),
        _ => format!("{} days ago", seconds / 86400),
    };
    format!("{age}    /    {} KB", meta.len().div_ceil(1024))
}

impl ProjectHistory {
    pub(crate) fn local() -> Self {
        match std::env::var_os("LOCALAPPDATA")
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
        {
            Some(home) => Self::from_file(home.join("Music Project").join("Recent projects.json")),
            None => Self {
                notice: "Recent projects will only be kept for this session.".into(),
                ..Self::default()
            },
        }
    }

    fn from_file(file: PathBuf) -> Self {
        match read(&file) {
            Ok(recent) => Self {
                storage: Some(file),
                recent,
                ..Self::default()
            },
            Err(e) => Self {
                notice: format!("Using session history only • {e}"),
                ..Self::default()
            },
        }
    }

    pub(crate) fn remember(&mut self, path: &Path) {
        let Ok(path) = std::path::absolute(path) else {
            return;
        };
        if !valid(&path) {
            return;
        }
        self.update(&path, true);
    }

    fn refresh(&mut self) {
        // Merge with another editor's most recently persisted list when possible.
        if let Some(file) = &self.storage {
            match read(file) {
                Ok(recent) => self.recent = recent,
                Err(e) => {
                    self.notice = format!("Cannot update recent projects • {e}");
                    self.storage = None;
                }
            }
        }
    }

    fn update(&mut self, path: &Path, add: bool) {
        self.refresh();
        self.recent.retain(|entry| entry != path);
        if add {
            self.recent.insert(0, path.to_path_buf());
            self.recent.truncate(LIMIT);
        }
        if let Some(file) = &self.storage {
            let result = fs::create_dir_all(file.parent().unwrap())
                .map_err(err)
                .and_then(|_| {
                    atomic_write(file, |out| {
                        serde_json::to_writer(out, &self.recent).map_err(err)
                    })
                });
            self.notice = match result {
                Ok(()) => String::new(),
                Err(e) => {
                    self.storage = None;
                    format!("Using session history only • {e}")
                }
            };
        }
    }

    fn open(&mut self, store: Option<&recovery::Recovery>) {
        self.refresh();
        self.open = true;
        self.row = 0;
        self.search.clear();
        self.recovery = false;
        self.snapshots.clear();
        if let Some(store) = store {
            match store.candidates() {
                Ok(paths) => {
                    self.snapshots = paths
                        .into_iter()
                        .rev()
                        .map(|path| {
                            let label = snapshot_description(&path);
                            (path, label)
                        })
                        .collect();
                    self.recovery = self.recent.is_empty() && !self.snapshots.is_empty();
                }
                Err(e) => self.notice = format!("Cannot list recovery copies • {e}"),
            }
        }
    }

    fn panel(&mut self, ui: &mut egui::Ui) -> Option<(Action, PathBuf)> {
        ui.set_width(570.);
        ui.horizontal(|ui| {
            let previous = self.recovery;
            ui.selectable_value(
                &mut self.recovery,
                false,
                format!("Recent    {}", self.recent.len()),
            );
            ui.selectable_value(
                &mut self.recovery,
                true,
                format!("Recovery    {}", self.snapshots.len()),
            );
            if previous != self.recovery {
                self.row = 0;
                self.search.clear();
            }
        });
        let mut reset = false;
        if self.recovery {
            ui.label("Unsaved work from closed sessions, newest first. Restore opens a copy.");
        } else {
            let response = ui.add(
                egui::TextEdit::singleline(&mut self.search)
                    .desired_width(f32::INFINITY)
                    .hint_text("Search project names and folders"),
            );
            response.request_focus();
            if response.changed() {
                reset = true;
                self.row = 0;
            }
        }
        let query = self.search.to_lowercase();
        let paths: Vec<_> = if self.recovery {
            self.snapshots
                .iter()
                .map(|(path, label)| (path, Some(label)))
                .collect()
        } else {
            self.recent
                .iter()
                .filter(|path| path.to_string_lossy().to_lowercase().contains(&query))
                .map(|path| (path, None))
                .collect()
        };
        let count = paths.len();
        self.row = self.row.min(count.saturating_sub(1));
        let (up, down) = ui.input(|i| {
            (
                i.key_pressed(egui::Key::ArrowUp),
                i.key_pressed(egui::Key::ArrowDown),
            )
        });
        if count > 0 && (up || down) {
            self.row = (self.row + if down { 1 } else { count - 1 }) % count;
        }
        let mut open = false;
        egui::ScrollArea::vertical()
            .id_salt(("projects", self.recovery))
            .auto_shrink([false, false])
            .max_height(240.)
            .show(ui, |ui| {
                ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Truncate);
                if count == 0 {
                    ui.label(if self.recovery {
                        "No available recovery copies."
                    } else if self.recent.is_empty() {
                        "Save or open a project to see it here."
                    } else {
                        "No matching projects."
                    });
                }
                for (i, (path, info)) in paths.iter().enumerate() {
                    let name = path.file_name().unwrap_or_default().to_string_lossy();
                    let label = match info {
                        Some(age) => format!("{age}    •    {name}"),
                        None => format!(
                            "{}    •    {}",
                            name,
                            path.parent().unwrap_or(Path::new("")).display()
                        ),
                    };
                    let response = ui
                        .add_sized(
                            [ui.available_width(), 27.],
                            egui::SelectableLabel::new(self.row == i, label),
                        )
                        .on_hover_text(path.display().to_string());
                    if response.clicked() {
                        self.row = i;
                        open = response.double_clicked();
                    }
                    if self.row == i && (up || down || reset) {
                        response.scroll_to_me(None);
                    }
                }
            });
        let selected = paths.get(self.row).map(|(path, _)| (*path).clone());
        let mut forget = false;
        let mut copy = false;
        ui.separator();
        ui.horizontal(|ui| {
            let available = selected.is_some();
            open |= ui
                .add_enabled(
                    available,
                    egui::Button::new(if self.recovery {
                        "Restore copy   Enter"
                    } else {
                        "Open   Enter"
                    }),
                )
                .clicked();
            if !self.recovery {
                copy = ui
                    .add_enabled(available, egui::Button::new("Open a copy   Shift+Enter"))
                    .clicked();
                forget = ui
                    .add_enabled(available, egui::Button::new("Forget"))
                    .on_hover_text("Remove the shortcut and keep the original file.")
                    .clicked();
            }
            if ui.button("Close   Esc").clicked() {
                self.open = false;
            }
        });
        if !self.notice.is_empty() {
            ui.add(egui::Label::new(egui::RichText::new(&self.notice).color(ORANGE)).truncate())
                .on_hover_text(&self.notice);
        } else {
            ui.small("Ctrl+Alt+S saves a numbered version beside the current project.");
        }
        let path = selected?;
        if forget {
            self.update(&path, false);
            self.row = self.row.min(count.saturating_sub(2));
            return None;
        }
        let enter = press_modifiers(ui.ctx(), egui::Key::Enter).filter(|m| !m.command && !m.alt);
        if !self.open || !(open || copy || enter.is_some()) {
            return None;
        }
        self.open = false;
        let action = if self.recovery {
            Action::RestoreDraft
        } else if copy || enter.is_some_and(|m| m.shift) {
            Action::LoadCopy
        } else {
            Action::Load
        };
        Some((action, path))
    }
}

impl Studio {
    pub(crate) fn open_project_history(&mut self) {
        self.projects.open(self.recovery.as_ref());
    }
    pub(super) fn project_history_panel(&mut self, ctx: &egui::Context) {
        let mut request = None;
        egui::Window::new("Project history")
            .resizable(false)
            .collapsible(false)
            .anchor(Align2::CENTER_CENTER, vec2(0., 0.))
            .show(ctx, |ui| {
                request = self.projects.panel(ui);
            });
        if let Some((action, path)) = request {
            self.pending_drop = Some(path);
            self.act(action);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn history_persists_only_recent_project_locations_and_forget_keeps_files() {
        let base = std::env::temp_dir().join(format!("music-recent-{}", std::process::id()));
        fs::create_dir(&base).unwrap();
        let data = base.join("history.json");
        let mut history = ProjectHistory::from_file(data.clone());
        let other = base.join("other.wav");
        history.remember(&other);
        assert!(history.recent.is_empty());
        for i in 0..20 {
            history.remember(&base.join(format!("music {i}.music")));
        }
        let keep = base.join("music 7.music");
        Project::demo().save(&keep).unwrap();
        history.remember(&keep);
        let mut reopened = ProjectHistory::from_file(data.clone());
        assert_eq!(reopened.recent.len(), LIMIT);
        assert_eq!(reopened.recent[0], keep);
        assert_eq!(reopened.recent[1], base.join("music 19.music"));
        assert!(!reopened.recent.contains(&base.join("music 2.music")));
        reopened.update(&keep, false);
        assert!(!read(&data).unwrap().contains(&keep));
        history.open(None);
        assert!(!history.recent.contains(&keep));
        assert_eq!(Project::load(&keep).unwrap(), Project::demo());
        fs::write(&data, br#"["relative.music"]"#).unwrap();
        assert!(read(&data).is_err());
        assert!(ProjectHistory::from_file(data.clone()).storage.is_none());
        fs::remove_file(data).unwrap();
        fs::remove_file(keep).unwrap();
        fs::remove_dir(base).unwrap();
    }
}
