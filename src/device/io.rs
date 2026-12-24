use super::*;
use std::sync::atomic::{AtomicU32, AtomicUsize, Ordering::*};

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Endpoint {
    #[default]
    Default,
    Named(String, usize),
}
impl Endpoint {
    pub fn label(&self) -> String {
        match self {
            Self::Default => "System default".into(),
            Self::Named(name, 0) => name.clone(),
            Self::Named(name, n) => format!("{name} ({})", n.saturating_add(1)),
        }
    }
    fn resolve(&self, input: bool) -> Result<cpal::Device, String> {
        let host = cpal::default_host();
        let kind = if input { "input" } else { "output" };
        match self {
            Self::Default => {
                if input {
                    host.default_input_device()
                } else {
                    host.default_output_device()
                }
            }
            Self::Named(name, index) => devices(&host, input)?
                .filter(|device| device.name().as_ref().ok() == Some(name))
                .nth(*index),
        }
        .ok_or_else(|| {
            format!(
                "Audio {kind} unavailable • {}. Refresh devices.",
                self.label()
            )
        })
    }
}

fn devices(host: &cpal::Host, input: bool) -> Result<impl Iterator<Item = cpal::Device>, String> {
    if input {
        host.input_devices()
    } else {
        host.output_devices()
    }
    .map_err(err)
}

pub fn enumerate(input: bool) -> Result<Vec<Endpoint>, String> {
    let host = cpal::default_host();
    let mut list = vec![Endpoint::Default];
    let mut counts = std::collections::BTreeMap::new();
    for name in devices(&host, input)?.filter_map(|d| d.name().ok()) {
        let n = counts.entry(name.clone()).or_insert(0);
        list.push(Endpoint::Named(name, *n));
        *n += 1;
    }
    Ok(list)
}

#[derive(Clone, Default, PartialEq, Eq)]
pub struct Settings {
    pub output: Endpoint,
    pub frames: Option<u32>,
    pub input: Option<Endpoint>,
    pub channel: Option<usize>,
}
impl Settings {
    pub(super) fn output_config(
        &self,
    ) -> Result<(cpal::Device, cpal::StreamConfig, cpal::SampleFormat), String> {
        let output = self.output.resolve(false)?;
        let default = output.default_output_config().map_err(err)?;
        let mut config = default.config();
        if let Some(size) = self.frames {
            if let cpal::SupportedBufferSize::Range { min, max } = *default.buffer_size() {
                if !(min..=max).contains(&size) {
                    return Err(format!("Output supports {min}–{max} frames. Try Auto."));
                }
            }
            config.buffer_size = cpal::BufferSize::Fixed(size);
        }
        Ok((output, config, default.sample_format()))
    }
}

#[derive(Default)]
pub struct Stats {
    pub frames: AtomicUsize,
    pub load: AtomicUsize,
    pub peak_load: AtomicUsize,
    pub over_budget: AtomicUsize,
    pub underruns: AtomicUsize,
    pub gaps: AtomicUsize,
    pub overruns: AtomicUsize,
    pub peak: AtomicU32,
    pub monitor: AtomicU32,
    pub failure: AtomicU32,
}
impl Stats {
    // Per mille of the available block time. Includes all callback work
    // plus any time the OS descheduled us inside this block.
    pub fn report(&self, elapsed: std::time::Duration, frames: usize, rate: u32) {
        if frames == 0 {
            return;
        }
        let fraction = elapsed.as_secs_f64() * rate as f64 / frames as f64;
        let load = (fraction * 1000.).round() as usize;
        self.load.store(load, Relaxed);
        self.peak_load.fetch_max(load, Relaxed);
        if fraction > 1. {
            self.over_budget.fetch_add(1, Relaxed);
        }
    }
    pub fn reset(&self) {
        self.peak_load.store(0, Relaxed);
        self.over_budget.store(0, Relaxed);
        self.underruns.store(0, Relaxed);
        self.gaps.store(0, Relaxed);
        self.overruns.store(0, Relaxed);
    }
    pub fn failure(&self) -> Option<String> {
        match self.failure.load(Relaxed) {
            1 => Some("Audio output stopped. Choose an output with F10.".into()),
            2 => Some("Audio input stopped. Reconnect or disable the input with F10.".into()),
            _ => None,
        }
    }
}

