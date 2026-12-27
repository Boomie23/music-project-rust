//! Windows WAV browser. Paths stay in the local library, never in the song.
use super::*;
use std::fs;
use std::os::windows::fs::MetadataExt;
use std::path::Path;
use std::sync::atomic::AtomicBool;

const MAX_FILES: usize = 10_000;
const MAX_ENTRIES: usize = 50_000;
const MAX_PINS: usize = 12;

struct FileEntry {
    path: PathBuf,
    label: String,
    search: String,
}

#[derive(Default)]
struct Catalog {
    files: Vec<FileEntry>,
    skipped: usize,
    partial: bool,
}

fn regular(path: &Path) -> Result<fs::Metadata, String> {
    let meta = fs::symlink_metadata(path).map_err(err)?;
    // Includes NTFS junctions, symbolic links and cloud placeholders.
    if meta.file_attributes() & 0x400 != 0 {
        return Err("Choose a local folder or WAV instead of a link.".into());
    }
    Ok(meta)
}

fn scan(root: &Path, cancel: &AtomicBool) -> Result<Catalog, String> {
    if !regular(root)?.is_dir() {
        return Err("Choose a folder containing WAV files.".into());
    }
    let mut list = Catalog::default();
    let mut pending = vec![(root.to_owned(), 0)];
    let mut budget = MAX_ENTRIES;
    'folders: while let Some((folder, depth)) = pending.pop() {
        if cancel.load(Relaxed) {
            return Err("Scan cancelled".into());
        }
        let entries = match fs::read_dir(&folder) {
            Ok(entries) => entries,
            Err(e) if folder == root => return Err(err(e)),
            Err(_) => {
                list.skipped += 1;
                continue;
            }
        };
        for item in entries {
            if cancel.load(Relaxed) {
                return Err("Scan cancelled".into());
            }
            if budget == 0 || list.files.len() == MAX_FILES {
                list.partial = true;
                break 'folders;
            }
            budget -= 1;
            let Ok(item) = item else {
                list.skipped += 1;
                continue;
            };
            let path = item.path();
            let Ok(meta) = regular(&path) else {
                list.skipped += 1;
                continue;
            };
            if meta.is_dir() {
                if depth < 16 {
                    pending.push((path, depth + 1));
                } else {
                    list.partial = true;
                }
            } else if meta.is_file()
                && path
                    .extension()
                    .is_some_and(|ext| ext.eq_ignore_ascii_case("wav"))
            {
                let relative = path.strip_prefix(root).unwrap_or(&path);
                let mut label = item.file_name().to_string_lossy().into_owned();
                if let Some(parent) = relative.parent().filter(|p| !p.as_os_str().is_empty()) {
                    label.push_str("     •     ");
                    label.push_str(&parent.to_string_lossy().replace('\\', " / "));
                }
                list.files.push(FileEntry {
                    path,
                    search: label.to_lowercase(),
                    label,
                });
            }
        }
    }
    list.files
        .sort_by(|a, b| a.search.cmp(&b.search).then(a.path.cmp(&b.path)));
    Ok(list)
}

