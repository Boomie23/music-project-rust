use super::*;
use std::sync::atomic::{AtomicI16, AtomicU64, AtomicUsize, Ordering::*};

/// All boundaries are absolute output frames. A positive offset discards
/// incoming latency and continues collecting the tail after playback ends.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct CapturePlan {
    count: [usize; 4],
    pub buffered: usize,
    pub lead: usize,
    pub length: usize,
    pub offset: usize,
}
impl CapturePlan {
    pub fn new(
        p: &Project,
        pattern: usize,
        rate: u32,
        count_in: bool,
        offset_ms: u32,
    ) -> Result<Self, String> {
        p.can_record(pattern)?;
        if !(8000..=192000).contains(&rate) || offset_ms > 500 {
            return Err("Use an 8–192 kHz output and 0–500 ms of recording compensation.".into());
        }
        let length = boundary(p.patterns[pattern].steps() as usize, rate, p) as usize;
        if length > rate as usize * 30 {
            return Err(
                "This pattern exceeds the 30-second sample limit. Use a shorter pattern.".into(),
            );
        }
        Ok(Self {
            buffered: 0,
            count: std::array::from_fn(|i| boundary(i * 4, rate, p) as usize),
            lead: if count_in {
                boundary(STEPS as usize, rate, p) as usize
            } else {
                0
            },
            length,
            offset: (rate as usize * offset_ms as usize + 500) / 1000,
        })
    }
    /// Begin scheduling the pattern early enough to hear its first sample
    /// at the end of the audible count-in. Manual I/O correction is separate.
    pub fn with_channel_latency(mut self, frames: usize) -> Self {
        let latency = frames.min(crate::host::channel::MAX_CHAIN_LATENCY + 5120);
        self.lead = self.lead - self.buffered + latency;
        self.buffered = latency;
        self
    }
    pub fn captured(self, elapsed: usize) -> usize {
        elapsed
            .saturating_sub(self.lead + self.offset)
            .min(self.length)
    }
    pub fn beat(self, elapsed: usize) -> Option<usize> {
        let position = elapsed.checked_sub(self.buffered)?;
        (elapsed < self.lead).then(|| self.count.partition_point(|&frame| frame <= position))
    }
}

/// Allocated before the stream opens. The callback writes each sample once
/// per pass and publishes complete blocks. The editor only reads that prefix.
pub struct Tape {
    data: Box<[AtomicI16]>,
    generation: AtomicU64,
    elapsed: AtomicUsize,
}
impl Tape {
    pub fn new(rate: u32) -> Self {
        Self {
            data: (0..rate.min(192000) as usize * 30)
                .map(|_| AtomicI16::new(0))
                .collect(),
            generation: AtomicU64::new(0),
            elapsed: AtomicUsize::new(0),
        }
    }
    pub fn start(&self, generation: u64) {
        self.elapsed.store(0, Relaxed);
        self.generation.store(generation, Release);
    }
    pub fn publish(&self, elapsed: usize) {
        self.elapsed.store(elapsed, Release);
    }
    pub fn progress(&self, generation: u64) -> usize {
        if self.generation.load(Acquire) != generation {
            return 0;
        }
        self.elapsed.load(Acquire)
    }
    pub fn read(&self, n: usize) -> Vec<i16> {
        self.data.iter().take(n).map(|x| x.load(Relaxed)).collect()
    }
}

impl Engine {
    pub fn capture_frame(
        &mut self,
        p: &Project,
        mode: Mode,
        plan: CapturePlan,
        time: usize,
        input: f32,
        tape: &Tape,
    ) -> [f32; 2] {
        if time < plan.lead {
            if let Some(position) = time.checked_sub(plan.buffered) {
                if let Ok(beat) = plan.count.binary_search(&position) {
                    self.click_samples = self.rate / 25;
                    self.accent = beat == 0;
                }
            }
            return self.frame(p, mode, time >= plan.lead - plan.buffered);
        }
        let position = time - plan.lead;
        if position >= plan.offset && position - plan.offset < plan.length {
            let pcm = (input.clamp(-1., 1.) * 32767.).round() as i16;
            tape.data[position - plan.offset].store(pcm, Relaxed);
        }
        if position < plan.length {
            self.frame(p, mode, true)
        } else {
            [0.; 2]
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct TakeEdits {
    pub start: usize,
    pub end: usize,
    pub fade_in: usize,
    pub fade_out: usize,
    pub align_start: bool,
}
impl TakeEdits {
    pub fn full(length: usize) -> Self {
        Self {
            start: 0,
            end: length,
            fade_in: 0,
            fade_out: 0,
            align_start: false,
        }
    }
    pub fn render(self, source: &Sample) -> Result<Sample, String> {
        source.validate()?;
        if self.start >= self.end || self.end > source.pcm.len() {
            return Err("Select a nonempty range inside the take.".into());
        }
        let render = |data: &[i16]| {
            if data.is_empty() {
                return vec![];
            }
            let mut pcm = vec![0; if self.align_start { 0 } else { self.start }];
            let range = &data[self.start..self.end];
            pcm.reserve(range.len());
            let ramp = |i: usize, n: usize| {
                if n == 0 {
                    1.
                } else {
                    (i as f32 / n.min(range.len()) as f32).min(1.)
                }
            };
            for (i, &sample) in range.iter().enumerate() {
                let gain = ramp(i, self.fade_in) * ramp(range.len() - 1 - i, self.fade_out);
                pcm.push((sample as f32 * gain).round() as i16);
            }
            pcm
        };
        Ok(Sample {
            rate: source.rate,
            pcm: render(&source.pcm),
            right: render(&source.right),
        })
    }
}
