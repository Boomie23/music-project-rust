use super::*;

/// Dropping the modal cancels the worker even when closing the project.
pub(crate) struct Resampling {
    before: Project,
    result: mpsc::Receiver<Result<Project, String>>,
    progress: Arc<AtomicU8>,
    name: String,
}

impl Drop for Resampling {
    fn drop(&mut self) {
        self.progress.store(u8::MAX, Relaxed);
    }
}

impl Studio {
    pub(crate) fn resample(&mut self) {
        if self.exporting.is_some() || self.resampling.is_some() {
            self.status = "Wait for the current render to finish.".into();
            return;
        }
        if self.project.tracks.len() >= MAX_TRACKS {
            self.status = "Resampling needs a free channel. All 16 are in use.".into();
            return;
        }
        let mode = self.transport.mode;
        let (bars, name) = match mode {
            Mode::Pattern(i) => (None, format!("Pattern {}", i + 1)),
            Mode::Song => {
                let Some((a, b)) = self.transport.song_loop else {
                    self.status = "Select bars on the Playlist ruler to resample.".into();
                    return;
                };
                (Some((a, b)), format!("Playlist bars {}–{b}", a + 1))
            }
        };
        let mut project = self.project.clone();
        let binding = self.master.exporter(&project);
        let paths = self.channel_hosts.paths(&project);
        let (tx, result) = mpsc::channel();
        let progress = Arc::new(AtomicU8::new(0));
        self.resampling = Some(Resampling {
            before: project.clone(),
            result,
            progress: progress.clone(),
            name,
        });
        std::thread::spawn(move || {
            let result = master::for_render(binding, &project).and_then(|host| {
                let sample = engine::resample_mix(
                    &project,
                    mode,
                    bars,
                    host,
                    master::channel_render(&paths, &project)?,
                    |percent| progress.fetch_max(percent, Relaxed) != u8::MAX,
                )?;
                project.add_resample(sample)?;
                Ok(project)
            });
            let _ = tx.send(result);
        });
    }

    pub(crate) fn cancel_resample(&mut self) {
        if self.resampling.take().is_some() {
            self.status = "Resampling cancelled.".into();
        }
    }

    pub(super) fn resample_panel(&mut self, ctx: &egui::Context) {
        let Some(job) = &self.resampling else { return };
        let mut cancel = false;
        egui::Window::new("Resample to Channel Rack")
            .anchor(Align2::CENTER_CENTER, vec2(0., 0.))
            .resizable(false)
            .collapsible(false)
            .show(ctx, |ui| {
                ui.set_width(350.);
                ui.colored_label(
                    GREEN,
                    format!("{}   /   {}%", job.name, job.progress.load(Relaxed)),
                );
                ui.label("Rendering the stereo mix with effects at 48 kHz.");
                cancel = ui.button("Cancel   Esc").clicked();
            });
        if cancel {
            self.cancel_resample();
            return;
        }
        let result = match job.result.try_recv() {
            Err(mpsc::TryRecvError::Empty) => {
                ctx.request_repaint_after(Duration::from_millis(30));
                return;
            }
            Err(mpsc::TryRecvError::Disconnected) => Err("Resampling worker stopped.".into()),
            Ok(result) => result,
        };
        let current = self.project == job.before;
        self.resampling = None;
        match result {
            Ok(project) if current => {
                self.stop();
                let original = std::mem::replace(&mut self.project, project);
                self.remember(original);
                let i = self.project.tracks.len() - 1;
                self.select(i);
                self.scroll = i.saturating_sub(7);
                self.goto(View::Rack);
                self.status = format!(
                    "Stereo mix added on channel {}. Open Sound to trim or slice it.",
                    i + 1
                );
            }
            Ok(_) => self.status = "Project changed. Discarded the resample.".into(),
            Err(error) => self.status = error,
        }
        ctx.request_repaint();
    }
}
