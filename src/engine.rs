//! Both the audio device and offline renderer call Engine::frame.
//! A bar starts on round(bar * exact_frames_per_bar), avoiding cumulative rounding drift.
use crate::model::*;
use std::f32::consts::TAU;
use std::path::Path;

mod channels;
mod clips;
pub use channels::LiveChannels;
use channels::{Events, Inputs, Offline};
mod fx;
pub use clips::{clip_steps, cut_audio};
#[cfg(windows)]
pub use clips::{transform_clip, ClipTransform};
mod recording;
pub use recording::{CapturePlan, TakeEdits, Tape};
mod stems;
mod stretch;
use crate::host::{Session, BLOCK};
pub use stems::{export_stems, export_stems_with_channels, export_stems_with_effect};
pub use stretch::stretch;
mod song;
pub use song::song_boundary;
pub fn timeline_grid(p: &Project) -> [u64; SONG_STEPS + 1] {
    let mut grid = [0; SONG_STEPS + 1];
    song::fill_times(&mut grid, p, RATE);
    grid
}
use song::Performance;

pub const RATE: u32 = AUDIO_CLOCK;

// Recurring filter and delay values can get stuck at a subnormal value
// after the input goes silent. Match the return and insert noise floor
// locally, without changing floating-point settings for hosted plug-ins.
#[inline]
fn settle(value: f32) -> f32 {
    if value.abs() < 1e-20 {
        0.
    } else {
        value
    }
}

/// One full-length, dry stereo audition. Decoding and waveform analysis have
/// already finished on a worker. The UI retires the sample after playback.
#[cfg(windows)]
pub struct SamplePreview {
    sample: std::sync::Arc<Sample>,
    position: u64,
    rate: u32,
    length: u64,
}

#[cfg(windows)]
impl SamplePreview {
    pub fn new(sample: std::sync::Arc<Sample>, rate: u32) -> Result<Self, &'static str> {
        sample.validate()?;
        if rate == 0 {
            return Err("Missing output sample rate.");
        }
        let length = (sample.pcm.len() as u64 * u64::from(rate)).div_ceil(u64::from(sample.rate));
        Ok(Self {
            sample,
            rate,
            length,
            position: 0,
        })
    }

    pub fn finished(&self) -> bool {
        self.position >= self.length
    }

    pub fn mix(&mut self, frame: &mut [f32; 2]) {
        if self.finished() {
            return;
        }
        let sample = &self.sample;
        let position = (self.position * u64::from(sample.rate)) as f64 / f64::from(self.rate);
        let i = position as usize;
        let t = position.fract() as f32;
        // Quiet auditions can play alongside an already running arrangement.
        // A short fade at the end avoids a discontinuity on trimmed loops.
        let fade = (self.length - self.position) as f32 / (self.rate / 500).max(1) as f32;
        let gain = 0.25 * fade.min(1.) / 32768.;
        let read = |pcm: &[i16]| {
            let a = pcm[i] as f32;
            let b = pcm.get(i + 1).copied().unwrap_or_default() as f32;
            (a + (b - a) * t) * gain
        };
        let left = read(&sample.pcm);
        let right = if sample.right.is_empty() {
            left
        } else {
            read(&sample.right)
        };
        frame[0] = (frame[0] + left).clamp(-1., 1.);
        frame[1] = (frame[1] + right).clamp(-1., 1.);
        self.position += 1;
    }
}

