//! Fixed-capacity single-producer/single-consumer queues. The callback
//! only copies complete packets and never waits on the processing worker.
use super::channel::MixBlock;
use super::*;
use std::sync::atomic::{AtomicBool, AtomicUsize};
const CAPACITY: usize = 64;
struct Slot {
    mix: Vec<[std::sync::atomic::AtomicU32; BLOCK]>,
    notes: [std::sync::atomic::AtomicU32; MAX_EVENTS],
    count: AtomicUsize,
    samples: [AtomicU64; BLOCK],
    epoch: AtomicU64,
    seq: AtomicU64,
}
struct Queue {
    read: AtomicUsize,
    write: AtomicUsize,
    slots: Vec<Slot>,
}
impl Queue {
    fn new(inserts: usize) -> Self {
        Self {
            read: 0.into(),
            write: 0.into(),
            slots: (0..CAPACITY)
                .map(|_| Slot {
                    mix: (0..inserts)
                        .map(|_| std::array::from_fn(|_| 0.into()))
                        .collect(),
                    notes: std::array::from_fn(|_| 0.into()),
                    count: 0.into(),
                    samples: std::array::from_fn(|_| 0.into()),
                    epoch: 0.into(),
                    seq: 0.into(),
                })
                .collect(),
        }
    }
    fn push(&self, epoch: u64, seq: u64, audio: &Audio) -> bool {
        self.push_notes(epoch, seq, audio, &[], None)
    }
    fn push_notes(
        &self,
        epoch: u64,
        seq: u64,
        audio: &Audio,
        notes: &[NoteEvent],
        mix: Option<&[MixBlock]>,
    ) -> bool {
        let w = self.write.load(Relaxed);
        if w.wrapping_sub(self.read.load(Acquire)) >= CAPACITY {
            return false;
        }
        let slot = &self.slots[w % CAPACITY];
        slot.epoch.store(epoch, Relaxed);
        slot.seq.store(seq, Relaxed);
        slot.count.store(notes.len(), Relaxed);
        if let Some(mix) = mix {
            for (v, w) in slot.mix.iter().flatten().zip(mix.iter().flatten()) {
                v.store(w.to_bits(), Relaxed);
            }
        }
        for (dst, n) in slot.notes.iter().zip(notes) {
            dst.store(u32::from_le_bytes(n.pack()), Relaxed);
        }
        for (pair, [a, b]) in slot.samples.iter().zip(audio) {
            pair.store(a.to_bits() as u64 | (b.to_bits() as u64) << 32, Relaxed);
        }
        self.write.store(w.wrapping_add(1), Release);
        true
    }
    fn pop(&self, expected: Option<(u64, u64)>, dst: &mut Audio) -> Option<(u64, u64)> {
        self.pop_notes(expected, dst, None)
    }
    fn pop_notes(
        &self,
        expected: Option<(u64, u64)>,
        dst: &mut Audio,
        mut events: Option<(&mut Vec<NoteEvent>, &mut [MixBlock])>,
    ) -> Option<(u64, u64)> {
        // Drop stale packets, but never consume a result from the future.
        for _ in 0..CAPACITY {
            let r = self.read.load(Relaxed);
            if r == self.write.load(Acquire) {
                return None;
            }
            let slot = &self.slots[r % CAPACITY];
            let key = (slot.epoch.load(Relaxed), slot.seq.load(Relaxed));
            if expected.is_some_and(|want| key > want) {
                return None;
            }
            let accept = expected.is_none_or(|want| key == want);
            if accept {
                if let Some((notes, mix)) = events.take() {
                    for (dst, v) in mix.iter_mut().flatten().zip(slot.mix.iter().flatten()) {
                        *dst = f32::from_bits(v.load(Relaxed));
                    }
                    notes.clear();
                    notes.extend(
                        slot.notes
                            .iter()
                            .take(slot.count.load(Relaxed))
                            .map(|n| NoteEvent::unpack(n.load(Relaxed).to_le_bytes())),
                    );
                }
                for (pair, sample) in slot.samples.iter().zip(&mut *dst) {
                    let bits = pair.load(Relaxed);
                    *sample = [
                        f32::from_bits(bits as u32),
                        f32::from_bits((bits >> 32) as u32),
                    ];
                }
            }
            self.read.store(r.wrapping_add(1), Release);
            if accept {
                return Some(key);
            }
        }
        None
    }
}
struct Pipes {
    input: Queue,
    output: Queue,
    epoch: AtomicU64,
    stopped: AtomicBool,
    failed: AtomicBool,
    late: AtomicUsize,
    completed: AtomicUsize,
}
pub struct Monitor {
    issues: Option<std::sync::mpsc::Receiver<HostIssue>>,
    shared: Arc<Pipes>,
    pub latency: usize,
}
impl Monitor {
    pub fn next_issue(&self) -> Option<HostIssue> {
        self.issues.as_ref()?.try_recv().ok()
    }
    pub fn failed(&self) -> bool {
        self.shared.failed.load(Acquire)
    }
    pub fn late(&self) -> usize {
        self.shared.late.load(Relaxed)
    }
    pub fn completed(&self) -> usize {
        self.shared.completed.load(Relaxed)
    }
}
impl Drop for Monitor {
    fn drop(&mut self) {
        self.shared.stopped.store(true, Release);
    }
}

