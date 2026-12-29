use super::*;
use device::{Endpoint, Settings};
use std::sync::atomic::Ordering::Relaxed;

#[cfg(all(test, windows))]
mod report_tests;

#[cfg(windows)]
#[derive(Default)]
struct OutputReport {
    rate: u32,
    channels: u16,
    requested: Option<u32>,
    delivered: usize,
    callbacks: usize,
    late: usize,
    underruns: usize,
    load: usize,
    peak: usize,
    peak_work_us: u32,
    longest: (u32, u32),
}

#[cfg(windows)]
impl OutputReport {
    fn summary(&self) -> String {
        let requested = self
            .requested
            .map_or_else(|| "Auto".to_string(), |v| v.to_string());
        let actual = if self.delivered == 0 || self.rate == 0 {
            "waiting for audio".into()
        } else {
            format!(
                "{} frames ({:.2} ms)",
                self.delivered,
                1000. * self.delivered as f64 / f64::from(self.rate)
            )
        };
        format!(
            "{} Hz  •  {} ch  •  {requested} → {actual}",
            self.rate, self.channels
        )
    }

    fn adjusted(&self) -> bool {
        self.delivered != 0 && self.requested.is_some_and(|n| n as usize != self.delivered)
    }

    fn load_line(&self) -> String {
        if self.callbacks == 0 {
            return "Waiting for a completed callback".into();
        }
        format!(
            "Load {:.1}%   Peak {:.1}%   Over budget {} / {}",
            self.load as f64 / 10.,
            self.peak as f64 / 10.,
            self.late,
            self.callbacks
        )
    }

    fn timing_line(&self) -> String {
        if self.callbacks < 2 || self.longest.0 == 0 {
            return "Waiting for two output callbacks".into();
        }
        let ms = |us: u32| f64::from(us) / 1000.;
        format!(
            "Peak work {:.2} ms   Longest interval {:.2} ms   Prior work {:.2} ms",
            ms(self.peak_work_us),
            ms(self.longest.0),
            ms(self.longest.1)
        )
    }

    // The clipboard gets numeric readings only. Device names, paths and
    // the user's project are deliberately absent from the report type.
    fn copy_text(&self) -> String {
        format!("{}\nWindows output • request → latest callback\n{}\n{}\n{}\nEstimated underruns {}\nInterval is the time between callback starts. Prior work is the render at the start of that interval. Round-trip latency requires a loopback test.",
            BUILD, self.summary(), self.load_line(), self.timing_line(), self.underruns)
    }
}

#[derive(Default)]
pub struct AudioPanel {
    pub open: bool,
    pub active: Settings,
    pub draft: Settings,
    outputs: Vec<Endpoint>,
    inputs: Vec<Endpoint>,
    pub error: String,
    peak: f32,
}

impl AudioPanel {
    pub fn show(&mut self) {
        self.open = true;
        self.draft = self.active.clone();
        self.refresh();
    }
    fn refresh(&mut self) {
        self.error.clear();
        for (input, devices) in [(false, &mut self.outputs), (true, &mut self.inputs)] {
            match device::enumerate(input) {
                Ok(list) => *devices = list,
                Err(msg) => {
                    *devices = vec![Endpoint::Default];
                    self.error = msg;
                }
            }
        }
    }
}

fn choice<T: Clone + PartialEq>(
    ui: &mut egui::Ui,
    label: &str,
    value: &mut T,
    options: impl IntoIterator<Item = T>,
    name: impl Fn(&T) -> String,
) -> bool {
    let old = value.clone();
    ui.horizontal(|ui| {
        ui.add_sized([100., 24.], egui::Label::new(label));
        egui::ComboBox::from_id_salt(label)
            .width(325.)
            .truncate()
            .selected_text(name(value))
            .show_ui(ui, |ui| {
                ui.set_max_width(320.);
                for item in options {
                    let title = name(&item);
                    ui.selectable_value(value, item, title);
                }
            });
    });
    *value != old
}

impl Studio {
    pub fn apply_audio(&mut self) {
        match Device::open(&self.project, &self.live.input, &self.audio.draft) {
            Ok(device) => {
                self.stop();
                self.device = Some(device);
                self.audio.active = self.audio.draft.clone();
                self.audio.error.clear();
                self.audio.peak = 0.;
                self.levels.fill(0.);
                self.status = "Audio ready. Monitoring is muted.".into();
            }
            Err(msg) => {
                self.audio.error = format!("Could not apply settings. {msg}");
            }
        }
    }

