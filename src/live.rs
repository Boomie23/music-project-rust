//! MIDI and computer keyboard input. Only the audio thread stamps note times.
use super::*;
use midir::{MidiInput, MidiInputConnection, MidiInputPort};
use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

pub type Input = Arc<Mutex<Buffer>>;
const CAPACITY: usize = 512;

#[derive(Clone, Copy)]
struct Event {
    channel: u8,
    key: u8,
    velocity: u8,
}
#[derive(Default, Clone, Copy)]
struct Keys {
    down: u128,
    sustained: u128,
    pedal: bool,
}

pub struct Buffer {
    keys: [Keys; 16],
    pending: Vec<Event>,
    captured: Vec<(u64, Event)>,
    generation: Option<u64>,
    frame: u64,
    overflow: bool,
}
impl Default for Buffer {
    fn default() -> Self {
        Self {
            keys: Default::default(),
            pending: Vec::with_capacity(CAPACITY),
            captured: Vec::with_capacity(CAPACITY),
            generation: None,
            frame: 0,
            overflow: false,
        }
    }
}
impl Buffer {
    pub fn clear_pending(&mut self) {
        self.keys.fill(Keys::default());
        self.pending.clear();
    }
    fn push(&mut self, event: Event) {
        if self.pending.len() < CAPACITY {
            self.pending.push(event);
        } else {
            self.overflow = true;
        }
    }
    pub fn receive(&mut self, bytes: &[u8]) {
        let &[status, key @ 0..=127, value @ 0..=127] = bytes else {
            return;
        };
        let channel = status & 15;
        let keys = &mut self.keys[channel as usize];
        // Resolve pedal holds on the MIDI thread. The engine and the take
        // receive identical note lengths, including same-key retriggers.
        if status & 0xf0 == 0xb0 {
            let mut releases = match key {
                64 if value >= 64 => {
                    keys.pedal = true;
                    return;
                }
                64 | 121 => {
                    keys.pedal = false;
                    std::mem::take(&mut keys.sustained)
                }
                120 | 123 => {
                    let active = keys.down | keys.sustained;
                    *keys = Keys::default();
                    active
                }
                _ => return,
            };
            while releases != 0 {
                let key = releases.trailing_zeros() as u8;
                releases &= releases - 1;
                self.push(Event {
                    channel,
                    key,
                    velocity: 0,
                });
            }
            return;
        }
        if !(12..=107).contains(&key) {
            return;
        }
        let velocity = match status & 0xf0 {
            0x90 => value,
            0x80 => 0,
            _ => return,
        };
        let bit = 1u128 << key;
        if velocity > 0 {
            keys.down |= bit;
            keys.sustained &= !bit;
        } else {
            let was_down = keys.down & bit != 0;
            keys.down &= !bit;
            if keys.pedal && (was_down || keys.sustained & bit != 0) {
                keys.sustained |= bit;
                return;
            }
        }
        self.push(Event {
            channel,
            key,
            velocity,
        });
    }
    // Called with try_lock once per audio block. Both vectors are preallocated.
    pub fn process(
        &mut self,
        engine: &mut engine::Engine,
        p: &Project,
        transport: Transport,
        master_frames: usize,
    ) {
        if self.generation.is_some_and(|g| g != transport.generation) {
            return;
        }
        self.frame = engine.heard_position(master_frames);
        for e in self.pending.drain(..) {
            engine.monitor(
                p,
                e.destination(p, transport.track),
                e.channel,
                e.key,
                e.velocity,
            );
            if self.generation.is_some() {
                if self.captured.len() < CAPACITY {
                    self.captured.push((self.frame, e));
                } else {
                    self.overflow = true;
                }
            }
        }
    }
}

impl Event {
    fn destination(self, p: &Project, focus: usize) -> usize {
        p.midi_routes
            .get(self.channel as usize)
            .copied()
            .flatten()
            .unwrap_or(focus)
    }
}
struct Take {
    original: Project,
    rate: u32,
    held: BTreeMap<(u8, u8), (usize, u8, usize)>,
    full: bool,
}

