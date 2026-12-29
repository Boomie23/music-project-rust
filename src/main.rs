#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod device;
mod edit;
#[cfg(windows)]
mod harmony;
mod live;
mod master;
mod recovery;
mod takes;
mod ui;
use device::{Audition, Device, Transport};
use eframe::egui;
use music_project::{
    engine::{self, Mode},
    model::*,
};
use std::sync::{
    atomic::{AtomicU8, Ordering::Relaxed},
    Arc,
};
use std::{path::PathBuf, sync::mpsc, time::Duration};

const BUILD: &str = concat!(
    "Music Project ",
    env!("CARGO_PKG_VERSION"),
    " · ",
    env!("MUSIC_REVISION")
);
const TYPING_KEYS: [egui::Key; 13] = {
    use egui::Key::*;
    [Z, S, X, D, C, V, G, B, H, N, J, M, Comma]
};

#[derive(PartialEq, Clone, Copy)]
enum View {
    Rack,
    Piano,
    Playlist,
    Mixer,
}
#[derive(Clone, Copy)]
enum Drag {
    #[cfg(windows)]
    RollPan(f32),
    #[cfg(windows)]
    Stamp {
        start: u8,
        root: u8,
    },
    #[cfg(windows)]
    RollBrush {
        brush: edit::Brush,
        last: (u8, i16),
        changed: bool,
        reset: bool,
    },
    #[cfg(windows)]
    RackGraph {
        last: (u8, i16),
        reset: bool,
        add: bool,
        changed: bool,
    },
    #[cfg(windows)]
    ClipBox {
        from: (usize, usize),
    },
    #[cfg(windows)]
    ClipGroup {
        from: (usize, usize),
        copy: bool,
    },
    Automation {
        track: usize,
        target: ui::AutomationTarget,
        last: usize,
        value: i16,
        erase: bool,
        changed: bool,
    },
    AudioClip {
        index: usize,
        offset: usize,
        copy: bool,
    },
    Sound(usize),
    Steps(bool),
    Note {
        index: usize,
        changed: bool,
        from: (u8, u8),
        resize: bool,
    },
    Lasso {
        from: (u8, u8),
        origin: egui::Pos2,
    },
    #[cfg(not(windows))]
    Velocity,
    PaintClips {
        erase: bool,
        lane: usize,
        last: usize,
        changed: bool,
    },
    MoveClip {
        lane: usize,
        start: usize,
        offset: usize,
        id: usize,
    },
    Ruler(usize),
    Dial {
        control: usize,
        y: f32,
        start: i32,
    },
    Level(usize),
}
#[derive(Clone, Copy)]
enum FileRender {
    Wav(Mode),
    Midi(Mode),
    #[cfg(windows)]
    Loop(usize, usize),
}
#[derive(Clone, Copy)]
enum Action {
    New,
    #[cfg(windows)]
    New808([bool; KIT_808.len()]),
    Demo,
    Load,
    #[cfg(windows)]
    LoadCopy,
    #[cfg(windows)]
    RestoreDraft,
    #[cfg(windows)]
    SaveVersion,
    Save,
    SaveAs,
    Export,
    Stems,
    ExportMidi,
    OpenMidi,
    Import,
    Exit,
}
#[derive(Clone, Copy)]
enum Name {
    Project,
    Track(usize),
    Lane(usize),
}
#[cfg(windows)]
struct RhythmPreview {
    draft: Project,
    previous_mode: Mode,
    previous_step: usize,
    was_running: bool,
}

