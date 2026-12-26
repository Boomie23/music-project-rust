//! Each trusted instrument or effect runs in its own disposable process.
//! The real-time callback never talks to a pipe or waits for the child.
#[cfg(any(windows, target_os = "linux"))]
use crate::model::EffectValue;
use crate::model::{err, MasterEffect, CONTROL_LIMIT};
pub(crate) mod channel;
mod live;
pub use channel::{ChannelChain, ChannelConfig, Channels, HostIssue, Paths, Stage};
pub use live::{Live, Monitor};
use serde::{Deserialize, Serialize};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{ChildStdin, ChildStdout, Command, Stdio};
use std::sync::{
    atomic::{AtomicU64, Ordering::*},
    Arc,
};
use std::time::Duration;

#[cfg(any(windows, target_os = "linux"))]
mod clap;
#[cfg(windows)]
mod editor;
#[cfg(target_os = "linux")]
#[path = "host/x11.rs"]
mod editor;
#[cfg(windows)]
mod lifetime;
#[cfg(target_os = "linux")]
#[path = "host/linux_lifetime.rs"]
mod lifetime;
#[cfg(any(windows, target_os = "linux"))]
mod vst;
pub const BLOCK: usize = 256;
pub type Audio = [[f32; 2]; BLOCK];
pub const MAX_EVENTS: usize = 512;
/// Zero-based MIDI channel. A zero velocity is a release.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct NoteEvent {
    pub offset: u8,
    pub channel: u8,
    pub key: u8,
    pub velocity: u8,
}
impl NoteEvent {
    fn pack(self) -> [u8; 4] {
        [self.offset, self.channel, self.key, self.velocity]
    }
    fn unpack([offset, channel, key, velocity]: [u8; 4]) -> Self {
        Self {
            offset,
            channel,
            key,
            velocity,
        }
    }
}
fn check_notes(notes: &[NoteEvent]) -> Result<(), String> {
    if notes.len() > MAX_EVENTS
        || !notes.is_sorted_by_key(|e| e.offset)
        || notes.iter().any(|e| {
            e.channel > 15 || e.key > 127 || e.velocity > 127 || e.offset as usize >= BLOCK
        })
    {
        return Err("Invalid or overloaded instrument event block.".into());
    }
    Ok(())
}
const SILENCE: Audio = [[0.; 2]; BLOCK];
const BYTES: usize = 8 * BLOCK;
const BROKEN: &str = "Plug-in stopped responding or crashed. Dry audio restored.";
const LIMIT: usize = 18 * 1024 * 1024;

/// Display metadata comes from a temporary trusted process. Only the
/// parameter ID and normalized override are portable project properties.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Control {
    pub id: u32,
    pub name: String,
    pub value: f64,
    pub default: f64,
    pub steps: u32,
    pub min: f64,
    pub max: f64,
}
impl Control {
    fn valid(&self) -> bool {
        self.id != u32::MAX
            && !self.name.trim().is_empty()
            && self.name.len() <= 1024
            && (0.0..=1.0).contains(&self.value)
            && (0.0..=1.0).contains(&self.default)
            && self.max > self.min
            && (self.max - self.min).is_finite()
    }
    pub fn snap(&self, value: f64) -> f64 {
        let value = value.clamp(0., 1.);
        if self.steps == 0 {
            value
        } else {
            let steps = f64::from(self.steps);
            (value * steps).round() / steps
        }
    }
}
fn check_controls(controls: &[Control]) -> Result<(), String> {
    let mut ids = std::collections::BTreeSet::new();
    if controls.len() > CONTROL_LIMIT || controls.iter().any(|c| !c.valid() || !ids.insert(c.id)) {
        return Err("Invalid plug-in controls".into());
    }
    Ok(())
}