struct Scan {
    result: mpsc::Receiver<Result<Catalog, String>>,
    cancel: Arc<AtomicBool>,
}
impl Drop for Scan {
    fn drop(&mut self) {
        self.cancel.store(true, Relaxed);
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Action {
    Preview,
    Add,
    Replace,
    Playlist,
}

struct Placement {
    wav: Track,
    // The browser holds the editor while placing, so a previous clip can
    // supply the same embedded source without re-importing the file.
    first_clip: Option<usize>,
}

struct Loaded {
    track: Track,
    peaks: Vec<f32>,
}
fn decode(path: &Path) -> Result<Loaded, String> {
    if !regular(path)?.is_file() {
        return Err("Expected a WAV file.".into());
    }
    let track = load_wav(path)?;
    let source = track.sample.as_ref().ok_or("Missing sample")?;
    let mut peaks = vec![0f32; 480];
    for (i, &v) in source.pcm.iter().enumerate() {
        let peak = v
            .unsigned_abs()
            .max(source.right.get(i).map_or(0, |v| v.unsigned_abs()));
        let col = i * peaks.len() / source.pcm.len();
        peaks[col] = peaks[col].max(peak as f32 / 32768.);
    }
    Ok(Loaded { track, peaks })
}

struct Decode {
    index: usize,
    result: mpsc::Receiver<Result<Loaded, String>>,
}

#[derive(Default)]
pub(crate) struct SampleBrowser {
    root: Option<PathBuf>,
    pins: Vec<PathBuf>,
    scan: Option<Scan>,
    catalog: Catalog,
    query: String,
    matches: Vec<usize>,
    selected: usize,
    reveal: bool,
    decode: Option<Decode>,
    loaded: Option<Loaded>,
    placing: Option<Placement>,
    request: Option<Action>,
    message: String,
}

fn pins_file() -> Result<PathBuf, String> {
    let base = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .ok_or("Local app data unavailable.")?;
    Ok(base.join("Music Project").join("Sample folders.json"))
}
fn read_pins(path: &Path) -> Result<Vec<PathBuf>, String> {
    let file = match fs::File::open(path) {
        Ok(f) => f,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(err(e)),
    };
    if file.metadata().map_err(err)?.len() > 1024 * 1024 {
        return Err("Sample folder settings too large.".into());
    }
    let pins: Vec<PathBuf> = serde_json::from_reader(file).map_err(err)?;
    if pins.len() > MAX_PINS || pins.iter().any(|p| !p.is_absolute()) {
        return Err("Invalid sample folder settings.".into());
    }
    Ok(pins)
}

impl SampleBrowser {
    pub(crate) fn load_pins(&mut self) {
        match pins_file().and_then(|path| read_pins(&path)) {
            Ok(pins) => self.pins = pins,
            Err(e) => self.message = format!("Cannot read pinned folders • {e}"),
        }
    }

    fn toggle_pin(&mut self, file: &Path) -> Result<(), String> {
        let root = self.root.as_ref().ok_or("Choose a folder first.")?;
        let mut next = self.pins.clone();
        if let Some(i) = next.iter().position(|p| p == root) {
            next.remove(i);
        } else {
            if next.len() == MAX_PINS {
                return Err("Unpin a folder first. Limit is 12.".into());
            }
            next.push(root.clone());
        }
        fs::create_dir_all(file.parent().ok_or("Missing settings directory.")?).map_err(err)?;
        atomic_write(file, |out| serde_json::to_writer(out, &next).map_err(err))?;
        self.pins = next;
        Ok(())
    }

    pub(crate) fn start(&mut self, root: PathBuf) {
        self.cancel();
        self.scan = None;
        self.catalog = Catalog::default();
        self.query.clear();
        self.filter();
        self.decode = None;
        self.root = Some(root.clone());
        let (tx, result) = mpsc::channel();
        let cancel = Arc::new(AtomicBool::new(false));
        let flag = cancel.clone();
        self.scan = Some(Scan { result, cancel });
        std::thread::spawn(move || {
            let _ = tx.send(scan(&root, &flag));
        });
    }

    fn poll_scan(&mut self) {
        let Some(scan) = &self.scan else { return };
        let result = match scan.result.try_recv() {
            Err(mpsc::TryRecvError::Empty) => return,
            Err(_) => Err("Scan worker stopped.".into()),
            Ok(result) => result,
        };
        self.scan = None;
        match result {
            Ok(list) => {
                self.catalog = list;
                self.filter();
            }
            Err(e) => self.message = format!("Cannot scan folder • {e}"),
        }
    }

    fn filter(&mut self) {
        self.cancel();
        let query = self.query.to_lowercase();
        let words: Vec<_> = query.split_whitespace().collect();
        self.matches = self
            .catalog
            .files
            .iter()
            .enumerate()
            .filter(|(_, file)| words.iter().all(|word| file.search.contains(word)))
            .map(|(i, _)| i)
            .collect();
        self.selected = 0;
        self.reveal = true;
    }

    fn cancel(&mut self) {
        self.request = None;
        self.loaded = None;
        self.message.clear();
    }

    fn select(&mut self, index: usize) {
        if self.selected != index {
            self.cancel();
            self.selected = index;
        }
        self.request = Some(Action::Preview);
    }

    // Only one decode at a time. Rapid navigation replaces the desired row.
    // A previous selection may complete after the user edits the search box.
    fn ready(&mut self) -> Option<Action> {
        let &index = self.matches.get(self.selected)?;
        let action = self.request?;
        if let Some(job) = &self.decode {
            let result = match job.result.try_recv() {
                Err(mpsc::TryRecvError::Empty) => return None,
                Err(_) => Err("WAV reader stopped.".into()),
                Ok(result) => result,
            };
            let current = job.index == index;
            self.decode = None;
            if current {
                match result {
                    Ok(data) => self.loaded = Some(data),
                    Err(e) => {
                        self.message = format!("Cannot load WAV • {e}");
                        self.request = None;
                        return None;
                    }
                }
            }
        }
        if self.loaded.is_none() {
            let path = self.catalog.files[index].path.clone();
            let (tx, result) = mpsc::channel();
            self.decode = Some(Decode { index, result });
            self.message = "Reading WAV…".into();
            std::thread::spawn(move || {
                let _ = tx.send(decode(&path));
            });
            return None;
        }
        self.request = None;
        self.message.clear();
        Some(action)
    }
}

impl SampleBrowser {
    fn folders(&mut self, ui: &mut egui::Ui, device: Option<&Device>) {
        let mut next = None;
        ui.horizontal(|ui| {
            if ui.button("Choose folder…").clicked() {
                next = choose_folder("Browse WAV samples", &mut self.message);
            }
            if !self.pins.is_empty() {
                ui.menu_button("Pinned folders", |ui| {
                    for path in &self.pins {
                        if ui
                            .button(short(&path.display().to_string(), 58))
                            .on_hover_text(path.display().to_string())
                            .clicked()
                        {
                            next = Some(path.clone());
                            ui.close_menu();
                        }
                    }
                });
            }
            if let Some(root) = &self.root {
                if ui.button("Refresh").clicked() {
                    next = Some(root.clone());
                }
                let name = if self.pins.contains(root) {
                    "Unpin"
                } else {
                    "Pin folder"
                };
                if ui.button(name).clicked() {
                    self.message = match pins_file().and_then(|path| self.toggle_pin(&path)) {
                        Ok(()) => "Pinned folders updated on this PC.".into(),
                        Err(e) => e,
                    };
                }
            }
        });
        if let Some(root) = next {
            stop(device);
            self.start(root);
        }
        if let Some(root) = &self.root {
            let path = root.display().to_string();
            ui.add(egui::Label::new(egui::RichText::new(&path).color(DIM)).truncate())
                .on_hover_text(path);
        } else {
            ui.label("Choose a folder to search its WAV files and subfolders.");
        }
    }

    fn results(&mut self, ui: &mut egui::Ui, device: Option<&Device>, can_add: bool) {
        use egui::Key::*;
        let search = ui.add(
            egui::TextEdit::singleline(&mut self.query)
                .hint_text("Search filenames and folders")
                .desired_width(f32::INFINITY),
        );
        search.request_focus();
        if search.changed() {
            stop(device);
            self.filter();
        }
        let count = self.matches.len();
        if self.scan.is_some() {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label("Scanning subfolders…");
                if ui.button("Cancel scan").clicked() {
                    self.scan = None;
                    self.message = "Scan cancelled. Refresh to try again.".into();
                }
            });
        } else {
            ui.small(format!(
                "{} of {} WAVs    /    {} skipped{}",
                count,
                self.catalog.files.len(),
                self.catalog.skipped,
                if self.catalog.partial {
                    "    /    Partial results. Choose a smaller folder."
                } else {
                    ""
                }
            ));
        }
        let (up, down) = ui.input(|i| (i.key_pressed(ArrowUp), i.key_pressed(ArrowDown)));
        if count > 0 && (up || down) {
            stop(device);
            self.select((self.selected + if down { 1 } else { count - 1 }) % count);
            self.reveal = true;
        }
        let row_height = 24.;
        let stride = row_height + ui.spacing().item_spacing.y;
        let mut list = egui::ScrollArea::vertical()
            .id_salt("sample_files")
            .max_height(stride * 7.)
            .auto_shrink([false, false]);
        if std::mem::take(&mut self.reveal) {
            list = list.vertical_scroll_offset(self.selected.saturating_sub(3) as f32 * stride);
        }
        let mut chosen = None;
        list.show_rows(ui, row_height, count, |ui, range| {
            ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Truncate);
            for i in range {
                let item = &self.catalog.files[self.matches[i]];
                let response = ui
                    .add_sized(
                        [ui.available_width(), row_height],
                        egui::SelectableLabel::new(i == self.selected, &item.label),
                    )
                    .on_hover_text(item.path.display().to_string());
                if response.clicked() {
                    chosen = Some((i, can_add && response.double_clicked()));
                }
            }
        });
        if let Some((index, add)) = chosen {
            stop(device);
            self.select(index);
            if add {
                self.request = Some(Action::Add);
            }
        }
    }

    fn waveform(&self, ui: &mut egui::Ui) {
        let (area, _) =
            ui.allocate_exact_size(vec2(ui.available_width(), 68.), egui::Sense::hover());
        let p = ui.painter();
        p.rect_filled(area, 4., DARK);
        let y = area.center().y;
        p.line_segment(
            [pos2(area.left(), y), pos2(area.right(), y)],
            Stroke::new(1_f32, EDGE),
        );
        if let Some(data) = &self.loaded {
            let sample = data.track.sample.as_ref().unwrap();
            for (i, &peak) in data.peaks.iter().enumerate() {
                let x = area.left() + (i as f32 + 0.5) * area.width() / data.peaks.len() as f32;
                let h = peak * 31.;
                p.line_segment([pos2(x, y - h), pos2(x, y + h)], Stroke::new(1_f32, GREEN));
            }
            ui.add(
                egui::Label::new(format!(
                    "{}    /    {:.2} s    /    {} Hz    /    {}",
                    data.track.name,
                    sample.pcm.len() as f64 / sample.rate as f64,
                    sample.rate,
                    if sample.right.is_empty() {
                        "Mono"
                    } else {
                        "Stereo"
                    }
                ))
                .truncate(),
            );
        } else {
            ui.label("Click a WAV or use Up / Down to preview. Double-click to add.");
        }
    }

    fn panel(
        &mut self,
        ui: &mut egui::Ui,
        device: Option<&Device>,
        track: usize,
        can_add: bool,
        can_replace: bool,
    ) -> bool {
        ui.set_width(580.);
        self.folders(ui, device);
        self.results(ui, device, can_add);
        self.waveform(ui);
        let available = !self.matches.is_empty();
        let enter = press_modifiers(ui.ctx(), egui::Key::Enter).filter(|m| !m.alt);
        let mut close = false;
        ui.horizontal(|ui| {
            if ui
                .add_enabled(available, egui::Button::new("Preview"))
                .clicked()
            {
                self.request = Some(Action::Preview);
            }
            if ui.button("Stop").clicked() {
                self.request = None;
                self.message.clear();
                stop(device);
            }
            if ui
                .add_enabled(available && can_add, egui::Button::new("Add   Enter"))
                .clicked()
                || available && can_add && enter.is_some_and(|m| !m.command && !m.shift)
            {
                self.request = Some(Action::Add);
            }
            if ui
                .add_enabled(
                    available && can_replace,
                    egui::Button::new(format!("Replace {:02}   Shift+Enter", track + 1)),
                )
                .clicked()
                || available && can_replace && enter.is_some_and(|m| !m.command && m.shift)
            {
                self.request = Some(Action::Replace);
            }
            if ui
                .add_enabled(available, egui::Button::new("Playlist   Ctrl+Enter"))
                .on_hover_text("Click a lane to place the WAV. Shift-click to place more copies.")
                .clicked()
                || available && enter.is_some_and(|m| m.command && !m.shift)
            {
                self.request = Some(Action::Playlist);
            }
            close = ui.button("Close   Esc").clicked();
        });
        if !self.message.is_empty() {
            ui.add(egui::Label::new(egui::RichText::new(&self.message).color(ORANGE)).truncate())
                .on_hover_text(&self.message);
        } else if !can_replace {
            ui.small("Bypass the selected channel’s instrument in F11 before replacing its sound.");
        } else if !can_add {
            ui.small("All channels are in use. Replace a sound or place the WAV on the Playlist.");
        } else if device.is_none() {
            ui.small("No output device. You can still add samples. Check audio in F10.");
        } else {
            ui.small(
                "Preview plays the original WAV. Adding or replacing embeds a copy in the project.",
            );
        }
        close
    }
}