struct Studio {
    note_tools: bool,
    automation_open: bool,
    automation_target: ui::AutomationTarget,
    #[cfg(windows)]
    automation_copy: Option<ui::AutomationCopy>,
    audio_drop: Option<(usize, usize)>,
    clip_edit: Option<(usize, AudioClip)>,
    #[cfg(windows)]
    clip_process: ui::ClipProcess,
    #[cfg(windows)]
    resampling: Option<ui::Resampling>,
    clip_waves: ui::ClipWaves,
    #[cfg(windows)]
    clips: ui::ClipEditor,
    master: master::Master,
    channel_hosts: master::ChannelHosts,
    flp: Option<music_project::flp::Import>,
    plugins: ui::Plugins,
    fx: Option<ui::FxEditor>,
    #[cfg(windows)]
    chain_copy: Option<ChainPreset>,
    picker: Option<ui::Picker>,
    #[cfg(windows)]
    rhythm_preview: Option<RhythmPreview>,
    #[cfg(windows)]
    samples: ui::SampleBrowser,
    #[cfg(windows)]
    projects: ui::ProjectHistory,
    recorder: takes::Recorder,
    audio: ui::AudioPanel,
    live: live::Live,
    project: Project,
    path: Option<PathBuf>,
    device: Option<Device>,
    transport: Transport,
    step: usize,
    levels: [f32; MAX_TRACKS + 1],
    view: View,
    track: usize,
    pattern: usize,
    top: u8,
    scroll: usize,
    visible_bars: usize,
    first_bar: usize,
    first_lane: usize,
    rack_bar: u8,
    #[cfg(windows)]
    graph: ui::RackGraph,
    roll: edit::Roll,
    drag: Option<Drag>,
    undo: Vec<Project>,
    redo: Vec<Project>,
    dirty: bool,
    revision: bool,
    preview: Option<Audition>,
    status: String,
    confirm: Option<Action>,
    pending_drop: Option<PathBuf>,
    exporting: Option<mpsc::Receiver<Result<String, String>>>,
    stem_progress: Option<Arc<AtomicU8>>,
    waveforms: Vec<Vec<f32>>,
    instrument_scroll: usize,
    kit_808: bool,
    custom: Vec<f32>,
    help: bool,
    guide: ui::Guide,
    closing: bool,
    recovery: Option<recovery::Recovery>,
    recoverable: Vec<PathBuf>,
    rename: Option<Name>,
    drop_target: Option<usize>,
    title: String,
}
impl Studio {
    fn new(project: Project, with_audio: bool) -> Self {
        let live = live::Live::default();
        let audio = ui::AudioPanel::default();
        let welcome =
            "Space to play   /   R to record   /   F8 to add a sound   /   F1 for shortcuts";
        let (device, status) = if with_audio {
            match Device::open(&project, &live.input, &audio.active) {
                Ok(d) => (Some(d), welcome.into()),
                Err(e) => (
                    None,
                    format!("Audio unavailable • {e} • You can still export WAV"),
                ),
            }
        } else {
            (None, welcome.into())
        };
        let waveforms = BANK
            .iter()
            .map(|s| engine::peaks(&Track::new(*s)))
            .collect();
        let mut a = Self {
            note_tools: false,
            automation_open: false,
            automation_target: ui::AutomationTarget::Volume,
            #[cfg(windows)]
            automation_copy: None,
            audio_drop: None,
            clip_edit: None,
            #[cfg(windows)]
            clip_process: Default::default(),
            #[cfg(windows)]
            resampling: None,
            clip_waves: Default::default(),
            #[cfg(windows)]
            clips: Default::default(),
            master: master::Master::default(),
            channel_hosts: Default::default(),
            flp: None,
            plugins: ui::Plugins::default(),
            fx: None,
            #[cfg(windows)]
            chain_copy: None,
            picker: None,
            #[cfg(windows)]
            rhythm_preview: None,
            #[cfg(windows)]
            samples: ui::SampleBrowser::default(),
            #[cfg(windows)]
            projects: ui::ProjectHistory::default(),
            recorder: takes::Recorder::default(),
            audio,
            live,
            project,
            path: None,
            device,
            transport: Transport::default(),
            step: 0,
            levels: [0.; MAX_TRACKS + 1],
            view: View::Rack,
            track: 0,
            pattern: 0,
            top: 69,
            scroll: 0,
            visible_bars: 8,
            first_bar: 0,
            first_lane: 0,
            rack_bar: 0,
            #[cfg(windows)]
            graph: Default::default(),
            roll: edit::Roll::default(),
            drag: None,
            undo: vec![],
            redo: vec![],
            dirty: false,
            revision: true,
            preview: None,
            status,
            confirm: None,
            pending_drop: None,
            exporting: None,
            stem_progress: None,
            waveforms,
            instrument_scroll: 0,
            kit_808: false,
            custom: vec![],
            help: false,
            guide: ui::Guide::default(),
            closing: false,
            recovery: None,
            recoverable: Vec::new(),
            rename: None,
            drop_target: None,
            title: String::new(),
        };
        a.select(0);
        a
    }
    fn setup_recovery(&mut self, offer: bool) {
        match recovery::Recovery::open() {
            Ok(store) => {
                if offer {
                    match store.candidates() {
                        Ok(paths) => self.recoverable = paths,
                        Err(e) => self.status = format!("Cannot list recovery files • {e}"),
                    }
                }
                self.recovery = Some(store);
            }
            Err(e) => self.status = format!("Crash recovery unavailable • {e}"),
        }
    }
    fn clear_recovery(&mut self) {
        if let Some(store) = &mut self.recovery {
            if let Err(e) = store.clear() {
                self.status = format!("Could not retire recovery file • {e}");
            }
        }
    }
    fn restore_snapshot(&mut self, path: PathBuf) {
        let Some(mut store) = self.recovery.take() else {
            return;
        };
        match store.recover(path) {
            Ok(project) => {
                self.reset(project, None);
                self.dirty = true;
                self.recoverable.clear();
                self.status = "Recovered unsaved work. Use Save to choose a project file.".into();
            }
            Err(e) => self.status = format!("Cannot restore this snapshot • {e}"),
        }
        self.recovery = Some(store);
    }
    fn before(&mut self) {
        self.remember(self.project.clone());
    }
    fn remember(&mut self, previous: Project) {
        if self.undo.len() >= 64 {
            self.undo.remove(0);
        }
        self.undo.push(previous);
        self.redo.clear();
        self.touch()
    }
    fn touch(&mut self) {
        #[cfg(windows)]
        {
            self.clips.clear_selection();
            if matches!(
                self.drag,
                Some(Drag::ClipBox { .. } | Drag::ClipGroup { .. })
            ) {
                self.drag = None;
            }
        }
        self.master.cancel_channel_edit();
        self.dirty = true;
        if let Some(store) = &mut self.recovery {
            store.changed();
        }
        self.revision = true;
        if self
            .transport
            .song_loop
            .is_some_and(|(_, end)| end > self.project.bars())
        {
            self.transport.song_loop = None;
        }
    }
    fn travel(&mut self, redo: bool) {
        let (from, to) = if redo {
            (&mut self.redo, &mut self.undo)
        } else {
            (&mut self.undo, &mut self.redo)
        };
        if let Some(p) = from.pop() {
            #[cfg(windows)]
            if p.tracks.len() != self.project.tracks.len()
                || p.patterns.iter().map(|pat| pat.bars).ne(self
                    .project
                    .patterns
                    .iter()
                    .map(|pat| pat.bars))
            {
                self.clips = Default::default();
            }
            to.push(std::mem::replace(&mut self.project, p));
            self.touch();
            self.stop();
            self.clip_edit = None;
            self.audio_drop = None;
            self.track = self.track.min(self.project.tracks.len() - 1);
            self.choose(self.pattern.min(self.project.patterns.len() - 1));
            self.drag = None
        }
    }
    fn select(&mut self, i: usize) {
        #[cfg(windows)]
        if self.track != i && self.automation_target != ui::AutomationTarget::Pan {
            self.automation_target = ui::AutomationTarget::Volume;
        }
        self.roll.reset_selection();
        self.track = i;
        let t = &self.project.tracks[i];
        let notes = self.project.patterns[self.pattern]
            .notes
            .iter()
            .filter(|n| n.track == i)
            .collect::<Vec<_>>();
        let key = if notes.is_empty() {
            t.root()
        } else {
            (notes.iter().map(|n| n.key as usize).sum::<usize>() / notes.len()) as u8
        };
        self.top = (key + 9).clamp(29, 107);
        self.custom = if t.sample.is_some() {
            engine::peaks(t)
        } else {
            vec![]
        };
    }
    fn preview(&mut self, key: u8) {
        self.preview = Some(Audition::Channel(self.track, key))
    }
    fn choose(&mut self, id: usize) {
        #[cfg(windows)]
        if id != self.pattern {
            self.roll.window = Default::default();
        }
        self.pattern = id;
        self.rack_bar = 0;
        if self.transport.mode != Mode::Song {
            self.transport.mode = Mode::Pattern(id);
            self.seek(0);
        }
        self.select(self.track)
    }
    fn resize(&mut self, bars: u8) {
        let old = self.project.clone();
        if let Err(e) = self.project.resize_pattern(self.pattern, bars) {
            self.status = e.into();
            return;
        }
        self.remember(old);
        #[cfg(windows)]
        {
            self.clips = Default::default();
        }
        self.rack_bar = self.rack_bar.min(bars - 1);
        self.roll.cursor = self.roll.cursor.min(bars * STEPS - 1);
        #[cfg(windows)]
        {
            let steps = bars * STEPS;
            let (first, _) = self.roll.window.bounds(steps);
            self.roll.window.pan_to(steps, self.roll.snap, first as f32);
        }
        self.seek(0);
        self.status = format!("Pattern {} is now {} bar(s).", self.pattern + 1, bars);
    }
    fn add_pattern(&mut self, copy: bool) {
        if self.project.patterns.len() >= MAX_PATTERNS {
            self.status = format!("{MAX_PATTERNS} patterns maximum");
            return;
        }
        self.before();
        let a = if copy {
            self.project.patterns[self.pattern].clone()
        } else {
            Pattern::default()
        };
        self.project.patterns.push(a);
        self.choose(self.project.patterns.len() - 1)
    }
    fn goto(&mut self, view: View) {
        #[cfg(windows)]
        if view != View::Playlist {
            self.clips.clear_selection();
        }
        #[cfg(windows)]
        if view != View::Piano {
            self.roll.stamp = None;
        }
        self.note_tools = false;
        self.view = view;
        self.drag = None;
        let mode = match view {
            View::Playlist => Mode::Song,
            View::Mixer => self.transport.mode,
            _ => Mode::Pattern(self.pattern),
        };
        if mode != self.transport.mode {
            self.transport.mode = mode;
            self.seek(0)
        }
        if view == View::Piano {
            self.select(self.track)
        }
    }
    fn seek(&mut self, s: usize) {
        let s = match (self.transport.mode, self.transport.song_loop) {
            (Mode::Song, Some((a, b))) if !(a..b).contains(&(s / 16)) => a * 16,
            _ => s,
        };
        // Empty bars are valid edit positions. Sending one as a running
        // start would wrap it into an unrelated part of the arrangement.
        #[cfg(windows)]
        if self.transport.running
            && self.transport.mode == Mode::Song
            && s >= self.project.bars() * STEPS as usize
        {
            self.transport.running = false;
            self.status = "Beyond the last clip. Choose an earlier bar or add a clip.".into();
        }
        self.transport.generation += 1;
        self.transport.start = s;
        self.step = s
    }
    fn stop(&mut self) {
        self.live.input.lock().unwrap().clear_pending();
        self.transport.running = false;
        self.seek(0)
    }
    fn play(&mut self) {
        let bars = self.transport.mode.bars(&self.project);
        if bars == 0 {
            self.status = "Playlist empty. Click a lane to add the current pattern.".into();
            return;
        }
        #[cfg(windows)]
        if !self.transport.running
            && self.transport.mode == Mode::Song
            && self.transport.song_loop.is_none()
            && self.step >= bars * STEPS as usize
        {
            self.status = "Beyond the last clip. Choose an earlier bar or add a clip.".into();
            return;
        }
        if !self.ensure_audio() {
            return;
        }
        self.transport.running = !self.transport.running;
        self.seek(self.step)
    }
    fn reset(&mut self, p: Project, path: Option<PathBuf>) {
        self.forget_master();
        self.forget_channels();
        self.live.typing_octave = None;
        #[cfg(windows)]
        {
            self.kit_808 = p
                .tracks
                .iter()
                .all(|t| KIT_808.iter().any(|&i| BANK[i] == t.sound));
            self.instrument_scroll = 0;
        }
        self.project = p;
        self.rename = None;
        self.automation_open = false;
        self.automation_target = ui::AutomationTarget::Volume;
        #[cfg(windows)]
        {
            self.automation_copy = None;
        }
        self.clip_edit = None;
        self.audio_drop = None;
        self.clip_waves = Default::default();
        #[cfg(windows)]
        {
            self.roll.guide = Default::default();
            self.resampling = None;
            self.clip_process = Default::default();
            self.roll.window = Default::default();
            self.graph = Default::default();
            self.clips = Default::default();
        }
        self.drop_target = None;
        self.path = path;
        self.stop();
        self.track = 0;
        self.pattern = 0;
        self.goto(View::Rack);
        self.choose(0);
        self.scroll = 0;
        self.first_bar = 0;
        self.first_lane = 0;
        self.transport.song_loop = None;
        self.drag = None;
        self.dirty = false;
        self.revision = true;
        self.undo.clear();
        self.redo.clear();
        self.status = "Project ready".into();
        self.clear_recovery();
    }
    fn history_open(&self) -> bool {
        #[cfg(windows)]
        {
            self.projects.open
        }
        #[cfg(not(windows))]
        {
            false
        }
    }
    fn is_resampling(&self) -> bool {
        #[cfg(windows)]
        {
            self.resampling.is_some()
        }
        #[cfg(not(windows))]
        {
            false
        }
    }

