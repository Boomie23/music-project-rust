//! Channel plugs share F11's trusted-path review, editor and control workflow.
use super::*;
use music_project::host::{Channels, Paths};
use std::sync::Weak;

#[derive(Default, Copy, Clone, PartialEq)]
pub(super) enum Slot {
    #[default]
    Master,
    Instrument(usize),
    Effect(usize),
}
impl Slot {
    pub(super) fn valid(self, p: &Project) -> bool {
        match self {
            Self::Master => true,
            Self::Instrument(i) | Self::Effect(i) => i < p.tracks.len(),
        }
    }
    pub(super) fn on_track(self, i: usize) -> Self {
        match self {
            Self::Master => self,
            Self::Instrument(_) => Self::Instrument(i),
            Self::Effect(_) => Self::Effect(i),
        }
    }
    pub(super) fn get(self, p: &Project) -> Option<&MasterEffect> {
        match self {
            Self::Master => p.master_fx.as_ref(),
            Self::Instrument(i) => p.tracks.get(i)?.instrument.as_ref(),
            Self::Effect(i) => p.tracks.get(i)?.plugin_fx.as_ref(),
        }
    }
    pub(super) fn set(self, p: &mut Project, fx: Option<MasterEffect>) {
        match self {
            Self::Master => p.master_fx = fx,
            Self::Instrument(i) => p.tracks[i].instrument = fx,
            Self::Effect(i) => p.tracks[i].plugin_fx = fx,
        }
    }
}

// Weak identities allow undo and redo without retaining discarded presets.
// A file containing the same bytes never inherits a trusted session path.
struct Approval {
    state: Weak<Vec<u8>>,
    id: String,
    instrument: bool,
    path: PathBuf,
    failed: bool,
}
impl Approval {
    fn matches(&self, slot: Slot, fx: &MasterEffect) -> bool {
        self.instrument == matches!(slot, Slot::Instrument(_))
            && self.id == fx.id
            && self.state.ptr_eq(&Arc::downgrade(&fx.state))
    }
}
type LiveSetup = (
    engine::LiveChannels,
    Vec<Option<Monitor>>,
    Vec<(usize, String)>,
);
type Signature = Vec<(Option<MasterEffect>, Option<MasterEffect>)>;
#[derive(Default)]
pub(crate) struct ChannelHosts {
    approved: Vec<Approval>,
    device: Option<usize>,
    snapshot: Option<Signature>,
    pending: Option<mpsc::Receiver<Result<LiveSetup, String>>>,
    monitors: Vec<Option<Monitor>>,
    latency: usize,
}
impl ChannelHosts {
    #[cfg(all(windows, test))]
    pub(super) fn monitor(&self, track: usize) -> Option<&Monitor> {
        self.monitors.get(track)?.as_ref()
    }
    pub(crate) fn latency(&self) -> usize {
        self.latency
    }
    fn approval(&self, slot: Slot, fx: &MasterEffect) -> Option<&Approval> {
        self.approved.iter().find(|a| a.matches(slot, fx))
    }
    pub(super) fn bind(&mut self, slot: Slot, fx: &MasterEffect, path: PathBuf) {
        self.approved
            .retain(|a| a.state.strong_count() != 0 && !a.matches(slot, fx));
        self.approved.push(Approval {
            state: Arc::downgrade(&fx.state),
            id: fx.id.clone(),
            instrument: matches!(slot, Slot::Instrument(_)),
            path,
            failed: false,
        });
        self.snapshot = None;
    }
    pub(crate) fn paths(&self, p: &Project) -> Vec<Paths> {
        let path = |slot: Slot| {
            self.approval(slot, slot.get(p)?)
                .filter(|a| !a.failed)
                .map(|a| a.path.clone())
        };
        (0..p.tracks.len())
            .map(|i| Paths {
                instrument: path(Slot::Instrument(i)),
                effect: path(Slot::Effect(i)),
            })
            .collect()
    }
    fn current(&self, p: &Project, device: Option<usize>) -> bool {
        fn same(a: Option<&MasterEffect>, b: Option<&MasterEffect>) -> bool {
            match (a, b) {
                (None, None) => true,
                (Some(a), Some(b)) => {
                    a.id == b.id
                        && a.wet == b.wet
                        && Arc::ptr_eq(&a.state, &b.state)
                        && Arc::ptr_eq(&a.parameters, &b.parameters)
                }
                _ => false,
            }
        }
        self.device == device
            && self.snapshot.as_ref().is_some_and(|sig| {
                sig.len() == p.tracks.len()
                    && sig.iter().zip(&p.tracks).all(|((a, b), t)| {
                        same(a.as_ref(), t.active_instrument())
                            && same(b.as_ref(), t.active_plugin_fx())
                    })
            })
    }
    fn failed(&mut self, p: &Project, i: usize) {
        for slot in [Slot::Instrument(i), Slot::Effect(i)] {
            if let Some(fx) = slot.get(p) {
                if let Some(a) = self.approved.iter_mut().find(|a| a.matches(slot, fx)) {
                    a.failed = true;
                }
            }
        }
        self.monitors[i] = None;
    }
}

