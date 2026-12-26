//! Session-only bindings. Opening a project, a recovery file or a preset
//! never executes a DLL path supplied by a file.
use super::*;
use music_project::host::{Control, Live, Monitor, Session};
mod channels;
mod rack;
use channels::Slot;
pub(crate) use channels::{channel_render, ChannelHosts};

enum Operation {
    Defaults,
    Restore,
    Editor,
    Inspect,
    Apply(Arc<Vec<EffectValue>>),
}
enum Reply {
    Ready(Session),
    Controls(Vec<Control>),
}
struct Draft {
    controls: Vec<Control>,
    original: Vec<f64>,
    search: String,
}
impl Draft {
    fn new(controls: Vec<Control>) -> Self {
        Self {
            original: controls.iter().map(|c| c.value).collect(),
            controls,
            search: String::new(),
        }
    }
    fn values(&self, fx: &MasterEffect) -> Vec<EffectValue> {
        let mut values = fx.parameters.as_ref().clone();
        for (c, &original) in self.controls.iter().zip(&self.original) {
            if c.value == original {
                continue;
            }
            if let Some(value) = values.iter_mut().find(|p| p.id == c.id) {
                value.normalized = c.snap(c.value);
            } else {
                values.push(EffectValue {
                    id: c.id,
                    normalized: c.snap(c.value),
                });
            }
        }
        values
    }
}