    fn saved(&mut self, path: PathBuf) {
        self.dirty = false;
        self.status = format!("Saved {}", path.display());
        #[cfg(windows)]
        self.projects.remember(&path);
        self.path = Some(path);
        self.clear_recovery();
    }

    fn act(&mut self, a: Action) {
        let replaces = matches!(
            a,
            Action::New | Action::Load | Action::OpenMidi | Action::Demo | Action::Exit
        );
        #[cfg(windows)]
        let replaces = replaces
            || matches!(
                a,
                Action::RestoreDraft | Action::LoadCopy | Action::New808(_)
            );
        if self.dirty && replaces {
            self.confirm = Some(a);
            return;
        }
        self.run(a)
    }
    fn run(&mut self, a: Action) {
        self.confirm = None;
        match a {
            Action::New => self.reset(Project::empty(), None),
            #[cfg(windows)]
            Action::New808(selected) => match Project::starter_808(selected) {
                Ok(project) => {
                    self.reset(project, None);
                    self.status =
                        "808 Starter   /   Click steps or open the Piano Roll to add notes.".into();
                }
                Err(reason) => self.status = reason.into(),
            },
            Action::Demo => self.reset(Project::demo(), None),
            Action::Exit => {
                self.clear_recovery();
                self.closing = true
            }
            #[cfg(windows)]
            Action::SaveVersion => {
                let Some(path) = self.path.as_deref() else {
                    self.run(Action::SaveAs);
                    return;
                };
                if self.recovery.as_ref().is_some_and(|s| s.reserved(path)) {
                    self.status = "Choose Save As outside the recovery folder.".into();
                    return;
                }
                match self.project.save_version(path) {
                    Ok(path) => self.saved(path),
                    Err(e) => self.status = format!("Could not save version • {e}"),
                }
            }
            #[cfg(windows)]
            Action::RestoreDraft => {
                if let Some(path) = self.pending_drop.take() {
                    self.restore_snapshot(path);
                }
            }
            #[cfg(windows)]
            Action::LoadCopy => {
                if let Some(path) = self.pending_drop.take() {
                    match Project::load(&path) {
                        Ok(p) => {
                            self.reset(p, None);
                            self.touch();
                            self.status =
                                "Opened a copy. Save to choose a new project file.".into();
                        }
                        Err(e) => self.status = format!("Open copy failed • {e}"),
                    }
                }
            }
            Action::Save | Action::SaveAs => {
                let target = if matches!(a, Action::Save) {
                    self.path.clone()
                } else {
                    None
                };
                if let Some(path) =
                    target.or_else(|| choose_save(&self.project.title, "music", &mut self.status))
                {
                    if self
                        .recovery
                        .as_ref()
                        .is_some_and(|store| store.reserved(&path))
                    {
                        self.status = "Choose a save location outside the recovery folder.".into();
                        return;
                    }
                    match self.project.save(&path) {
                        Ok(()) => self.saved(path),
                        Err(e) => self.status = e,
                    }
                }
            }
            Action::Load | Action::OpenMidi => {
                let ext = if matches!(a, Action::OpenMidi) {
                    "mid"
                } else {
                    "music"
                };
                if let Some(path) = self
                    .pending_drop
                    .take()
                    .or_else(|| choose_file(&self.project.title, ext, false, &mut self.status))
                {
                    let midi = path.extension().is_some_and(|s| {
                        s.eq_ignore_ascii_case("mid") || s.eq_ignore_ascii_case("midi")
                    });
                    if path
                        .extension()
                        .is_some_and(|s| s.eq_ignore_ascii_case("flp"))
                    {
                        match music_project::flp::import(&path) {
                            Ok(report) => self.flp = Some(report),
                            Err(e) => self.status = format!("FLP import failed • {e}"),
                        }
                    } else if midi || matches!(a, Action::OpenMidi) {
                        match music_project::midi::import(&path) {
                            Ok(p) => {
                                self.reset(p, None);
                                self.touch();
                                self.goto(View::Playlist);
                                self.status =
                                    "MIDI imported on a 1/16 grid. Save as .music.".into();
                            }
                            Err(e) => self.status = format!("MIDI import failed • {e}"),
                        }
                    } else {
                        #[cfg(windows)]
                        if self.recovery.as_ref().is_some_and(|s| s.reserved(&path)) {
                            self.status =
                                "Use Project history → Recovery to restore a snapshot.".into();
                            return;
                        }
                        match Project::load(&path) {
                            Ok(p) => {
                                #[cfg(windows)]
                                self.projects.remember(&path);
                                self.reset(p, Some(path));
                            }
                            Err(e) => self.status = format!("Open failed • {e}"),
                        }
                    }
                }
            }
            Action::Import => {
                if let Some(path) = self
                    .pending_drop
                    .take()
                    .or_else(|| choose_file("sample", "wav", false, &mut self.status))
                {
                    match load_wav(&path) {
                        Ok(t) => self.add_track(t),
                        Err(e) => self.status = format!("WAV import failed • {e}"),
                    }
                }
            }
            Action::Export | Action::ExportMidi => {
                let midi = matches!(a, Action::ExportMidi);
                let ext = if midi { "mid" } else { "wav" };
                if self.exporting.is_some() {
                    return;
                }
                let mode = self.transport.mode;
                if mode.bars(&self.project) == 0 {
                    self.status = "Empty Playlist. Add clips or switch to PAT.".into();
                    return;
                }
                let tag = match mode {
                    Mode::Song => "Song".into(),
                    Mode::Pattern(i) => format!("Pattern {}", i + 1),
                };
                if let Some(path) = choose_save(
                    &format!("{} - {tag}", self.project.title),
                    ext,
                    &mut self.status,
                ) {
                    let target = if midi {
                        FileRender::Midi(mode)
                    } else {
                        FileRender::Wav(mode)
                    };
                    self.render_file(path, target, &tag);
                }
            }
            Action::Stems => {
                if self.exporting.is_some() {
                    return;
                }
                let mode = self.transport.mode;
                if mode.bars(&self.project) == 0 {
                    self.status = "Choose a pattern or add clips before exporting stems.".into();
                    return;
                }
                if let Some(parent) = choose_folder(
                    "Choose a parent folder for the new stem set",
                    &mut self.status,
                ) {
                    self.render_stems(parent, mode);
                }
            }
        }
    }
    fn accept_flp(&mut self) {
        if let Some(report) = self.flp.take() {
            self.reset(report.project, None);
            self.touch();
            if report.clips > 0 {
                self.goto(View::Playlist);
            }
            self.status = "FLP imported. Replace muted sounds, unmute and save as .music.".into();
        }
    }
    #[cfg(windows)]
    fn export_loop(&mut self) {
        let Some((a, b)) = self.transport.song_loop else {
            self.status = "Drag the Playlist ruler or Shift-click a bar first.".into();
            return;
        };
        if self.exporting.is_some() {
            self.status = "Wait for the current export to finish.".into();
            return;
        }
        let tag = if b == a + 1 {
            format!("Bar {b}")
        } else {
            format!("Bars {}-{b}", a + 1)
        };
        if let Some(path) = choose_save(
            &format!("{} - {tag}", self.project.title),
            "wav",
            &mut self.status,
        ) {
            self.render_file(path, FileRender::Loop(a, b), &tag);
        }
    }

