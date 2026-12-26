//! Channel plugs share F11's trusted-path review, editor and control workflow.
use super::*;
use music_project::host::{ChannelConfig, Channels, HostIssue, Paths, Stage};
use std::sync::Weak;

#[derive(Default, Copy, Clone, PartialEq)]
pub(super) enum Slot {
    #[default]
    Master,
    Instrument(usize),
    Effect(usize, usize),
}
impl Slot {
    pub(super) fn valid(self, p: &Project) -> bool {
        match self {
            Self::Master => true,
            Self::Instrument(i) => i < p.tracks.len(),
            Self::Effect(i, j) => {
                j < MAX_EXTERNAL && p.tracks.get(i).is_some_and(|t| j <= t.external.len())
            }
        }
    }
    pub(super) fn on_track(self, i: usize, p: &Project) -> Self {
        match self {
            Self::Master => self,
            Self::Instrument(_) => Self::Instrument(i),
            Self::Effect(track, j) => {
                Self::Effect(i, if i == track && self.valid(p) { j } else { 0 })
            }
        }
    }
    pub(super) fn get(self, p: &Project) -> Option<&MasterEffect> {
        match self {
            Self::Master => p.master_fx.as_ref(),
            Self::Instrument(i) => p.tracks.get(i)?.instrument.as_ref(),
            Self::Effect(i, j) => Some(&p.tracks.get(i)?.external.get(j)?.effect),
        }
    }
    pub(super) fn set(self, p: &mut Project, fx: Option<MasterEffect>) {
        match self {
            Self::Master => p.master_fx = fx,
            Self::Instrument(i) => p.tracks[i].instrument = fx,
            Self::Effect(i, j) => {
                let inserts = &mut p.tracks[i].external;
                match fx {
                    Some(fx) if j == inserts.len() => inserts.push(ExternalInsert::new(fx)),
                    Some(fx) => inserts[j].effect = fx,
                    None => {
                        inserts.remove(j);
                    }
                }
            }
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
    Vec<(usize, HostIssue)>,
);
type Signature = Vec<ChannelConfig>;

// Keep only the settings on this project's clipboard. Look up approval at
// paste time so that a host failure after Copy cannot restart the failed DLL.
enum PluginCopy {
    Instrument(MasterEffect),
    Inserts(Vec<ExternalInsert>),
}

#[derive(Default)]
pub(crate) struct ChannelHosts {
    approved: Vec<Approval>,
    clipboard: Option<PluginCopy>,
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
                effects: (0..p.tracks[i].external.len())
                    .map(|j| path(Slot::Effect(i, j)))
                    .collect(),
            })
            .collect()
    }
    fn current(&self, p: &Project, device: Option<usize>) -> bool {
        self.device == device
            && self.snapshot.as_ref().is_some_and(|sig| {
                sig.len() == p.tracks.len()
                    && sig.iter().zip(&p.tracks).all(|(s, t)| s.matches(t, true))
            })
    }
    fn failed(&mut self, p: &Project, i: usize, issue: HostIssue) -> String {
        let target = match issue.stage {
            Stage::Instrument => Some(Slot::Instrument(i)),
            Stage::Insert(j) => Some(Slot::Effect(i, j)),
            Stage::Channel => None,
        };
        let slots = std::iter::once(Slot::Instrument(i)).chain(
            p.tracks[i]
                .active_inserts()
                .map(|(j, _)| Slot::Effect(i, j)),
        );
        for slot in slots {
            if target.is_some_and(|s| s != slot) {
                continue;
            }
            if let Some(fx) = slot.get(p) {
                if let Some(a) = self.approved.iter_mut().find(|a| a.matches(slot, fx)) {
                    a.failed = true;
                }
            }
        }
        let label = match issue.stage {
            Stage::Insert(j) => format!("insert {} bypassed", j + 1),
            Stage::Instrument => "instrument silent".into(),
            Stage::Channel => {
                self.monitors[i] = None;
                "host stopped".into()
            }
        };
        format!(
            "Channel {} • {label} • F11 to retry • {}",
            i + 1,
            issue.reason
        )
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
            h.snapshot = Some(p.tracks.iter().map(ChannelConfig::snapshot).collect());
            h.pending = None;
            let detach = !h.monitors.is_empty();
            h.monitors.clear();
            h.latency = 0;
            let Some(d) = &self.device else { return };
            if detach {
                d.channels(None);
            }
            let paths = h.paths(p);
            if p.tracks.iter().zip(&paths).any(|(t, x)| x.connected(t)) {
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
                    for (i, issue) in issues {
                        self.status = h.failed(p, i, issue);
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
            while let Some(issue) = h.monitors[i].as_ref().and_then(Monitor::next_issue) {
                self.status = h.failed(p, i, issue);
            }
            if h.monitors[i].as_ref().is_some_and(Monitor::failed) {
                self.status = h.failed(
                    p,
                    i,
                    HostIssue {
                        stage: Stage::Channel,
                        reason: "Worker stopped".into(),
                    },
                );
            }
        }
    }
    pub(super) fn select_slot(&mut self, slot: Slot) {
        self.master.slot = slot;
        self.master.mix = None;
        self.master.selection = None;
        self.master.notice.clear();
    }
    // Visit active processors in signal order. An unapproved preset always
    // needs confirmation, even if its ID matches another connected slot.
    pub(super) fn missing_plugins(&mut self, ui: &mut egui::Ui) {
        let mut first = None;
        let mut after = None;
        let mut found = false;
        let mut count = 0;
        let mut visit = |slot: Slot, missing: bool| {
            if missing {
                count += 1;
                first.get_or_insert(slot);
                if found {
                    after.get_or_insert(slot);
                }
            }
            found |= self.master.slot == slot;
        };
        for (i, t) in self.project.tracks.iter().enumerate() {
            let slots = std::iter::once(Slot::Instrument(i))
                .chain((0..t.external.len()).map(|j| Slot::Effect(i, j)));
            for slot in slots {
                let active = match slot {
                    Slot::Instrument(_) => t.active_instrument(),
                    Slot::Effect(_, j) => t.external[j].active(),
                    Slot::Master => unreachable!(),
                };
                visit(
                    slot,
                    active.is_some_and(|fx| {
                        self.channel_hosts
                            .approval(slot, fx)
                            .is_none_or(|a| a.failed)
                    }),
                );
            }
        }
        visit(
            Slot::Master,
            self.project.active_effect().is_some() && self.master.exporter(&self.project).is_none(),
        );
        if let Some(next) = after.or(first) {
            if ui
                .button(format!("Missing ({count})"))
                .on_hover_text(
                    "Visit the next missing or failed plug-in blocking WAV and stem export",
                )
                .clicked()
            {
                if let Slot::Instrument(i) | Slot::Effect(i, _) = next {
                    self.select(i);
                }
                self.select_slot(next);
            }
        }
    }

    fn matching_module(&self, slot: Slot, fx: &MasterEffect) -> Option<PathBuf> {
        let mut paths = self
            .channel_hosts
            .approved
            .iter()
            .filter(|a| {
                !a.failed
                    && a.state.strong_count() > 0
                    && a.id == fx.id
                    && a.instrument == matches!(slot, Slot::Instrument(_))
            })
            .map(|a| &a.path);
        let first = paths.next()?;
        paths.all(|p| p == first).then(|| first.clone())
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
        let Slot::Effect(i, j) = self.master.slot else {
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
            if apply && self.project.tracks[i].external[j].mix != lane {
                self.before();
                self.project.tracks[i].external[j].mix = lane;
            }
        }
    }
    fn copy_channels(&mut self, slot: Slot, whole_chain: bool) {
        let copy = match slot {
            Slot::Instrument(i) => self.project.tracks[i]
                .instrument
                .clone()
                .map(PluginCopy::Instrument),
            Slot::Effect(i, j) => {
                let inserts = &self.project.tracks[i].external;
                if whole_chain && !inserts.is_empty() {
                    Some(PluginCopy::Inserts(inserts.clone()))
                } else {
                    inserts
                        .get(j)
                        .map(|fx| PluginCopy::Inserts(vec![fx.clone()]))
                }
            }
            Slot::Master => None,
        };
        if copy.is_some() {
            self.channel_hosts.clipboard = copy;
        }
    }

    fn paste_channels(&mut self, slot: Slot) -> Result<(), String> {
        let mut next = self.project.clone();
        let mut approvals = Vec::new();
        let mut independent = |target, fx: &mut MasterEffect| {
            if let Some(a) = self
                .channel_hosts
                .approval(target, fx)
                .filter(|a| !a.failed)
            {
                approvals.push((target, a.path.clone()));
            }
            // The state identity is also the approval and failure identity.
            // Two identical presets must remain independently recoverable.
            fx.state = Arc::new((*fx.state).clone());
        };
        let first = match (slot, &self.channel_hosts.clipboard) {
            (Slot::Instrument(i), Some(PluginCopy::Instrument(source))) => {
                if next.tracks[i].instrument.is_some() {
                    return Err("Choose an empty instrument slot.".into());
                }
                let mut fx = source.clone();
                independent(slot, &mut fx);
                next.tracks[i].instrument = Some(fx);
                slot
            }
            (Slot::Effect(i, _), Some(PluginCopy::Inserts(source))) => {
                let inserts = &mut next.tracks[i].external;
                let start = inserts.len();
                if start + source.len() > MAX_EXTERNAL {
                    return Err("There are too few empty insert slots for this chain.".into());
                }
                for mut item in source.iter().cloned() {
                    independent(Slot::Effect(i, inserts.len()), &mut item.effect);
                    inserts.push(item);
                }
                Slot::Effect(i, start)
            }
            _ => return Err("Copy a matching channel plug-in first.".into()),
        };
        next.validate()?;
        next.check_sample_budget()?;
        self.before();
        self.project = next;
        for (target, path) in approvals {
            self.channel_hosts
                .bind(target, target.get(&self.project).unwrap(), path);
        }
        self.select_slot(first);
        self.seek(self.step);
        Ok(())
    }

    fn clipboard_panel(&mut self, ui: &mut egui::Ui, slot: Slot) {
        ui.horizontal_wrapped(|ui| {
            self.rack_actions(ui);
            let instrument = matches!(slot, Slot::Instrument(_));
            let occupied = slot.get(&self.project).is_some();
            if occupied {
                let copy = if instrument {
                    "Copy instrument"
                } else {
                    "Copy insert"
                };
                if ui.button(copy).clicked() {
                    self.copy_channels(slot, false);
                }
            }
            let count = self.project.tracks[self.track].external.len();
            if !instrument && count > 1 && ui.button("Copy chain").clicked() {
                self.copy_channels(slot, true);
            }
            let (enabled, title, hint) = match &self.channel_hosts.clipboard {
                Some(PluginCopy::Instrument(fx)) if instrument => (
                    !occupied,
                    "Paste instrument".to_owned(),
                    format!("Paste {} into an empty instrument slot", fx.name),
                ),
                Some(PluginCopy::Inserts(items)) if !instrument => (
                    count + items.len() <= MAX_EXTERNAL,
                    format!("Append ({})", items.len()),
                    format!(
                        "Append with wet automation. {} free slots",
                        MAX_EXTERNAL - count
                    ),
                ),
                _ => return,
            };
            if ui
                .add_enabled(enabled, egui::Button::new(title))
                .on_hover_text(&hint)
                .on_disabled_hover_text(hint)
                .clicked()
            {
                if let Err(e) = self.paste_channels(slot) {
                    self.master.notice = e;
                }
            }
        });
    }

    fn select_insert(&mut self, ui: &mut egui::Ui, track: usize, current: usize) -> Slot {
        let items = &self.project.tracks[track].external;
        let count = items.len();
        let mut selected = current;
        ui.horizontal(|ui| {
            ui.label("Order");
            for (n, item) in items.iter().enumerate() {
                let label = if item.active().is_some() {
                    format!("{}", n + 1)
                } else {
                    format!("{}×", n + 1)
                };
                let issue = match self
                    .channel_hosts
                    .approval(Slot::Effect(track, n), &item.effect)
                {
                    _ if item.active().is_none() => "Bypassed",
                    Some(a) if a.failed => "Failed",
                    None => "Disconnected",
                    Some(_) => "",
                };
                let mut label = egui::RichText::new(label);
                if !issue.is_empty() && item.active().is_some() {
                    label = label.color(ui::MASTER_COLOR);
                }
                ui.selectable_value(&mut selected, n, label)
                    .on_hover_text(format!("{}  {issue}", item.effect.name));
            }
            if count < MAX_EXTERNAL {
                ui.selectable_value(&mut selected, count, "+ Add")
                    .on_hover_text("Choose an empty insert at the end of the chain");
            }
        });
        if selected < count {
            let destination = ui
                .horizontal(|ui| {
                    ui.label(format!("Insert {} of {}", selected + 1, count));
                    let earlier = ui
                        .add_enabled(selected > 0, egui::Button::new("Earlier"))
                        .clicked();
                    let later = ui
                        .add_enabled(selected + 1 < count, egui::Button::new("Later"))
                        .clicked();
                    if earlier {
                        selected - 1
                    } else if later {
                        selected + 1
                    } else {
                        selected
                    }
                })
                .inner;
            if destination != selected {
                self.before();
                self.project.tracks[track]
                    .external
                    .swap(selected, destination);
                self.seek(self.step);
                selected = destination;
            }
        }
        let slot = Slot::Effect(track, selected);
        if current != selected {
            self.select_slot(slot);
        }
        slot
    }

    pub(super) fn channel_panel(&mut self, ui: &mut egui::Ui, slot: Slot, busy: bool) {
        if !slot.valid(&self.project) {
            return;
        }
        ui.add_enabled_ui(!busy, |ui| self.slot_editor(ui, slot));
    }

    fn slot_editor(&mut self, ui: &mut egui::Ui, mut slot: Slot) {
        let instrument = matches!(slot, Slot::Instrument(_));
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
                slot = slot.on_track(index, &self.project);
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
        if let Slot::Effect(i, j) = slot {
            slot = self.select_insert(ui, i, j);
        }
        self.clipboard_panel(ui, slot);
        slot = self.master.slot;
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
            || matches!(slot, Slot::Effect(i, j) if self.project.tracks[i].external[j].active().is_none())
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
        if path.is_none() && self.master.selection.is_none() {
            if let Some(module) = self.matching_module(slot, &fx) {
                if ui
                    .button("Review matching file")
                    .on_hover_text(module.display().to_string())
                    .clicked()
                {
                    self.master.selection = Some(module);
                }
            }
        }
        ui.horizontal_wrapped(|ui| {
            if let Slot::Effect(i, j) = slot {
                let mut wet = self.master.mix.unwrap_or(fx.wet);
                let response = ui.add(egui::Slider::new(&mut wet, 0..=100).suffix("%").text("Wet"));
                if response.changed() {
                    self.master.mix = Some(wet);
                }
                if self.master.mix.is_some() && !response.dragged() {
                    self.master.mix = None;
                    if wet != fx.wet {
                        self.before();
                        self.project.tracks[i].external[j].effect.wet = wet;
                    }
                }
                let lane = &self.project.tracks[i].external[j].mix;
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
                if let Slot::Effect(i, j) = slot {
                    self.select_slot(Slot::Effect(
                        i,
                        j.min(self.project.tracks[i].external.len().saturating_sub(1)),
                    ));
                }
                self.seek(self.step);
            }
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
    let fx = Slot::Effect(0, 0);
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
    // Two instances of the same file have independent approvals, even
    // when the plug-in has an empty state and no native editor.
    let second = Slot::Effect(0, 1);
    run(&mut a, second, "gain.vst3", Operation::Defaults);
    assert!(second.get(&a.project).unwrap().parameters.is_empty());
    a.channel_hosts.failed(
        &a.project,
        0,
        HostIssue {
            stage: Stage::Insert(1),
            reason: "Stopped".into(),
        },
    );
    let paths = a.channel_hosts.paths(&a.project);
    assert!(paths[0].instrument.is_some() && paths[0].effects[0].is_some());
    assert!(paths[0].effects[1].is_none());
    assert!(channel_render(&paths, &a.project).is_err());
    run(&mut a, second, "gain.vst3", Operation::Restore);
    assert!(channel_render(&a.channel_hosts.paths(&a.project), &a.project).is_ok());
    a.before();
    a.project.tracks[0].external.swap(0, 1);
    assert_eq!(
        second.get(&a.project).unwrap().parameters[0].normalized,
        0.25
    );
    let edited = a.project.clone();
    let saved = serde_json::from_slice(&serde_json::to_vec(&edited).unwrap()).unwrap();
    a.reset(saved, None);
    for (slot, name) in [
        (inst, "notes.vst3"),
        (fx, "gain.vst3"),
        (second, "gain.vst3"),
    ] {
        assert!(channel_render(&a.channel_hosts.paths(&a.project), &a.project).is_err());
        run(&mut a, slot, name, Operation::Restore);
    }
    assert!(channel_render(&a.channel_hosts.paths(&a.project), &a.project).is_ok());
    assert_eq!(a.project, edited);
    assert!(!a.dirty && a.undo.is_empty());
    // Copies may reuse this session's known path. They must have separate
    // identities so that failures and retries apply only to their own slot.
    a.copy_channels(fx, true);
    a.paste_channels(Slot::Effect(1, 0)).unwrap();
    assert_eq!(a.project.tracks[0].external, a.project.tracks[1].external);
    assert!(channel_render(&a.channel_hosts.paths(&a.project), &a.project).is_ok());
    a.channel_hosts.failed(
        &a.project,
        0,
        HostIssue {
            stage: Stage::Insert(0),
            reason: "Test failure after copy".into(),
        },
    );
    a.paste_channels(Slot::Effect(2, 0)).unwrap();
    let paths = a.channel_hosts.paths(&a.project);
    assert!(paths[0].effects[0].is_none());
    assert!(paths[1].effects.iter().all(Option::is_some));
    assert!(paths[2].effects[0].is_none());
    assert!(paths[2].effects[1].is_some());
    let missing = Slot::Effect(2, 0);
    assert_eq!(
        a.matching_module(missing, missing.get(&a.project).unwrap()),
        paths[1].effects[0]
    );
    assert!(a
        .matching_module(inst, missing.get(&a.project).unwrap())
        .is_none());
    a.reset(edited, None);
    assert!(a.channel_hosts.clipboard.is_none());
    assert!(a.channel_hosts.paths(&a.project)[0]
        .effects
        .iter()
        .all(Option::is_none));
}