fn stop(device: Option<&Device>) {
    if let Some(device) = device {
        device.audition_wav(None);
    }
}

impl Studio {
    pub(crate) fn cancel_sample_preview(&mut self) {
        if self.samples.placing.take().is_some() {
            self.status = "Finished placing audio".into();
        }
        self.samples.scan = None;
        self.samples.cancel();
        self.samples.decode = None;
        stop(self.device.as_ref());
    }

    pub(super) fn sample_browser(&mut self, ctx: &egui::Context) -> bool {
        if self.placing_sample() {
            return true;
        }
        self.samples.poll_scan();
        let can_add = self.project.tracks.len() < MAX_TRACKS;
        let can_replace = self.project.tracks[self.track]
            .active_instrument()
            .is_none();
        let mut close = false;
        egui::Window::new("Sample browser")
            .resizable(false)
            .collapsible(false)
            .anchor(Align2::CENTER_CENTER, vec2(0., 0.))
            .show(ctx, |ui| {
                close =
                    self.samples
                        .panel(ui, self.device.as_ref(), self.track, can_add, can_replace);
            });
        if close {
            self.cancel_sample_preview();
            return false;
        }
        if let Some(action) = self.samples.ready() {
            let track = &self.samples.loaded.as_ref().unwrap().track;
            if action == Action::Playlist {
                if self.project.audio_clips.len() >= MAX_AUDIO_CLIPS {
                    self.samples.message = "The Playlist already has 512 audio clips.".into();
                    return true;
                }
                let wav = track.clone();
                self.cancel_sample_preview();
                self.goto(View::Playlist);
                self.samples.placing = Some(Placement {
                    wav,
                    first_clip: None,
                });
                self.status =
                    "Click to place WAV   /   Shift-click for more   /   Esc to finish".into();
                ctx.request_repaint();
            } else if action == Action::Preview {
                if let Some(device) = &self.device {
                    device.audition_wav(track.sample.clone());
                }
            } else {
                let replace = action == Action::Replace;
                let mut next = self.project.clone();
                if replace && can_replace {
                    next.set_sound(self.track, track.clone());
                } else if !replace && can_add {
                    next.tracks.push(track.clone());
                } else {
                    self.samples.message =
                        "Channel unavailable. Choose a different destination.".into();
                    return true;
                }
                if let Err(e) = next.validate().and_then(|_| next.check_sample_budget()) {
                    self.samples.message = e;
                    return true;
                }
                let sound = track.clone();
                drop(next);
                self.cancel_sample_preview();
                if replace {
                    self.replace_track(self.track, sound);
                } else {
                    self.add_track(sound);
                    self.status = "Added WAV to the Channel Rack   /   Ctrl Z to undo".into();
                }
                return false;
            }
        }
        if self.samples.scan.is_some() || self.samples.request.is_some() {
            ctx.request_repaint_after(Duration::from_millis(16));
        }
        true
    }