    pub(super) fn audio_panel(&mut self, ui: &mut egui::Ui) {
        ui.set_width(455.);
        ui.add_space(5.);
        let panel = &mut self.audio;
        ui.colored_label(ORANGE, "DEVICE SETUP");
        choice(
            ui,
            "Output",
            &mut panel.draft.output,
            panel.outputs.iter().cloned(),
            Endpoint::label,
        );
        choice(
            ui,
            "Buffer",
            &mut panel.draft.frames,
            [
                None,
                Some(64),
                Some(128),
                Some(256),
                Some(512),
                Some(1024),
                Some(2048),
            ],
            |frames| frames.map_or_else(|| "Auto".into(), |n| format!("{n} frames")),
        );
        if choice(
            ui,
            "Input",
            &mut panel.draft.input,
            std::iter::once(None).chain(panel.inputs.iter().cloned().map(Some)),
            |e| e.as_ref().map_or_else(|| "Off".into(), Endpoint::label),
        ) {
            panel.draft.channel = None;
        }
        if panel.draft.input.is_some() {
            choice(
                ui,
                "Source",
                &mut panel.draft.channel,
                std::iter::once(None).chain((0..8).map(Some)),
                |channel| {
                    channel.map_or_else(|| "Mix to mono".into(), |i| format!("Channel {}", i + 1))
                },
            );
        }
        ui.add_space(6.);
        ui.horizontal(|ui| {
            if ui.button("Refresh").clicked() {
                panel.refresh();
            }
            if ui.button("Defaults").clicked() {
                panel.draft = Settings::default();
            }
            if panel.draft != panel.active {
                ui.colored_label(ORANGE, "Changes pending");
            }
        });
        ui.separator();
        if let Some(device) = &self.device {
            let stats = &device.io.stats;
            let frames = stats.frames.load(Relaxed);
            ui.colored_label(GREEN, "ACTIVE OUTPUT");
            ui.label(&device.output);
            #[cfg(windows)]
            let report = OutputReport {
                rate: device.rate,
                channels: device.channels,
                requested: panel.active.frames,
                delivered: frames,
                callbacks: stats.callbacks.load(Relaxed),
                late: stats.over_budget.load(Relaxed),
                underruns: stats.underruns.load(Relaxed),
                load: stats.load.load(Relaxed),
                peak: stats.peak_load.load(Relaxed),
                peak_work_us: stats.peak_work_us.load(Relaxed),
                longest: stats.longest_interval(),
            };
            #[cfg(windows)]
            ui.colored_label(if report.adjusted() { ORANGE } else { FG }, report.summary())
                .on_hover_text("Applied request → latest callback from the driver. Orange indicates a different size. The duration is one callback period.");
            #[cfg(not(windows))]
            ui.monospace(format!(
                "{} Hz   •   {} ch   •   {} frames ({:.1} ms)",
                device.rate,
                device.channels,
                frames,
                1000. * frames as f32 / device.rate as f32
            ));
            #[cfg(windows)]
            ui.label(report.load_line())
                .on_hover_text("Elapsed time as a percentage of one callback period, including scheduling delays. Over budget counts late callbacks since reset.");
            #[cfg(windows)]
            ui.small(report.timing_line())
                .on_hover_text("Longest time between callback starts and the work measured at its beginning. Peak work is the longest single render since reset. Includes scheduling delays.");
            #[cfg(not(windows))]
            ui.monospace(format!("Load {:.1}%   •   Peak {:.1}%   •   Over budget {}",
                stats.load.load(Relaxed) as f32*0.1,stats.peak_load.load(Relaxed) as f32*0.1,
                stats.over_budget.load(Relaxed)))
                .on_hover_text("Callback wall time divided by the delivered buffer duration. Includes scheduling delays.");
            ui.horizontal(|ui| {
                ui.label(format!("Estimated underruns    {}", stats.underruns.load(Relaxed)))
                    .on_hover_text("Counts long output callback gaps. Driver buffering and scheduling can affect this estimate.");
                if ui.small_button("Reset counts").clicked() { stats.reset(); }
                #[cfg(windows)]
                if ui.small_button("Copy stats").on_hover_text("Copy build and output timing readings without device names or project details.").clicked() {
                    ui.ctx().copy_text(report.copy_text());
                }
            });
            if let Some((source, rate, channels)) = &device.io.source {
                ui.add_space(6.);
                ui.colored_label(GREEN, "ACTIVE INPUT");
                ui.label(source);
                ui.monospace(format!(
                    "{rate} Hz   •   {channels} ch   •   {} gaps   •   {} overflows",
                    stats.gaps.load(Relaxed),
                    stats.overruns.load(Relaxed)
                ));
                panel.peak = (panel.peak * 0.91).max(f32::from_bits(stats.peak.swap(0, Relaxed)));
                let db = 20. * panel.peak.max(0.001).log10();
                ui.add(
                    egui::ProgressBar::new(((db + 60.) / 60.).clamp(0., 1.))
                        .text(format!("Input   {db:.1} dBFS"))
                        .fill(if db > -1. { COLORS[2] } else { GREEN }),
                );
                let mut gain = stats.monitor.load(Relaxed);
                ui.horizontal(|ui| {
                    ui.label("Monitor");
                    if ui
                        .add(egui::Slider::new(&mut gain, 0..=100).suffix("%"))
                        .changed()
                    {
                        stats.monitor.store(gain, Relaxed);
                    }
                    if ui.button("Mute").clicked() {
                        stats.monitor.store(0, Relaxed);
                    }
                });
                ui.small("Use headphones to avoid feedback. Monitoring is live and excluded from exports.");
            } else {
                ui.small("Input is off. Choose an input and apply to enable its level meter.");
            }
        } else {
            ui.label("No active output. Choose a device and apply to reconnect.");
        }
        if !panel.error.is_empty() {
            ui.colored_label(COLORS[2], &panel.error);
        }
        ui.separator();
        ui.small(
            "Apply stops playback and mutes monitoring. The driver may adjust the buffer size.",
        );
        ui.add_space(4.);
        let mut apply = false;
        ui.horizontal(|ui| {
            apply = ui.button("Apply devices").clicked();
            if ui.button("Close").clicked() {
                panel.open = false;
            }
        });
        if apply {
            self.apply_audio();
        }
    }
}
