use super::*;

/// Independent per-insert state. Coefficients change on project sync only.
#[derive(Clone, Copy, Default)]
pub(super) struct Strip {
    pub chain: Chain,
    split: [[f32; 2]; 2],
    bus_split: [[f32; 2]; 2],
    pole: [f32; 2],
    gain: [f32; 3],
    eq_on: bool,
    threshold: f32,
    exponent: f32,
    attack: f32,
    release: f32,
    wet: f32,
    envelope: f32,
    source: Option<usize>,
    pub sends: [f32; 2],
}

impl Strip {
    pub fn clear_bus(&mut self) {
        self.bus_split = [[0.; 2]; 2];
    }
    pub fn configure(&mut self, fx: Insert, rate: u32) {
        let sr = rate as f32;
        self.pole = [200., 3400.].map(|hz| 1. - (-TAU * hz / sr).exp());
        self.gain = fx.eq.map(|db| 10f32.powf(db as f32 / 20.));
        self.eq_on = fx.eq != [0; 3];
        self.threshold = 10f32.powf(fx.threshold as f32 / 20.);
        self.exponent = 1. / fx.ratio as f32 - 1.;
        self.attack = 1. - (-1000. / (sr * fx.attack as f32)).exp();
        self.release = 1. - (-1000. / (sr * fx.release as f32)).exp();
        self.wet = fx.wet as f32 * 0.01;
        if self.source != fx.sidechain || fx.ratio == 1 {
            self.envelope = 0.;
        }
        self.source = fx.sidechain;
        self.sends = fx.sends.map(|v| v as f32 * 0.01);
    }

    pub fn eq(&mut self, channel: usize, x: f32, group: bool) -> f32 {
        let state = if group {
            &mut self.bus_split[channel]
        } else {
            &mut self.split[channel]
        };
        if !self.eq_on {
            *state = [0.; 2];
            return x;
        }
        for (z, k) in state.iter_mut().zip(self.pole) {
            *z = settle(*z + k * (x - *z));
        }
        let [lo, lp] = *state;
        lo * self.gain[0] + (lp - lo) * self.gain[1] + (x - lp) * self.gain[2]
    }

    // Read every detector from the same pre-compressor snapshot. Even
    // reciprocal sends are independent of track order and never feed back.
    pub fn compress(&mut self, dry: [f32; 2], samples: &[[f32; 2]; MAX_TRACKS]) -> [f32; 2] {
        if self.exponent == 0. || self.wet == 0. {
            return dry;
        }
        let [l, r] = self.source.map_or(dry, |i| samples[i]);
        let peak = l.abs().max(r.abs());
        let k = if peak > self.envelope {
            self.attack
        } else {
            self.release
        };
        self.envelope = settle(self.envelope + k * (peak - self.envelope));
        if self.envelope <= self.threshold {
            return dry;
        }
        let gain = (self.envelope / self.threshold).powf(self.exponent);
        dry.map(|x| x * (1. + self.wet * (gain - 1.)))
    }
}

#[test]
fn quiet_tail_eq_state_returns_to_zero_on_inputs_and_buses() {
    let mut strip = Strip::default();
    strip.configure(
        Insert {
            eq: [3, -2, 1],
            ..Insert::default()
        },
        RATE,
    );
    for group in [false, true] {
        for ch in 0..2 {
            let x = if ch == 0 { 0.8 } else { -0.5 };
            assert_ne!(strip.eq(ch, x, group), 0.);
            assert_ne!(strip.eq(ch, 0., group), 0.);
            for _ in 0..5000 {
                strip.eq(ch, 0., group);
            }
        }
    }
    assert_eq!(strip.split, [[0.; 2]; 2]);
    assert_eq!(strip.bus_split, [[0.; 2]; 2]);
}