    /// Only the Playlist handles pointer input until placement is finished.
    /// The normal browser modal still protects shortcuts and external drops.
    pub(super) fn place_browser_sample(
        &mut self,
        s: &Surface,
        inside: bool,
        lane: usize,
        start: usize,
    ) -> Option<(AudioClip, bool)> {
        let pending = self.samples.placing.as_ref()?;
        if s.right {
            self.cancel_sample_preview();
            self.picker = None;
            return None;
        }
        if !inside {
            return None;
        }
        let sample = pending.wav.sample.as_ref()?;
        let first = pending.first_clip;
        let source = first
            .and_then(|i| self.project.audio_clips.get(i))
            .map_or(self.project.audio_sources.len(), |clip| clip.source);
        // The same WAV can span different step counts across tempo markers.
        let length = engine::clip_steps(&self.project, start, sample);
        let clip = AudioClip::new(
            source,
            self.track,
            lane,
            start,
            length.as_ref().copied().unwrap_or(SONG_STEPS - start),
        );
        let fits = length.is_ok() && self.project.fits_audio(clip, None);
        s.p.ctx().set_cursor_icon(if fits {
            CursorIcon::Crosshair
        } else {
            CursorIcon::NotAllowed
        });
        if s.pressed {
            if !fits {
                self.status = length.err().unwrap_or_else(|| {
                    "Choose an empty space for the whole WAV. Esc to finish.".into()
                });
                return Some((clip, false));
            }
            let count = self.project.audio_clips.len();
            if let Some(i) = first {
                self.place_clip(i, clip, true);
            } else {
                self.drop_audio(pending.wav.clone(), (lane, start));
            }
            if self.project.audio_clips.len() == count {
                return Some((clip, false));
            }
            if count + 1 == MAX_AUDIO_CLIPS || !s.p.ctx().input(|i| i.modifiers.shift) {
                self.samples.placing = None;
                self.picker = None;
            } else {
                self.samples.placing.as_mut()?.first_clip = Some(first.unwrap_or(count));
                self.status = "WAV placed. Shift-click for more copies. Esc to finish.".into();
            }
            return None;
        }
        Some((clip, fits))
    }
}