// One capture thread publishes samples to one rendering thread. The cursors
// are monotonic, wrapping only at usize::MAX. No callback owns a heap allocation.
pub(super) struct Pipe {
    samples: Box<[AtomicU32]>,
    read: AtomicUsize,
    written: AtomicUsize,
}
impl Pipe {
    pub(super) fn new(rate: u32) -> Self {
        let size = (rate as usize / 4).max(8192).next_power_of_two();
        Self {
            samples: (0..size).map(|_| AtomicU32::new(0)).collect(),
            read: AtomicUsize::new(0),
            written: AtomicUsize::new(0),
        }
    }
    fn push(&self, sample: f32) -> bool {
        let write = self.written.load(Relaxed);
        if write.wrapping_sub(self.read.load(Acquire)) >= self.samples.len() {
            return false;
        }
        self.samples[write & (self.samples.len() - 1)].store(sample.to_bits(), Relaxed);
        self.written.store(write.wrapping_add(1), Release);
        true
    }
    fn available(&self) -> usize {
        self.written
            .load(Acquire)
            .wrapping_sub(self.read.load(Relaxed))
    }
    fn pop(&self) -> Option<f32> {
        let read = self.read.load(Relaxed);
        if self.written.load(Acquire) == read {
            return None;
        }
        let bits = self.samples[read & (self.samples.len() - 1)].load(Relaxed);
        self.read.store(read.wrapping_add(1), Release);
        Some(f32::from_bits(bits))
    }
}

pub struct AudioIo {
    pub tape: Option<Arc<Tape>>,
    pub stats: Arc<Stats>,
    pub(super) pipe: Option<Arc<Pipe>>,
    pub stream: Option<cpal::Stream>,
    pub source: Option<(String, u32, u16)>,
}
impl AudioIo {
    pub fn new(settings: &Settings, rate: u32) -> Result<Self, String> {
        let stats = Arc::new(Stats::default());
        let Some(endpoint) = &settings.input else {
            return Ok(Self {
                tape: None,
                stats,
                pipe: None,
                stream: None,
                source: None,
            });
        };
        let device = endpoint.resolve(true)?;
        let default = device.default_input_config().map_err(err)?;
        let config = default.config();
        if settings
            .channel
            .is_some_and(|channel| channel >= config.channels as usize)
        {
            return Err(format!(
                "This input has {} channel(s). Choose Mix or a lower channel.",
                config.channels
            ));
        }
        let pipe = Arc::new(Pipe::new(rate));
        let capture = Capture {
            pipe: pipe.clone(),
            stats: stats.clone(),
            channel: settings.channel,
            rate,
        };
        let stream = match default.sample_format() {
            cpal::SampleFormat::F32 => capture.build::<f32>(&device, &config),
            cpal::SampleFormat::I16 => capture.build::<i16>(&device, &config),
            cpal::SampleFormat::U16 => capture.build::<u16>(&device, &config),
            cpal::SampleFormat::I32 => capture.build::<i32>(&device, &config),
            _ => Err("Unsupported input sample format".into()),
        }?;
        let source = Some((
            device.name().unwrap_or_else(|_| endpoint.label()),
            config.sample_rate.0,
            config.channels,
        ));
        Ok(Self {
            tape: Some(Arc::new(Tape::new(rate))),
            stats,
            pipe: Some(pipe),
            stream: Some(stream),
            source,
        })
    }
}
struct Capture {
    stats: Arc<Stats>,
    pipe: Arc<Pipe>,
    channel: Option<usize>,
    rate: u32,
}
impl Capture {
    fn build<T>(
        self,
        device: &cpal::Device,
        config: &cpal::StreamConfig,
    ) -> Result<cpal::Stream, String>
    where
        T: cpal::SizedSample,
        f32: cpal::FromSample<T>,
    {
        let errors = self.stats.clone();
        let channels = config.channels as usize;
        let mut convert = music_project::engine::InputRate::new(config.sample_rate.0, self.rate);
        device
            .build_input_stream(
                config,
                move |samples: &[T], _| {
                    let mut peak = 0f32;
                    let mut lost = false;
                    for frame in samples.chunks_exact(channels) {
                        let x = match self.channel {
                            Some(i) => frame[i].to_sample::<f32>(),
                            None => {
                                frame.iter().map(|x| x.to_sample::<f32>()).sum::<f32>()
                                    / channels as f32
                            }
                        };
                        let x = if x.is_finite() { x.clamp(-1., 1.) } else { 0. };
                        peak = peak.max(x.abs());
                        convert.push(x, |sample| {
                            lost |= !self.pipe.push(sample);
                        });
                    }
                    self.stats.peak.fetch_max(peak.to_bits(), Relaxed);
                    if lost {
                        self.stats.overruns.fetch_add(1, Relaxed);
                    }
                },
                move |_| errors.failure.store(2, Relaxed),
                None,
            )
            .map_err(err)
    }
}