    fn render_file(&mut self, path: PathBuf, target: FileRender, tag: &str) {
        let p = self.project.clone();
        let binding = self.master.exporter(&p);
        let paths = self.channel_hosts.paths(&p);
        let (tx, rx) = mpsc::channel();
        self.exporting = Some(rx);
        self.status = if matches!(target, FileRender::Midi(_)) {
            format!("Writing {tag} MIDI…")
        } else {
            format!("Rendering {tag} at 48 kHz…")
        };
        std::thread::spawn(move || {
            let result = match target {
                FileRender::Midi(mode) => music_project::midi::export(&p, mode, &path),
                FileRender::Wav(mode) => master::for_render(binding, &p).and_then(|host| {
                    engine::export_with_channels(
                        &p,
                        mode,
                        &path,
                        host,
                        master::channel_render(&paths, &p)?,
                    )
                }),
                #[cfg(windows)]
                FileRender::Loop(a, b) => master::for_render(binding, &p).and_then(|host| {
                    engine::export_song_range(
                        &p,
                        (a, b),
                        &path,
                        host,
                        master::channel_render(&paths, &p)?,
                    )
                }),
            }
            .map(|_| format!("Exported {}", path.display()));
            let _ = tx.send(result);
        });
    }

    fn render_stems(&mut self, parent: PathBuf, mode: Mode) {
        let project = self.project.clone();
        let binding = self.master.exporter(&project);
        let paths = self.channel_hosts.paths(&project);
        let (tx, rx) = mpsc::channel();
        let progress = Arc::new(AtomicU8::new(0));
        self.exporting = Some(rx);
        self.stem_progress = Some(progress.clone());
        self.status = "Rendering stems. Click Cancel to stop.".into();
        std::thread::spawn(move || {
            let result = master::for_render(binding, &project)
                .and_then(|host| {
                    engine::export_stems_with_channels(
                        &project,
                        mode,
                        &parent,
                        host,
                        master::channel_render(&paths, &project)?,
                        |percent| progress.fetch_max(percent, Relaxed) != u8::MAX,
                    )
                })
                .map(|folder| format!("Exported {}", folder.display()));
            let _ = tx.send(result);
        });
    }
    fn replace_track(&mut self, i: usize, t: Track) {
        let root = t.root();
        self.before();
        self.project.set_sound(i, t);
        self.select(i);
        self.seek(self.step);
        self.preview(root);
        self.status = format!(
            "Replaced sound on {}   /   Ctrl Z to undo",
            self.project.tracks[i].name
        );
    }
    fn add_track(&mut self, t: Track) {
        if self.project.tracks.len() >= MAX_TRACKS {
            self.status = "All 16 channel slots are in use.".into();
            return;
        }
        self.before();
        self.project.tracks.push(t);
        let i = self.project.tracks.len() - 1;
        self.select(i);
        self.scroll = i.saturating_sub(7);
        self.goto(View::Rack);
        self.preview(self.project.tracks[i].root());
    }
    fn keys(&mut self, ctx: &egui::Context) {
        use egui::Key::*;
        if self.confirm.is_some() || self.rename.is_some() || !self.recoverable.is_empty() {
            return;
        }
        let cmd = ctx.input(|i| i.modifiers.command);
        let key = |k| ctx.input(|i| i.key_pressed(k));
        #[cfg(windows)]
        if self.resampling.is_some() {
            if key(Escape) {
                self.cancel_resample();
            }
            return;
        }
        #[cfg(windows)]
        if self.projects.open {
            if key(Escape) {
                self.projects.open = false;
            }
            return;
        }
        if self.flp.is_some() {
            if key(Escape) {
                self.flp = None;
            }
            return;
        }
        if self.plugins.open {
            if key(Escape) && self.master.discard_draft() {
                return;
            }
            if key(Escape) || key(F11) {
                self.master.discard_draft();
                self.plugins.open = false;
            }
            return;
        }
        if self.note_tools {
            if key(Escape) {
                self.note_tools = false;
            }
            return;
        }
        if self.clip_edit.is_some() {
            if key(Escape) {
                self.clip_edit = None;
                #[cfg(windows)]
                {
                    self.clip_process = Default::default();
                }
            }
            return;
        }
        if self.fx.is_some() {
            if key(Escape) {
                self.close_fx(false);
            } else if key(Space) && !ctx.wants_keyboard_input() {
                self.play();
            }
            return;
        }
        if self.picker.is_some() {
            if key(Escape) || key(F8) {
                #[cfg(windows)]
                self.cancel_sample_preview();
                self.picker = None;
            }
            return;
        }
        if self.recorder.open {
            self.capture_keys(ctx);
            return;
        }
        if self.audio.open {
            if key(Escape) || key(F10) {
                self.audio.open = false;
            }
            return;
        }
        if self.live.dialog {
            if key(Escape) || key(F8) {
                self.live.dialog = false;
            }
            return;
        }
        if self.live.recording() {
            self.record_keys(ctx);
            return;
        }
        if !self.help && self.view == View::Piano && self.roll_keys(ctx) {
            return;
        }
        #[cfg(windows)]
        if !self.help && self.view == View::Rack && self.graph_keys(ctx) {
            return;
        }
        #[cfg(windows)]
        if !self.help && self.view == View::Playlist && self.clip_keys(ctx) {
            return;
        }
        if key(F1) || key(Escape) {
            self.help = !self.help && key(F1);
            return;
        }
        if self.help {
            return;
        }
        // The user can release Ctrl or Shift between the key press and
        // the next repaint. Use that press's own modifier snapshot.
        let shortcut = ctx.input(|i| {
            i.events.iter().find_map(|e| match e {
                egui::Event::Key {
                    key,
                    modifiers,
                    pressed: true,
                    repeat,
                    ..
                } if modifiers.command => Some((*key, *modifiers, *repeat)),
                _ => None,
            })
        });
        if let Some((key, m, repeat)) = shortcut {
            if repeat {
                return;
            }
            match key {
                F8 if self.drag.is_none() => self.live.scan(),
                F if self.drag.is_none() => self.picker = Some(ui::Picker::default()),
                Z => self.travel(m.shift),
                Y => self.travel(true),
                #[cfg(windows)]
                N if m.shift && !m.alt => self.act(Action::New808([true; KIT_808.len()])),
                N => self.act(Action::New),
                #[cfg(windows)]
                S if m.alt => {
                    if !m.shift && self.drag.is_none() {
                        self.act(Action::SaveVersion);
                    }
                }
                S => self.act(if m.shift {
                    Action::SaveAs
                } else {
                    Action::Save
                }),
                #[cfg(windows)]
                O if m.shift => {
                    if self.drag.is_none() {
                        self.open_project_history();
                    }
                }
                O => self.act(Action::Load),
                #[cfg(windows)]
                R if m.alt && !m.shift && self.drag.is_none() => self.resample(),
                #[cfg(windows)]
                R if !m.alt && !m.shift && self.drag.is_none() => self.export_loop(),
                E => self.act(if m.alt {
                    Action::Stems
                } else if m.shift {
                    Action::ExportMidi
                } else {
                    Action::Export
                }),
                I => self.act(if m.shift {
                    Action::OpenMidi
                } else {
                    Action::Import
                }),
                _ => {}
            }
            return;
        }
        if cmd {
            return;
        }
        #[cfg(windows)]
        if self.drag.is_none() && !ctx.input(|i| i.modifiers.alt) {
            if key(F2) || key(F4) {
                self.name_pattern(key(F4));
                return;
            }
            if key(F3) {
                self.open_patterns();
                return;
            }
        }
        if key(F8) && self.drag.is_none() {
            #[cfg(windows)]
            if press_modifiers(ctx, F8).is_some_and(|m| m.shift) {
                self.open_sample_browser();
                return;
            }
            self.picker = Some(ui::Picker::default());
            return;
        }
        if key(F11) && self.drag.is_none() {
            self.plugins.open = true;
            return;
        }
        if key(F10) && self.drag.is_none() {
            self.audio.show();
            return;
        }
        if key(L) && self.drag.is_none() {
            self.transport.mode = match self.transport.mode {
                Mode::Song => Mode::Pattern(self.pattern),
                Mode::Pattern(_) => Mode::Song,
            };
            self.seek(0);
            return;
        }
        if ctx.input(|i| {
            i.events.iter().any(|event| {
                matches!(
                    event,
                    egui::Event::Key {
                        key: R,
                        pressed: true,
                        repeat: false,
                        ..
                    }
                )
            })
        }) && self.drag.is_none()
        {
            if press_modifiers(ctx, R).is_some_and(|m| m.shift) {
                self.show_recorder();
            } else {
                self.record();
            }
            return;
        }
        if key(Space) {
            self.play()
        }
        if key(Home) {
            self.stop()
        }
        for (k, v) in [
            (F5, View::Playlist),
            (F6, View::Rack),
            (F7, View::Piano),
            (F9, View::Mixer),
        ] {
            if key(k) {
                self.goto(v)
            }
        }
        if self.live.typing_octave.is_some() {
            self.typing_keys(ctx);
            return;
        }
        for (delta, k) in TYPING_KEYS.into_iter().enumerate() {
            if key(k) {
                let pitch = self.project.tracks[self.track].keyboard_root() + delta as u8;
                self.preview(pitch)
            }
        }
    }
    fn playback_project(&self) -> &Project {
        #[cfg(windows)]
        if let Some(preview) = &self.rhythm_preview {
            return &preview.draft;
        }
        self.fx
            .as_ref()
            .map(|fx| &fx.draft)
            .or(self.recorder.preview.as_ref())
            .unwrap_or(&self.project)
    }