pub(crate) fn channel_render(paths: &[Paths], p: &Project) -> Result<Option<Channels>, String> {
    if p.uses_channels() {
        Channels::open(&program()?, p, paths, engine::RATE).map(Some)
    } else {
        Ok(None)
    }
}
impl Studio {
    // Applying a late bank would seek the transport and invalidate the
    // recording generation. Let the current setup settle before count-in.
    pub(crate) fn recording_ready(&mut self) -> bool {
        self.poll_channels();
        !self.master.busy() && self.channel_hosts.pending.is_none()
    }
    pub(crate) fn forget_channels(&mut self) {
        if let Some(d) = &self.device {
            d.channels(None);
        }
        self.channel_hosts = Default::default();
    }
    pub(crate) fn poll_channels(&mut self) {
        if self.transport.capture.is_some() || self.live.recording() {
            return;
        }
        let device = self.device.as_ref().map(|d| d.instance);
        let h = &mut self.channel_hosts;
        let p = &self.project;
        if !h.current(p, device) {
            h.device = device;
            h.snapshot = Some(
                p.tracks
                    .iter()
                    .map(|t| {
                        (
                            t.active_instrument().cloned(),
                            t.active_plugin_fx().cloned(),
                        )
                    })
                    .collect(),
            );
            h.pending = None;
            let detach = !h.monitors.is_empty();
            h.monitors.clear();
            h.latency = 0;
            let Some(d) = &self.device else { return };
            if detach {
                d.channels(None);
            }
            let paths = h.paths(p);
            if p.tracks.iter().zip(&paths).any(|(t, x)| {
                t.active_instrument().is_some() && x.instrument.is_some()
                    || t.active_plugin_fx().is_some() && x.effect.is_some()
            }) {
                let (tx, rx) = mpsc::channel();
                h.pending = Some(rx);
                let rate = d.rate;
                let buffer = d.io.stats.frames.load(Relaxed);
                let project = p.clone();
                std::thread::spawn(move || {
                    let result = program().map(|exe| {
                        let (channels, issues) = Channels::available(&exe, &project, &paths, rate);
                        let (bank, monitors) = engine::LiveChannels::prepare(channels, buffer);
                        (bank, monitors, issues)
                    });
                    let _ = tx.send(result);
                });
            }
            if detach {
                self.seek(self.step);
            }
            return;
        }
        if let Some(rx) = &h.pending {
            let reply = match rx.try_recv() {
                Err(mpsc::TryRecvError::Empty) => return,
                Err(_) => Err("Channel host startup stopped.".into()),
                Ok(reply) => reply,
            };
            h.pending = None;
            match reply {
                Ok((bank, monitors, issues)) => {
                    h.latency = bank.latency;
                    h.monitors = monitors;
                    for (i, e) in issues {
                        h.failed(p, i);
                        self.status = format!("Channel {} failed • F11 to retry • {e}", i + 1);
                    }
                    if let Some(d) = &self.device {
                        d.channels(Some(bank));
                    }
                    self.seek(self.step);
                }
                Err(e) => self.status = e,
            }
            return;
        }
        for i in 0..h.monitors.len() {
            if h.monitors[i].as_ref().is_some_and(Monitor::failed) {
                h.failed(p, i);
                self.status = format!("Channel {} host stopped • F11 to retry", i + 1);
            }
        }
    }
    pub(super) fn select_slot(&mut self, slot: Slot) {
        self.master.slot = slot;
        self.master.mix = None;
        self.master.selection = None;
        self.master.notice.clear();
    }
    pub(super) fn slot_path(&self, slot: Slot, fx: &MasterEffect) -> Option<PathBuf> {
        if slot == Slot::Master {
            self.master
                .binding
                .as_ref()
                .filter(|b| b.matches(fx))
                .map(|b| b.path.clone())
        } else {
            self.channel_hosts
                .approval(slot, fx)
                .map(|a| a.path.clone())
        }
    }
    pub(super) fn wet_panel(&mut self, ui: &mut egui::Ui) {
        let Slot::Effect(i) = self.master.slot else {
            self.master.curve = None;
            return;
        };
        let Some(fx) = self.master.slot.get(&self.project) else {
            self.master.curve = None;
            return;
        };
        let (bar, lane) = self.master.curve.as_mut().unwrap();
        ui.label(format!(
            "Channel {:02}    /    {}    /    Wet mix",
            i + 1,
            ui::abbreviate(&fx.name, 28)
        ));
        let cursor =
            (self.transport.mode == Mode::Song && self.transport.running).then_some(self.step);
        ui::automation(ui, lane, 0, i16::from(fx.wet), bar, cursor);
        let (apply, cancel) = ui
            .horizontal(|ui| {
                (
                    ui.button("Apply automation").clicked(),
                    ui.button("Cancel").clicked(),
                )
            })
            .inner;
        if apply || cancel {
            let (_, lane) = self.master.curve.take().unwrap();
            if apply && self.project.tracks[i].plugin_mix != lane {
                self.before();
                self.project.tracks[i].plugin_mix = lane;
            }
        }
    }
    pub(super) fn channel_panel(&mut self, ui: &mut egui::Ui, mut slot: Slot, busy: bool) {
        if !slot.valid(&self.project) {
            return;
        }
        let instrument = matches!(slot, Slot::Instrument(_));
        ui.add_enabled_ui(!busy, |ui| {
            ui.horizontal(|ui| {
                let mut index = self.track;
                let label = |i: usize| {
                    format!(
                        "{:02}   {}",
                        i + 1,
                        ui::abbreviate(&self.project.tracks[i].name, 22)
                    )
                };
                egui::ComboBox::from_id_salt("plugin_target")
                    .width(208.)
                    .selected_text(label(index))
                    .show_ui(ui, |ui| {
                        for i in 0..self.project.tracks.len() {
                            ui.selectable_value(&mut index, i, label(i));
                        }
                    });
                if index != self.track {
                    self.select(index);
                    slot = slot.on_track(index);
                    self.select_slot(slot);
                }
                if instrument {
                    let mut ch = self.project.tracks[index].note_channel;
                    egui::ComboBox::from_label("MIDI out")
                        .selected_text((ch + 1).to_string())
                        .show_ui(ui, |ui| {
                            for c in 0..16 {
                                ui.selectable_value(&mut ch, c, (c + 1).to_string());
                            }
                        });
                    if ch != self.project.tracks[index].note_channel {
                        self.before();
                        self.project.tracks[index].note_channel = ch;
                        self.seek(self.step);
                    }
                }
            });
            let Some(fx) = slot.get(&self.project).cloned() else {
                ui.label(if instrument {
                    "Choose a mono or stereo instrument. Bypass restores the built-in sound."
                } else {
                    "Select a stereo effect. It processes this source before the mixer."
                });
                return;
            };
            let h = &self.channel_hosts;
            let approval = h.approval(slot, &fx);
            let status = if fx.bypass
                || !instrument && self.project.tracks[self.track].active_plugin_fx().is_none()
            {
                "Bypassed".into()
            } else if approval.is_none() {
                if instrument {
                    "Disconnected • instrument silent"
                } else {
                    "Disconnected • dry"
                }
                .into()
            } else if approval.is_some_and(|a| a.failed) {
                "Host failed • retry required".into()
            } else if self.device.is_none() {
                "Offline render only".into()
            } else if let Some(Some(m)) = h.monitors.get(self.track) {
                format!("{} frames aligned • {} late", h.latency, m.late())
            } else {
                "Connecting…".into()
            };
            ui.label(format!("{}    /    {status}", ui::abbreviate(&fx.name, 28)));
            let path = approval.map(|a| a.path.clone());
            ui.horizontal_wrapped(|ui| {
                if !instrument {
                    let mut wet = self.master.mix.unwrap_or(fx.wet);
                    let response =
                        ui.add(egui::Slider::new(&mut wet, 0..=100).suffix("%").text("Wet"));
                    if response.changed() {
                        self.master.mix = Some(wet);
                    }
                    if self.master.mix.is_some() && !response.dragged() {
                        self.master.mix = None;
                        if wet != fx.wet {
                            self.before();
                            self.project.tracks[self.track]
                                .plugin_fx
                                .as_mut()
                                .unwrap()
                                .wet = wet;
                        }
                    }
                    let lane = &self.project.tracks[self.track].plugin_mix;
                    if ui
                        .selectable_label(!lane.0.is_empty(), "Automate wet")
                        .clicked()
                    {
                        self.master.curve =
                            Some(((self.step / STEPS as usize).min(BARS - 1), lane.clone()));
                    }
                }
                if ui
                    .button(if fx.bypass { "Enable" } else { "Bypass" })
                    .clicked()
                {
                    let mut changed = fx.clone();
                    changed.bypass = !fx.bypass;
                    self.before();
                    slot.set(&mut self.project, Some(changed));
                    self.seek(self.step);
                }
                if let Some(path) = path {
                    for (name, op) in [
                        ("Editor", Operation::Editor),
                        ("Controls", Operation::Inspect),
                        ("Retry", Operation::Restore),
                    ] {
                        if ui.button(name).clicked() {
                            self.start_slot(slot, path.clone(), op);
                        }
                    }
                }
                if ui.button("Remove").clicked() {
                    self.before();
                    slot.set(&mut self.project, None);
                    if !instrument {
                        self.project.tracks[self.track].plugin_mix = Lane::default();
                    }
                    self.seek(self.step);
                }
            });
        });
    }
}

