use super::*;

#[cfg(windows)]
#[derive(Default)]
pub(crate) enum ClipProcess {
    #[default]
    Idle,
    Working {
        before: Box<Project>,
        receiver: mpsc::Receiver<Result<Project, String>>,
    },
    Error(String),
}

/// Cached on the editor side. Copies of a clip share a single waveform.
#[derive(Default)]
pub(crate) struct ClipWaves(Vec<(Arc<Sample>, Vec<f32>)>);
impl ClipWaves {
    fn prepare(&mut self, project: &Project) {
        self.0.truncate(project.audio_sources.len());
        for (i, src) in project.audio_sources.iter().enumerate() {
            if self
                .0
                .get(i)
                .is_some_and(|(s, _)| Arc::ptr_eq(s, &src.sample))
            {
                continue;
            }
            let n = src.sample.pcm.len();
            let bins = n.min(2048);
            let peaks = (0..bins)
                .map(|k| {
                    let a = k * n / bins;
                    let b = (k + 1) * n / bins;
                    src.sample.pcm[a..b]
                        .iter()
                        .chain(src.sample.right.get(a..b).unwrap_or_default())
                        .map(|x| x.unsigned_abs())
                        .max()
                        .unwrap_or_default() as f32
                        / 32768.
                })
                .collect();
            let item = (Arc::clone(&src.sample), peaks);
            if i == self.0.len() {
                self.0.push(item);
            } else {
                self.0[i] = item;
            }
        }
    }
}

impl Studio {
    #[cfg(windows)]
    fn clip_busy(&mut self, ui: &mut egui::Ui) -> bool {
        let ClipProcess::Working { before, receiver } = &self.clip_process else {
            return false;
        };
        ui.set_width(412.);
        ui.label("Processing a separate copy of the audio…");
        if ui.button("Cancel   Esc").clicked() {
            self.clip_process = ClipProcess::Idle;
            self.clip_edit = None;
            return true;
        }
        let result = match receiver.try_recv() {
            Err(mpsc::TryRecvError::Empty) => {
                ui.ctx().request_repaint_after(Duration::from_millis(30));
                return true;
            }
            Err(mpsc::TryRecvError::Disconnected) => Err("Audio processing stopped.".into()),
            Ok(result) => result,
        };
        if self.project != **before {
            self.clip_edit = None;
            self.clip_process = ClipProcess::Idle;
            self.status = "Project changed. Discarded the processed clip.".into();
            return true;
        }
        match result {
            Ok(project) => {
                self.clip_process = ClipProcess::Idle;
                self.clip_edit = None;
                if project != self.project {
                    let old = std::mem::replace(&mut self.project, project);
                    self.remember(old);
                    self.status = "Processed one WAV placement. Ctrl+Z to undo.".into();
                } else {
                    self.status = "Audio already matches this placement.".into();
                }
            }
            Err(error) => self.clip_process = ClipProcess::Error(error),
        }
        ui.ctx().request_repaint();
        true
    }

    #[cfg(windows)]
    pub(crate) fn process_clip(
        &mut self,
        index: usize,
        draft: AudioClip,
        action: engine::ClipTransform,
    ) {
        let (sender, receiver) = mpsc::channel();
        let project = self.project.clone();
        self.clip_process = ClipProcess::Working {
            before: Box::new(project.clone()),
            receiver,
        };
        std::thread::spawn(move || {
            let _ = sender.send(engine::transform_clip(project, index, draft, action));
        });
    }

    pub(crate) fn drop_audio(&mut self, wav: Track, (lane, start): (usize, usize)) {
        let Some(sample) = wav.sample.as_ref() else {
            return;
        };
        let original = self.project.clone();
        let result = engine::clip_steps(&self.project, start, sample).and_then(|steps| {
            self.project
                .place_audio(wav, self.track, lane, start, steps)
        });
        match result {
            Ok(_) => {
                self.remember(original);
                self.transport.mode = Mode::Song;
                self.seek(start);
                self.status = format!(
                    "WAV on lane {}  /  Mixer {}  /  Double-click to edit. Shift-click to split.",
                    lane + 1,
                    self.track + 1
                );
            }
            Err(e) => self.status = e,
        }
    }