#[derive(Serialize, Deserialize)]
struct Request {
    instrument: bool,
    rate: u32,
    effect: Option<MasterEffect>,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Info {
    pub effect: MasterEffect,
    pub latency: u32,
}
impl Info {
    fn check(&self) -> Result<(), String> {
        self.effect.validate()?;
        if self.latency > 192000 {
            return Err("Plug-in reports excessive latency.".into());
        }
        Ok(())
    }
}

fn send(w: &mut impl Write, body: &impl Serialize) -> Result<(), String> {
    let data = serde_json::to_vec(body).map_err(err)?;
    if data.len() > LIMIT {
        return Err("Effect state too large".into());
    }
    w.write_all(&(data.len() as u32).to_le_bytes())
        .and_then(|_| w.write_all(&data))
        .and_then(|_| w.flush())
        .map_err(err)
}
fn recv<T: serde::de::DeserializeOwned>(r: &mut impl Read) -> Result<T, String> {
    let mut size = [0; 4];
    r.read_exact(&mut size).map_err(|_| BROKEN)?;
    let len = u32::from_le_bytes(size) as usize;
    if len > LIMIT {
        return Err("Invalid host reply size".into());
    }
    let mut data = vec![0; len];
    r.read_exact(&mut data).map_err(|_| BROKEN)?;
    serde_json::from_slice(&data).map_err(|_| "Invalid host reply".into())
}
fn encode(audio: &Audio) -> [u8; BYTES] {
    let mut buffer = [0; BYTES];
    for (sample, bytes) in audio.iter().flatten().zip(buffer.as_chunks_mut::<4>().0) {
        *bytes = sample.to_le_bytes();
    }
    buffer
}
fn decode(bytes: &[u8; BYTES]) -> Audio {
    let mut data = SILENCE;
    for (dst, s) in data.iter_mut().flatten().zip(bytes.as_chunks::<4>().0) {
        *dst = f32::from_le_bytes(*s);
    }
    data
}

pub struct Session {
    pub instrument: bool,
    pub(crate) rate: u32,
    pid: u32,
    pub info: Info,
    input: ChildStdin,
    output: ChildStdout,
    progress: Arc<AtomicU64>,
}
impl Session {
    /// The ID of this session's helper process, for diagnostics.
    pub fn process_id(&self) -> u32 {
        self.pid
    }
    /// Call from a worker. The executable and module must both come from
    /// the running application or an explicit local selection.
    pub fn spawn(
        exe: &Path,
        module: &Path,
        rate: u32,
        effect: Option<MasterEffect>,
    ) -> Result<Self, String> {
        Self::open(exe, module, rate, effect, false)
    }
    pub fn instrument(
        exe: &Path,
        module: &Path,
        rate: u32,
        effect: Option<MasterEffect>,
    ) -> Result<Self, String> {
        Self::open(exe, module, rate, effect, true)
    }
    fn open(
        exe: &Path,
        module: &Path,
        rate: u32,
        effect: Option<MasterEffect>,
        instrument: bool,
    ) -> Result<Self, String> {
        if let Some(e) = &effect {
            e.validate()?;
        }
        if !module.is_absolute() || !(8000..=192000).contains(&rate) {
            return Err("Invalid module path or rate".into());
        }
        let mut cmd = Command::new(exe);
        #[cfg(target_os = "linux")]
        cmd.env(lifetime::OWNER, std::process::id().to_string());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(0x08000000);
        }
        let mut child = cmd
            .arg("--host-effect")
            .arg(module)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(err)?;
        let pid = child.id();
        // The helper waits for its request before loading any module.
        // Assign it before the handshake so it cannot outlive this DAW.
        #[cfg(windows)]
        let job = match lifetime::attach(&child) {
            Ok(job) => job,
            Err(error) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(format!("Could not supervise plug-in host: {error}"));
            }
        };
        let mut input = child.stdin.take().unwrap();
        let mut output = child.stdout.take().unwrap();
        let progress = Arc::new(AtomicU64::new(1));
        let heartbeat = progress.clone();
        // Keep ownership of the child outside any blocking read or write.
        // Odd values mean that the worker is waiting for a response.
        std::thread::spawn(move || {
            #[cfg(windows)]
            let _job = job;
            let mut last = 0;
            let mut stalled = 0;
            loop {
                if matches!(child.try_wait(), Ok(Some(_))) {
                    return;
                }
                let tick = heartbeat.load(Acquire);
                if tick == last && tick & 1 == 1 {
                    stalled += 1;
                } else {
                    stalled = 0;
                }
                if stalled >= 100 || Arc::strong_count(&heartbeat) == 1 {
                    if stalled < 100 {
                        std::thread::sleep(Duration::from_millis(100));
                    }
                    let _ = child.kill();
                    let _ = child.wait();
                    return;
                }
                last = tick;
                std::thread::sleep(Duration::from_millis(50));
            }
        });
        let request = Request {
            rate,
            effect,
            instrument,
        };
        send(&mut input, &request)?;
        let info = recv::<Result<Info, String>>(&mut output)??;
        info.check()?;
        if request
            .effect
            .as_ref()
            .is_some_and(|e| e.id != info.effect.id)
        {
            return Err("Wrong plug-in ID".into());
        }
        progress.store(2, Release);
        Ok(Self {
            instrument,
            pid,
            rate,
            input,
            output,
            info,
            progress,
        })
    }
    pub fn controls(mut self) -> Result<Vec<Control>, String> {
        self.progress.fetch_add(1, Release);
        self.input
            .write_all(&[5])
            .and_then(|_| self.input.flush())
            .map_err(err)?;
        let mut controls = recv::<Result<Vec<Control>, String>>(&mut self.output)??;
        check_controls(&controls)?;
        for value in self.info.effect.parameters.iter() {
            let control = controls
                .iter_mut()
                .find(|c| c.id == value.id)
                .ok_or("Missing saved parameter")?;
            control.value = control.snap(value.normalized);
        }
        Ok(controls)
    }
    /// Edit a temporary instance. Dropping this session kills a stalled
    /// editor without interrupting the independent playback instance.
    pub fn edit(
        mut self,
        hidden: bool,
        cancel: &std::sync::atomic::AtomicBool,
    ) -> Result<MasterEffect, String> {
        self.progress.fetch_add(1, Release);
        self.input
            .write_all(&[if hidden { 4 } else { 3 }])
            .and_then(|_| self.input.flush())
            .map_err(err)?;
        loop {
            let mut tag = [0];
            self.output
                .read_exact(&mut tag)
                .map_err(|_| "Editor stopped responding")?;
            if cancel.load(Acquire) {
                return Err("Editor cancelled.".into());
            }
            match tag[0] {
                0 => {
                    self.progress.fetch_add(2, Release);
                }
                1 => break,
                _ => return Err("Invalid editor reply".into()),
            }
        }
        let state = recv::<Result<Vec<u8>, String>>(&mut self.output)??;
        if state.is_empty() {
            return Err("Editor did not return a preset".into());
        }
        self.info.effect.state = Arc::new(state);
        // The native editor started with the overrides applied. Its new
        // preset replaces them, including any edits to the same parameters.
        self.info.effect.parameters = Arc::default();
        self.info.effect.validate()?;
        Ok(self.info.effect.clone())
    }
    pub fn process(&mut self, block: &Audio, reset: bool) -> Result<Audio, String> {
        self.process_notes(block, reset, &[])
    }
    pub fn process_notes(
        &mut self,
        block: &Audio,
        reset: bool,
        notes: &[NoteEvent],
    ) -> Result<Audio, String> {
        check_notes(notes)?;
        if !self.instrument && !notes.is_empty() {
            return Err("Note events require an instrument.".into());
        }
        self.progress.fetch_add(1, Release);
        let mut bytes = [0; BYTES];
        let mut header = [0; 3 + MAX_EVENTS * 4];
        header[0] = if reset { 2 } else { 1 };
        header[1..3].copy_from_slice(&(notes.len() as u16).to_le_bytes());
        for (dst, e) in header[3..].as_chunks_mut::<4>().0.iter_mut().zip(notes) {
            dst.copy_from_slice(&e.pack());
        }
        self.input
            .write_all(&header[..3 + notes.len() * 4])
            .and_then(|_| self.input.write_all(&encode(block)))
            .and_then(|_| self.input.flush())
            .and_then(|_| self.output.read_exact(&mut bytes))
            .map_err(|_| BROKEN)?;
        self.progress.fetch_add(1, Release);
        let audio = decode(&bytes);
        if audio
            .iter()
            .flatten()
            .any(|s| !s.is_finite() || s.abs() > 64.)
        {
            return Err("Unsafe plug-in output. Bypassed.".into());
        }
        Ok(audio)
    }
}