#[cfg(all(test, windows))]
#[test]
#[ignore = "Build test modules with scripts/test-host.ps1"]
fn channel_control_history_recalls_only_approved_states() {
    fn run(a: &mut Studio, slot: Slot, name: &str, op: Operation) {
        let module = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("target/host-fixtures")
            .join(name);
        a.select_slot(slot);
        a.start_slot(slot, module, op);
        let start = std::time::Instant::now();
        while a.master.busy() {
            a.poll_master();
            assert!(start.elapsed() < Duration::from_secs(8));
            std::thread::sleep(Duration::from_millis(10));
        }
        a.poll_channels();
    }
    let mut a = Studio::new(Project::empty(), false);
    let inst = Slot::Instrument(0);
    let fx = Slot::Effect(0);
    run(&mut a, inst, "notes.vst3", Operation::Defaults);
    assert!(
        a.project.tracks[0].instrument.is_some(),
        "{}",
        a.master.notice
    );
    run(&mut a, fx, "gain.vst3", Operation::Defaults);
    run(&mut a, fx, "gain.vst3", Operation::Inspect);
    let draft = a.master.draft.as_mut().unwrap();
    draft.controls[0].value = 0.25;
    let values = draft.values(fx.get(&a.project).unwrap());
    run(&mut a, fx, "gain.vst3", Operation::Apply(values.into()));
    assert_eq!(a.undo.len(), 3);
    let edited = a.project.clone();
    assert_eq!(fx.get(&edited).unwrap().parameters[0].normalized, 0.25);
    for redo in [false, true] {
        a.travel(redo);
        a.poll_channels();
        assert_eq!(
            fx.get(&a.project).unwrap().parameters.len(),
            usize::from(redo)
        );
        assert!(channel_render(&a.channel_hosts.paths(&a.project), &a.project).is_ok());
    }
    assert_eq!(a.project, edited);
    run(&mut a, fx, "exit.clap", Operation::Defaults);
    assert_eq!(a.project, edited);
    assert!(!a.master.notice.is_empty());
    let saved = serde_json::from_slice(&serde_json::to_vec(&edited).unwrap()).unwrap();
    a.reset(saved, None);
    for (slot, name) in [(inst, "notes.vst3"), (fx, "gain.vst3")] {
        assert!(channel_render(&a.channel_hosts.paths(&a.project), &a.project).is_err());
        run(&mut a, slot, name, Operation::Restore);
    }
    assert!(channel_render(&a.channel_hosts.paths(&a.project), &a.project).is_ok());
    assert_eq!(a.project, edited);
    assert!(!a.dirty && a.undo.is_empty());
}