    fn tick(&mut self, ctx: &egui::Context) {
        // Allow a panic command while a settings panel has keyboard focus.
        if press_modifiers(ctx, egui::Key::H).is_some_and(|m| m.command && !m.alt && !m.shift) {
            #[cfg(windows)]
            self.cancel_sample_preview();
            self.silence_notes();
        }
        self.poll_master();
        self.check_capture();
        self.read_input();
        if let Some(rx) = &self.exporting {
            match rx.try_recv() {
                Ok(msg) => {
                    self.stem_progress = None;
                    self.status = msg.unwrap_or_else(|e| {
                        if e == "Stem export cancelled." {
                            e
                        } else {
                            format!("Export failed • {e}")
                        }
                    });
                    self.exporting = None
                }
                Err(mpsc::TryRecvError::Disconnected) => {
                    self.stem_progress = None;
                    self.status = "Renderer stopped".into();
                    self.exporting = None
                }
                _ => {}
            }
        }
        if self.closing {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            return;
        }
        if ctx.input(|i| i.viewport().close_requested()) {
            self.finish_take();
            #[cfg(windows)]
            {
                self.projects.open = false;
                self.cancel_resample();
            }
            self.live.dialog = false;
            self.audio.open = false;
            #[cfg(windows)]
            self.cancel_sample_preview();
            self.picker = None;
            self.close_fx(false);
            self.plugins.open = false;
            self.flp = None;
        }
        if ctx.input(|i| i.viewport().close_requested()) && self.recorder.open {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            self.end_capture();
            self.stop_preview();
            if self.recorder.review.is_some() {
                self.recorder.message =
                    "Keep or discard this take before closing the project.".into();
            } else {
                self.recorder.open = false;
            }
        } else if ctx.input(|i| i.viewport().close_requested()) && self.exporting.is_some() {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            self.status = "Finishing export. Wait for it before closing.".into();
        } else if ctx.input(|i| i.viewport().close_requested()) && self.dirty {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            self.act(Action::Exit)
        }
        let mut channel_drop = None;
        if self.confirm.is_none()
            && !self.history_open()
            && !self.is_resampling()
            && !self.recorder.open
            && !self.audio.open
            && self.picker.is_none()
            && self.fx.is_none()
            && self.clip_edit.is_none()
            && !self.note_tools
            && !self.plugins.open
            && self.flp.is_none()
            && !self.live.dialog
            && !self.live.recording()
            && self.rename.is_none()
            && !self.help
            && self.recoverable.is_empty()
        {
            if let Some(path) =
                ctx.input(|i| i.raw.dropped_files.first().and_then(|f| f.path.clone()))
            {
                let ext = path
                    .extension()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .to_lowercase();
                match ext.as_str() {
                    "music" | "mid" | "midi" | "flp" => {
                        self.pending_drop = Some(path);
                        self.act(Action::Load);
                    }
                    "wav" | "rack" => channel_drop = Some((path, ext)),
                    #[cfg(windows)]
                    "chain" => channel_drop = Some((path, ext)),
                    #[cfg(windows)]
                    _ => self.status = "Drop WAV, MIDI, FLP, .chain, .rack or .music files".into(),
                    #[cfg(not(windows))]
                    _ => self.status = "Drop a WAV, MIDI, FLP, .rack or .music file".into(),
                }
            }
        }
        self.keys(ctx);
        self.release_typing(ctx);
        let last_target = self.drop_target.take();
        let last_audio = self.audio_drop.take();
        self.paint(ctx);
        #[cfg(windows)]
        if self.picker.is_none() {
            self.stop_rhythm_preview();
        }
        if let Some((path, extension)) =
            channel_drop.filter(|_| !self.live.recording() && !self.recorder.open)
        {
            let placement = if self.view != View::Playlist {
                None
            } else if ctx.pointer_hover_pos().is_some() {
                self.audio_drop
            } else {
                last_audio
            };
            let target = if ctx.pointer_hover_pos().is_some() {
                self.drop_target
            } else {
                last_target
            };
            if extension == "chain" {
                #[cfg(windows)]
                match ChainPreset::load(&path) {
                    Ok(preset) => {
                        let destination = target
                            .filter(|&i| i < self.project.tracks.len())
                            .unwrap_or(self.track);
                        self.review_chain(destination, preset);
                    }
                    Err(e) => self.status = format!("Could not open effect chain • {e}"),
                }
            } else if extension == "rack" {
                if self.master.busy() {
                    self.status =
                        "Wait for the current plug-in operation before opening a rack.".into();
                } else {
                    if let Some(i) = target.filter(|&i| i < self.project.tracks.len()) {
                        self.select(i);
                    }
                    self.plugins.open = true;
                    self.review_rack(&path);
                }
            } else {
                match load_wav(&path) {
                    Ok(t) if placement.is_some() => self.drop_audio(t, placement.unwrap()),
                    Ok(t) => match target {
                        Some(i) if i < self.project.tracks.len() => self.replace_track(i, t),
                        _ => self.add_track(t),
                    },
                    Err(e) => self.status = format!("WAV import failed • {e}"),
                }
            }
        }
        if let Some(store) = &mut self.recovery {
            if let Err(e) = store.poll(&self.project) {
                self.status = format!("Recovery snapshot failed • {e}");
            }
        }
        self.poll_channels();
        if let Some(device) = &self.device {
            self.transport.track = self.track;
            let audition = self.preview.take();
            let (position, levels, error) = device.update(
                self.revision.then(|| self.playback_project()),
                self.transport,
                audition,
            );
            self.revision = false;
            if self.transport.running {
                self.step = position
            }
            for (level, meter) in self.levels.iter_mut().zip(levels) {
                *level = meter.max(*level * 0.86)
            }
            if let Some(msg) = error {
                #[cfg(windows)]
                self.stop_rhythm_preview();
                self.end_capture();
                self.stop_preview();
                self.recorder.message.clone_from(&msg);
                self.finish_take();
                self.audio.error.clone_from(&msg);
                self.live.connected = None;
                self.status = msg;
                self.device = None;
                self.stop();
            }
        }
        ctx.request_repaint_after(Duration::from_millis(
            if self.transport.running || self.audio.open || self.levels[MAX_TRACKS] > 0.01 {
                16
            } else {
                90
            },
        ));
    }
}
#[cfg(windows)]
fn choose_folder(title: &str, _status: &mut String) -> Option<PathBuf> {
    rfd::FileDialog::new().set_title(title).pick_folder()
}
#[cfg(not(windows))]
fn choose_folder(title: &str, status: &mut String) -> Option<PathBuf> {
    let mut cmd = std::process::Command::new("zenity");
    cmd.args(["--file-selection", "--directory", "--title", title]);
    dialog_selection(cmd.output(), status)
}