#[cfg(any(windows, target_os = "linux"))]
trait Processor {
    fn info(&self) -> &Info;
    fn controls(&self) -> Result<Vec<Control>, String>;
    fn configure(&mut self, values: Arc<Vec<EffectValue>>, controls: &[Control]);
    fn edit(
        &mut self,
        hidden: bool,
        tick: &mut dyn FnMut() -> Result<(), String>,
    ) -> Result<Vec<u8>, String>;
    fn process(&mut self, input: &Audio, reset: bool) -> Result<Audio, String> {
        self.process_notes(input, reset, &[])
    }
    fn process_notes(
        &mut self,
        input: &Audio,
        reset: bool,
        notes: &[NoteEvent],
    ) -> Result<Audio, String>;
}
#[cfg(any(windows, target_os = "linux"))]
fn load(path: &Path, request: &Request) -> Result<Box<dyn Processor>, String> {
    let ext = path.extension().unwrap_or_default().to_string_lossy();
    if !path.is_absolute() || !(8000..=192000).contains(&request.rate) {
        return Err("Invalid host request".into());
    }
    if let Some(effect) = &request.effect {
        effect.validate()?;
    }
    let mut plugin = if ext.eq_ignore_ascii_case("clap") {
        clap::load(path, request)?
    } else if ext.eq_ignore_ascii_case("vst3") {
        vst::load(path, request)?
    } else {
        return Err("Choose a CLAP or VST3 module".into());
    };
    if let Some(fx) = request
        .effect
        .as_ref()
        .filter(|fx| !fx.parameters.is_empty())
    {
        let controls = plugin.controls()?;
        check_controls(&controls)?;
        for value in fx.parameters.iter() {
            if !controls.iter().any(|c| c.id == value.id) {
                return Err("This plug-in version lacks a saved control".into());
            }
        }
        plugin.configure(fx.parameters.clone(), &controls);
    }
    Ok(plugin)
}
#[cfg(any(windows, target_os = "linux"))]
pub fn run_child(path: PathBuf) {
    let Ok((mut stdin, mut stdout)) = lifetime::private_streams() else {
        return;
    };
    let plugin = recv::<Request>(&mut stdin).and_then(|req| load(&path, &req));
    let reply: Result<_, String> = plugin.as_ref().map(|p| p.info()).map_err(Clone::clone);
    if send(&mut stdout, &reply).is_err() {
        return;
    }
    let Ok(mut plugin) = plugin else {
        return;
    };
    let mut cmd = [0];
    let mut bytes = [0; BYTES];
    let mut held = [0u128; 16];
    while stdin.read_exact(&mut cmd).is_ok() {
        if cmd[0] == 5 {
            let _ = send(&mut stdout, &plugin.controls());
            break;
        }
        if matches!(cmd[0], 3 | 4) {
            let prepare = if !plugin.info().effect.parameters.is_empty() {
                plugin.process(&SILENCE, false).map(|_| ())
            } else {
                Ok(())
            };
            let result = prepare.and_then(|_| {
                plugin.edit(cmd[0] == 4, &mut || {
                    stdout
                        .write_all(&[0])
                        .and_then(|_| stdout.flush())
                        .map_err(err)
                })
            });
            if stdout.write_all(&[1]).is_ok() {
                let _ = send(&mut stdout, &result);
            }
            break;
        }
        if !matches!(cmd[0], 1 | 2) {
            break;
        }
        let mut len = [0; 2];
        if stdin.read_exact(&mut len).is_err() {
            break;
        }
        let n = u16::from_le_bytes(len) as usize;
        let mut data = [0; MAX_EVENTS * 4];
        if n > MAX_EVENTS || stdin.read_exact(&mut data[..4 * n]).is_err() {
            break;
        }
        let mut notes = [NoteEvent::default(); MAX_EVENTS];
        for (dst, raw) in notes[..n].iter_mut().zip(data.as_chunks::<4>().0) {
            *dst = NoteEvent::unpack(*raw);
        }
        if check_notes(&notes[..n]).is_err() || stdin.read_exact(&mut bytes).is_err() {
            break;
        }
        // Some synths keep oscillators running across deactivation or omit
        // reset entirely. Release exactly the notes they received, discard
        // that block, then process the first new block with the normal reset.
        if cmd[0] == 2 {
            let mut releases = [NoteEvent::default(); MAX_EVENTS];
            let mut count = 0;
            for (channel, keys) in held.iter_mut().enumerate() {
                while *keys != 0 {
                    let key = keys.trailing_zeros() as u8;
                    *keys &= *keys - 1;
                    releases[count] = NoteEvent {
                        offset: 0,
                        channel: channel as u8,
                        key,
                        velocity: 0,
                    };
                    count += 1;
                    if count == MAX_EVENTS {
                        if plugin.process_notes(&SILENCE, false, &releases).is_err() {
                            return;
                        }
                        count = 0;
                    }
                }
            }
            if count != 0
                && plugin
                    .process_notes(&SILENCE, false, &releases[..count])
                    .is_err()
            {
                return;
            }
        }
        for event in &notes[..n] {
            let keys = &mut held[event.channel as usize];
            let mask = 1u128 << event.key;
            if event.velocity == 0 {
                *keys &= !mask;
            } else {
                *keys |= mask;
            }
        }
        let Ok(block) = plugin.process_notes(&decode(&bytes), cmd[0] == 2, &notes[..n]) else {
            break;
        };
        if stdout
            .write_all(&encode(&block))
            .and_then(|_| stdout.flush())
            .is_err()
        {
            break;
        }
    }
}
#[cfg(not(any(windows, target_os = "linux")))]
pub fn run_child(_: PathBuf) {
    let _ = send(
        &mut std::io::stdout(),
        &Result::<Info, String>::Err("External hosting requires Windows or Linux x64.".into()),
    );
}

pub(crate) fn blend(dry: [f32; 2], wet: [f32; 2], mix: u8) -> [f32; 2] {
    let a = mix as f32 * 0.01;
    std::array::from_fn(|i| (dry[i] * (1. - a) + wet[i] * a).clamp(-1., 1.))
}