/// Four unequal, damped feedback paths. Reflection about the mean preserves
/// energy before the feedback coefficient attenuates each pass.
pub(super) struct Return {
    lines: [Vec<f32>; 4],
    heads: [usize; 4],
    lp: [f32; 4],
    feedback: f32,
    damping: f32,
    enabled: bool,
}
impl Return {
    pub fn new(rate: u32, hall: bool) -> Self {
        let times = if hall {
            [37.1, 43.7, 53.3, 61.1]
        } else {
            [13.7, 17.1, 21.3, 29.3]
        };
        Self {
            lines: times.map(|ms| vec![0.; (rate as f32 * ms * 0.001).round().max(1.) as usize]),
            heads: [0; 4],
            lp: [0.; 4],
            feedback: if hall { 0.84 } else { 0.68 },
            damping: 1. - (-TAU * if hall { 4200. } else { 6300. } / rate as f32).exp(),
            enabled: false,
        }
    }
    pub fn enable(&mut self, enabled: bool) {
        if self.enabled && !enabled {
            self.clear();
        }
        self.enabled = enabled;
    }
    pub fn clear(&mut self) {
        for line in &mut self.lines {
            line.fill(0.);
        }
        self.lp = [0.; 4];
        self.heads = [0; 4];
    }
    pub fn process(&mut self, [l, r]: [f32; 2]) -> [f32; 2] {
        if !self.enabled {
            return [0.; 2];
        }
        for (i, z) in self.lp.iter_mut().enumerate() {
            *z = settle(*z + self.damping * (self.lines[i][self.heads[i]] - *z));
        }
        let twice_mean = self.lp.iter().sum::<f32>() * 0.5;
        for (i, input) in [
            l,
            r,
            (l + r) * std::f32::consts::FRAC_1_SQRT_2,
            (l - r) * std::f32::consts::FRAC_1_SQRT_2,
        ]
        .into_iter()
        .enumerate()
        {
            self.lines[i][self.heads[i]] = input + (twice_mean - self.lp[i]) * self.feedback;
            self.heads[i] += 1;
            if self.heads[i] == self.lines[i].len() {
                self.heads[i] = 0;
            }
        }
        [
            (self.lp[0] + self.lp[2]) * 0.27,
            (self.lp[1] - self.lp[3]) * 0.27,
        ]
    }
}

/// The fixed-size processing state is separate from editable slots and their
/// automation vectors. Recompute coefficients only on a project update.
#[derive(Clone, Copy, Default)]
pub(super) struct Chain {
    slots: [Stage; MAX_EFFECTS],
    count: usize,
}
#[derive(Clone, Copy, Default)]
struct Stage {
    kind: Option<Processor>,
    coefficient: f32,
    mix: f32,
    slope: f32,
    memory: [f32; 2],
    phase: f32,
}
impl Chain {
    pub fn configure(&mut self, slots: &[EffectSlot], rate: u32) {
        self.count = slots.len().min(MAX_EFFECTS);
        self.slots[self.count..].fill(Stage::default());
        for (stage, slot) in self.slots.iter_mut().zip(slots) {
            let kind = (!slot.bypass).then_some(slot.kind);
            if stage.kind != kind {
                *stage = Stage {
                    kind,
                    ..Default::default()
                };
            }
            stage.mix = slot.mix as f32 * 0.01;
            stage.slope = 0.;
            let amount = slot.amount as f32;
            stage.coefficient = match slot.kind {
                Processor::Drive => 10f32.powf(amount / 20.),
                Processor::HighPass | Processor::LowPass => {
                    1. - (-TAU * (amount / rate as f32).min(0.49)).exp()
                }
                Processor::Width => amount * 0.01,
                Processor::Crusher => 2f32.powi(slot.amount as i32 - 1),
                Processor::Tremolo => amount * 0.1 / rate as f32,
            };
        }
    }

    pub fn automate(&mut self, slots: &[EffectSlot], step: usize, duration: f32, elapsed: f32) {
        for (stage, slot) in self.slots.iter_mut().zip(slots) {
            if slot.mix_lane.0.is_empty() {
                continue;
            }
            let amount = |at| slot.mix_lane.at(at, slot.mix as i16) * 0.01;
            let start = amount(step);
            stage.slope = (amount(step + 1) - start) / duration;
            stage.mix = start + elapsed * stage.slope;
        }
    }

    pub fn process(&mut self, mut dry: [f32; 2], advance: bool) -> [f32; 2] {
        for stage in &mut self.slots[..self.count] {
            let Some(kind) = stage.kind else { continue };
            let k = stage.coefficient;
            let wet = match kind {
                Processor::Drive => dry.map(|v| (v * k).tanh()),
                Processor::HighPass | Processor::LowPass => {
                    for (state, x) in stage.memory.iter_mut().zip(dry) {
                        *state = settle(*state + k * (x - *state));
                    }
                    if kind == Processor::HighPass {
                        [dry[0] - stage.memory[0], dry[1] - stage.memory[1]]
                    } else {
                        stage.memory
                    }
                }
                Processor::Width => {
                    let mid = (dry[0] + dry[1]) * 0.5;
                    let side = (dry[0] - dry[1]) * 0.5 * k;
                    [mid + side, mid - side]
                }
                Processor::Crusher => dry.map(|x| (x * k).round() / k),
                Processor::Tremolo => {
                    let gain = 0.5 + 0.5 * (stage.phase * TAU).cos();
                    stage.phase = (stage.phase + k).fract();
                    dry.map(|v| v * gain)
                }
            };
            let mix = stage.mix.clamp(0., 1.);
            if advance {
                stage.mix += stage.slope;
            }
            for ch in 0..2 {
                dry[ch] += (wet[ch] - dry[ch]) * mix;
            }
        }
        dry
    }
}