/// Linear conversion of a continuous mono input to the output sample clock.
/// Integer phase preserves the fractional position between callback blocks.
pub struct InputRate {
    source: u32,
    target: u32,
    phase: u32,
    last: Option<f32>,
}
impl InputRate {
    pub fn new(source: u32, target: u32) -> Self {
        assert!(source > 0 && target > 0);
        Self {
            source,
            target,
            phase: 0,
            last: None,
        }
    }
    pub fn push(&mut self, value: f32, mut emit: impl FnMut(f32)) {
        let Some(last) = self.last.replace(value) else {
            emit(value);
            self.phase = self.source;
            return;
        };
        while self.phase <= self.target {
            emit(last + (value - last) * (self.phase as f32 / self.target as f32));
            self.phase += self.source;
        }
        self.phase -= self.target;
    }
}
const POLYPHONY: usize = 80;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Pattern(usize),
    Song,
}
impl Mode {
    pub fn bars(self, p: &Project) -> usize {
        match self {
            Self::Pattern(i) => p.patterns.get(i).map_or(0, |part| part.bars as usize),
            Self::Song => p.bars(),
        }
    }
}
pub fn boundary(step: usize, rate: u32, p: &Project) -> u64 {
    let swing = if step % 2 == 1 {
        p.swing as f64 * 0.0045
    } else {
        0.0
    };
    ((step as f64 + swing) * 15.0 * rate as f64 / p.tempo as f64).round() as u64
}
/// Nearest grid line on the unwrapped playback clock, including swung offbeats.
pub fn nearest_step(frame: u64, rate: u32, p: &Project, snap: u8) -> usize {
    let grid = usize::from(snap.max(1));
    let left = (frame as f64 * p.tempo as f64 / (15. * rate as f64 * grid as f64)) as usize * grid;
    let right = left + grid;
    if frame.abs_diff(boundary(left, rate, p)) < frame.abs_diff(boundary(right, rate, p)) {
        left
    } else {
        right
    }
}
#[derive(Clone, Copy, Default)]
struct Voice {
    external: Option<(u8, u8)>,
    zone: Option<usize>,
    region: Sampler,
    envelope: Envelope,
    slide: i8,
    slide_frames: u32,
    link: Option<(usize, u32, u8, usize)>,
    bend_offset: f64,
    live: Option<(u8, u8)>,
    track: usize,
    age: u32,
    length: u32,
    cut: u32,
    pitch: f32,
    gain: f32,
    gate: u32,
    seed: u32,
    prev: f32,
}
fn sample_index(region: &Sampler, frames: usize, i: usize) -> Option<usize> {
    let start = region.start as usize;
    let len = region.stop(frames).min(frames).saturating_sub(start);
    if len == 0 {
        return None;
    }
    let offset = match region.mode {
        Playback::Loop => i % len,
        Playback::PingPong if len == 1 => 0,
        Playback::PingPong => {
            let period = 2 * (len - 1);
            let k = i % period;
            k.min(period - k)
        }
        _ if i >= len => return None,
        _ => i,
    };
    Some(
        start
            + if region.reverse {
                len - 1 - offset
            } else {
                offset
            },
    )
}
impl Voice {
    fn trigger(note: Note, t: &Track, rate: u32, gate: u32, zone: Option<usize>) -> Self {
        let tune = t.tune as f32 + note.key as f32;
        let mut region = *t.region(zone);
        let root = if t.sound == Sound::Sample {
            region.root
        } else {
            t.root()
        };
        let mut transpose = tune - root as f32;
        if region.slices > 1 {
            let i = note.key.wrapping_sub(region.root);
            if i >= region.slices {
                return Self::default();
            }
            let frames = t.source(zone).map_or(0, |s| s.pcm.len());
            let start = region.slice_boundary(frames, i);
            region.end = Some(region.slice_boundary(frames, i + 1) as u32);
            region.start = start as u32;
            transpose = t.tune as f32;
        }
        let pitch = 2f32.powf(transpose / 12.);
        let decay = 0.15 + 0.017 * t.decay as f32;
        let seconds = match t.sound {
            Sound::Kick => 0.62,
            Sound::Snare | Sound::Clap => 0.37,
            Sound::Hat => 0.13,
            Sound::OpenHat => 0.72,
            Sound::Rim => 0.21,
            Sound::Kick808 => 1.15,
            Sound::Snare808 => 0.31,
            Sound::Clap808 => 0.46,
            Sound::Hat808 => 0.095,
            Sound::Open808 => 0.86,
            Sound::Cowbell808 => 0.54,
            Sound::Sub808 => 0.32,
            Sound::Punch808 => 0.14,
            Sound::Dirt808 => 0.23,
            Sound::FingerBass => 0.14,
            Sound::TinePiano => 0.37,
            Sound::MutedGuitar => 0.078,
            Sound::PulseLead => 0.11,
            Sound::BrightPiano => 0.24,
            Sound::Harp => 0.58,
            Sound::Vibraphone => 0.42,
            Sound::Clarinet => 0.09,
            Sound::SoftBrass => 0.18,
            Sound::ReeseBass => 0.105,
            Sound::Sample => t.source(zone).map_or(0., |s| {
                (region.stop(s.pcm.len()) - region.start as usize) as f32 / s.rate as f32 / pitch
            }),
            _ => 0.19,
        };
        let life = (rate as f32
            * seconds
            * decay.min(if t.sound == Sound::Sample { 1. } else { 2. })) as u32;
        let length = if t.envelope.enabled {
            let end = gate.saturating_add((rate as u64 * t.envelope.release as u64 / 1000) as u32);
            if t.sound.melodic() || region.mode.repeats() {
                end
            } else {
                life.min(end)
            }
        } else if t.sound.melodic() {
            life + gate
        } else if region.mode.repeats() {
            gate.saturating_add(rate * 3 / 1000)
        } else if region.mode == Playback::Gate {
            life.min(gate.saturating_add(rate * 3 / 1000))
        } else {
            life
        };
        Self {
            external: None,
            zone,
            region,
            envelope: t.envelope,
            slide: note.slide,
            slide_frames: gate.max(1),
            link: None,
            bend_offset: 0.,
            live: None,
            track: note.track,
            age: 0,
            cut: u32::MAX,
            length,
            gate,
            pitch: if t.sound.melodic() {
                440. * 2f32.powf((tune - 69.) / 12.)
            } else {
                pitch
            },
            gain: note.velocity as f32 / 127.,
            seed: 13971 + note.step as u32 * 88871,
            prev: 0.,
        }
    }
    fn tick(&mut self, track: &Track, rate: f32, controls: Performance) -> [f32; 2] {
        if self.age >= self.length.min(self.cut) {
            return [0.; 2];
        }
        let s = track.sound;
        let time = self.age as f32 / rate;
        if (s.melodic() || self.region.mode.repeats())
            && self.live.is_none()
            && self.age == self.gate
            && controls.pedal
        {
            self.gate += 1;
            self.length += 1;
        }
        let mut frequency = self.pitch;
        let x = if s.melodic() || self.slide != 0 {
            let phase = (self.age as f64 + self.bend_offset) as f32 / rate * self.pitch;
            let mut bend = if s.melodic() { controls.bend } else { 1. };
            if self.slide != 0 {
                let progress = self.age.min(self.slide_frames) as f32 / self.slide_frames as f32;
                bend *= 2f32.powf(progress * self.slide as f32 / 12.);
            }
            self.bend_offset += (bend - 1.) as f64;
            frequency *= bend;
            phase
        } else {
            time * self.pitch
        };
        let env = (self.age as f32 / self.length as f32).min(1.);
        self.age += 1;
        let mut right = None;
        let result = if s.melodic() {
            let a = TAU * x;
            // Taper partials before Nyquist as pitch bends cross the limit.
            let partial = |ratio: f32| {
                let margin = (0.49 * rate - frequency * ratio) / (0.05 * rate);
                if margin <= 0. {
                    0.
                } else {
                    (a * ratio).sin() * margin.min(1.)
                }
            };
            let y = match s {
                // A short pitch drop settles onto the same pitch and slide
                // clock as the other melodic voices. Keep the low end dry.
                Sound::Sub808 => {
                    let phase = a + 0.42 * (1. - (-68. * time).exp());
                    (0.91 * phase.sin() + 0.075 * partial(2.)) * (-0.38 * time).exp()
                }
                Sound::Punch808 => {
                    let phase = a + 4.8 * (1. - (-98. * time).exp());
                    let impact = 0.22 * partial(5.) * (-52. * time).exp();
                    (1.75 * phase.sin() + impact).tanh() * (-1.35 * time).exp()
                }
                Sound::Dirt808 => {
                    let drive = 2.8 + 1.6 * (-12. * time).exp();
                    let tone = partial(1.) + 0.24 * partial(3.) - 0.12 * partial(5.);
                    (0.72 * (drive * tone).tanh() + 0.25 * partial(1.)) * (-0.57 * time).exp()
                }
                Sound::Bass => {
                    let b = a + 0.75 * (1. - (-100. * time).exp());
                    (1.47 * b.sin() + 0.26 * (b * 2.).sin() + 0.13 * (b * 3.).sin()).tanh()
                        * (-0.63 * time).exp()
                }
                Sound::FingerBass => {
                    // A rounded fundamental under a much shorter string attack.
                    let body = 0.72 * partial(1.) + 0.17 * partial(2.001);
                    let pluck =
                        0.22 * partial(3.003) + 0.13 * partial(4.01) + 0.085 * partial(6.018);
                    body * (-1.6 * time).exp() + self.gain * pluck * (-15. * time).exp()
                }
                Sound::TinePiano => {
                    // A harder hammer strike excites the inharmonic tine modes.
                    let tine = 0.62 * partial(1.) + 0.13 * partial(1.002);
                    let strike = 0.21 * partial(2.) + 0.19 * partial(4.08) + 0.12 * partial(6.91);
                    let tremolo = 0.94 + 0.06 * (TAU * 4.3 * time).sin();
                    (tine * (-1.1 * time).exp() + self.gain * strike * (-8.8 * time).exp())
                        * tremolo
                }
                Sound::MutedGuitar => {
                    let string = 0.55 * partial(1.) + 0.3 * partial(2.002) + 0.19 * partial(3.006)
                        - 0.11 * partial(5.024);
                    let pick = 0.24 * partial(7.05) + 0.16 * partial(10.13);
                    string * (-11. * time).exp() + self.gain * pick * (-74. * time).exp()
                }
                Sound::PulseLead => {
                    // Odd harmonics carry the square tone. Slowly introduce
                    // even harmonics to vary its timbre without bending pitch.
                    let pulse = partial(1.)
                        + partial(3.) / 3.
                        + partial(5.) / 5.
                        + partial(7.) / 7.
                        + partial(9.) / 9.;
                    let motion = 0.12 + 0.16 * (TAU * 1.7 * time).sin();
                    0.68 * pulse + motion * (partial(2.) - 0.45 * partial(4.))
                }
                Sound::BrightPiano => {
                    // Nearly unison strings beat slowly after the hammer
                    // transient. Higher modes stretch and decay faster.
                    let body = 0.40 * partial(1.) + 0.12 * partial(1.0014) + 0.15 * partial(2.001);
                    let hammer = 0.20 * partial(3.005)
                        + 0.14 * partial(4.012)
                        + 0.09 * partial(6.042)
                        + 0.055 * partial(8.095);
                    let damp = 0.89 + (frequency / 1800.).min(2.);
                    body * (-damp * time).exp() + self.gain * hammer * (-7.6 * time).exp()
                }
                Sound::Harp => {
                    // Plucking near a third of the string suppresses the
                    // third and sixth modes, leaving the octave prominent.
                    let body = 0.61 * partial(1.) + 0.25 * partial(2.0007);
                    let nail = -0.13 * partial(4.005) - 0.08 * partial(5.01)
                        + 0.065 * partial(7.03)
                        + 0.035 * partial(8.05);
                    body * (-2.45 * time).exp() + self.gain * nail * (-24. * time).exp()
                }
                Sound::Vibraphone => {
                    // A tuned metal bar over a rotating resonator.
                    let bar = 0.78 * partial(1.) * (-1.28 * time).exp();
                    let strike = 0.26 * partial(4.) + 0.11 * partial(9.68);
                    let rotor = 0.88 + 0.12 * (TAU * 5.2 * time).sin();
                    rotor * (bar + self.gain * strike * (-11. * time).exp())
                }
                Sound::Clarinet => {
                    let air = 1. - (-80. * time).exp();
                    let reed = 0.68 * partial(1.)
                        + 0.21 * partial(3.)
                        + 0.11 * partial(5.)
                        + 0.065 * partial(7.);
                    let edge = 0.11 * partial(2.) + 0.05 * partial(4.);
                    let breath = 0.96 + 0.04 * (TAU * 4.9 * time).sin();
                    air * breath * (reed + edge * self.gain * air)
                }
                Sound::SoftBrass => {
                    // The upper harmonics bloom after the fundamental.
                    let air = 1. - (-42. * time).exp();
                    let bell = 0.49 * partial(1.) + 0.15 * partial(0.998);
                    let buzz = 0.28 * partial(2.)
                        + 0.17 * partial(3.)
                        + 0.10 * partial(4.)
                        + 0.065 * partial(5.);
                    air * (bell + self.gain * (1. - (-14. * time).exp()) * buzz)
                }
                Sound::ReeseBass => {
                    // Keep the fundamental centered while two detuned upper
                    // stacks drift through one another on long notes.
                    let stack = |ratio: f32| {
                        0.135 * partial(2. * ratio)
                            + 0.09 * partial(3. * ratio)
                            + 0.064 * partial(4. * ratio)
                            + 0.042 * partial(6. * ratio)
                            + 0.03 * partial(8. * ratio)
                    };
                    0.64 * partial(1.) + (0.6 + 0.4 * self.gain) * (stack(0.993) + stack(1.007))
                }
                Sound::Keys => {
                    (0.62 * (a + 0.8 * (-4.8 * time).exp() * (2.001 * a).sin()).sin()
                        + 0.2 * (1.003 * a).sin()
                        + 0.11 * (2. * a).sin())
                        * (-1.46 * time).exp()
                }
                Sound::Pluck => {
                    (0.52 * (a + 1.5 * (-9. * time).exp() * (2.002 * a).sin()).sin()
                        + 0.25 * (a * 1.003).sin()
                        + 0.19 * (a * 3.01).sin())
                        * (-4. * time).exp()
                }
                Sound::Pad => {
                    (0.21 * a.sin()
                        + 0.24 * (a * 1.005).sin()
                        + 0.24 * (a * 0.994).sin()
                        + 0.13 * (a * 0.5).sin()
                        + 0.09 * (a * 2.002).sin())
                        * (1. - (-8. * time).exp())
                }
                Sound::Saw => {
                    let mut y = 0.;
                    for h in 1..=8 {
                        if h as f32 * self.pitch < rate * 0.45 {
                            y += (a * h as f32).sin() / h as f32;
                        }
                    }
                    y * 0.5
                }
                Sound::Bell => {
                    0.74 * (a + 2.55 * (a * 3.51).sin() * (-6. * time).exp()).sin()
                        * (-2.3 * time).exp()
                }
                Sound::Marimba => {
                    // A short, velocity-sensitive strike over a resonant bar.
                    let body = partial(1.) * 0.8 * (-3.6 * time).exp();
                    let strike = 0.36 * partial(3.99) * (-16. * time).exp()
                        + 0.17 * partial(9.23) * (-43. * time).exp();
                    body + self.gain * strike
                }
                Sound::Organ => {
                    let drawbars = 0.18 * partial(0.5)
                        + 0.48 * partial(1.)
                        + 0.19 * partial(2.)
                        + 0.12 * partial(3.)
                        + 0.08 * partial(4.)
                        + 0.04 * partial(6.);
                    (drawbars + 0.24 * partial(3.) * (-11. * time).exp())
                        * (0.96 + 0.04 * (TAU * 5.7 * time).sin())
                }
                Sound::Flute => {
                    let breath = 1. - (-62. * time).exp();
                    let vibrato = 0.1 * (1. - (-5. * time).exp()) * (TAU * 5.2 * time).sin();
                    let tone = (a + vibrato).sin()
                        * ((0.49 * rate - frequency) / (0.05 * rate)).clamp(0., 1.);
                    (0.72 * tone
                        + 0.18 * partial(2.) * (0.5 + self.gain)
                        + 0.1 * partial(3.) * (-5. * time).exp())
                        * breath
                }
                Sound::Strings => {
                    let section = 0.21 * (partial(0.996) + partial(1.004))
                        + 0.17 * partial(1.)
                        + 0.095 * (partial(1.993) + partial(2.007))
                        + 0.085 * partial(3.002)
                        + 0.06 * partial(4.01)
                        + 0.04 * partial(4.98)
                        + 0.03 * partial(7.);
                    section * (1. - (-17. * time).exp())
                }
                _ => 0.,
            };
            if self.envelope.enabled {
                y
            } else {
                let release = (self.length - self.age) as f32
                    / self.length.saturating_sub(self.gate).max(1) as f32;
                y * release.min(1.).powi(2) * (time * 245.).min(1.)
            }
        } else if s == Sound::Sample {
            if let Some(sample) = track.source(self.zone) {
                let f = x * sample.rate as f32;
                let i = f as usize;
                let region = &self.region;
                let a = sample_index(region, sample.pcm.len(), i);
                let b = sample_index(region, sample.pcm.len(), i + 1);
                let read = |pcm: &[i16]| {
                    let v = a.map_or(0., |j| pcm[j] as f32);
                    let next = b.map_or(0., |j| pcm[j] as f32);
                    (v + (next - v) * f.fract()) / 32768.
                };
                if !sample.right.is_empty() {
                    right = Some(read(&sample.right));
                }
                read(&sample.pcm)
            } else {
                0.
            }
        } else {
            self.seed = self.seed.wrapping_mul(1664525).wrapping_add(1013904223);
            let noise = self.seed as f32 / 2147483648. - 1.;
            let hp = noise - self.prev;
            self.prev = noise;
            match s {
                Sound::Kick808 => {
                    let phase = TAU * (50. * x + 1.12 * (1. - (-70. * x).exp()));
                    let click = 0.18 * hp * (-320. * x).exp();
                    (1.28 * phase.sin()).tanh() * (-5.8 * env).exp() + click
                }
                Sound::Snare808 => {
                    let body = 0.65 * (TAU * 176. * x).sin() + 0.32 * (TAU * 336. * x).sin();
                    body * (-9. * env).exp() + 0.43 * hp * (-5. * env).exp()
                }
                Sound::Clap808 => {
                    let hands = if x < 0.0315 {
                        (-(x % 0.0105) * 285.).exp()
                    } else {
                        0.52 * (-18. * (x - 0.0315)).exp()
                    };
                    (noise + 0.18 * hp) * (hands + 0.26 * (-4.2 * env).exp())
                }
                Sound::Hat808 | Sound::Open808 => {
                    let metal = (TAU * 3113. * x).sin() * (TAU * 4951. * x).sin()
                        + 0.58 * (TAU * 7169. * x).sin();
                    let decay = if s == Sound::Open808 { 4.9 } else { 6.7 };
                    (0.26 * metal + 0.34 * hp) * (-decay * env).exp()
                }
                Sound::Cowbell808 => {
                    let ring = 0.67 * (TAU * 541. * x).sin() + 0.49 * (TAU * 799. * x).sin();
                    (1.65 * ring).tanh() * (-6.2 * env).exp()
                }
                Sound::Kick => {
                    let p = TAU
                        * (47. * x
                            + 1.42 * (1. - (-54. * x).exp())
                            + 0.22 * (1. - (-520. * x).exp()));
                    (1.7 * p.sin() * (-5.3 * env).exp()).tanh() + 0.15 * noise * (-480. * x).exp()
                }
                Sound::Snare => {
                    (0.64
                        * (TAU * (185. * x + 0.3 * (1. - (-110. * x).exp()))).sin()
                        * (-10. * env).exp())
                        + (0.44 * noise + 0.28 * hp) * (-5.9 * env).exp()
                }
                Sound::Clap => {
                    let burst = if x < 0.038 {
                        (-(x % 0.0127) * 190.).exp()
                    } else {
                        0.65 * (-40. * (x - 0.038)).exp()
                    };
                    (1.05 * noise - 0.35 * hp) * (0.55 * (-4. * env).exp() + burst)
                }
                Sound::Hat | Sound::OpenHat => {
                    (hp * 0.33 + 0.09 * (x * 43213.).sin() * (x * 15557.).sin())
                        * (-6.4 * env).exp()
                }
                Sound::Rim => {
                    (0.5 * (x * 3120.).sin() + 0.41 * (x * 5480.).sin() + noise * 0.21)
                        * (-8. * env).exp()
                }
                _ => 0.,
            }
        };
        let amplitude = if self.envelope.enabled {
            let e = self.envelope;
            let ms = self.age.min(self.gate) as f32 * 1000. / rate;
            let attack = e.attack as f32;
            let level = if ms < attack {
                ms / attack
            } else {
                let sustain = e.sustain as f32 * 0.01;
                let progress = if e.decay == 0 {
                    1.
                } else {
                    ((ms - attack) / e.decay as f32).min(1.)
                };
                1. + (sustain - 1.) * progress
            };
            let release =
                self.age.saturating_sub(self.gate) as f32 * 1000. / (rate * e.release as f32);
            level * (1. - release).max(0.)
        } else {
            1.
        };
        [result, right.unwrap_or(result)].map(|result| {
            result
                * self.gain
                * amplitude
                * ((self.length.min(self.cut) - self.age) as f32 / (rate * 0.003)).min(1.)
                * (time * 3600.).min(1.)
        })
    }
}
#[derive(Clone, Copy, Default)]
struct Mix {
    direct: bool,
    bus: bool,
    left: f32,
    right: f32,
    filter: f32,
    send: f32,
    audible: bool,
    slope: [f32; 2],
}
pub struct Engine {
    blends: [[channels::Blend; MAX_EXTERNAL]; MAX_TRACKS],
    events: Events,
    channel_hosts: Option<LiveChannels>,
    order: [usize; MAX_TRACKS],
    timeline: clips::Timeline,
    strips: [fx::Strip; MAX_TRACKS],
    returns: [fx::Return; 2],
    step_start: u64,
    // Only visit extra onsets requested by this step. No per-frame note
    // scans, allocation or secondary transport clock for delayed hits.
    pulse_at: u64,
    pulse_tick: u8,
    song_times: Box<[u64]>,
    controls: [Performance; MAX_TRACKS],
    mixer_controls: [Performance; MAX_TRACKS],
    mixer_step: Option<(usize, u64)>,
    mixer_elapsed: u64,
    prior_step: Option<usize>,
    rate: u32,
    voices: [Voice; POLYPHONY],
    // Keep slot order stable for stealing and summing. The tail is silent.
    voice_end: usize,
    mix: [Mix; MAX_TRACKS],
    filter: [[f32; 2]; MAX_TRACKS],
    delay: Vec<[f32; 2]>,
    head: usize,
    spacing: usize,
    frame: u64,
    next: u64,
    clock: usize,
    song_steps: usize,
    pub step: usize,
    /// Live rehearsal range in bars, with an exclusive end. Offline renders use the whole song.
    pub song_loop: Option<(usize, usize)>,
    pub click: bool,
    click_samples: u32,
    accent: bool,
    pub meters: [f32; MAX_TRACKS + 1],
}
impl Engine {
    pub fn new(rate: u32, p: &Project) -> Self {
        let mut e = Self {
            events: Events::new(),
            blends: [[channels::Blend::default(); MAX_EXTERNAL]; MAX_TRACKS],
            channel_hosts: None,
            order: [0; MAX_TRACKS],
            timeline: clips::Timeline::default(),
            strips: [fx::Strip::default(); MAX_TRACKS],
            returns: [fx::Return::new(rate, false), fx::Return::new(rate, true)],
            step_start: 0,
            pulse_at: u64::MAX,
            pulse_tick: 0,
            song_times: vec![0; SONG_STEPS + 1].into_boxed_slice(),
            controls: [Performance::default(); MAX_TRACKS],
            mixer_controls: [Performance::default(); MAX_TRACKS],
            mixer_step: None,
            mixer_elapsed: 0,
            prior_step: None,
            rate,
            voices: [Voice::default(); POLYPHONY],
            voice_end: 0,
            mix: [Mix::default(); MAX_TRACKS],
            filter: [[0.; 2]; MAX_TRACKS],
            delay: vec![[0.; 2]; rate as usize * 2],
            head: 0,
            spacing: 1,
            frame: 0,
            next: 0,
            clock: 0,
            song_steps: 0,
            step: 0,
            click: false,
            song_loop: None,
            click_samples: 0,
            accent: false,
            meters: [0.; MAX_TRACKS + 1],
        };
        e.sync(p);
        e
    }
    pub fn reset(&mut self, p: &Project, start: usize) {
        self.events.clear();
        if let Some(bank) = &mut self.channel_hosts {
            bank.reset();
        }
        self.voices.fill(Voice::default());
        self.voice_end = 0;
        self.strips.fill(fx::Strip::default());
        for bus in &mut self.returns {
            bus.clear();
        }
        self.filter.fill([0.; 2]);
        self.delay.fill([0.; 2]);
        self.click_samples = 0;
        self.prior_step = None;
        self.mixer_step = None;
        self.mixer_elapsed = 0;
        self.meters.fill(0.);
        self.clock = start;
        self.step = start;
        self.frame = boundary(start, self.rate, p);
        self.next = self.frame;
        self.pulse_at = u64::MAX;
        self.sync(p)
    }
    pub fn sync(&mut self, p: &Project) {
        // Refresh controls without breaking a held tie on a mixer edit.
        self.controls.fill(Performance::default());
        if let Some(step) = self.prior_step {
            for (i, t) in p.tracks.iter().enumerate() {
                self.controls[i].advance(step, &t.controls);
            }
        }
        self.song_steps = p.bars().max(1) * STEPS as usize;
        if !p.tempos.is_empty() {
            song::fill_times(&mut self.song_times[..=self.song_steps], p, self.rate);
        }
        self.order = p.routing_order();
        self.update_blends(p);
        let mut receives = [false; MAX_TRACKS];
        for &i in &self.order[..p.tracks.len()] {
            let t = &p.tracks[i];
            self.strips[i].configure(t.insert, self.rate);
            let direct = p.audible(i);
            let audible = direct || receives[i];
            if audible {
                if let Some(output) = t.output {
                    receives[output] = true;
                }
            }
            if !receives[i] {
                self.strips[i].clear_bus();
            }
            self.strips[i]
                .chain
                .configure(if audible { &t.chain } else { &[] }, self.rate);
            let v = if audible { t.level as f32 * 0.01 } else { 0. };
            let pan = (t.pan as f32 * 0.01 + 1.) * TAU / 8.;
            let cutoff = 70. * 260f32.powf(t.cutoff as f32 * 0.01);
            self.mix[i] = Mix {
                direct,
                bus: receives[i],
                audible,
                slope: [0.; 2],
                left: pan.cos() * v,
                right: pan.sin() * v,
                filter: 1. - (-TAU * cutoff / self.rate as f32).exp(),
                send: t.echo as f32 * 0.0065,
            }
        }
        for (i, bus) in self.returns.iter_mut().enumerate() {
            bus.enable(p.tracks.iter().any(|t| t.insert.sends[i] > 0));
        }
        self.mixer_controls.fill(Performance::default());
        if let Some((step, duration)) = self.mixer_step {
            self.automate(p, step, duration, self.mixer_elapsed);
        }
        if self.prior_step.is_some() {
            self.timeline
                .locate(p, self.step, self.rate, &self.song_times);
        }
        self.spacing = (45. * self.rate as f32 / p.tempo as f32).round() as usize;
    }
    fn update_blends(&mut self, p: &Project) {
        for (blend, t) in self.blends.iter_mut().zip(&p.tracks) {
            for (curve, insert) in blend.iter_mut().zip(&t.external) {
                curve.set(insert, self.step, self.next.saturating_sub(self.step_start));
            }
        }
    }
    fn wet_elapsed(&self, mode: Mode, running: bool) -> Option<u64> {
        (running && mode == Mode::Song).then(|| self.frame.saturating_sub(self.step_start + 1))
    }
    fn automate(&mut self, p: &Project, step: usize, duration: u64, elapsed: u64) {
        let duration = duration.max(1) as f32;
        let elapsed = elapsed as f32;
        for (i, (m, t)) in self.mix.iter_mut().zip(&p.tracks).enumerate() {
            self.mixer_controls[i].advance(step, &t.controls);
            if m.audible && !t.chain.is_empty() {
                self.strips[i]
                    .chain
                    .automate(&t.chain, step, duration, elapsed);
            }
            if !m.audible || t.level_lane.0.is_empty() && t.pan_lane.0.is_empty() {
                continue;
            }
            let gains = |step| {
                let v = t.level_lane.at(step, t.level as i16) * 0.01;
                let pan = (t.pan_lane.at(step, t.pan as i16) * 0.01 + 1.) * TAU / 8.;
                [pan.cos() * v, pan.sin() * v]
            };
            let [l, r] = gains(step);
            let end = gains(step + 1);
            m.slope = [(end[0] - l) / duration, (end[1] - r) / duration];
            m.left = l + m.slope[0] * elapsed;
            m.right = r + m.slope[1] * elapsed;
        }
    }
    pub fn trigger(&mut self, p: &Project, n: Note) {
        let zone = p.tracks[n.track].zone_index(n.key, n.velocity);
        self.trigger_source(p, n, zone);
    }
    /// Auditioning the base WAV must still work when a zone covers its key.
    pub fn preview_base(&mut self, p: &Project, n: Note) {
        self.trigger_source(p, n, None);
    }
    fn trigger_source(&mut self, p: &Project, n: Note, zone: Option<usize>) {
        let gate = (boundary(n.step as usize + n.len as usize, self.rate, p)
            - boundary(n.step as usize, self.rate, p)) as u32;
        self.start_voice(p, n, gate, None, zone);
    }
    /// Sample position keeps advancing across PAT loops.
    pub fn position(&self) -> u64 {
        self.frame
    }
    /// MIDI timestamps follow the pattern heard through buffered plug-ins.
    /// Hardware and driver latency are unknown to the engine.
    pub fn heard_position(&self, master_frames: usize) -> u64 {
        let channels = self.channel_hosts.as_ref().map_or(0, |bank| bank.latency);
        self.frame
            .saturating_sub(channels as u64)
            .saturating_sub(master_frames as u64)
    }
    /// Key releases only affect monitored voices, never sequenced notes.
    pub fn monitor(&mut self, p: &Project, focus: usize, channel: u8, key: u8, velocity: u8) {
        self.monitor_targets(
            p,
            p.midi_targets(channel, key, focus),
            channel,
            key,
            velocity,
        );
    }
    /// Keep the physical source identity separate from the route. A typing
    /// key and a hardware key can share an input without stealing releases.
    pub fn monitor_targets(
        &mut self,
        p: &Project,
        targets: [Option<usize>; 2],
        source: u8,
        key: u8,
        velocity: u8,
    ) {
        let id = Some((source, key));
        for voice in &mut self.voices {
            if voice.live == id {
                voice.live = None;
                if let Some((channel, key)) = voice.external.take() {
                    self.events.push(voice.track, channel, key, 0);
                    voice.length = 0;
                    continue;
                }
                if voice.age >= voice.length.min(voice.cut) {
                    continue;
                }
                let tail = if voice.envelope.enabled {
                    (self.rate as u64 * voice.envelope.release as u64 / 1000) as u32
                } else {
                    voice
                        .length
                        .saturating_sub(voice.gate)
                        .max(self.rate * 3 / 1000)
                };
                voice.gate = voice.age;
                voice.length = voice.length.min(voice.age.saturating_add(tail));
            }
        }
        if velocity == 0 {
            return;
        }
        for track in targets.into_iter().flatten() {
            if track < p.tracks.len() {
                self.monitor_attack(p, track, source, key, velocity);
            }
        }
    }
    fn monitor_attack(&mut self, p: &Project, track: usize, channel: u8, key: u8, velocity: u8) {
        let note = Note {
            velocity,
            ..Note::new(track, 0, key, 1)
        };
        // One-shots play to completion. Bound a lost melodic note-off to one minute.
        let t = &p.tracks[track];
        let zone = t.zone_index(key, velocity);
        if t.active_instrument().is_some()
            || t.region(zone).mode != Playback::OneShot
            || p.tracks[track].sound.melodic()
            || p.tracks[track].envelope.enabled
        {
            self.start_voice(p, note, self.rate * 60, Some((channel, key)), zone);
        } else {
            self.trigger_source(p, note, zone);
        }
    }
    fn start_voice(
        &mut self,
        p: &Project,
        n: Note,
        gate: u32,
        live: Option<(u8, u8)>,
        zone: Option<usize>,
    ) -> Option<usize> {
        let track = &p.tracks[n.track];
        let s = track.region(zone);
        let external = track.active_instrument().is_some();
        if !external && s.slices > 1 && n.key.wrapping_sub(s.root) >= s.slices {
            return None;
        }
        if external {
            for v in &mut self.voices {
                if v.track == n.track && v.external == Some((track.note_channel, n.key)) {
                    self.events.push(v.track, track.note_channel, n.key, 0);
                    v.external = None;
                    v.length = 0;
                }
            }
        }
        // Fade competing voices over 3 ms without changing their synthesis envelopes.
        if track.choke != 0 && p.audible(n.track) {
            for v in &mut self.voices {
                if v.age < v.length.min(v.cut)
                    && p.tracks
                        .get(v.track)
                        .is_some_and(|t| t.choke == track.choke)
                {
                    v.cut = v
                        .cut
                        .min(v.age.saturating_add((self.rate * 3 / 1000).max(1)));
                }
            }
        }
        let idx = self
            .voices
            .iter()
            .position(|v| v.age >= v.length.min(v.cut))
            .unwrap_or_else(|| {
                self.voices
                    .iter()
                    .enumerate()
                    .min_by_key(|(_, v)| v.length.min(v.cut) - v.age)
                    .unwrap()
                    .0
            });
        let old = &self.voices[idx];
        if let Some((ch, key)) = old.external {
            self.events.push(old.track, ch, key, 0);
        }
        self.voices[idx] = if external {
            self.events
                .push(n.track, track.note_channel, n.key, n.velocity);
            Voice {
                external: Some((track.note_channel, n.key)),
                track: n.track,
                gate,
                length: gate.saturating_add(1),
                cut: u32::MAX,
                ..Default::default()
            }
        } else {
            Voice::trigger(n, track, self.rate, gate, zone)
        };
        self.voices[idx].live = live;
        self.voice_end = self.voice_end.max(idx + 1);
        Some(idx)
    }
    fn song_note(&mut self, p: &Project, lane: usize, pos: usize, n: Note) {
        let end = pos + n.len as usize;
        let gate = if p.tempos.is_empty() {
            boundary(end, self.rate, p) - boundary(pos, self.rate, p)
        } else {
            self.song_times[end] - self.song_times[pos]
        } as u32;
        let link = n.tie.map(|id| (lane, id, n.key, end));
        if let Some(id) = n.tie {
            if n.step == 0 && pos != 0 {
                if let Some(v) = self
                    .voices
                    .iter_mut()
                    .find(|v| v.track == n.track && v.link == Some((lane, id, n.key, pos)))
                {
                    if (v.external.is_some()
                        || p.tracks[n.track].sound.melodic()
                        || v.region.mode.repeats())
                        && v.age < v.length.min(v.cut)
                    {
                        let tail = v.length.saturating_sub(v.gate);
                        v.gate = v.age + gate;
                        v.length = v.gate + tail;
                    }
                    v.link = link;
                    return;
                }
            }
        }
        let zone = p.tracks[n.track].zone_index(n.key, n.velocity);
        if let Some(i) = self.start_voice(p, n, gate, None, zone) {
            self.voices[i].link = link;
        }
    }
    fn sequence(&mut self, p: &Project, mode: Mode, sources: bool) {
        let len = match mode {
            Mode::Song => self.song_steps,
            Mode::Pattern(_) => mode.bars(p).max(1) * STEPS as usize,
        };
        self.step = match (mode, self.song_loop) {
            (Mode::Song, Some((a, b))) if a < b && b <= len / STEPS as usize => {
                let start = a * STEPS as usize;
                if self.clock < start {
                    self.clock = start;
                    self.frame = boundary(start, self.rate, p);
                }
                start + (self.clock - start) % ((b - a) * STEPS as usize)
            }
            _ => self.clock % len,
        };
        let pos = self.step;
        self.clock += 1;
        self.next = if mode == Mode::Song && !p.tempos.is_empty() {
            self.frame + (self.song_times[pos + 1] - self.song_times[pos])
        } else {
            boundary(self.clock, self.rate, p)
        };
        if sources {
            self.step_start = self.frame;
            self.sequence_notes(p, mode, 0);
        }
        if sources && mode == Mode::Song {
            self.update_blends(p);
            self.timeline.locate(p, pos, self.rate, &self.song_times);
        }
    }
    fn sequence_hit(&mut self, p: &Project, lane: Option<usize>, n: Note, tick: u8) {
        if !n.timed() {
            if tick == 0 {
                if let Some(lane) = lane {
                    self.song_note(p, lane, self.step, n);
                } else {
                    self.trigger(p, n);
                }
            }
            return;
        }
        let mut due = false;
        let mut next = None;
        for sub in n.pulses() {
            if sub > tick {
                let at = self.step_start + Note::tick_offset(self.next - self.step_start, sub);
                if at < self.pulse_at {
                    self.pulse_at = at;
                    self.pulse_tick = sub;
                }
                next = Some(at);
                break;
            }
            due |= sub == tick;
        }
        if !due {
            return;
        }
        let end = next.unwrap_or_else(|| {
            if n.len == 1 {
                self.next
            } else if lane.is_some() && !p.tempos.is_empty() {
                self.step_start
                    + (self.song_times[self.step + n.len as usize] - self.song_times[self.step])
            } else {
                boundary(self.clock - 1 + n.len as usize, self.rate, p)
            }
        });
        let gate = end.saturating_sub(self.frame).max(1) as u32;
        let zone = p.tracks[n.track].zone_index(n.key, n.velocity);
        self.start_voice(p, n, gate, None, zone);
    }

