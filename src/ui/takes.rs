use super::*;
use std::sync::atomic::Ordering::Relaxed;

fn waveform(ui: &mut egui::Ui, review: &crate::takes::Review) {
    let (area, _) = ui.allocate_exact_size(vec2(ui.available_width(), 92.), egui::Sense::hover());
    let painter = ui.painter();
    painter.rect_filled(area, 4., DARK);
    let len = review.source.pcm.len();
    let edits = review.edits;
    for (i, &peak) in review.peaks.iter().enumerate() {
        let f = i as f32 / review.peaks.len() as f32;
        let x = area.left() + f * area.width();
        let pos = (f * len as f32) as usize;
        let inside = (edits.start..edits.end).contains(&pos);
        let fade_in = pos.saturating_sub(edits.start) as f32 / edits.fade_in.max(1) as f32;
        let fade_out = edits.end.saturating_sub(pos) as f32 / edits.fade_out.max(1) as f32;
        let gain = if inside {
            fade_in.min(fade_out).min(1.)
        } else {
            1.
        };
        let h = (peak * gain * 42.).max(0.7);
        painter.line_segment(
            [pos2(x, area.center().y - h), pos2(x, area.center().y + h)],
            Stroke::new(1_f32, if inside { GREEN } else { EDGE }),
        );
    }
    for i in [edits.start, edits.end] {
        let x = area.left() + area.width() * i as f32 / len as f32;
        painter.line_segment(
            [pos2(x, area.top()), pos2(x, area.bottom())],
            Stroke::new(2_f32, ORANGE),
        );
    }
}

fn edit_time(
    ui: &mut egui::Ui,
    name: &str,
    frames: &mut usize,
    rate: u32,
    range: std::ops::RangeInclusive<usize>,
) {
    ui.add(
        egui::Slider::new(frames, range)
            .text(name)
            .custom_formatter(move |frames, _| format!("{:.3} s", frames / rate as f64))
            .custom_parser(move |text| {
                text.trim_end_matches('s')
                    .trim()
                    .parse::<f64>()
                    .ok()
                    .map(|n| n * rate as f64)
            }),
    );
}
impl Studio {
    pub(super) fn take_panel(&mut self, ui: &mut egui::Ui) {
        ui.set_width(460.);
        ui.add_space(4.);
        let bars = self.project.patterns[self.pattern].bars;
        ui.colored_label(
            ORANGE,
            format!(
                "PATTERN {}    /    {bars} BAR{}    /    {} BPM",
                self.pattern + 1,
                if bars == 1 { "" } else { "S" },
                self.project.tempo
            ),
        );
        if let Some(review) = &mut self.recorder.review {
            let rate = review.source.rate;
            let len = review.source.pcm.len();
            ui.label(format!(
                "{:.3} s recorded   •   {} Hz   •   mono",
                len as f64 / rate as f64,
                rate
            ));
            waveform(ui, review);
            let e = &mut review.edits;
            let playing = self.recorder.preview.is_some();
            ui.add_enabled_ui(!playing, |ui| {
                ui.spacing_mut().slider_width = 245.;
                edit_time(ui, "Trim start", &mut e.start, rate, 0..=e.end - 1);
                edit_time(ui, "Trim end", &mut e.end, rate, e.start + 1..=len);
                let max = e.end - e.start;
                edit_time(ui, "Fade in", &mut e.fade_in, rate, 0..=max);
                edit_time(ui, "Fade out", &mut e.fade_out, rate, 0..=max);
                ui.checkbox(
                    &mut e.align_start,
                    "Move trimmed audio to the pattern start",
                );
                if ui.button("Reset edits").clicked() {
                    *e = engine::TakeEdits::full(len);
                }
            });
            ui.separator();
            ui.horizontal(|ui| {
                if ui
                    .button(if playing {
                        "Stop preview"
                    } else {
                        "Preview mix"
                    })
                    .clicked()
                {
                    self.preview_capture();
                }
                if ui.button("Keep take").clicked() {
                    self.commit_capture();
                }
                if ui.button("Discard").clicked() {
                    self.stop_preview();
                    self.recorder.review = None;
                    self.recorder.message.clear();
                }
            });
        } else {
            if let Some(d) = &self.device {
                if let Some((name, _, _)) = &d.io.source {
                    ui.label(name);
                    let level = f32::from_bits(d.io.stats.peak.swap(0, Relaxed));
                    ui.add(
                        egui::ProgressBar::new(level.sqrt())
                            .text(format!("Input  {:.1} dBFS", 20. * level.max(0.001).log10()))
                            .fill(if level > 0.95 { COLORS[2] } else { GREEN }),
                    );
                }
            }
            if let Some(plan) = self.transport.capture {
                let t = self.capture_position();
                if t < plan.buffered {
                    ui.heading("Preparing channel audio…");
                } else if let Some(beat) = plan.beat(t) {
                    ui.heading(format!("Count-in    {beat} / 4"));
                } else {
                    ui.colored_label(COLORS[2], "RECORDING");
                }
                let progress = plan.captured(t) as f32 / plan.length as f32;
                ui.add(egui::ProgressBar::new(progress).show_percentage());
                if ui.button("Stop and review    Space").clicked() {
                    self.end_capture();
                }
            } else {
                ui.label("Record one pass onto a new channel. Existing notes and earlier takes keep playing.");
                ui.checkbox(
                    &mut self.recorder.count_in,
                    "One bar of metronome before recording",
                );
                ui.add(
                    egui::Slider::new(&mut self.recorder.offset_ms, 0..=500)
                        .text("Input compensation")
                        .suffix(" ms"),
                );
                ui.small("Measure device delay with plug-ins bypassed. Use headphones to prevent feedback.");
                ui.add_space(5.);
                match self.capture_plan() {
                    Ok(plan) => {
                        if plan.buffered > 0 {
                            ui.small(format!(
                                "{} frames of channel latency are compensated automatically.",
                                plan.buffered
                            ));
                        }
                        if ui.button("Start recording    Space").clicked() {
                            self.start_capture();
                        }
                    }
                    Err(e) => {
                        ui.colored_label(ORANGE, e);
                    }
                }
                ui.horizontal(|ui| {
                    if ui.button("Audio devices").clicked() {
                        self.recorder.open = false;
                        self.audio.show();
                    }
                    if ui.button("Close").clicked() {
                        self.recorder.open = false;
                    }
                });
            }
        }
        if !self.recorder.message.is_empty() {
            ui.colored_label(ORANGE, &self.recorder.message);
        }
    }
}
