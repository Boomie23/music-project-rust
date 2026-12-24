//! Fixed-capacity single-producer/single-consumer queues. The callback
//! only copies complete packets and never waits on the processing worker.
use super::*;
use std::sync::atomic::{AtomicBool, AtomicUsize};
const CAPACITY: usize = 64;
struct Slot {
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
    fn new() -> Self {
        Self {
            read: 0.into(),
            write: 0.into(),
            slots: (0..CAPACITY)
                .map(|_| Slot {
                    samples: std::array::from_fn(|_| 0.into()),
                    epoch: 0.into(),
                    seq: 0.into(),
                })
                .collect(),
        }
    }
    fn push(&self, epoch: u64, seq: u64, audio: &Audio) -> bool {
        let w = self.write.load(Relaxed);
        if w.wrapping_sub(self.read.load(Acquire)) >= CAPACITY {
            return false;
        }
        let slot = &self.slots[w % CAPACITY];
        slot.epoch.store(epoch, Relaxed);
        slot.seq.store(seq, Relaxed);
        for (pair, [a, b]) in slot.samples.iter().zip(audio) {
            pair.store(a.to_bits() as u64 | (b.to_bits() as u64) << 32, Relaxed);
        }
        self.write.store(w.wrapping_add(1), Release);
        true
    }
    fn pop(&self, expected: Option<(u64, u64)>, dst: &mut Audio) -> Option<(u64, u64)> {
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
    shared: Arc<Pipes>,
    pub latency: usize,
}
impl Monitor {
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
    pub fn new(mut session: Session, buffer: usize) -> (Self, Monitor) {
        let lead = (buffer.clamp(512, 2048) * 2 + 1024).next_multiple_of(BLOCK);
        let latency = lead + session.info.latency as usize;
        let shared = Arc::new(Pipes {
            input: Queue::new(),
            output: Queue::new(),
            epoch: 0.into(),
            stopped: false.into(),
            failed: false.into(),
            late: 0.into(),
            completed: 0.into(),
        });
        let worker = shared.clone();
        std::thread::spawn(move || {
            let mut input = SILENCE;
            let mut next = (0, 0);
            while !worker.stopped.load(Acquire) {
                let Some((epoch, seq)) = worker.input.pop(None, &mut input) else {
                    std::thread::sleep(Duration::from_millis(1));
                    continue;
                };
                if epoch != worker.epoch.load(Acquire) {
                    continue;
                }
                match session.process(&input, next != (epoch, seq)) {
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
                epoch: 0,
                input: SILENCE,
                output: SILENCE,
                valid: false,
                dry: vec![[0.; 2]; latency],
                lead,
                frame: 0,
            },
            Monitor { shared, latency },
        )
    }
    pub fn reset(&mut self) {
        self.frame = 0;
        self.epoch = self.epoch.wrapping_add(1);
        self.shared.epoch.store(self.epoch, Release);
        self.valid = false;
    }
    pub fn process(&mut self, sample: [f32; 2], wet: u8) -> [f32; 2] {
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
        if offset + 1 == BLOCK {
            self.shared
                .input
                .push(self.epoch, (frame / BLOCK) as u64, &self.input);
        }
        if frame >= length && self.valid {
            blend(dry, self.output[offset], wet)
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
        let q = Queue::new();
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