#[cfg(not(windows))]
fn dialog_selection(
    output: std::io::Result<std::process::Output>,
    status: &mut String,
) -> Option<PathBuf> {
    use std::os::unix::ffi::OsStringExt;
    match output {
        Ok(mut out) if out.status.success() => {
            // Only remove the line terminator. Spaces and non-UTF-8 bytes
            // may identify a different file than the one the user approved.
            if out.stdout.last() == Some(&b'\n') {
                out.stdout.pop();
            }
            if !out.stdout.is_empty() {
                return Some(std::ffi::OsString::from_vec(out.stdout).into());
            }
            *status = "The file chooser returned an empty path.".into();
        }
        Ok(out) if out.status.code() == Some(1) => {} // Cancelled
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            *status = "Install Zenity to open the file chooser.".into();
        }
        _ => *status = "File chooser failed. Check Zenity and your display.".into(),
    }
    None
}
fn press_modifiers(ctx: &egui::Context, want: egui::Key) -> Option<egui::Modifiers> {
    ctx.input(|i| {
        i.events.iter().find_map(|e| match e {
            egui::Event::Key {
                key,
                pressed: true,
                modifiers,
                ..
            } if *key == want => Some(*modifiers),
            _ => None,
        })
    })
}

fn choose_save(name: &str, ext: &str, status: &mut String) -> Option<PathBuf> {
    let path = choose_file(name, ext, true, status)?;
    confirmed_destination(path, ext, status)
}

