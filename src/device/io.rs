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

// F10 requests the callback size. CPAL 0.15.3's ALSA backend sets the
// *total* hardware buffer and asks for a period of one quarter that size.
// Check the total against the driver's bounds, but report callback units.
fn output_buffer(frames: u32, limits: &cpal::SupportedBufferSize) -> Result<u32, String> {
    let periods = if cfg!(target_os = "linux") { 4 } else { 1 };
    let size = frames
        .checked_mul(periods)
        .ok_or("Buffer too large. Try Auto.")?;
    if let cpal::SupportedBufferSize::Range { min, max } = *limits {
        if !(min..=max).contains(&size) {
            let first = min.div_ceil(periods);
            let last = max / periods;
            if first > last {
                return Err("Unsupported output buffer. Try Auto.".into());
            }
            return Err(format!("Output supports {first}–{last} frames. Try Auto."));
        }
    }
    Ok(size)
}

impl Settings {
    pub(super) fn output_config(
        &self,
    ) -> Result<(cpal::Device, cpal::StreamConfig, cpal::SampleFormat), String> {
        let output = self.output.resolve(false)?;
        let default = output.default_output_config().map_err(err)?;
        let mut config = default.config();
        if let Some(size) = self.frames {
            config.buffer_size =
                cpal::BufferSize::Fixed(output_buffer(size, default.buffer_size())?);
        }
        Ok((output, config, default.sample_format()))
    }
}

#[derive(Default)]
pub struct Stats {
    pub frames: AtomicUsize,
    #[cfg(windows)]
    pub callbacks: AtomicUsize,
    #[cfg(windows)]
    pub peak_work_us: AtomicU32,
    // Keep the longest start-to-start interval and the preceding render
    // together, even if the UI reads while a new peak arrives.
    #[cfg(windows)]
    longest_pair: std::sync::atomic::AtomicU64,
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
    #[cfg(windows)]
    fn micros(elapsed: std::time::Duration) -> u32 {
        elapsed.as_micros().min(u128::from(u32::MAX)) as u32
    }

    #[cfg(windows)]
    pub fn longest_interval(&self) -> (u32, u32) {
        let pair = self.longest_pair.load(Relaxed);
        ((pair >> 32) as u32, pair as u32)
    }

    pub fn interval(
        &self,
        elapsed: std::time::Duration,
        frames: usize,
        rate: u32,
        _prior_work: std::time::Duration,
    ) {
        #[cfg(windows)]
        {
            // A reset between two callbacks discards the straddling interval.
            if self.callbacks.load(Relaxed) == 0 || frames == 0 {
                return;
            }
            let pair =
                (u64::from(Self::micros(elapsed)) << 32) | u64::from(Self::micros(_prior_work));
            self.longest_pair.fetch_max(pair, Relaxed);
        }
        if late(elapsed, frames, rate) {
            self.underruns.fetch_add(1, Relaxed);
        }
    }

