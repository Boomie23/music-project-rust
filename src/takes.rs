//! Audio overdubs stay outside the project until the user accepts a take.
use super::*;
use engine::{CapturePlan, TakeEdits};
use std::sync::atomic::Ordering::Relaxed;

pub struct Recorder {
    pub open: bool,
    pub count_in: bool,
    pub offset_ms: u32,
    pub review: Option<Review>,
    pub preview: Option<Project>,
    pub message: String,
    baseline: (usize, usize),
}
impl Default for Recorder {
    fn default() -> Self {
        Self {
            open: false,
            count_in: true,
            offset_ms: 0,
            review: None,
            preview: None,
            message: String::new(),
            baseline: (0, 0),
        }
    }
}

pub struct Review {
    pub source: Sample,
    pub edits: TakeEdits,
    pub peaks: Vec<f32>,
}
impl Review {
    pub fn new(source: Sample) -> Self {
        let edits = TakeEdits::full(source.pcm.len());
        let peaks = source
            .pcm
            .chunks(source.pcm.len().div_ceil(420).max(1))
            .map(|block| block.iter().map(|x| x.unsigned_abs()).max().unwrap_or(0) as f32 / 32768.)
            .collect();
        Self {
            source,
            edits,
            peaks,
        }
    }
}
impl Device {
    fn input_errors(&self) -> (usize, usize) {
        (
            self.io.stats.gaps.load(Relaxed),
            self.io.stats.overruns.load(Relaxed),
        )
    }
}
impl Studio {
    pub fn show_recorder(&mut self) {
        self.recorder.open = true;
        self.recorder.message.clear();
    }
    pub fn capture_plan(&self) -> Result<CapturePlan, String> {
        let d = self
            .device
            .as_ref()
            .filter(|d| d.io.tape.is_some())
            .ok_or("Choose an input in Audio devices and apply it first.")?;
        CapturePlan::new(
            &self.project,
            self.pattern,
            d.rate,
            self.recorder.count_in,
            self.recorder.offset_ms,
        )
        .map(|plan| plan.with_channel_latency(self.channel_hosts.latency()))
    }
    pub fn start_capture(&mut self) {
        if !self.recording_ready() {
            self.recorder.message =
                "Wait for plug-ins to finish connecting before recording.".into();
            return;
        }
        let plan = match self.capture_plan() {
            Ok(plan) => plan,
            Err(e) => {
                self.recorder.message = e;
                return;
            }
        };
        self.recorder.baseline = self.device.as_ref().unwrap().input_errors();
        self.recorder.message.clear();
        self.recorder.preview = None;
        self.preview = None;
        self.goto(View::Rack);
        self.seek(0);
        self.transport.running = true;
        self.transport.capture = Some(plan);
    }
    pub fn capture_position(&self) -> usize {
        self.device
            .as_ref()
            .and_then(|d| d.io.tape.as_ref())
            .map_or(0, |t| t.progress(self.transport.generation))
    }
    pub fn check_capture(&mut self) {
        if let Some(plan) = self.transport.capture {
            if plan.captured(self.capture_position()) >= plan.length {
                self.end_capture();
            }
        }
    }
    pub fn end_capture(&mut self) {
        let Some(plan) = self.transport.capture.take() else {
            return;
        };
        let n = plan.captured(self.capture_position());
        self.stop();
        if n == 0 {
            self.recorder.message = "Stopped before the first input frame.".into();
            return;
        }
        let device = self.device.as_ref().unwrap();
        let data = device.io.tape.as_ref().unwrap().read(n);
        if device.input_errors() != self.recorder.baseline {
            self.recorder.message =
                "Input dropped frames during this take. Listen before keeping it.".into();
        } else if data.iter().all(|&x| x == 0) {
            self.recorder.message =
                "This take is silent. Check the input and source channel.".into();
        }
        self.recorder.review = Some(Review::new(Sample {
            rate: device.rate,
            pcm: data,
            right: vec![],
        }));
    }
    fn with_take(&self) -> Result<Project, String> {
        let review = self.recorder.review.as_ref().ok_or("No audio to keep")?;
        let mut next = self.project.clone();
        let sample = review.edits.render(&review.source)?;
        next.add_recording(self.pattern, sample)?;
        next.validate()?;
        Ok(next)
    }
    pub fn stop_preview(&mut self) {
        if self.recorder.preview.take().is_some() {
            self.stop();
            self.revision = true;
        }
    }
    pub fn preview_capture(&mut self) {
        if self.recorder.preview.is_some() {
            self.stop_preview();
            return;
        }
        if self.device.is_none() {
            self.recorder.message =
                "Output unavailable. Keep the take and reconnect with F10.".into();
            return;
        }
        match self.with_take() {
            Ok(p) => {
                self.recorder.preview = Some(p);
                self.revision = true;
                self.transport.running = true;
                self.seek(0);
            }
            Err(e) => self.recorder.message = e,
        }
    }
    pub fn commit_capture(&mut self) {
        self.stop_preview();
        match self.with_take() {
            Ok(project) => {
                let previous = std::mem::replace(&mut self.project, project);
                self.remember(previous);
                self.recorder.review = None;
                self.recorder.open = false;
                self.goto(View::Rack);
                self.select(self.project.tracks.len() - 1);
                self.scroll = self.track.saturating_sub(3);
                self.status =
                    "Kept an embedded audio take. Ctrl Z undoes it. Shift R adds an overdub."
                        .into();
            }
            Err(e) => self.recorder.message = e,
        }
    }
    pub fn capture_keys(&mut self, ctx: &egui::Context) {
        if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            if self.transport.capture.is_some() {
                self.end_capture();
            } else if self.recorder.review.is_some() {
                self.stop_preview();
            } else {
                self.recorder.open = false;
            }
        } else if ctx.input(|i| i.key_pressed(egui::Key::Space)) {
            if self.transport.capture.is_some() {
                self.end_capture();
            } else if self.recorder.review.is_some() {
                self.preview_capture();
            } else {
                self.start_capture();
            }
        }
    }
}