struct Pending {
    slot: Slot,
    _cancel: CancelOnDrop,
    op: Operation,
    rx: mpsc::Receiver<Result<Reply, String>>,
    path: PathBuf,
    expected: Option<MasterEffect>,
    device: Option<usize>,
}
struct CancelOnDrop(Arc<std::sync::atomic::AtomicBool>);
impl Drop for CancelOnDrop {
    fn drop(&mut self) {
        self.0.store(true, Relaxed);
    }
}
struct Binding {
    path: PathBuf,
    effect: MasterEffect,
    device: Option<usize>,
    monitor: Option<Monitor>,
    latency: u32,
    failed: bool,
}
impl Binding {
    fn matches(&self, fx: &MasterEffect) -> bool {
        self.effect.id == fx.id
            && Arc::ptr_eq(&self.effect.state, &fx.state)
            && Arc::ptr_eq(&self.effect.parameters, &fx.parameters)
    }
}
#[derive(Default)]
pub(crate) struct Master {
    slot: Slot,
    pending: Option<Pending>,
    binding: Option<Binding>,
    notice: String,
    selection: Option<PathBuf>,
    mix: Option<u8>,
    draft: Option<Draft>,
    rack: Option<rack::RackReview>,
    curve: Option<(usize, Lane)>,
}
impl Master {
    pub fn cancel_channel_edit(&mut self) {
        self.rack = None;
        if self
            .pending
            .as_ref()
            .is_some_and(|p| p.slot != Slot::Master)
        {
            self.pending = None;
            self.notice = "Project changed. Please retry.".into();
        }
        if self.slot != Slot::Master {
            self.draft = None;
            self.curve = None;
        }
    }
    pub fn discard_draft(&mut self) -> bool {
        self.rack.take().is_some() || self.draft.take().is_some() || self.curve.take().is_some()
    }
    pub fn exporter(&self, project: &Project) -> Option<PathBuf> {
        let fx = project.active_effect()?;
        self.binding
            .as_ref()
            .filter(|b| b.matches(fx) && !b.failed)
            .map(|b| b.path.clone())
    }
    pub fn busy(&self) -> bool {
        self.pending.is_some()
    }
}
pub(crate) fn for_render(path: Option<PathBuf>, p: &Project) -> Result<Option<Session>, String> {
    let Some(fx) = p.active_effect() else {
        return Ok(None);
    };
    let path =
        path.ok_or("Reconnect the effect in F11 or explicitly bypass it before exporting.")?;
    let exe = program()?;
    Session::spawn(&exe, &path, engine::RATE, Some(fx.clone())).map(Some)
}
#[cfg(all(test, any(windows, target_os = "linux")))]
fn test_fixtures() -> PathBuf {
    std::env::var_os("MUSIC_TEST_FIXTURES")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("target/host-fixtures"))
}
fn program() -> Result<PathBuf, String> {
    #[cfg(not(test))]
    return std::env::current_exe().map_err(err);
    // The Rust test runner does not implement the application's host CLI.
    #[cfg(test)]
    Ok(std::env::var_os("MUSIC_TEST_EXE")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join(if cfg!(debug_assertions) {
                    "target/debug"
                } else {
                    "target/release"
                })
                .join(format!("music-project{}", std::env::consts::EXE_SUFFIX))
        }))
}
impl Studio {
    pub(crate) fn forget_master(&mut self) {
        if let Some(device) = &self.device {
            device.route(None);
        }
        self.master = Master::default();
    }
    fn connect_master(&mut self, path: PathBuf, restore: bool) {
        self.start_master(
            path,
            if restore {
                Operation::Restore
            } else {
                Operation::Defaults
            },
        )
    }
    fn start_master(&mut self, path: PathBuf, op: Operation) {
        self.start_slot(Slot::Master, path, op)
    }
    fn start_slot(&mut self, slot: Slot, path: PathBuf, op: Operation) {
        if self.master.busy() {
            return;
        }
        let (tx, rx) = mpsc::channel();
        let rate = self.device.as_ref().map_or(engine::RATE, |d| d.rate);
        let expected = slot.get(&self.project).cloned();
        let editing = matches!(op, Operation::Editor);
        let inspect = matches!(op, Operation::Inspect);
        let config = match &op {
            Operation::Defaults => None,
            Operation::Apply(values) => expected.clone().map(|mut fx| {
                fx.parameters = values.clone();
                fx
            }),
            _ => expected.clone(),
        };
        self.master.draft = None;
        let cancel = Arc::new(std::sync::atomic::AtomicBool::new(false));
        self.master.pending = Some(Pending {
            slot,
            _cancel: CancelOnDrop(cancel.clone()),
            op,
            rx,
            path: path.clone(),
            expected,
            device: self.device.as_ref().map(|d| d.instance),
        });
        self.master.notice = if editing {
            "Close the plug-in window to apply changes."
        } else {
            "Starting isolated host…"
        }
        .into();
        self.master.selection = None;
        std::thread::spawn(move || {
            let session = program().and_then(|exe| {
                let open = |config| {
                    if matches!(slot, Slot::Instrument(_)) {
                        Session::instrument(&exe, &path, rate, config)
                    } else {
                        Session::spawn(&exe, &path, rate, config)
                    }
                };
                let mut session = open(config)?;
                if inspect {
                    return session.controls().map(Reply::Controls);
                }
                if editing {
                    let preset = session.edit(false, &cancel)?;
                    session = open(Some(preset))?;
                }
                // Test one silent block before replacing a working insert.
                session.process(&[[0.; 2]; music_project::host::BLOCK], false)?;
                Ok(Reply::Ready(session))
            });
            let _ = tx.send(session);
        });
    }
    pub(crate) fn poll_master(&mut self) {
        let device_id = self.device.as_ref().map(|d| d.instance);
        if let Some(b) = &mut self.master.binding {
            if !self
                .project
                .master_fx
                .as_ref()
                .is_some_and(|fx| b.matches(fx))
            {
                // Undoing a control edit preserves the original state Arc.
                // Reopen only that same approved, still-working module. A
                // deserialized project cannot supply this session identity.
                if let Some(fx) = self.project.master_fx.as_ref().filter(|fx| {
                    !b.failed && b.effect.id == fx.id && Arc::ptr_eq(&b.effect.state, &fx.state)
                }) {
                    let path = b.path.clone();
                    b.effect = fx.clone();
                    b.monitor = None;
                    b.failed = true;
                    if let Some(device) = &self.device {
                        device.route(None);
                    }
                    self.master.pending = None;
                    self.connect_master(path, true);
                } else {
                    self.forget_master();
                }
                return;
            }
            if !b.failed && b.monitor.as_ref().is_some_and(Monitor::failed) {
                b.failed = true;
                b.monitor = None;
                if let Some(d) = &self.device {
                    d.route(None);
                }
                self.master.notice =
                    "Host failed. Playing dry. Retry from the last saved state.".into();
                self.status = "Master effect failed • Dry playback • F11 to retry".into();
            } else if !b.failed && b.device != device_id && self.master.pending.is_none() {
                b.device = device_id;
                b.monitor = None;
                let path = b.path.clone();
                if device_id.is_some() {
                    self.connect_master(path, true);
                }
            }
        }
        let Some(pending) = &self.master.pending else {
            return;
        };
        let result = match pending.rx.try_recv() {
            Ok(msg) => msg,
            Err(mpsc::TryRecvError::Empty) => return,
            Err(_) => Err("Host worker stopped".into()),
        };
        let request = self.master.pending.take().unwrap();
        let slot = request.slot;
        if !slot.valid(&self.project)
            || request.expected.as_ref() != slot.get(&self.project)
            || request.device != device_id
        {
            self.master.notice = "Device or project changed. Please retry.".into();
            return;
        }
        let session = match result {
            Ok(Reply::Ready(s)) => s,
            Ok(Reply::Controls(controls)) => {
                if controls.is_empty() {
                    self.master.notice = "This plug-in exposes no editable controls.".into();
                } else {
                    self.master.notice.clear();
                    self.master.draft = Some(Draft::new(controls));
                }
                return;
            }
            Err(msg) => {
                self.master.notice = msg.clone();
                self.status = msg;
                return;
            }
        };
        let latency = session.info.latency;
        let effect = if matches!(request.op, Operation::Restore) {
            request.expected.unwrap()
        } else {
            let mut fx = session.info.effect.clone();
            if matches!(request.op, Operation::Editor | Operation::Apply(_)) {
                if let Some(old) = request.expected {
                    fx.wet = old.wet;
                    fx.bypass = old.bypass;
                    if matches!(request.op, Operation::Apply(_)) {
                        fx.state = old.state;
                    }
                }
            }
            if slot.get(&self.project) != Some(&fx) {
                let mut next = self.project.clone();
                slot.set(&mut next, Some(fx.clone()));
                if let Err(e) = next.validate().and_then(|_| next.check_sample_budget()) {
                    self.master.notice = e;
                    return;
                }
                self.before();
                self.project = next;
            } else {
                fx = slot.get(&self.project).unwrap().clone();
            }
            fx
        };
        if slot != Slot::Master {
            self.channel_hosts.bind(slot, &effect, request.path);
            self.master.notice.clear();
            self.status = "Channel plug-in connected    /    F11 for settings".into();
            return;
        }
        let monitor = self.device.as_ref().map(|device| {
            let (mut bridge, monitor) = Live::new(session, device.io.stats.frames.load(Relaxed));
            bridge.reset();
            device.route(Some(bridge));
            monitor
        });
        self.master.binding = Some(Binding {
            path: request.path,
            effect,
            device: device_id,
            monitor,
            latency,
            failed: false,
        });
        self.master.notice.clear();
        self.status = "Master effect ready    /    F11 for settings".into();
    }