    fn sequence_notes(&mut self, p: &Project, mode: Mode, tick: u8) {
        self.pulse_at = u64::MAX;
        let pos = self.step;
        let bar = pos / STEPS as usize;
        match mode {
            Mode::Pattern(i) => {
                if let Some(part) = p.patterns.get(i) {
                    for &n in &part.notes {
                        if n.step as usize == pos {
                            self.sequence_hit(p, None, n, tick);
                        }
                    }
                }
            }
            Mode::Song => {
                if tick == 0 {
                    if self.prior_step != pos.checked_sub(1) || pos == 0 {
                        self.controls.fill(Performance::default());
                        for v in &mut self.voices {
                            v.link = None;
                        }
                    }
                    self.prior_step = Some(pos);
                    for (i, t) in p.tracks.iter().enumerate() {
                        self.controls[i].advance(pos, &t.controls);
                    }
                }
                for lane in 0..LANES {
                    if let Some((start, i)) = p.clip_at(lane, bar) {
                        for &n in &p.patterns[i].notes {
                            if n.step as usize == pos - start * STEPS as usize {
                                self.sequence_hit(p, Some(lane), n, tick);
                            }
                        }
                    }
                }
            }
        }
    }
    pub fn frame(&mut self, p: &Project, mode: Mode, running: bool) -> [f32; 2] {
        self.mix_frame(p, mode, running, None, None)
    }
    pub fn replace_channels(&mut self, hosts: Option<LiveChannels>) -> Option<LiveChannels> {
        self.events.clear();
        std::mem::replace(&mut self.channel_hosts, hosts)
    }
    fn advance_clock(&mut self, p: &Project, mode: Mode, running: bool, sources: bool) {
        if running {
            if self.frame >= self.next {
                self.sequence(p, mode, sources)
            } else if sources && self.frame >= self.pulse_at {
                self.sequence_notes(p, mode, self.pulse_tick)
            }
            self.frame += 1;
        }
    }
    fn raw(&mut self, p: &Project, mode: Mode, running: bool) -> Inputs {
        self.advance_clock(p, mode, running, true);
        let mut samples = [[0.; 2]; MAX_TRACKS];
        if running && mode == Mode::Song && !p.audio_clips.is_empty() {
            self.timeline
                .mix(p, self.rate, self.frame - 1 - self.step_start, &mut samples);
        }
        let rate = self.rate as f32;
        while self.voice_end > 0 {
            let last = &self.voices[self.voice_end - 1];
            // External notes still need a release event on the last frame.
            if last.external.is_some() || last.age < last.length.min(last.cut) {
                break;
            }
            self.voice_end -= 1;
        }
        for v in &mut self.voices[..self.voice_end] {
            if let Some((ch, key)) = v.external {
                if v.age >= v.gate.min(v.cut) {
                    self.events.push(v.track, ch, key, 0);
                    v.external = None;
                    v.length = 0;
                } else {
                    v.age += 1;
                }
                continue;
            }
            if v.age < v.length.min(v.cut) {
                if let Some(t) = p.tracks.get(v.track) {
                    let [l, r] = v.tick(t, rate, self.controls[v.track]);
                    samples[v.track][0] += l;
                    samples[v.track][1] += r;
                } else {
                    v.length = 0;
                }
            }
        }
        samples
    }
    fn mix_frame(
        &mut self,
        p: &Project,
        mode: Mode,
        running: bool,
        mut stems: Option<&mut [[f32; 2]; MAX_TRACKS + 3]>,
        rendered: Option<Inputs>,
    ) -> [f32; 2] {
        let boundary = running && self.frame >= self.next;
        let mut samples = if let Some(ready) = rendered {
            // Offline has already sequenced and synthesized the sources ahead
            // of their plug-ins. Advance only the compensated mixer clock.
            debug_assert!(self.channel_hosts.is_none());
            self.advance_clock(p, mode, running, false);
            ready
        } else {
            self.raw(p, mode, running)
        };
        let mut marker = boundary.then(|| (self.step, self.next.saturating_sub(self.frame - 1)));
        let elapsed = self.wet_elapsed(mode, running);
        if let Some(bank) = &mut self.channel_hosts {
            bank.process(&mut samples, &self.events, &self.blends, elapsed);
            marker = bank.clock(marker);
        }
        self.events.advance();
        if let Some((pos, duration)) = marker {
            let meter = if mode == Mode::Song {
                p.meter_at(pos)
            } else {
                Meter::default()
            };
            let beat = 16 / meter.unit as usize;
            if self.click && (pos - meter.step).is_multiple_of(beat) {
                self.click_samples = self.rate / 25;
                self.accent = (pos - meter.step).is_multiple_of(beat * meter.beats as usize);
            }
            if mode == Mode::Song {
                if self.mixer_step.map(|(step, _)| step + 1) != Some(pos) {
                    self.mixer_controls.fill(Performance::default());
                }
                self.mixer_step = marker;
                self.mixer_elapsed = 0;
                self.automate(p, pos, duration, 0);
            }
        }
        if self
            .channel_hosts
            .as_ref()
            .is_some_and(|bank| bank.priming())
        {
            return [0.; 2];
        }
        if running && mode == Mode::Song {
            self.mixer_elapsed += 1;
        }
        let mut output = [0.; 2];
        let mut send = [0.; 2];
        let mut reverb = [[0.; 2]; 2];
        for (i, sample) in samples.iter_mut().enumerate().take(p.tracks.len()) {
            let m = &self.mix[i];
            for (ch, signal) in sample.iter_mut().enumerate() {
                let z = &mut self.filter[i][ch];
                *z = settle(*z + m.filter * (*signal - *z));
                *signal = if m.direct {
                    self.strips[i].eq(ch, *z, false)
                } else {
                    0.
                };
            }
        }
        // Keep external sidechain keys independent of bus order. The channel's
        // own compressor sees both its direct signal and its routed children.
        let mut routed = [[0.; 2]; MAX_TRACKS];
        for &i in &self.order[..p.tracks.len()] {
            let m = &mut self.mix[i];
            let mut input = samples[i];
            if m.bus {
                for (ch, x) in input.iter_mut().enumerate() {
                    *x += self.strips[i].eq(ch, routed[i][ch], true);
                }
            }
            let signal = self.strips[i].compress(input, &samples);
            let signal = self.strips[i]
                .chain
                .process(signal, running && mode == Mode::Song);
            let (left, right) = self.mixer_controls[i].levels();
            let l = signal[0] * m.left * left;
            let r = signal[1] * m.right * right;
            if running && mode == Mode::Song {
                m.left += m.slope[0];
                m.right += m.slope[1];
            }
            for (bus, amount) in reverb.iter_mut().zip(self.strips[i].sends) {
                bus[0] += l * amount;
                bus[1] += r * amount;
            }
            if let Some(destination) = p.tracks[i].output {
                routed[destination][0] += l;
                routed[destination][1] += r;
            } else {
                if let Some(taps) = &mut stems {
                    taps[i] = [l, r];
                }
                output[0] += l;
                output[1] += r;
            }
            send[0] += l * m.send;
            send[1] += r * m.send;
            self.meters[i] = self.meters[i].max(l.abs()).max(r.abs())
        }
        let echo = self.delay[(self.head + self.delay.len() - self.spacing) % self.delay.len()];
        let room = self.returns[0].process(reverb[0]);
        let hall = self.returns[1].process(reverb[1]);
        if let Some(taps) = stems {
            taps[MAX_TRACKS] = echo;
            taps[MAX_TRACKS + 1] = room;
            taps[MAX_TRACKS + 2] = hall;
        }
        self.delay[self.head] = [
            settle(send[0] + echo[1] * 0.33),
            settle(send[1] + echo[0] * 0.33),
        ];
        self.head = (self.head + 1) % self.delay.len();
        let tick = if self.click_samples > 0 {
            self.click_samples -= 1;
            let seconds = self.click_samples as f32 / self.rate as f32;
            (seconds * TAU * if self.accent { 1580. } else { 1040. }).sin() * seconds * 5.
        } else {
            0.
        };
        for ch in 0..2 {
            let v =
                ((output[ch] + echo[ch] + room[ch] + hall[ch] + tick) * p.master as f32 * 0.0105)
                    .tanh();
            output[ch] = v;
            self.meters[MAX_TRACKS] = self.meters[MAX_TRACKS].max(v.abs());
        }
        output
    }
}
#[test]
fn quiet_tail_filters_and_cross_feedback_stop_but_keep_the_first_reflection() {
    let mut p = Project::empty();
    p.tracks.truncate(1);
    p.tracks[0].cutoff = 0;
    let mut e = Engine::new(RATE, &p);
    e.filter[0] = [0.5, -0.5];
    // Shorten the echo interval for the test. The dry channel has no send.
    e.spacing = 1;
    e.delay[0] = [0.25, -0.125];
    e.head = 1;
    e.frame(&p, Mode::Pattern(0), false);
    assert_eq!(e.delay[1], [-0.125 * 0.33, 0.25 * 0.33]);
    assert!(e.filter[0][0] > 0. && e.filter[0][1] < 0.);
    for _ in 1..12000 {
        e.frame(&p, Mode::Pattern(0), false);
    }
    assert_eq!(e.delay[64], [0.; 2]);
    assert_eq!(e.filter[0], [0.; 2]);
}