impl Take {
    fn event(&mut self, part: &mut Pattern, track: usize, snap: u8, at: usize, e: Event) {
        let id = (e.channel, e.key);
        if let Some((start, velocity, destination)) = self.held.remove(&id) {
            self.write(
                part,
                destination,
                e.key,
                velocity,
                start,
                at.saturating_sub(start).max(snap as usize),
            );
        }
        if e.velocity > 0 {
            self.held
                .insert(id, (at, e.velocity, e.destination(&self.original, track)));
        }
    }
    fn write(
        &mut self,
        part: &mut Pattern,
        track: usize,
        key: u8,
        velocity: u8,
        start: usize,
        length: usize,
    ) {
        let steps = part.steps() as usize;
        let step = start % steps;
        let len = length.min(steps);
        let first = len.min(steps - step);
        // Keep both pieces of a wrapped note or neither.
        if part.notes.len() + 1 + usize::from(first < len) > MAX_NOTES {
            self.full = true;
            return;
        }
        let mut add = |step, len| {
            part.notes.push(Note {
                slide: 0,
                tie: None,
                track,
                key,
                velocity,
                step,
                len,
            })
        };
        add(step as u8, first as u8);
        if first < len {
            add(0, (len - first) as u8);
        }
    }
}

#[derive(Default)]
pub struct Live {
    pub route_channel: u8,
    pub input: Input,
    pub dialog: bool,
    pub ports: Vec<(String, MidiInputPort)>,
    pub message: String,
    pub connected: Option<(String, MidiInputConnection<()>)>,
    take: Option<Take>,
}

impl Live {
    pub fn recording(&self) -> bool {
        self.take.is_some()
    }
    pub fn scan(&mut self) {
        self.dialog = true;
        self.ports.clear();
        match MidiInput::new("Music Project") {
            Ok(midi) => {
                for port in midi.ports() {
                    let name = midi
                        .port_name(&port)
                        .unwrap_or_else(|_| format!("Input {}", self.ports.len() + 1));
                    self.ports.push((name, port));
                }
                self.message = if self.ports.is_empty() {
                    "No MIDI inputs found. Connect a controller and refresh.".into()
                } else {
                    "Choose a MIDI input to play the selected channel.".into()
                };
            }
            Err(e) => self.message = format!("Cannot list MIDI inputs • {e}"),
        }
    }
    pub fn connect(&mut self, index: usize) -> Result<(), String> {
        let (name, port) = &self.ports[index];
        let midi = MidiInput::new("Music Project").map_err(err)?;
        let input = self.input.clone();
        let connection = midi
            .connect(
                port,
                "Music Project input",
                move |_, bytes, _| {
                    if let Ok(mut buffer) = input.lock() {
                        buffer.receive(bytes);
                    }
                },
                (),
            )
            .map_err(err)?;
        self.connected = Some((name.clone(), connection));
        self.input.lock().unwrap().clear_pending();
        self.dialog = false;
        Ok(())
    }
}