    fn control_panel(&mut self, ui: &mut egui::Ui) {
        let slot = self.master.slot;
        let Some(fx) = slot.get(&self.project).cloned() else {
            self.master.draft = None;
            return;
        };
        let Some(draft) = &mut self.master.draft else {
            return;
        };
        ui.label(format!("{}    /    Controls", ui::abbreviate(&fx.name, 42)));
        ui.small("Values are percentages of each control's range. Apply to update playback.");
        ui.add(
            egui::TextEdit::singleline(&mut draft.search)
                .hint_text("Find a parameter")
                .char_limit(90),
        );
        let search = draft.search.trim().to_lowercase();
        let mut count = 0;
        egui::ScrollArea::vertical()
            .id_salt("master_controls")
            .max_height(310.)
            .show(ui, |ui| {
                for c in draft
                    .controls
                    .iter_mut()
                    .filter(|c| c.name.to_lowercase().contains(&search))
                {
                    count += 1;
                    ui.push_id(c.id, |ui| {
                        ui.horizontal(|ui| {
                            ui.add_sized([220., 24.], egui::Label::new(&c.name).truncate())
                                .on_hover_text(&c.name);
                            let mut percent = c.value * 100.;
                            let mut slider = egui::Slider::new(&mut percent, 0.0..=100.0)
                                .suffix("%")
                                .max_decimals(3);
                            if c.steps > 0 {
                                slider = slider.step_by(100. / f64::from(c.steps));
                            }
                            if ui.add(slider).changed() {
                                c.value = c.snap(percent / 100.);
                            }
                            if ui.small_button("Reset").clicked() {
                                c.value = c.snap(c.default);
                            }
                        });
                    });
                }
                if count == 0 {
                    ui.label("No matching controls.");
                }
            });
        ui.separator();
        let changed = draft
            .controls
            .iter()
            .zip(&draft.original)
            .any(|(c, old)| c.value != *old);
        let (apply, cancel) = ui
            .horizontal(|ui| {
                (
                    ui.add_enabled(changed, egui::Button::new("Apply controls"))
                        .clicked(),
                    ui.button("Cancel").clicked(),
                )
            })
            .inner;
        if apply {
            let values = draft.values(&fx);
            if let Some(path) = self.slot_path(slot, &fx) {
                self.start_slot(slot, path, Operation::Apply(Arc::new(values)));
            }
        } else if cancel {
            self.master.discard_draft();
        }
    }