pub fn peaks(t: &Track) -> Vec<f32> {
    let n = Note::new(0, 0, t.root(), 4);
    let mut v = Voice::trigger(n, t, 24000, 11520, None);
    let mut result = vec![0.0f32; 320];
    for i in 0..v.length {
        let col = i as usize * 320 / v.length as usize;
        let [l, r] = v.tick(t, 24000., Performance::default());
        result[col] = result[col].max(l.abs()).max(r.abs());
    }
    result
}
fn render_frames(p: &Project, mode: Mode) -> Result<u64, String> {
    p.validate()?;
    if let Mode::Pattern(i) = mode {
        if i >= p.patterns.len() {
            return Err("Unknown pattern".into());
        }
    }
    let bars = mode.bars(p);
    if bars == 0 {
        return Err("The Playlist is empty".into());
    }
    let end = STEPS as usize * bars;
    Ok(if mode == Mode::Song {
        song_boundary(end, RATE, p)
    } else {
        boundary(end, RATE, p)
    })
}
pub fn export(p: &Project, mode: Mode, path: &Path) -> Result<(), String> {
    export_with_effect(p, mode, path, None)
}

/// Run the master effect on the render worker. Prime and drain its
/// reported delay, pairing dry samples with their time-aligned wet output.
fn render_mix(
    p: &Project,
    frames: u64,
    session: Option<Session>,
    mut next: impl FnMut(u64) -> Result<[f32; 2], String>,
    mut emit: impl FnMut([f32; 2]) -> Result<(), String>,
) -> Result<(), String> {
    let Some(fx) = p.active_effect() else {
        for i in 0..frames {
            emit(next(i)?)?;
        }
        return Ok(());
    };
    let mut host = session
        .filter(|s| {
            s.info.effect.id == fx.id && s.info.effect.parameters == fx.parameters && s.rate == RATE
        })
        .ok_or("Reconnect the master effect in F11 or explicitly bypass it before exporting.")?;
    let lag = host.info.latency as u64;
    let mut delay = std::collections::VecDeque::with_capacity(lag as usize + BLOCK);
    for start in (0..frames + lag).step_by(BLOCK) {
        let mut input = [[0.; 2]; BLOCK];
        for (i, sample) in input.iter_mut().enumerate() {
            let at = start + i as u64;
            if at < frames {
                *sample = next(at)?;
                delay.push_back(*sample);
            }
        }
        let output = host.process(&input, false)?;
        for (i, wet) in output.into_iter().enumerate() {
            let at = start + i as u64;
            if (lag..frames + lag).contains(&at) {
                let dry = delay.pop_front().ok_or("Effect timing mismatch")?;
                emit(crate::host::blend(dry, wet, fx.wet))?;
            }
        }
    }
    Ok(())
}
pub fn export_with_effect(
    p: &Project,
    mode: Mode,
    path: &Path,
    session: Option<Session>,
) -> Result<(), String> {
    export_with_channels(p, mode, path, session, None)
}
pub fn export_with_channels(
    p: &Project,
    mode: Mode,
    path: &Path,
    session: Option<Session>,
    channels: Option<crate::host::Channels>,
) -> Result<(), String> {
    write_mix_wav(p, mode, path, session, channels, None)
}