impl Studio {
    pub fn silence_notes(&mut self) {
        self.finish_take();
        self.end_capture();
        self.stop_preview();
        self.preview = None;
        self.live.input.lock().unwrap().clear_pending();
        self.transport.running = false;
        self.seek(self.step);
        self.status = "Playback stopped • Held notes and effect tails cleared".into();
    }
    pub fn ensure_audio(&mut self) -> bool {
        if self.device.is_none() {
            match Device::open(&self.project, &self.live.input, &self.audio.active) {
                Ok(d) => self.device = Some(d),
                Err(e) => {
                    self.status = e;
                    return false;
                }
            }
        }
        true
    }
    pub fn record(&mut self) {
        if self.live.recording() {
            self.finish_take();
        } else if self.ensure_audio() {
            self.begin_take(self.device.as_ref().unwrap().rate);
        }
    }
    pub fn begin_take(&mut self, rate: u32) {
        if !self.recording_ready() {
            self.status = "Plug-ins are connecting. Press R again once ready.".into();
            return;
        }
        if self.project.patterns[self.pattern].notes.len() >= MAX_NOTES {
            self.status = "Pattern full. Create a new pattern to record.".into();
            return;
        }
        self.goto(View::Piano);
        self.transport.mode = Mode::Pattern(self.pattern);
        self.seek(0);
        self.transport.running = true;
        self.preview = None;
        self.live.take = Some(Take {
            original: self.project.clone(),
            rate,
            held: BTreeMap::new(),
            full: false,
        });
        let mut input = self.live.input.lock().unwrap();
        input.clear_pending();
        input.captured.clear();
        input.generation = Some(self.transport.generation);
        input.overflow = false;
        input.frame = 0;
    }
    pub fn read_input(&mut self) {
        let mut input = self.live.input.lock().unwrap();
        let overflow = std::mem::take(&mut input.overflow);
        if let Some(take) = &mut self.live.take {
            let part = &mut self.project.patterns[self.pattern];
            let before = part.notes.len();
            for (frame, e) in input.captured.drain(..) {
                let at = engine::nearest_step(frame, take.rate, &take.original, self.roll.snap);
                take.event(part, self.track, self.roll.snap, at, e);
            }
            let full = take.full;
            let changed = before != part.notes.len();
            drop(input);
            if changed {
                self.touch();
            }
            if overflow || full {
                self.finish_take();
            }
        } else {
            if overflow {
                // A missing note-off must not leave the surviving attacks queued
                // to play after the transport has been reset.
                input.clear_pending();
            }
            drop(input);
            if overflow {
                self.end_capture();
                self.stop_preview();
                self.stop();
            }
        }
        if overflow {
            self.status = "MIDI input overloaded. Stopped to release held notes.".into();
        }
    }
    pub fn finish_take(&mut self) {
        let Some(mut take) = self.live.take.take() else {
            return;
        };
        let part = &mut self.project.patterns[self.pattern];
        let mut input = self.live.input.lock().unwrap();
        input.generation = None;
        let snap = self.roll.snap;
        for (frame, e) in input.captured.drain(..) {
            let at = engine::nearest_step(frame, take.rate, &take.original, snap);
            take.event(part, self.track, snap, at, e);
        }
        let end = engine::nearest_step(input.frame, take.rate, &take.original, snap);
        for e in input.pending.drain(..) {
            take.event(part, self.track, snap, end, e);
        }
        input.clear_pending();
        drop(input);
        for ((_, key), (start, velocity, destination)) in std::mem::take(&mut take.held) {
            take.write(
                part,
                destination,
                key,
                velocity,
                start,
                end.saturating_sub(start).max(snap as usize),
            );
        }
        let count = part.notes.len() - take.original.patterns[self.pattern].notes.len();
        if count > 0 {
            self.remember(take.original);
            self.select(self.track);
        }
        self.stop();
        self.status = if take.full {
            format!("Pattern full. Kept {count} notes. Some notes did not fit.")
        } else if count > 0 {
            format!("Recorded {count} notes   /   Space to play   /   Ctrl Z to undo take")
        } else {
            "Recording stopped. No notes added.".into()
        };
    }
    pub fn record_keys(&mut self, ctx: &egui::Context) {
        use egui::Key::*;
        let stop = ctx.input(|i| {
            let mut input = self.live.input.lock().unwrap();
            for event in &i.events {
                if let egui::Event::Key {
                    key,
                    pressed,
                    repeat: false,
                    modifiers,
                    ..
                } = event
                {
                    if *pressed && modifiers.command {
                        continue;
                    }
                    if let Some(index) = TYPING_KEYS.iter().position(|k| k == key) {
                        input.push(Event {
                            channel: 16,
                            key: self.project.tracks[self.track].keyboard_root() + index as u8,
                            velocity: if *pressed { 100 } else { 0 },
                        });
                    }
                }
            }
            i.events.iter().any(|event| {
                matches!(
                    event,
                    egui::Event::Key {
                        key: R | Space | Home | Escape,
                        pressed: true,
                        repeat: false,
                        ..
                    }
                )
            }) || (!i.focused && self.live.connected.is_none())
        });
        if stop {
            self.finish_take();
        }
    }
}