    pub(crate) fn master_panel(&mut self, ui: &mut egui::Ui) {
        ui.set_width(540.);
        if self.master.rack.is_some() {
            self.rack_panel(ui);
            return;
        }
        ui.horizontal(|ui| {
            let mut slot = self.master.slot;
            ui.add_enabled_ui(
                !self.master.busy() && self.master.draft.is_none() && self.master.curve.is_none(),
                |ui| {
                    ui.selectable_value(&mut slot, Slot::Master, "Master");
                    ui.selectable_value(&mut slot, Slot::Instrument(self.track), "Instrument");
                    if ui
                        .selectable_label(matches!(slot, Slot::Effect(..)), "Channel effect")
                        .clicked()
                        && !matches!(slot, Slot::Effect(..))
                    {
                        slot = Slot::Effect(self.track, 0);
                    }
                },
            );
            if slot != self.master.slot {
                self.select_slot(slot);
            }
            if !self.master.busy() && self.master.draft.is_none() && self.master.curve.is_none() {
                self.missing_plugins(ui);
            }
            if ui
                .button(if self.transport.running {
                    "Pause"
                } else {
                    "Play"
                })
                .clicked()
            {
                self.play();
            }
        });
        let busy = self.master.busy();
        if self.master.curve.is_some() {
            self.wet_panel(ui);
            return;
        }
        if self.master.draft.is_some() {
            self.control_panel(ui);
            return;
        }
        if !busy {
            let slot = self.master.slot.on_track(self.track, &self.project);
            if slot != self.master.slot {
                self.select_slot(slot);
            }
        }
        let mut slot = self.master.slot;
        if slot != Slot::Master {
            self.channel_panel(ui, slot, busy);
            slot = self.master.slot;
        } else if let Some(fx) = self.project.master_fx.clone() {
            let binding = self.master.binding.as_ref().filter(|b| b.matches(&fx));
            let label = match binding {
                Some(b) if b.failed && busy => "Reconnecting • dry".into(),
                Some(b) if b.failed => "Host stopped • dry".into(),
                Some(_) if fx.bypass || fx.wet == 0 => "Bypassed".into(),
                Some(b) => match &b.monitor {
                    None => "Offline render only".into(),
                    Some(m) => {
                        let rate = self.device.as_ref().map_or(engine::RATE, |d| d.rate);
                        format!(
                            "{} frames ({:.1} ms)    /    {} late",
                            m.latency,
                            m.latency as f64 * 1000. / rate as f64,
                            m.late()
                        )
                    }
                },
                None => "Disconnected • choose the matching file to reconnect".into(),
            };
            let retry = binding.map(|b| b.path.clone());
            let info = ui.label(format!("{}    /    {label}", ui::abbreviate(&fx.name, 24)));
            if let Some((b, m)) = binding.and_then(|b| b.monitor.as_ref().map(|m| (b, m))) {
                info.on_hover_text(format!(
                    "{} reported frames + {} buffered frames\n{} processed blocks\n{}",
                    b.latency,
                    m.latency - b.latency as usize,
                    m.completed(),
                    b.path.display()
                ));
            }
            ui.add_enabled_ui(!busy, |ui| {
                ui.horizontal_wrapped(|ui| {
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
                            self.project.master_fx.as_mut().unwrap().wet = wet;
                            self.seek(self.step);
                        }
                    }
                    if ui
                        .button(if fx.bypass { "Enable" } else { "Bypass" })
                        .clicked()
                    {
                        self.before();
                        self.project.master_fx.as_mut().unwrap().bypass = !fx.bypass;
                        self.seek(self.step);
                    }
                    if let Some(path) = retry {
                        if ui.button("Editor").clicked() {
                            self.start_master(path.clone(), Operation::Editor);
                        }
                        if ui.button("Controls").clicked() {
                            self.start_master(path.clone(), Operation::Inspect);
                        }
                        if ui.button("Retry").clicked() {
                            self.connect_master(path, true);
                        }
                    }
                    if ui.button("Remove").clicked() {
                        self.before();
                        self.project.master_fx = None;
                        self.forget_master();
                    }
                });
            });
        } else {
            ui.label("No master effect. Select a stereo processor below.");
        }
        if !self.master.notice.is_empty() {
            ui.label(ui::abbreviate(&self.master.notice, 80));
        }
        if busy {
            if ui.button("Cancel operation").clicked() {
                self.master.pending = None;
                self.master.notice.clear();
            }
        } else if let Some(path) = self.master.selection.clone() {
            ui.separator();
            ui.colored_label(
                ui::MASTER_COLOR,
                "Only open plug-ins you trust. They run with your account permissions.",
            );
            ui.label(ui::abbreviate(&path.to_string_lossy(), 75))
                .on_hover_text(path.display().to_string());
            ui.horizontal(|ui| {
                if slot.get(&self.project).is_some() && ui.button("Restore saved plug-in").clicked()
                {
                    self.start_slot(slot, path.clone(), Operation::Restore);
                }
                if ui.button("Load defaults").clicked() {
                    self.start_slot(slot, path, Operation::Defaults);
                }
                if ui.button("Cancel").clicked() {
                    self.master.selection = None;
                }
            });
        }
        ui.separator();
        if let Some(path) = self.plugins.panel(ui) {
            self.master.selection = Some(path);
        }
    }
}