pub struct Live {
    mix: Vec<MixBlock>,
    shared: Arc<Pipes>,
    input: Audio,
    output: Audio,
    valid: bool,
    epoch: u64,
    frame: usize,
    dry: Vec<[f32; 2]>,
    lead: usize,
}
impl Live {
    pub fn latency(&self) -> usize {
        self.dry.len()
    }
    pub fn new(mut session: Session, buffer: usize) -> (Self, Monitor) {
        Self::worker(
            buffer,
            session.info.latency as usize,
            0,
            move |audio, reset, _, _| session.process(audio, reset),
        )
    }
    pub fn channel(mut chain: ChannelChain, buffer: usize) -> (Self, Monitor) {
        let issues = chain.report_live_issues();
        let (bridge, mut monitor) = Self::worker(
            buffer,
            chain.latency(),
            chain.mix_count(),
            move |audio, reset, notes, mix| chain.process_mix(audio, reset, notes, mix),
        );
        monitor.issues = Some(issues);
        (bridge, monitor)
    }
    fn worker(
        buffer: usize,
        delay: usize,
        inserts: usize,
        mut run: impl FnMut(&Audio, bool, &[NoteEvent], &[MixBlock]) -> Result<Audio, String>
            + Send
            + 'static,
    ) -> (Self, Monitor) {
        let lead = (buffer.clamp(512, 2048) * 2 + 1024).next_multiple_of(BLOCK);
        let latency = lead + delay;
        let shared = Arc::new(Pipes {
            input: Queue::new(inserts),
            output: Queue::new(0),
            epoch: 0.into(),
            stopped: false.into(),
            failed: false.into(),
            late: 0.into(),
            completed: 0.into(),
        });
        let worker = shared.clone();
        std::thread::spawn(move || {
            let mut input = SILENCE;
            let mut mix = vec![[0.; BLOCK]; inserts];
            let mut notes = Vec::with_capacity(MAX_EVENTS);
            let mut next = (0, 0);
            while !worker.stopped.load(Acquire) {
                let Some((epoch, seq)) =
                    worker
                        .input
                        .pop_notes(None, &mut input, Some((&mut notes, &mut mix)))
                else {
                    std::thread::sleep(Duration::from_millis(1));
                    continue;
                };
                if epoch != worker.epoch.load(Acquire) {
                    continue;
                }
                match run(&input, next != (epoch, seq), &notes, &mix) {
                    Ok(out) => {
                        if worker.output.push(epoch, seq, &out) {
                            worker.completed.fetch_add(1, Relaxed);
                        }
                    }
                    Err(_) => {
                        worker.failed.store(true, Release);
                        break;
                    }
                }
                next = (epoch, seq + 1);
            }
        });
        (
            Self {
                shared: shared.clone(),
                mix: vec![[0.; BLOCK]; inserts],
                epoch: 0,
                input: SILENCE,
                output: SILENCE,
                valid: false,
                dry: vec![[0.; 2]; latency],
                lead,
                frame: 0,
            },
            Monitor {
                shared,
                latency,
                issues: None,
            },
        )
    }
    pub fn reset(&mut self) {
        self.frame = 0;
        self.epoch = self.epoch.wrapping_add(1);
        self.shared.epoch.store(self.epoch, Release);
        self.valid = false;
    }
    pub fn process(&mut self, sample: [f32; 2], wet: u8) -> [f32; 2] {
        self.process_notes(sample, wet, &[], |_| 1.)
            .map(|v| v.clamp(-1., 1.))
    }
    pub(crate) fn process_notes(
        &mut self,
        sample: [f32; 2],
        wet: u8,
        notes: &[NoteEvent],
        mix: impl Fn(usize) -> f32,
    ) -> [f32; 2] {
        let frame = self.frame;
        let offset = frame % BLOCK;
        let length = self.dry.len();
        let slot = &mut self.dry[frame % length];
        let dry = if frame >= length { *slot } else { [0.; 2] };
        *slot = sample;
        self.frame += 1;
        if self.shared.failed.load(Acquire) || self.shared.stopped.load(Acquire) {
            return dry;
        }
        if offset == 0 && frame >= self.lead {
            let key = (self.epoch, ((frame - self.lead) / BLOCK) as u64);
            self.valid = self
                .shared
                .output
                .pop(Some(key), &mut self.output)
                .is_some();
            if !self.valid {
                self.shared.late.fetch_add(1, Relaxed);
            }
        }
        self.input[offset] = sample;
        for (i, dst) in self.mix.iter_mut().enumerate() {
            dst[offset] = mix(i);
        }
        if offset + 1 == BLOCK {
            self.shared.input.push_notes(
                self.epoch,
                (frame / BLOCK) as u64,
                &self.input,
                notes,
                Some(&self.mix),
            );
        }
        if frame >= length && self.valid {
            if wet == 100 {
                self.output[offset]
            } else {
                blend(dry, self.output[offset], wet)
            }
        } else {
            dry
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn bounded_queues_reject_overflow_skip_stale_and_preserve_future_audio() {
        let q = Queue::new(0);
        for n in 0..CAPACITY {
            assert!(q.push(2, n as u64, &[[n as f32, -0.5]; BLOCK]));
        }
        assert!(!q.push(3, 0, &SILENCE));
        let mut data = SILENCE;
        assert!(q.pop(Some((1, 12)), &mut data).is_none());
        assert_eq!(q.pop(Some((2, 54)), &mut data), Some((2, 54)));
        assert_eq!(data[0], [54., -0.5]);
        assert!(q.push(3, 0, &SILENCE));
        assert_eq!(q.pop(Some((3, 0)), &mut data), Some((3, 0)));
        assert_eq!(data, SILENCE);
    }
}