/// Render a zero-based, end-exclusive selection from the Playlist. Run the
/// mix from the beginning so that sustains, automation and effect tails carry
/// into the selection. Trim only after channel and master delay compensation.
#[cfg(windows)]
pub fn export_song_range(
    p: &Project,
    bars: (usize, usize),
    path: &Path,
    session: Option<Session>,
    channels: Option<crate::host::Channels>,
) -> Result<(), String> {
    write_mix_wav(p, Mode::Song, path, session, channels, Some(bars))
}

fn write_mix_wav(
    p: &Project,
    mode: Mode,
    path: &Path,
    session: Option<Session>,
    channels: Option<crate::host::Channels>,
    bars: Option<(usize, usize)>,
) -> Result<(), String> {
    let plan = MixPlan::new(p, mode, bars)?;
    atomic_write(path, |out| {
        let spec = hound::WavSpec {
            channels: 2,
            sample_rate: RATE,
            bits_per_sample: 16,
            sample_format: hound::SampleFormat::Int,
        };
        let mut writer = hound::WavWriter::new(out, spec).map_err(err)?;
        plan.render(
            p,
            session,
            channels,
            |_| true,
            |frame| {
                for value in frame {
                    writer.write_sample(value).map_err(err)?;
                }
                Ok(())
            },
        )?;
        writer.finalize().map_err(err)
    })
}