#[cfg(all(test, windows))]
#[test]
#[ignore = "Silent Windows output switching with scripts/test-host.ps1 -Release fixtures"]
fn windows_host_switches_outputs_and_preserves_a_working_device() {
    check_host_output_switch();
}

#[cfg(all(test, target_os = "linux"))]
#[test]
#[ignore = "Requires working ALSA output and scripts/test-linux.sh fixtures"]
fn linux_host_switches_outputs_and_preserves_a_working_device() {
    check_host_output_switch();
}

#[cfg(all(test, any(windows, target_os = "linux")))]
fn check_host_output_switch() {
    use device::{Endpoint, Settings};
    use std::sync::atomic::Ordering::Relaxed;
    use std::time::{Duration, Instant};

    let mut project = Project::demo();
    project.master = 0;
    let mut a = Studio::new(project, false);
    a.apply_audio();
    let default = a
        .device
        .as_ref()
        .expect("Default output unavailable")
        .output
        .clone();
    let choices = device::enumerate(false).unwrap();
    let alternate = choices
        .iter()
        .find(|e| matches!(e,Endpoint::Named(name,_) if *name!=default));
    let distinct = alternate.is_some();
    let alternate = alternate
        .or_else(|| choices.get(1))
        .expect("No named output")
        .clone();
    let path = test_fixtures().join("probe.clap");
    for (slot, file) in [
        (Slot::Instrument(0), "notes.vst3"),
        (Slot::Effect(0, 0), "probe.clap"),
    ] {
        a.start_slot(slot, path.with_file_name(file), Operation::Defaults);
        let start = Instant::now();
        while a.master.busy() {
            a.poll_master();
            assert!(start.elapsed() < Duration::from_secs(8));
            std::thread::sleep(Duration::from_millis(10));
        }
        assert!(slot.get(&a.project).is_some(), "{}", a.master.notice);
    }
    a.connect_master(path, false);
    let mut previous = None;
    for (index, output) in [Endpoint::Default, alternate, Endpoint::Default]
        .into_iter()
        .enumerate()
    {
        if index > 0 {
            a.audio.draft = Settings {
                output,
                ..Default::default()
            };
            a.apply_audio();
            assert!(a.audio.error.is_empty(), "{}", a.audio.error);
            assert!(!a.transport.running);
        }
        let start = Instant::now();
        loop {
            a.poll_master();
            a.poll_channels();
            if !a.master.busy() && a.channel_hosts.monitor(0).is_some() {
                break;
            }
            assert!(
                start.elapsed() < Duration::from_secs(8),
                "Host reconnect timed out"
            );
            std::thread::sleep(Duration::from_millis(10));
        }
        let binding = a
            .master
            .binding
            .as_ref()
            .unwrap_or_else(|| panic!("{}", a.master.notice));
        let monitor = binding.monitor.as_ref().expect("Expected live bridge");
        let d = a.device.as_ref().unwrap();
        assert_ne!(previous, Some(d.instance));
        assert_eq!(binding.device, Some(d.instance));
        assert!(d.io.stream.is_none());
        assert_eq!(binding.latency, 2);
        previous = Some(d.instance);
        a.transport.mode = engine::Mode::Song;
        a.transport.running = true;
        a.transport.generation += 1;
        d.update(Some(&a.project), a.transport, None);
        std::thread::sleep(Duration::from_millis(1350));
        let (step, levels, error) = d.update(None, a.transport, None);
        assert!(step > 0 && levels[MAX_TRACKS] == 0. && error.is_none());
        assert!(!monitor.failed() && monitor.completed() > 20);
        let channel = a.channel_hosts.monitor(0).unwrap();
        assert!(!channel.failed() && channel.completed() > 20);
        println!(
            "Instrument and channel insert processed {} blocks, {} late",
            channel.completed(),
            channel.late()
        );
        println!("Route {index}, distinct alternate {distinct}, {}Hz, {} frames, {} rendered blocks, {} late, {} estimated underruns",
            d.rate,d.io.stats.frames.load(Relaxed),monitor.completed(),monitor.late(),d.io.stats.underruns.load(Relaxed));
        let working = a.audio.active.clone();
        a.audio.draft.output =
            Endpoint::Named("Music Project absent test endpoint".into(), usize::MAX);
        a.apply_audio();
        assert!(!a.audio.error.is_empty());
        assert!(a.audio.active == working && a.transport.running);
        assert_eq!(a.device.as_ref().map(|d| d.instance), previous);
        assert!(a.master.exporter(&a.project).is_some());
    }
    assert_eq!(
        a.undo.len(),
        3,
        "Switching hardware must not edit the project"
    );
}