#[derive(Default)]
pub(super) struct Reader {
    ready: bool,
}
impl Reader {
    pub fn block(&mut self, pipe: &Pipe, frames: usize) {
        if pipe.available() >= frames.saturating_mul(2).min(pipe.samples.len()) {
            self.ready = true;
        }
    }
    pub fn sample(&mut self, pipe: &Pipe, stats: &Stats) -> f32 {
        if !self.ready {
            return 0.;
        }
        if let Some(x) = pipe.pop() {
            return x;
        }
        self.ready = false;
        stats.gaps.fetch_add(1, Relaxed);
        0.
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn bounded_fifo_primes_wraps_and_reports_each_gap_once() {
        let pipe = Pipe::new(48000);
        let mut reader = Reader::default();
        let stats = Stats::default();
        reader.block(&pipe, 128);
        assert_eq!(reader.sample(&pipe, &stats), 0.);
        assert_eq!(stats.gaps.load(Relaxed), 0);
        for n in 0..pipe.samples.len() {
            assert!(pipe.push(n as f32));
        }
        assert!(!pipe.push(9.));
        reader.block(&pipe, 128);
        for n in 0..pipe.samples.len() {
            assert_eq!(reader.sample(&pipe, &stats), n as f32);
        }
        for _ in 0..16 {
            assert_eq!(reader.sample(&pipe, &stats), 0.);
        }
        assert_eq!(stats.gaps.load(Relaxed), 1);
        assert!(pipe.push(0.75) && pipe.push(-0.25));
        reader.block(&pipe, 1);
        assert_eq!(reader.sample(&pipe, &stats), 0.75);
        assert_eq!(reader.sample(&pipe, &stats), -0.25);
        stats.reset();
        assert_eq!(stats.gaps.load(Relaxed), 0);
    }
    #[test]
    fn callback_load_uses_the_delivered_buffer_and_resets_peak() {
        use std::time::Duration;
        let stats = Stats::default();
        stats.report(Duration::from_millis(6), 240, 48000);
        stats.report(Duration::from_millis(6), 480, 48000);
        stats.report(Duration::from_millis(1), 0, 48000);
        assert_eq!(stats.load.load(Relaxed), 600);
        assert_eq!(stats.peak_load.load(Relaxed), 1200);
        assert_eq!(stats.over_budget.load(Relaxed), 1);
        stats.reset();
        assert_eq!(stats.peak_load.load(Relaxed), 0);
        assert_eq!(stats.over_budget.load(Relaxed), 0);
    }
    #[test]
    fn estimated_underruns_tolerate_callback_jitter() {
        use std::time::Duration;
        assert!(!late(Duration::from_millis(12), 480, 48000));
        assert!(late(Duration::from_millis(18), 480, 48000));
        assert!(!late(Duration::from_millis(3), 64, 48000));
    }
    #[test]
    fn duplicate_names_are_distinct() {
        assert_ne!(
            Endpoint::Named("USB".into(), 0).label(),
            Endpoint::Named("USB".into(), 1).label()
        );
    }
    #[test]
    #[ignore = "Requires a physical Windows audio output. Opens only silent playback."]
    fn windows_output_smoke() {
        use std::time::Duration;
        let mut p = Project::demo();
        p.master = 0;
        for track in &mut p.tracks {
            track.insert.sends = [25, 30];
            track.insert.ratio = 3;
            track.insert.eq = [1, -1, 1];
        }
        let input = Input::default();
        let mut settings = Settings::default();
        for frames in [
            None,
            Some(64),
            Some(128),
            Some(256),
            Some(512),
            Some(1024),
            Some(2048),
        ] {
            settings.frames = frames;
            let device = Device::open(&p, &input, &settings).unwrap();
            assert!(device.io.stream.is_none());
            let transport = Transport {
                running: true,
                mode: Mode::Song,
                generation: 1,
                ..Default::default()
            };
            device.update(None, transport, None);
            std::thread::sleep(Duration::from_millis(1500));
            let (step, levels, error) = device.update(None, transport, None);
            assert!(step > 0 && levels[MAX_TRACKS] == 0. && error.is_none());
            let size = device.io.stats.frames.load(Relaxed);
            println!(
                "Requested {frames:?}, got {size} frames at {} Hz, estimated underruns {}, peak {:.1}%, over budget {}",
                device.rate,
                device.io.stats.underruns.load(Relaxed),
                device.io.stats.peak_load.load(Relaxed) as f32 * 0.1,
                device.io.stats.over_budget.load(Relaxed)
            );
            assert!(size > 0);
            assert!(device.io.stats.failure().is_none());
        }
    }
}