    // Per mille of the available block time. Includes all callback work
    // plus any time the OS descheduled us inside this block.
    pub fn report(&self, elapsed: std::time::Duration, frames: usize, rate: u32) {
        if frames == 0 {
            return;
        }
        let fraction = elapsed.as_secs_f64() * rate as f64 / frames as f64;
        let load = (fraction * 1000.).round() as usize;
        #[cfg(windows)]
        {
            self.peak_work_us.fetch_max(Self::micros(elapsed), Relaxed);
            self.callbacks.fetch_add(1, Relaxed);
        }
        self.load.store(load, Relaxed);
        self.peak_load.fetch_max(load, Relaxed);
        if fraction > 1. {
            self.over_budget.fetch_add(1, Relaxed);
        }
    }
    pub fn reset(&self) {
        #[cfg(windows)]
        {
            self.callbacks.store(0, Relaxed);
            self.peak_work_us.store(0, Relaxed);
            self.longest_pair.store(0, Relaxed);
        }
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
        #[cfg(windows)]
        assert_eq!(stats.callbacks.load(Relaxed), 2);
        stats.reset();
        #[cfg(windows)]
        assert_eq!(stats.callbacks.load(Relaxed), 0);
        assert_eq!(stats.peak_load.load(Relaxed), 0);
        assert_eq!(stats.over_budget.load(Relaxed), 0);
    }
    #[test]
    #[cfg(windows)]
    fn longest_interval_retains_its_own_work_and_ignores_the_gap_before_reset() {
        use std::time::Duration;
        let ms = Duration::from_millis;
        let stats = Stats::default();
        stats.report(ms(3), 480, 48000);
        stats.interval(ms(21), 480, 48000, ms(3));
        stats.report(ms(11), 480, 48000);
        stats.interval(ms(12), 480, 48000, ms(11));
        assert_eq!(stats.longest_interval(), (21000, 3000));
        assert_eq!(stats.peak_work_us.load(Relaxed), 11000);
        assert_eq!(stats.underruns.load(Relaxed), 1);
        assert_eq!(stats.over_budget.load(Relaxed), 1);
        stats.reset();
        stats.interval(ms(90), 480, 48000, ms(11));
        assert_eq!(stats.longest_interval(), (0, 0));
        assert_eq!(stats.peak_work_us.load(Relaxed), 0);
        stats.report(ms(2), 480, 48000);
        stats.interval(ms(10), 480, 48000, ms(2));
        assert_eq!(stats.longest_interval(), (10000, 2000));
        assert_eq!(stats.underruns.load(Relaxed), 0);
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
    fn requested_callback_respects_hardware_limits() {
        let limits = cpal::SupportedBufferSize::Range {
            min: 129,
            max: 1024,
        };
        #[cfg(target_os = "linux")]
        {
            assert!(output_buffer(32, &limits).is_err());
            assert_eq!(output_buffer(64, &limits).unwrap(), 256);
            assert_eq!(output_buffer(256, &limits).unwrap(), 1024);
            assert!(output_buffer(257, &limits).is_err());
            assert!(output_buffer(u32::MAX, &cpal::SupportedBufferSize::Unknown).is_err());
        }
        #[cfg(not(target_os = "linux"))]
        {
            assert!(output_buffer(128, &limits).is_err());
            assert_eq!(output_buffer(256, &limits).unwrap(), 256);
            assert_eq!(output_buffer(1024, &limits).unwrap(), 1024);
            assert!(output_buffer(1025, &limits).is_err());
        }
    }

    #[cfg(windows)]
    #[test]
    #[ignore = "Requires a physical Windows audio output. Opens only silent playback."]
    fn windows_output_smoke() {
        check_output();
    }

    #[cfg(target_os = "linux")]
    #[test]
    #[ignore = "Requires working ALSA output. Opens only silent playback."]
    fn linux_output_smoke() {
        check_output();
    }

    #[cfg(any(windows, target_os = "linux"))]
    fn check_output() {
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
        let mut failures = Vec::new();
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
            let device = match Device::open(&p, &input, &settings) {
                Ok(device) => device,
                Err(error) => {
                    failures.push(format!("Could not open {frames:?}: {error}"));
                    continue;
                }
            };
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
            let size = device.io.stats.frames.load(Relaxed);
            println!(
                "Requested {frames:?}, got {size} frames at {} Hz, estimated underruns {}, peak {:.1}%, over budget {}",
                device.rate,
                device.io.stats.underruns.load(Relaxed),
                device.io.stats.peak_load.load(Relaxed) as f32 * 0.1,
                device.io.stats.over_budget.load(Relaxed)
            );
            if step == 0
                || levels[MAX_TRACKS] != 0.
                || error.is_some()
                || size == 0
                || device.io.stats.failure().is_some()
            {
                failures.push(format!("Requested {frames:?}, got {size}, step {step}, master {}, device error {error:?}", levels[MAX_TRACKS]));
            }
        }
        assert!(failures.is_empty(), "{failures:?}");
    }
}