#[cfg(all(test, any(windows, target_os = "linux")))]
#[test]
#[ignore = "Use scripts/test-host.ps1 or scripts/test-linux.sh"]
fn master_control_history_reconnects_only_the_current_session() {
    fn settle(a: &mut Studio) {
        let start = std::time::Instant::now();
        loop {
            a.poll_master();
            if !a.master.busy() {
                break;
            }
            assert!(start.elapsed() < Duration::from_secs(8));
            std::thread::sleep(Duration::from_millis(8));
        }
        assert!(
            a.master.exporter(&a.project).is_some(),
            "{}",
            a.master.notice
        );
    }
    let mut a = Studio::new(Project::empty(), false);
    let path = test_fixtures().join("gain.vst3");
    a.connect_master(path.clone(), false);
    settle(&mut a);
    a.start_master(path.clone(), Operation::Inspect);
    settle(&mut a);
    let draft = a.master.draft.as_mut().unwrap();
    assert_eq!(draft.controls[0].name, "Gain");
    draft.controls[0].value = 0.25;
    let values = draft.values(a.project.master_fx.as_ref().unwrap());
    assert_eq!(a.undo.len(), 1);
    a.start_master(path.clone(), Operation::Apply(values.into()));
    settle(&mut a);
    assert_eq!(a.undo.len(), 2);
    let edited = a.project.clone();
    assert_eq!(
        edited.master_fx.as_ref().unwrap().parameters[0].normalized,
        0.25
    );
    a.travel(false);
    settle(&mut a);
    assert!(a.project.master_fx.as_ref().unwrap().parameters.is_empty());
    a.travel(true);
    settle(&mut a);
    assert_eq!(a.project, edited);
    a.start_master(
        path,
        Operation::Apply(
            vec![EffectValue {
                id: 500,
                normalized: 0.1,
            }]
            .into(),
        ),
    );
    settle(&mut a);
    assert!(!a.master.notice.is_empty());
    assert_eq!(a.undo.len(), 2);
    assert_eq!(a.project, edited);
    let loaded = serde_json::from_slice(&serde_json::to_vec(&edited).unwrap()).unwrap();
    a.reset(loaded, None);
    a.poll_master();
    assert!(!a.master.busy() && a.master.exporter(&a.project).is_none());
}
