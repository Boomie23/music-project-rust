//! Session-only bindings. Opening a project, a recovery file or a preset
//! never executes a DLL path supplied by a file.
use super::*;
use music_project::host::{Live, Monitor, Session};

struct Pending {
    _cancel: CancelOnDrop,
    editing: bool,
    rx: mpsc::Receiver<Result<Session, String>>,
    path: PathBuf,
    expected: Option<MasterEffect>,
    restore: bool,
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
        self.effect.id == fx.id && Arc::ptr_eq(&self.effect.state, &fx.state)
    }
}
#[derive(Default)]
pub(crate) struct Master {
    pending: Option<Pending>,
    binding: Option<Binding>,
    notice: String,
    selection: Option<PathBuf>,
    mix: Option<u8>,
}
impl Master {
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
    let exe = std::env::current_exe().map_err(err)?;
    Session::spawn(&exe, &path, engine::RATE, Some(fx.clone())).map(Some)
}
impl Studio {
    pub(crate) fn forget_master(&mut self) {
        if let Some(device) = &self.device {
            device.route(None);
        }
        self.master = Master::default();
    }
    fn connect_master(&mut self, path: PathBuf, restore: bool) {
        self.start_master(path, restore, false)
    }
    fn start_master(&mut self, path: PathBuf, restore: bool, editing: bool) {
        if self.master.busy() {
            return;
        }
        let (tx, rx) = mpsc::channel();
        let rate = self.device.as_ref().map_or(engine::RATE, |d| d.rate);
        let expected = self.project.master_fx.clone();
        let config = if restore { expected.clone() } else { None };
        let cancel = Arc::new(std::sync::atomic::AtomicBool::new(false));
        self.master.pending = Some(Pending {
            _cancel: CancelOnDrop(cancel.clone()),
            editing,
            rx,
            path: path.clone(),
            expected,
            restore,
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
            let session = std::env::current_exe()
                .map_err(err)
                .and_then(|exe| {
                    let mut session = Session::spawn(&exe, &path, rate, config)?;
                    if editing {
                        let preset = session.edit(false, &cancel)?;
                        session = Session::spawn(&exe, &path, rate, Some(preset))?;
                    }
                    Ok(session)
                })
                .and_then(|mut s| {
                    // Test one silent block before replacing a working insert.
                    s.process(&[[0.; 2]; music_project::host::BLOCK], false)?;
                    Ok(s)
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
                self.forget_master();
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
        if request.expected != self.project.master_fx || request.device != device_id {
            self.master.notice = "Device or project changed. Please retry.".into();
            return;
        }
        let session = match result {
            Ok(s) => s,
            Err(msg) => {
                self.master.notice = msg.clone();
                self.status = msg;
                return;
            }
        };
        let latency = session.info.latency;
        let effect = if request.restore && !request.editing {
            request.expected.unwrap()
        } else {
            let mut fx = session.info.effect.clone();
            if request.editing {
                if let Some(old) = request.expected {
                    fx.wet = old.wet;
                    fx.bypass = old.bypass;
                }
            }
            self.before();
            self.project.master_fx = Some(fx.clone());
            fx
        };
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

    pub(crate) fn master_panel(&mut self, ui: &mut egui::Ui) {
        ui.set_width(540.);
        ui.horizontal(|ui| {
            ui.colored_label(ui::MASTER_COLOR, "MASTER EFFECT");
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
        if let Some(fx) = self.project.master_fx.clone() {
            let binding = self.master.binding.as_ref().filter(|b| b.matches(&fx));
            let label = match binding {
                Some(b) if b.failed => "Host stopped • dry".into(),
                Some(_) if fx.bypass || fx.wet == 0 => "Bypassed".into(),
                Some(b) => match &b.monitor {
                    None => "Offline render only".into(),
                    Some(m) => format!(
                        "{} + {} frames    /    {} late blocks",
                        b.latency,
                        m.latency - b.latency as usize,
                        m.late()
                    ),
                },
                None => "Disconnected • choose the matching file to reconnect".into(),
            };
            let retry = binding.map(|b| b.path.clone());
            ui.label(format!("{}    /    {label}", ui::abbreviate(&fx.name, 24)));
            ui.add_enabled_ui(!busy, |ui| {
                ui.horizontal(|ui| {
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
                            self.start_master(path.clone(), true, true);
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
                "Only open plug-ins you trust. They run with your Windows permissions.",
            );
            ui.label(ui::abbreviate(&path.to_string_lossy(), 75))
                .on_hover_text(path.display().to_string());
            ui.horizontal(|ui| {
                if self.project.master_fx.is_some() && ui.button("Restore saved effect").clicked() {
                    self.connect_master(path.clone(), true);
                }
                if ui.button("Load defaults").clicked() {
                    self.connect_master(path, false);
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