    pub(super) fn clip_panel(&mut self, ui: &mut egui::Ui) {
        let Some((index, mut c)) = self.clip_edit else {
            return;
        };
        #[cfg(windows)]
        if self.clip_busy(ui) {
            return;
        }
        let Some(&original) = self.project.audio_clips.get(index) else {
            self.clip_edit = None;
            return;
        };
        let source = &self.project.audio_sources[c.source];
        let sample = &source.sample;
        ui.set_width(412.);
        ui.heading(short(&source.name, 36));
        ui.label(format!(
            "Lane {}   /   Bar {}, step {}   /   {:.3} s source",
            c.lane + 1,
            c.start / 16 + 1,
            c.start % 16 + 1,
            sample.pcm.len() as f64 / sample.rate as f64
        ));
        ui.separator();
        let mut channel = c.track + 1;
        ui.horizontal(|ui| {
            ui.add(egui::Slider::new(&mut channel, 1..=self.project.tracks.len()).text("Mixer"));
            c.track = channel - 1;
            ui.colored_label(
                color(c.track),
                short(&self.project.tracks[c.track].name, 14),
            );
        });
        ui.add(
            egui::Slider::new(&mut c.gain, 0..=200)
                .text("Clip gain")
                .suffix("%"),
        );
        ui.add(egui::Slider::new(&mut c.steps, 1..=SONG_STEPS - c.start).text("Length in steps"));
        #[cfg(windows)]
        ui.horizontal(|ui| {
            for (name, steps) in [("½ bar", 8), ("1 bar", 16), ("2 bars", 32), ("4 bars", 64)] {
                if ui
                    .add_enabled(steps <= SONG_STEPS - c.start, egui::Button::new(name))
                    .clicked()
                {
                    c.steps = steps;
                }
            }
        });
        ui.add(
            egui::Slider::new(&mut c.offset, 0..=sample.timeline_frames() - 1)
                .text("Source offset (48 kHz frames)"),
        );
        ui.label(format!(
            "Start {:.3} s into the file. The clip stops at its end or the end of the WAV.",
            c.offset as f64 / engine::RATE as f64
        ));
        ui.add(
            egui::Slider::new(&mut c.fade_in, 0..=5000)
                .text("Fade in")
                .suffix(" ms"),
        );
        ui.add(
            egui::Slider::new(&mut c.fade_out, 0..=5000)
                .text("Fade out")
                .suffix(" ms"),
        );
        ui.horizontal(|ui| {
            if ui.button("Short fades").clicked() {
                c.fade_in = 10;
                c.fade_out = 10;
            }
            if ui.button("Reset edits").clicked() {
                c = original;
            }
        });
        let fits = self.project.fits_audio(c, Some(index));
        if !fits {
            ui.colored_label(ORANGE, "Shorten the clip to avoid overlap.");
        }
        #[cfg(windows)]
        if self.clip_edit != Some((index, c)) {
            self.clip_process = ClipProcess::Idle;
        }
        self.clip_edit = Some((index, c));
        ui.separator();
        #[cfg(windows)]
        {
            let start = engine::song_boundary(c.start, engine::RATE, &self.project);
            let span = |end| engine::song_boundary(end, engine::RATE, &self.project) - start;
            let frames = span(original.end()).min(u64::from(sample.timeline_frames() - c.offset));
            let target = span(c.end());
            ui.label(format!(
                "Fit {:.3} s into {:.3} s   /   {:.1}%",
                frames as f64 / engine::RATE as f64,
                target as f64 / engine::RATE as f64,
                100. * target as f64 / frames as f64,
            ));
            ui.small("Fit stretches the original audio. Reverse uses the chosen length. Both apply these settings to this clip only.");
            let mut action = None;
            ui.horizontal(|ui| {
                if ui
                    .add_enabled(fits, egui::Button::new("Fit to length"))
                    .clicked()
                {
                    action = Some(engine::ClipTransform::Fit);
                }
                if ui
                    .add_enabled(fits, egui::Button::new("Reverse audio"))
                    .clicked()
                {
                    action = Some(engine::ClipTransform::Reverse);
                }
            });
            if let ClipProcess::Error(error) = &self.clip_process {
                ui.colored_label(ORANGE, error);
            }
            if let Some(action) = action {
                self.process_clip(index, c, action);
                return;
            }
            ui.separator();
        }
        ui.horizontal(|ui| {
            if ui.button("Cancel   Esc").clicked() {
                self.clip_edit = None;
                #[cfg(windows)]
                {
                    self.clip_process = ClipProcess::Idle;
                }
            }
            if ui
                .add_enabled(fits, egui::Button::new("Apply clip"))
                .clicked()
            {
                if c != original {
                    self.place_clip(index, c, false);
                }
                self.clip_edit = None;
            }
        });
    }