/// Identical mixing, clock, compensation and conversion for files and
/// resampling. The worker emits only the requested section of the mix.
struct MixPlan {
    mode: Mode,
    first: u64,
    end: u64,
    total: u64,
}

impl MixPlan {
    fn new(p: &Project, mode: Mode, bars: Option<(usize, usize)>) -> Result<Self, String> {
        let total = render_frames(p, mode)?;
        let (first, end) = if let Some((a, b)) = bars {
            if mode != Mode::Song || a >= b || b > p.bars() {
                return Err("Select one or more bars inside the Playlist.".into());
            }
            let at = |bar| song_boundary(bar * STEPS as usize, RATE, p);
            (at(a), at(b))
        } else {
            (0, total)
        };
        Ok(Self {
            mode,
            first,
            end,
            total,
        })
    }

    fn render(
        self,
        p: &Project,
        session: Option<Session>,
        channels: Option<crate::host::Channels>,
        mut progress: impl FnMut(u8) -> bool,
        mut emit: impl FnMut([i16; 2]) -> Result<(), String>,
    ) -> Result<(), String> {
        let Self {
            mode,
            first,
            end,
            total,
        } = self;
        // Process the full input for plug-ins with lookahead, including the
        // rest of the block that straddles the selection's end.
        let frames = if channels.is_some() || p.active_effect().is_some() {
            total
        } else {
            end
        };
        let mut sources = Offline::new(p, frames, channels)?;
        let mut engine = Engine::new(RATE, p);
        let mut frame = 0;
        render_mix(
            p,
            frames,
            session,
            |at| {
                if at.is_multiple_of(4096) && !progress((at * 100 / frames) as u8) {
                    return Err("Resampling cancelled.".into());
                }
                Ok(engine.mix_frame(p, mode, true, None, Offline::next(&mut sources, p, mode)?))
            },
            |output| {
                let keep = (first..end).contains(&frame);
                frame += 1;
                if !keep {
                    return Ok(());
                }
                emit(output.map(|value| (value * 32760.).round() as i16))
            },
        )?;
        if !progress(100) {
            return Err("Resampling cancelled.".into());
        }
        Ok(())
    }
}

