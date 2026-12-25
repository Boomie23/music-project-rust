//! Session-only paths. Projects store plugin identity and state, never code paths.
use super::*;
use crate::model::{Project, Track};

#[derive(Clone, Default)]
pub struct Paths {
    pub instrument: Option<PathBuf>,
    pub effect: Option<PathBuf>,
}

pub struct Pair {
    instrument: Option<Session>,
    effect: Option<Session>,
    instrument_delay: Delay,
    effect_delay: Delay,
    mix_delay: Delay,
    wet: u8,
}

pub(crate) struct Delay {
    samples: Vec<[f32; 2]>,
    cursor: usize,
    filled: usize,
}
impl Delay {
    pub fn new(count: usize) -> Self {
        Self {
            samples: vec![[0.; 2]; count],
            cursor: 0,
            filled: 0,
        }
    }
    pub fn reset(&mut self) {
        self.cursor = 0;
        self.filled = 0;
    }
    pub fn tick(&mut self, v: [f32; 2]) -> [f32; 2] {
        if self.samples.is_empty() {
            return v;
        }
        let old = std::mem::replace(&mut self.samples[self.cursor], v);
        self.cursor += 1;
        if self.cursor == self.samples.len() {
            self.cursor = 0;
        }
        if self.filled < self.samples.len() {
            self.filled += 1;
            [0.; 2]
        } else {
            old
        }
    }
}
impl Pair {
    pub fn open(exe: &Path, t: &Track, paths: &Paths, rate: u32) -> Result<Option<Self>, String> {
        let instrument = t
            .active_instrument()
            .map(|config| {
                let path = paths
                    .instrument
                    .as_ref()
                    .ok_or("Reconnect or bypass the channel instrument.")?;
                Session::instrument(exe, path, rate, Some(config.clone()))
            })
            .transpose()?;
        let fx = t.active_plugin_fx();
        let effect = fx
            .map(|config| {
                let path = paths
                    .effect
                    .as_ref()
                    .ok_or("Reconnect or bypass the channel effect.")?;
                Session::spawn(exe, path, rate, Some(config.clone()))
            })
            .transpose()?;
        if instrument.is_none() && effect.is_none() {
            return Ok(None);
        }
        let delay =
            |s: &Option<Session>| Delay::new(s.as_ref().map_or(0, |h| h.info.latency as usize));
        Ok(Some(Self {
            mix_delay: Delay::new(if effect.is_some() {
                instrument.as_ref().map_or(0, |s| s.info.latency as usize)
                    + effect.as_ref().map_or(0, |s| s.info.latency as usize)
            } else {
                0
            }),
            instrument_delay: delay(&instrument),
            effect_delay: delay(&effect),
            instrument,
            effect,
            wet: fx.map_or(100, |e| e.wet),
        }))
    }
    pub fn latency(&self) -> usize {
        self.instrument_delay.samples.len() + self.effect_delay.samples.len()
    }
    pub fn process(
        &mut self,
        input: &Audio,
        reset: bool,
        events: &[NoteEvent],
    ) -> Result<Audio, String> {
        self.process_mix(input, reset, events, &[f32::from(self.wet) * 0.01; BLOCK])
    }
    pub(crate) fn process_mix(
        &mut self,
        input: &Audio,
        reset: bool,
        events: &[NoteEvent],
        mix: &[f32; BLOCK],
    ) -> Result<Audio, String> {
        if reset {
            self.mix_delay.reset();
            self.instrument_delay.reset();
            self.effect_delay.reset();
        }
        let mut sum = *input;
        if let Some(s) = &mut self.instrument {
            let signal = s.process_notes(&SILENCE, reset, events)?;
            for (dst, synth) in sum.iter_mut().zip(signal) {
                let dry = self.instrument_delay.tick(*dst);
                *dst = [dry[0] + synth[0], dry[1] + synth[1]];
            }
        }
        if let Some(s) = &mut self.effect {
            let signal = s.process(&sum, reset)?;
            for ((dst, wet), amount) in sum.iter_mut().zip(signal).zip(mix) {
                let dry = self.effect_delay.tick(*dst);
                let amount = self.mix_delay.tick([*amount, 0.])[0];
                *dst = std::array::from_fn(|i| dry[i] * (1. - amount) + wet[i] * amount);
            }
        }
        Ok(sum)
    }
}

pub struct Channels {
    pub(crate) pairs: Vec<Option<Pair>>,
    signature: Vec<(Option<MasterEffect>, Option<MasterEffect>)>,
    rate: u32,
}
impl Channels {
    /// Only live monitoring may run a partial setup. A broken channel must
    /// not prevent healthy channels from performing. Never use for export.
    pub fn available(
        exe: &Path,
        p: &Project,
        paths: &[Paths],
        rate: u32,
    ) -> (Self, Vec<(usize, String)>) {
        let mut errors = Vec::new();
        let mut pairs = Vec::new();
        for (i, t) in p.tracks.iter().enumerate() {
            let paths = paths.get(i).cloned().unwrap_or_default();
            let mut active = t.clone();
            if paths.instrument.is_none() {
                active.instrument = None;
            }
            if paths.effect.is_none() {
                active.plugin_fx = None;
            }
            pairs.push(Pair::open(exe, &active, &paths, rate).unwrap_or_else(|e| {
                errors.push((i, e));
                None
            }));
        }
        (
            Self {
                pairs,
                signature: Vec::new(),
                rate,
            },
            errors,
        )
    }
    pub fn matches(&self, p: &Project, rate: u32) -> bool {
        self.rate == rate
            && self.signature.len() == p.tracks.len()
            && self.signature.iter().zip(&p.tracks).all(|((a, b), t)| {
                a.as_ref() == t.active_instrument() && b.as_ref() == t.active_plugin_fx()
            })
    }
    pub fn open(exe: &Path, p: &Project, paths: &[Paths], rate: u32) -> Result<Self, String> {
        p.validate()?;
        let mut pairs = Vec::new();
        for (i, t) in p.tracks.iter().enumerate() {
            pairs.push(
                Pair::open(exe, t, paths.get(i).unwrap_or(&Paths::default()), rate)
                    .map_err(|e| format!("Channel {}: {e}", i + 1))?,
            );
        }
        let signature = p
            .tracks
            .iter()
            .map(|t| {
                (
                    t.active_instrument().cloned(),
                    t.active_plugin_fx().cloned(),
                )
            })
            .collect();
        Ok(Self {
            pairs,
            signature,
            rate,
        })
    }
}