// Changing a path after the native overwrite check could replace a
// different file without confirmation. The Windows filter supplies the
// default extension when the user types only the base name.
fn confirmed_destination(path: PathBuf, ext: &str, status: &mut String) -> Option<PathBuf> {
    if path.extension().is_some_and(|s| {
        s.eq_ignore_ascii_case(ext) || ext == "mid" && s.eq_ignore_ascii_case("midi")
    }) {
        Some(path)
    } else {
        *status = format!("Nothing saved. Choose a filename ending in .{ext}.");
        None
    }
}

#[cfg(windows)]
fn choose_file(name: &str, ext: &str, save: bool, _status: &mut String) -> Option<PathBuf> {
    let dialog = match ext {
        "music" if !save => {
            rfd::FileDialog::new().add_filter("Project or FL Studio import", &["music", "flp"])
        }
        "music" => rfd::FileDialog::new().add_filter("Music Project", &["music"]),
        "sound" => rfd::FileDialog::new().add_filter("Sound preset", &["sound"]),
        "rack" => rfd::FileDialog::new().add_filter("Channel plug-in rack", &["rack"]),
        "chain" => rfd::FileDialog::new().add_filter("Built-in mixer chain", &["chain"]),
        "mid" if !save => rfd::FileDialog::new().add_filter("MIDI file", &["mid", "midi"]),
        "mid" => rfd::FileDialog::new().add_filter("MIDI file", &["mid"]),
        _ => rfd::FileDialog::new().add_filter("Wave audio", &["wav"]),
    };
    if save {
        dialog.set_file_name(format!("{name}.{ext}")).save_file()
    } else {
        dialog.pick_file()
    }
}
#[cfg(not(windows))]
fn choose_file(name: &str, ext: &str, save: bool, status: &mut String) -> Option<PathBuf> {
    let mut cmd = std::process::Command::new("zenity");
    cmd.arg("--file-selection");
    if ext == "music" && !save {
        cmd.arg("--file-filter=*.music *.flp");
    } else if ext == "mid" && !save {
        cmd.arg("--file-filter=*.mid *.midi");
    } else {
        cmd.arg(format!("--file-filter=*.{ext}"));
    }
    if save {
        cmd.args([
            "--save",
            "--confirm-overwrite",
            &format!("--filename={name}.{ext}"),
        ]);
    }
    dialog_selection(cmd.output(), status)
}
impl eframe::App for Studio {
    fn update(&mut self, ctx: &egui::Context, _: &mut eframe::Frame) {
        self.tick(ctx)
    }
}
fn main() -> eframe::Result {
    let mut args = std::env::args_os().skip(1);
    let input = args.next();
    if input.as_deref() == Some(std::ffi::OsStr::new("--version")) {
        println!("{BUILD}");
        return Ok(());
    }
    if input.as_deref() == Some(std::ffi::OsStr::new("--host-effect")) {
        let Some(path) = args.next() else {
            std::process::exit(2)
        };
        music_project::host::run_child(PathBuf::from(path));
        return Ok(());
    }
    if input.as_deref() == Some(std::ffi::OsStr::new("--scan-plugins")) {
        let report = music_project::plugins::discover(args.map(PathBuf::from).collect());
        if serde_json::to_writer(std::io::stdout().lock(), &report).is_err() {
            std::process::exit(1);
        }
        return Ok(());
    }
    if input.as_deref() == Some(std::ffi::OsStr::new("--render-demo")) {
        let path = args
            .next()
            .map(PathBuf::from)
            .unwrap_or_else(|| "After Hours.wav".into());
        if let Err(e) = engine::export(&Project::demo(), Mode::Song, &path) {
            eprintln!("{e}");
            std::process::exit(1)
        }
        return Ok(());
    }
    let native = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1280., 820.])
            .with_min_inner_size([1050., 690.])
            .with_icon(ui::icon()),
        ..Default::default()
    };
    eframe::run_native(
        "Music Project",
        native,
        Box::new(move |_| {
            let mut app = Studio::new(Project::demo(), true);
            #[cfg(windows)]
            {
                app.samples.load_pins();
                app.projects = ui::ProjectHistory::local();
            }
            app.setup_recovery(input.is_none());
            if let Some(arg) = input {
                app.pending_drop = Some(PathBuf::from(arg));
                app.run(Action::Load);
            }
            Ok(Box::new(app))
        }),
    )
}

#[cfg(test)]
mod checks;