/// Render directly into a portable stereo sample. No temporary file or
/// triggering note is created. The caller publishes only a completed result.
#[cfg(windows)]
pub fn resample_mix(
    p: &Project,
    mode: Mode,
    bars: Option<(usize, usize)>,
    session: Option<Session>,
    channels: Option<crate::host::Channels>,
    progress: impl FnMut(u8) -> bool,
) -> Result<Sample, String> {
    if mode == Mode::Song && bars.is_none() {
        return Err("Select bars on the Playlist ruler to resample.".into());
    }
    let plan = MixPlan::new(p, mode, bars)?;
    let length = (plan.end - plan.first) as usize;
    if length > RATE as usize * 30 {
        return Err("Resample up to 30 seconds. Choose a shorter section.".into());
    }
    let mut sample = Sample {
        rate: RATE,
        pcm: Vec::with_capacity(length),
        right: Vec::with_capacity(length),
    };
    plan.render(p, session, channels, progress, |[l, r]| {
        sample.pcm.push(l);
        sample.right.push(r);
        Ok(())
    })?;
    if !sample.pcm.iter().chain(&sample.right).any(|&v| v != 0) {
        return Err("This mix is silent. Check the selection, mutes and levels.".into());
    }
    sample.validate()?;
    Ok(sample)
}