impl SampleBrowser {
    pub(super) fn placing(&self) -> bool {
        self.placing.is_some()
    }
}

#[cfg(test)]
impl SampleBrowser {
    pub(crate) fn reading(&self) -> bool {
        self.scan.is_some() || self.request.is_some()
    }
    pub(crate) fn current(&self) -> Option<&Track> {
        self.loaded.as_ref().map(|ready| &ready.track)
    }
    pub(crate) fn status(&self) -> &str {
        &self.message
    }
    pub(crate) fn count(&self) -> usize {
        self.matches.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn pinned_directories_round_trip_in_an_isolated_settings_file() {
        let dir = std::env::temp_dir().join(format!("music-pins-{}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        let file = dir.join("pins.json");
        let mut browser = SampleBrowser {
            root: Some(dir.clone()),
            ..Default::default()
        };
        browser.toggle_pin(&file).unwrap();
        assert_eq!(read_pins(&file).unwrap(), std::slice::from_ref(&dir));
        browser.toggle_pin(&file).unwrap();
        assert!(read_pins(&file).unwrap().is_empty());
        fs::write(&file, br#"["relative"]"#).unwrap();
        assert!(read_pins(&file).is_err());
        let bad = dir.join("pins.json").join("file");
        assert!(browser.toggle_pin(&bad).is_err());
        assert!(browser.pins.is_empty());
        fs::remove_file(file).unwrap();
        fs::remove_dir(dir).unwrap();
    }

    #[test]
    fn stale_decode_cannot_apply_a_different_file() {
        let (tx, result) = mpsc::channel();
        let mut browser = SampleBrowser {
            matches: vec![1, 0],
            request: Some(Action::Replace),
            decode: Some(Decode { index: 0, result }),
            ..Default::default()
        };
        assert!(browser.ready().is_none());
        tx.send(Ok(Loaded {
            track: Track::new(Sound::Bass),
            peaks: vec![],
        }))
        .unwrap();
        // An empty search must never commit a late success.
        browser.filter();
        assert!(browser.ready().is_none() && browser.loaded.is_none());
        assert!(scan(&std::env::temp_dir(), &AtomicBool::new(true)).is_err());
    }
}
