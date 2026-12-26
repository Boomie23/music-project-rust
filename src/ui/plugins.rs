use super::*;
use music_project::plugins::{scan, Catalog};
use std::sync::atomic::AtomicBool;

fn standard_folders() -> Vec<PathBuf> {
    let mut paths = Vec::new();
    #[cfg(target_os = "linux")]
    {
        if let Some(home) = std::env::var_os("HOME")
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
        {
            paths.extend([home.join(".clap"), home.join(".vst3")]);
        }
        for root in ["/usr/local/lib", "/usr/lib"] {
            paths.extend(["clap", "vst3"].map(|kind| PathBuf::from(root).join(kind)));
        }
        for name in ["CLAP_PATH", "VST3_PATH"] {
            if let Some(value) = std::env::var_os(name) {
                paths.extend(std::env::split_paths(&value).filter(|p| p.is_absolute()));
            }
        }
    }
    #[cfg(not(target_os = "linux"))]
    {
        if let Some(root) = std::env::var_os("CommonProgramFiles") {
            let root = PathBuf::from(root);
            paths.extend([root.join("VST3"), root.join("CLAP")]);
        }
        if let Some(root) = std::env::var_os("LOCALAPPDATA") {
            let root = PathBuf::from(root);
            paths.extend([
                root.join("Programs/Common/VST3"),
                root.join("Programs/Common/CLAP"),
            ]);
        }
    }
    paths.sort();
    paths.dedup();
    paths
}

#[derive(Default)]
pub(crate) struct Plugins {
    pub open: bool,
    catalog: Catalog,
    search: String,
    message: String,
    task: Option<mpsc::Receiver<Result<Catalog, String>>>,
    cancel: Arc<AtomicBool>,
}

impl Plugins {
    fn start(&mut self, paths: Vec<PathBuf>) {
        if self.task.is_some() {
            return;
        }
        let (tx, rx) = mpsc::channel();
        self.task = Some(rx);
        self.cancel = Arc::new(AtomicBool::new(false));
        let cancel = self.cancel.clone();
        self.message = "Scanning in a separate process…".into();
        std::thread::spawn(move || {
            let result = std::env::current_exe()
                .map_err(err)
                .and_then(|exe| scan(&exe, &paths, &cancel));
            let _ = tx.send(result);
        });
    }
    pub(crate) fn panel(&mut self, ui: &mut egui::Ui) -> Option<PathBuf> {
        let mut selected = None;
        if let Some(rx) = &self.task {
            match rx.try_recv() {
                Err(mpsc::TryRecvError::Empty) => {
                    ui.ctx().request_repaint_after(Duration::from_millis(80))
                }
                response => {
                    self.task = None;
                    match response.unwrap_or_else(|_| Err("Scanner thread stopped.".into())) {
                        Ok(catalog) => {
                            let n = catalog.entries.len();
                            let issues =
                                catalog.entries.iter().filter(|e| e.issue.is_some()).count();
                            self.message = format!(
                                "{} candidates    /    {issues} issues    /    {} skipped{}",
                                n - issues,
                                catalog.skipped,
                                if catalog.truncated {
                                    "    /    Partial results"
                                } else {
                                    ""
                                }
                            );
                            self.catalog = catalog;
                            self.search.clear();
                        }
                        Err(e) => self.message = e,
                    }
                }
            }
        }
        ui.set_width(540.);
        ui.label(if cfg!(target_os = "linux") {
            "CLAP and VST3    /    Linux x86-64"
        } else {
            "CLAP and VST3    /    Windows x64"
        });
        ui.small(
            "Scanning never loads a library. Select a plug-in to review its path before loading.",
        );
        ui.horizontal(|ui| {
            if self.task.is_some() {
                if ui.button("Cancel scan").clicked() {
                    self.cancel.store(true, Relaxed);
                }
            } else {
                if ui.button("Scan standard folders").clicked() {
                    self.start(standard_folders());
                }
                if ui.button("Scan a folder…").clicked() {
                    if let Some(folder) =
                        choose_folder("Choose a CLAP or VST3 folder", &mut self.message)
                    {
                        self.start(vec![folder]);
                    }
                }
            }
            if ui.button("Close").clicked() {
                self.open = false;
            }
        });
        ui.separator();
        ui.label(short(&self.message, 78));
        ui.add(
            egui::TextEdit::singleline(&mut self.search)
                .hint_text("Filter by path or format")
                .desired_width(520.),
        );
        let query = self.search.to_lowercase();
        egui::ScrollArea::vertical()
            .max_height(165.)
            .auto_shrink([false, false])
            .show(ui, |ui| {
                let mut shown = 0;
                for entry in &self.catalog.entries {
                    if !query.is_empty()
                        && !entry.path.to_lowercase().contains(&query)
                        && !entry.format.to_lowercase().contains(&query)
                    {
                        continue;
                    }
                    let name = std::path::Path::new(&entry.path)
                        .file_name()
                        .unwrap_or_default()
                        .to_string_lossy();
                    ui.horizontal(|ui| {
                        if entry.issue.is_none() && ui.small_button("Select").clicked() {
                            selected = Some(PathBuf::from(&entry.path));
                        }
                        ui.colored_label(
                            if entry.issue.is_some() { ORANGE } else { GREEN },
                            &entry.format,
                        );
                        ui.label(short(&name, 40)).on_hover_text(&entry.path);
                    });
                    if let Some(msg) = &entry.issue {
                        ui.small(short(msg, 76));
                    }
                    shown += 1;
                }
                if shown == 0 {
                    ui.small("No matching modules.");
                }
            });
        selected
    }
}
impl Drop for Plugins {
    fn drop(&mut self) {
        self.cancel.store(true, Relaxed);
    }
}