    pub(super) fn place_clip(&mut self, index: usize, clip: AudioClip, copy: bool) {
        let before = self.project.clone();
        match self.project.edit_audio(index, clip, copy) {
            Ok(()) => {
                self.remember(before);
                self.status = if copy {
                    "Copied audio clip"
                } else {
                    "Edited audio clip"
                }
                .into();
            }
            Err(e) => self.status = e,
        }
    }

    pub(super) fn clip_press(&mut self, index: usize, step: usize, s: &Surface) {
        let c = self.project.audio_clips[index];
        if s.right {
            let before = self.project.clone();
            self.project.remove_audio(index);
            self.remember(before);
            self.status = "Removed audio clip   /   Ctrl Z to undo".into();
        } else if s.p.ctx().input(|i| i.modifiers.shift) {
            let before = self.project.clone();
            match engine::cut_audio(&mut self.project, index, step) {
                Ok(()) => {
                    self.remember(before);
                    self.status = "Split audio at the grid line".into();
                }
                Err(e) => self.status = e,
            }
        } else {
            self.drag = Some(Drag::AudioClip {
                index,
                offset: step - c.start,
                copy: s.p.ctx().input(|i| i.modifiers.command),
            });
        }
    }

    pub(super) fn draw_audio(&mut self, s: &Surface, area: Rect, first: usize, dx: f32, h: f32) {
        self.clip_waves.prepare(&self.project);
        if self.project.audio_clips.is_empty() {
            return;
        }
        let grid = engine::timeline_grid(&self.project);
        let x = |step: usize| area.left() + (step as f32 - (first * 16) as f32) * dx;
        for c in &self.project.audio_clips {
            if !(self.first_lane..self.first_lane + playlist::VISIBLE_LANES).contains(&c.lane) {
                continue;
            }
            let l = x(c.start).max(area.left());
            let r = x(c.end()).min(area.right());
            if r <= l {
                continue;
            }
            let y = area.top() + h * (c.lane - self.first_lane) as f32;
            let bounds = rect(l, y, (r - l - 1.).max(1.), h - 2.);
            let accent = color(c.track);
            s.fill(bounds, tint(DARK, accent, 0.22), 2.);
            s.fill(rect(l, y, bounds.width(), 3.), accent, 1.);
            let source = &self.project.audio_sources[c.source];
            let peaks = &self.clip_waves.0[c.source].1;
            let total = source.sample.timeline_frames() as f32;
            let duration = (total - c.offset as f32).min((grid[c.end()] - grid[c.start]) as f32);
            let mid = bounds.center().y + 4.;
            for col in 0..bounds.width().ceil() as usize {
                let px = l + col as f32;
                let rel = (px - x(c.start)) / dx;
                let step = c.start + (rel as usize).min(c.steps - 1);
                let elapsed = (grid[step] - grid[c.start]) as f32
                    + (grid[step + 1] - grid[step]) as f32 * rel.fract();
                if elapsed >= duration {
                    break;
                }
                let pos = ((elapsed + c.offset as f32) / total * peaks.len() as f32) as usize;
                let mut amp = peaks[pos.min(peaks.len() - 1)] * c.gain as f32 / 100.;
                if c.fade_in > 0 {
                    amp *= (elapsed / (48. * c.fade_in as f32)).min(1.);
                }
                if c.fade_out > 0 {
                    amp *= ((duration - elapsed) / (48. * c.fade_out as f32)).min(1.);
                }
                let height = (amp.min(1.) * (h - 17.) / 2.).max(0.6);
                s.line(px, mid - height, px, mid + height, accent, 1.);
            }
            if bounds.width() > 46. {
                let label = short(
                    &format!("{:02} {}", c.track + 1, source.name),
                    ((bounds.width() - 5.) / 7.) as usize,
                );
                s.p.with_clip_rect(bounds).text(
                    pos2(l + 3., y + 2.),
                    Align2::LEFT_TOP,
                    label,
                    FontId::monospace(11.),
                    FG,
                );
            }
            if s.over(bounds) {
                s.edge(bounds, FG);
                if !s.down {
                    s.p.ctx().set_cursor_icon(CursorIcon::Grab);
                }
            }
        }
    }
}
