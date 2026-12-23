use crate::live::Input;
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use music_project::{
    engine::{Engine, Mode},
    model::*,
};
use std::sync::{Arc, Mutex};

#[derive(Clone, Copy)]
pub enum Audition {
    Channel(usize, u8),
    Bank(usize),
}
#[derive(Clone, Copy, PartialEq)]
pub struct Transport {
    pub track: usize,
    pub running: bool,
    pub mode: Mode,
    pub start: usize,
    pub generation: u64,
    pub metro: bool,
    pub song_loop: Option<(usize, usize)>,
}
impl Default for Transport {
    fn default() -> Self {
        Self {
            track: 0,
            running: false,
            mode: Mode::Pattern(0),
            start: 0,
            generation: 0,
            metro: false,
            song_loop: None,
        }
    }
}
#[derive(Default)]
struct Mailbox {
    pending: Option<Arc<Project>>,
    retired: Option<Arc<Project>>,
    transport: Transport,
    preview: Option<Audition>,
    step: usize,
    levels: [f32; MAX_TRACKS + 1],
    error: Option<String>,
}
pub struct Device {
    bus: Arc<Mutex<Mailbox>>,
    _stream: cpal::Stream,
    pub rate: u32,
}
impl Device {
    pub fn open(project: &Project, input: &Input) -> Result<Self, String> {
        let host = cpal::default_host();
        let device = host
            .default_output_device()
            .ok_or("No default audio output")?;
        let default = device.default_output_config().map_err(err)?;
        let rate = default.sample_rate().0;
        let config = default.config();
        let bus = Arc::new(Mutex::new(Mailbox::default()));
        let stream = match default.sample_format() {
            cpal::SampleFormat::F32 => build::<f32>(&device, &config, &bus, project, input),
            cpal::SampleFormat::I16 => build::<i16>(&device, &config, &bus, project, input),
            cpal::SampleFormat::U16 => build::<u16>(&device, &config, &bus, project, input),
            cpal::SampleFormat::I32 => build::<i32>(&device, &config, &bus, project, input),
            _ => Err("Unsupported device sample format".into()),
        }?;
        stream.play().map_err(err)?;
        Ok(Self {
            bus,
            _stream: stream,
            rate,
        })
    }
    pub fn update(
        &self,
        p: Option<&Project>,
        transport: Transport,
        preview: Option<Audition>,
    ) -> (usize, [f32; MAX_TRACKS + 1], Option<String>) {
        let snapshot = p.map(|s| Arc::new(s.clone()));
        let mut bus = self.bus.lock().unwrap();
        bus.retired.take();
        if snapshot.is_some() {
            bus.pending = snapshot
        }
        bus.transport = transport;
        if preview.is_some() {
            bus.preview = preview
        }
        let levels = std::mem::take(&mut bus.levels);
        (bus.step, levels, bus.error.take())
    }
}
fn build<T>(
    device: &cpal::Device,
    config: &cpal::StreamConfig,
    bus: &Arc<Mutex<Mailbox>>,
    initial: &Project,
    input: &Input,
) -> Result<cpal::Stream, String>
where
    T: cpal::SizedSample + cpal::FromSample<f32>,
{
    let events = bus.clone();
    let input = input.clone();
    let errors = bus.clone();
    let rate = config.sample_rate.0;
    let channels = config.channels as usize;
    let mut p = Arc::new(initial.clone());
    let mut engine = Engine::new(rate, &p);
    let mut transport = Transport::default();
    let mut bank = Project::empty();
    bank.tracks = BANK.iter().map(|s| Track::new(*s)).collect();
    let mut audition = Engine::new(rate, &bank);
    let mut remaining = 0;
    device
        .build_output_stream(
            config,
            move |output: &mut [T], _| {
                // Skip a UI handoff rather than waiting on a lock in the device callback.
                if let Ok(mut bus) = events.try_lock() {
                    let mut tempo_change = false;
                    if let Some(new) = bus.pending.take() {
                        tempo_change = p.tempo != new.tempo || p.swing != new.swing;
                        bus.retired = Some(std::mem::replace(&mut p, new));
                        engine.sync(&p);
                    }
                    if transport.generation != bus.transport.generation
                        || transport.mode != bus.transport.mode
                    {
                        engine.reset(&p, bus.transport.start);
                        audition.reset(&bank, 0);
                        remaining = 0;
                    } else if tempo_change {
                        engine.reset(&p, engine.step);
                    }
                    transport = bus.transport;
                    engine.click = transport.metro;
                    engine.song_loop = transport.song_loop;
                    if let Some(cmd) = bus.preview.take() {
                        match cmd {
                            Audition::Channel(i, key) if i < p.tracks.len() => {
                                engine.trigger(&p, Note::new(i, 0, key, 3))
                            }
                            Audition::Bank(i) if i < bank.tracks.len() => {
                                audition.reset(&bank, 0);
                                audition.trigger(&bank, Note::new(i, 0, BANK[i].root(), 4));
                                remaining = rate * 2;
                            }
                            _ => {}
                        }
                    }
                    bus.step = engine.step;
                    for (a, b) in bus.levels.iter_mut().zip(engine.meters.iter_mut()) {
                        *a = a.max(*b);
                        *b = 0.;
                    }
                }
                if let Ok(mut input) = input.try_lock() {
                    input.process(&mut engine, &p, transport);
                }
                for out in output.chunks_exact_mut(channels) {
                    let mut frame = engine.frame(&p, transport.mode, transport.running);
                    if remaining > 0 {
                        let a = audition.frame(&bank, Mode::Pattern(0), false);
                        remaining -= 1;
                        for c in 0..2 {
                            frame[c] = (frame[c] + a[c]).clamp(-1., 1.)
                        }
                    }
                    out.fill(T::from_sample(0.));
                    if channels == 1 {
                        out[0] = T::from_sample((frame[0] + frame[1]) * 0.5)
                    } else {
                        out[0] = T::from_sample(frame[0]);
                        out[1] = T::from_sample(frame[1])
                    }
                }
            },
            move |e| {
                if let Ok(mut bus) = errors.lock() {
                    bus.error = Some(e.to_string())
                }
            },
            None,
        )
        .map_err(err)
}