#[test]
fn bounded_sample_read_and_release() {
    let mut s = Sampler {
        start: 1,
        end: Some(4),
        ..Default::default()
    };
    let indices = |s| {
        (0..7)
            .map(|i| sample_index(&s, 5, i).unwrap_or(99))
            .collect::<Vec<_>>()
    };
    assert_eq!(indices(s), [1, 2, 3, 99, 99, 99, 99]);
    s.mode = Playback::Loop;
    assert_eq!(indices(s), [1, 2, 3, 1, 2, 3, 1]);
    s.reverse = true;
    s.mode = Playback::PingPong;
    assert_eq!(indices(s), [3, 2, 1, 2, 3, 2, 1]);
    s.end = Some(2);
    assert_eq!(indices(s), [1; 7]);
    let mut p = Project::empty();
    let t = &mut p.tracks[0];
    *t = Track::new(Sound::Sample);
    t.sample = Some(
        Sample {
            rate: 48000,
            pcm: vec![0, 16000, 0],
            right: vec![],
        }
        .into(),
    );
    t.sampler = s;
    let mut engine = Engine::new(48000, &p);
    engine.monitor(&p, 0, 0, 60, 100);
    for _ in 0..500 {
        engine.frame(&p, Mode::Song, false);
    }
    assert!(engine.voices.iter().any(|v| v.age == 500 && v.length > 500));
    engine.monitor(&p, 0, 0, 60, 0);
    assert!(engine.voices.iter().all(|v| v.length <= 644));
}

#[test]
fn prepared_audio_advances_the_mixer_without_retriggering_sources() {
    let mut p = Project::demo();
    p.tempos.push(Tempo { step: 16, bpm: 177 });
    p.tracks[0].pan_lane.edit(20, Some(77));
    p.tracks[0].controls.push(Control {
        step: 5,
        message: ControlMessage::Cc(7, 30),
    });
    for mode in [Mode::Song, Mode::Pattern(0)] {
        let mut source = Engine::new(RATE, &p);
        let mut mixer = Engine::new(RATE, &p);
        let mut live = Engine::new(RATE, &p);
        let mut audible = false;
        for i in 0..boundary(24, RATE, &p) {
            let input = source.raw(&p, mode, true);
            let output = mixer.mix_frame(&p, mode, true, None, Some(input));
            audible |= output != [0.; 2];
            assert_eq!(output, live.frame(&p, mode, true), "{mode:?} at {i}");
            assert_eq!(mixer.step, live.step);
            assert_eq!(mixer.voice_end, 0);
        }
        assert!(audible);
    }
}

#[test]
fn sparse_voice_slots_keep_the_last_release_and_reuse_holes() {
    let mut p = Project::empty();
    p.tracks[0] = Track::new(Sound::Sample);
    p.tracks[0].sample = Some(
        Sample {
            rate: RATE,
            pcm: vec![18000; 64],
            right: vec![],
        }
        .into(),
    );
    p.tracks[0].sampler.mode = Playback::Loop;
    let mut e = Engine::new(RATE, &p);
    for key in 0..POLYPHONY as u8 {
        e.monitor(&p, 0, 0, key, 100);
    }
    assert_eq!(e.voice_end, POLYPHONY);
    for key in 0..POLYPHONY as u8 - 1 {
        e.monitor(&p, 0, 0, key, 0);
    }
    for _ in 0..RATE / 2 {
        e.raw(&p, Mode::Song, false);
    }
    assert_eq!(e.voice_end, POLYPHONY);
    assert_ne!(e.raw(&p, Mode::Song, false)[0], [0.; 2]);
    e.monitor(&p, 0, 0, 100, 100);
    assert_eq!(e.voices[0].live, Some((0, 100)));
    e.monitor(&p, 0, 0, POLYPHONY as u8 - 1, 0);
    for _ in 0..RATE / 2 {
        e.raw(&p, Mode::Song, false);
    }
    assert_eq!(e.voice_end, 1);
    e.reset(&p, 0);
    assert_eq!(e.voice_end, 0);
    assert_eq!(e.raw(&p, Mode::Song, false)[0], [0.; 2]);
}

/// User-requested analysis on the editor thread. Keep each attack in the new slice.
pub fn detect_hits(sample: &Sample, region: &mut Sampler) -> bool {
    let n = sample.pcm.len();
    let limit = region.slice_limit(n);
    if limit < 2 {
        return false;
    }
    let start = region.start as usize;
    let end = region.stop(n);
    let level = |i: usize| {
        sample.pcm[i]
            .unsigned_abs()
            .max(sample.right.get(i).map_or(0, |x| x.unsigned_abs())) as u32
    };
    let peak = (start..end).map(level).max().unwrap_or_default();
    if peak < 64 {
        return false;
    }
    let window = (sample.rate as usize / 250).max(1);
    let gap = sample.rate as usize / 25;
    let mut previous = 0;
    let mut last = None;
    let mut cuts = [0; 15];
    let mut count = 1;
    for a in (start..end).step_by(window) {
        let b = end.min(a + window);
        let current = (a..b).map(level).max().unwrap_or_default();
        if current >= peak / 10 && current > previous * 2 && last.is_none_or(|v| a >= v + gap) {
            let onset = (a..b).find(|&i| level(i) >= current / 5).unwrap_or(a);
            if last.is_some() {
                cuts[count - 1] = onset as u32;
                count += 1;
                if count == limit as usize {
                    break;
                }
            }
            last = Some(onset);
        }
        previous = current.max(previous * 3 / 4);
    }
    if count == 1 {
        return false;
    }
    region.slices = count as u8;
    region.cuts = Some(cuts);
    true
}

#[test]
fn live_velocity_uses_zone_gate_and_base_preview_ignores_map() {
    let mut p = Project::empty();
    let source = || {
        let mut t = Track::new(Sound::Sample);
        t.sample = Some(
            Sample {
                rate: 48000,
                pcm: vec![12000; 128],
                right: vec![],
            }
            .into(),
        );
        t
    };
    let mut t = source();
    t.add_zone(source()).unwrap();
    let z = &mut t.zones[0];
    z.low = 60;
    z.hard = 63;
    z.sampler.mode = Playback::PingPong;
    p.set_sound(0, t);
    let mut e = Engine::new(48000, &p);
    e.monitor(&p, 0, 1, 60, 63);
    for _ in 0..800 {
        e.frame(&p, Mode::Song, false);
    }
    assert_eq!(e.voices[0].zone, Some(0));
    assert_eq!(e.voices[0].age, 800);
    e.monitor(&p, 0, 1, 60, 0);
    assert_eq!(e.voices[0].length, 944);
    e.monitor(&p, 0, 1, 60, 64);
    assert_eq!(e.voices[1].zone, None);
    assert!(e.voices[1].live.is_none());
    e.preview_base(
        &p,
        Note {
            velocity: 40,
            ..Note::new(0, 0, 60, 1)
        },
    );
    assert_eq!(e.voices[2].zone, None);
    assert!(e.voices[2].length > 0 && e.voices[2].length <= 128);
}
