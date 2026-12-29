use crate::live::Input;
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use music_project::host::Live;
use music_project::{
    engine::{self, CapturePlan, Engine, Mode, Tape},
    model::*,
};
use std::sync::atomic::Ordering::Relaxed;
use std::sync::{Arc, Mutex};
mod io;
pub use io::{enumerate, Endpoint, Settings};

pub(crate) fn preview_projects() -> Vec<Project> {
    BANK.iter()
        .map(|&sound| {
            let mut p = Project::empty();
            p.tracks = vec![Track::new(sound)];
            p
        })
        .collect()
}

#[derive(Clone, Copy)]
pub enum Audition {
    Base(usize, u8),
    Channel(usize, u8),
    Mapped(usize, u8, u8),
    Bank(usize),
}
#[derive(Clone, Copy, PartialEq)]
pub struct Transport {
    pub capture: Option<CapturePlan>,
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
            capture: None,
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
    #[cfg(windows)]
    browser: BrowserSwap,
    channels: Option<Option<engine::LiveChannels>>,
    old_channels: Option<engine::LiveChannels>,
    route: Option<Option<Live>>,
    old_route: Option<Live>,
    pending: Option<Arc<Project>>,
    retired: Option<Arc<Project>>,
    transport: Transport,
    preview: Option<Audition>,
    step: usize,
    levels: [f32; MAX_TRACKS + 1],
}
// An exchange slot, not a queue. Only the UI drops retired or superseded WAVs.
#[cfg(windows)]
#[derive(Default)]
struct BrowserSwap {
    sample: Option<engine::SamplePreview>,
    pending: bool,
}

