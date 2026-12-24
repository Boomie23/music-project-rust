use super::*;

/// Independent per-insert state. Coefficients change on project sync only.
#[derive(Clone, Copy, Default)]
pub(super) struct Strip {
    split: [[f32; 2]; 2],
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

    pub fn eq(&mut self, channel: usize, x: f32) -> f32 {
        if !self.eq_on {
            self.split[channel] = [0.; 2];
            return x;
        }
        for (z, k) in self.split[channel].iter_mut().zip(self.pole) {
            *z += k * (x - *z);
        }
        let [lo, lp] = self.split[channel];
        lo * self.gain[0] + (lp - lo) * self.gain[1] + (x - lp) * self.gain[2]
    }

    // Read every detector from the same pre-compressor snapshot. Even
    // reciprocal sends are independent of track order and never feed back.
    pub fn compress(&mut self, i: usize, samples: &[[f32; 2]; MAX_TRACKS]) -> [f32; 2] {
        let dry = samples[i];
        if self.exponent == 0. || self.wet == 0. {
            return dry;
        }
        let [l, r] = samples[self.source.unwrap_or(i)];
        let peak = l.abs().max(r.abs());
        let k = if peak > self.envelope {
            self.attack
        } else {
            self.release
        };
        self.envelope += k * (peak - self.envelope);
        if self.envelope < 1e-20 {
            self.envelope = 0.;
        }
        if self.envelope <= self.threshold {
            return dry;
        }
        let gain = (self.envelope / self.threshold).powf(self.exponent);
        dry.map(|x| x * (1. + self.wet * (gain - 1.)))
    }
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
            *z += self.damping * (self.lines[i][self.heads[i]] - *z);
            if z.abs() < 1e-20 {
                *z = 0.;
            }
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