#[cfg(windows)]
impl BrowserSwap {
    fn request(&mut self, sample: Option<engine::SamplePreview>) {
        self.sample = sample;
        self.pending = true;
    }
    fn exchange(&mut self, playing: &mut Option<engine::SamplePreview>) -> bool {
        if self.pending {
            std::mem::swap(playing, &mut self.sample);
            self.pending = false;
            return true;
        }
        if playing
            .as_ref()
            .is_some_and(engine::SamplePreview::finished)
            && self.sample.is_none()
        {
            std::mem::swap(playing, &mut self.sample);
        }
        false
    }
}
pub struct Device {
    pub instance: usize,
    bus: Arc<Mutex<Mailbox>>,
    _stream: cpal::Stream,
    pub rate: u32,
    pub output: String,
    pub channels: u16,
    pub io: io::AudioIo,
}
impl Device {
    #[cfg(windows)]
    pub fn audition_wav(&self, sample: Option<Arc<Sample>>) {
        let preview = sample.and_then(|s| engine::SamplePreview::new(s, self.rate).ok());
        self.bus.lock().unwrap().browser.request(preview);
    }
    pub fn channels(&self, bank: Option<engine::LiveChannels>) {
        let mut bus = self.bus.lock().unwrap();
        bus.old_channels.take();
        bus.channels = Some(bank);
    }
    pub fn open(project: &Project, input: &Input, settings: &Settings) -> Result<Self, String> {
        static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(1);
        let (device, config, format) = settings.output_config()?;
        let rate = config.sample_rate.0;
        let io = io::AudioIo::new(settings, rate)?;
        let bus = Arc::new(Mutex::new(Mailbox::default()));
        let stream = match format {
            cpal::SampleFormat::F32 => build::<f32>(&device, &config, &bus, project, input, &io),
            cpal::SampleFormat::I16 => build::<i16>(&device, &config, &bus, project, input, &io),
            cpal::SampleFormat::U16 => build::<u16>(&device, &config, &bus, project, input, &io),
            cpal::SampleFormat::I32 => build::<i32>(&device, &config, &bus, project, input, &io),
            _ => Err("Unsupported device sample format".into()),
        }?;
        if let Some(source) = &io.stream {
            source.play().map_err(err)?;
        }
        stream.play().map_err(err)?;
        Ok(Self {
            instance: NEXT.fetch_add(1, Relaxed),
            io,
            output: device.name().unwrap_or_else(|_| settings.output.label()),
            channels: config.channels,
            bus,
            _stream: stream,
            rate,
        })
    }
    pub fn route(&self, effect: Option<Live>) {
        let mut bus = self.bus.lock().unwrap();
        bus.old_route.take();
        bus.route = Some(effect);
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
        #[cfg(windows)]
        if !bus.browser.pending {
            bus.browser.sample.take();
        }
        bus.old_channels.take();
        bus.old_route.take();
        if snapshot.is_some() {
            bus.pending = snapshot
        }
        bus.transport = transport;
        if preview.is_some() {
            bus.preview = preview
        }
        let levels = std::mem::take(&mut bus.levels);
        (bus.step, levels, self.io.stats.failure())
    }
}
fn build<T>(
    device: &cpal::Device,
    config: &cpal::StreamConfig,
    bus: &Arc<Mutex<Mailbox>>,
    initial: &Project,
    input: &Input,
    io: &io::AudioIo,
) -> Result<cpal::Stream, String>
where
    T: cpal::SizedSample + cpal::FromSample<f32>,
{
    let events = bus.clone();
    let input = input.clone();
    let errors = io.stats.clone();
    let stats = io.stats.clone();
    let pipe = io.pipe.clone();
    let tape = io.tape.clone();
    let mut time = 0usize;
    let mut reader = io::Reader::default();
    let mut previous: Option<(cpal::StreamInstant, usize, std::time::Duration)> = None;
    let rate = config.sample_rate.0;
    let channels = config.channels as usize;
    let mut p = Arc::new(initial.clone());
    let mut engine = Engine::new(rate, &p);
    let mut effect: Option<Live> = None;
    let mut transport = Transport::default();
    // Prepare independent one-channel projects before entering the callback.
    // A browser index is never used as a mixer channel index.
    let previews = preview_projects();
    let mut current_preview = 0;
    let mut audition = Engine::new(rate, &previews[0]);
    let mut remaining = 0;
    #[cfg(windows)]
    let mut browser = None;
    device
        .build_output_stream(
            config,
            move |output: &mut [T], info| {
                let begin = std::time::Instant::now();
                let frames = output.len() / channels;
                let now = info.timestamp().callback;
                if let Some((then, prior, work)) = previous {
                    if let Some(elapsed) = now.duration_since(&then) {
                        stats.interval(elapsed, prior.max(frames), rate, work);
                    }
                }
                stats.frames.store(frames, Relaxed);
                let gain = stats.monitor.load(Relaxed) as f32 * 0.01;
                if let Some(pipe) = &pipe {
                    reader.block(pipe, frames);
                }
                // Skip a UI handoff rather than waiting on a lock in the device callback.
                if let Ok(mut bus) = events.try_lock() {
                    if let Some(bank) = bus.channels.take() {
                        bus.old_channels = engine.replace_channels(bank);
                    }
                    if let Some(route) = bus.route.take() {
                        bus.old_route = std::mem::replace(&mut effect, route);
                    }
                    let mut tempo_change = false;
                    if let Some(new) = bus.pending.take() {
                        tempo_change =
                            p.tempo != new.tempo || p.swing != new.swing || p.tempos != new.tempos;
                        bus.retired = Some(std::mem::replace(&mut p, new));
                        engine.sync(&p);
                    }
                    if transport.generation != bus.transport.generation
                        || transport.mode != bus.transport.mode
                    {
                        engine.reset(&p, bus.transport.start);
                        if let Some(fx) = &mut effect {
                            fx.reset();
                        }
                        time = 0;
                        if let Some(tape) = &tape {
                            if bus.transport.capture.is_some() {
                                tape.start(bus.transport.generation);
                            }
                        }
                        audition.reset(&previews[current_preview], 0);
                        remaining = 0;
                    } else if tempo_change {
                        engine.reset(&p, engine.step);
                        if let Some(fx) = &mut effect {
                            fx.reset();
                        }
                    }
                    transport = bus.transport;
                    engine.click = transport.metro;
                    engine.song_loop = transport.song_loop;
                    #[cfg(windows)]
                    if bus.browser.exchange(&mut browser) && browser.is_some() {
                        remaining = 0;
                    }
                    if let Some(cmd) = bus.preview.take() {
                        match cmd {
                            Audition::Base(i, key) if i < p.tracks.len() => {
                                engine.preview_base(&p, Note::new(i, 0, key, 3))
                            }
                            Audition::Channel(i, key) if i < p.tracks.len() => {
                                engine.trigger(&p, Note::new(i, 0, key, 3))
                            }
                            Audition::Mapped(i, key, velocity) if i < p.tracks.len() => engine
                                .trigger(
                                    &p,
                                    Note {
                                        velocity,
                                        ..Note::new(i, 0, key, 3)
                                    },
                                ),
                            Audition::Bank(i) if i < previews.len() => {
                                current_preview = i;
                                let bank = &previews[i];
                                audition.reset(bank, 0);
                                audition.trigger(bank, Note::new(0, 0, BANK[i].root(), 4));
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
                    let master_frames = effect
                        .as_ref()
                        .filter(|_| p.active_effect().is_some() && transport.capture.is_none())
                        .map_or(0, Live::latency);
                    input.process(&mut engine, &p, transport, master_frames);
                }
                for out in output.chunks_exact_mut(channels) {
                    let mic = pipe.as_ref().map_or(0., |pipe| reader.sample(pipe, &stats));
                    let mut frame = if let (Some(plan), Some(tape)) = (transport.capture, &tape) {
                        let frame = engine.capture_frame(&p, transport.mode, plan, time, mic, tape);
                        time += 1;
                        frame
                    } else {
                        engine.frame(&p, transport.mode, transport.running)
                    };
                    // Keep hardware monitoring and browser auditions out of
                    // the master effect and its processing latency.
                    if let (Some(fx), Some(config)) = (&mut effect, p.active_effect()) {
                        if transport.capture.is_none() {
                            frame = fx.process(frame, config.wet);
                        }
                    }
                    if remaining > 0 {
                        let a = audition.frame(&previews[current_preview], Mode::Pattern(0), false);
                        remaining -= 1;
                        for c in 0..2 {
                            frame[c] = (frame[c] + a[c]).clamp(-1., 1.)
                        }
                    }
                    #[cfg(windows)]
                    if let Some(preview) = &mut browser {
                        preview.mix(&mut frame);
                    }
                    if gain > 0. {
                        let x = mic * gain;
                        for sample in &mut frame {
                            *sample = (*sample + x).clamp(-1., 1.);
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
                if let Some(tape) = &tape {
                    if transport.capture.is_some() {
                        tape.publish(time);
                    }
                }
                let elapsed = begin.elapsed();
                previous = Some((now, frames, elapsed));
                stats.report(elapsed, frames, rate);
            },
            move |_| errors.failure.store(1, Relaxed),
            None,
        )
        .map_err(err)
}
// CPAL 0.15 has no WASAPI xrun event. Count unusually long callback gaps,
// allowing for variable block sizes and scheduling jitter.
fn late(elapsed: std::time::Duration, frames: usize, rate: u32) -> bool {
    let block = frames as f64 / rate as f64;
    frames > 0 && elapsed.as_secs_f64() > block + (block * 0.5).max(0.002)
}

#[cfg(windows)]
#[test]
fn browser_releases_finished_and_interrupted_wavs_on_the_ui_thread() {
    fn request(slot: &mut BrowserSwap) -> std::sync::Weak<Sample> {
        let sample = Arc::new(Sample {
            rate: 48000,
            pcm: vec![1200],
            right: vec![],
        });
        let weak = Arc::downgrade(&sample);
        slot.request(Some(engine::SamplePreview::new(sample, 48000).unwrap()));
        weak
    }
    let mut slot = BrowserSwap::default();
    let mut active = None;
    let first = request(&mut slot);
    assert!(slot.exchange(&mut active));
    let second = request(&mut slot);
    assert!(slot.exchange(&mut active));
    assert!(first.upgrade().is_some());
    drop(slot.sample.take());
    assert!(first.upgrade().is_none());
    active.as_mut().unwrap().mix(&mut [0.; 2]);
    assert!(!slot.exchange(&mut active));
    assert!(active.is_none() && second.upgrade().is_some());
    let last = request(&mut slot);
    assert!(second.upgrade().is_none());
    slot.exchange(&mut active);
    slot.request(None);
    assert!(slot.exchange(&mut active));
    assert!(active.is_none() && last.upgrade().is_some());
    drop(slot.sample.take());
    assert!(last.upgrade().is_none());
}
