//! Trusted paths exist only for this session. Missing inserts keep their
//! positions so later automation always reaches the correct processor.
use super::*;
use crate::model::{Project, Track, MAX_EXTERNAL};

/// Preserve the original live delay-line budget for the entire channel.
pub(crate) const MAX_CHAIN_LATENCY: usize = 384_000;
pub(crate) type MixBlock = [f32; BLOCK];

#[derive(Clone, Default)]
pub struct Paths {
    pub instrument: Option<PathBuf>,
    pub effects: Vec<Option<PathBuf>>,
}
impl Paths {
    pub fn connected(&self, t: &Track) -> bool {
        t.active_instrument().is_some() && self.instrument.is_some()
            || t.active_inserts()
                .any(|(i, _)| self.effects.get(i).is_some_and(Option::is_some))
    }
}
struct Insert {
    slot: usize,
    session: Session,
    dry: Delay,
    mix: Delay<f32>,
}
pub struct ChannelChain {
    instrument: Option<Session>,
    instrument_delay: Delay,
    inserts: Vec<Insert>,
    latency: usize,
}
pub(crate) struct Delay<T = [f32; 2]> {
    samples: Vec<T>,
    cursor: usize,
    filled: usize,
}
impl<T: Copy + Default> Delay<T> {
    pub fn new(count: usize) -> Self {
        Self {
            samples: vec![T::default(); count],
            cursor: 0,
            filled: 0,
        }
    }
    pub fn reset(&mut self) {
        self.cursor = 0;
        self.filled = 0;
    }
    pub fn tick(&mut self, v: T) -> T {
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
            T::default()
        } else {
            old
        }
    }
}

impl ChannelChain {
    fn open(
        exe: &Path,
        t: &Track,
        paths: &Paths,
        rate: u32,
        partial: bool,
    ) -> Result<Option<Self>, String> {
        if t.external.len() > MAX_EXTERNAL {
            return Err("Too many external inserts.".into());
        }
        let instrument = match (t.active_instrument(), paths.instrument.as_ref()) {
            (Some(config), Some(path)) => {
                Some(Session::instrument(exe, path, rate, Some(config.clone()))?)
            }
            (Some(_), None) if !partial => {
                return Err("Reconnect or bypass the channel instrument.".into())
            }
            _ => None,
        };
        let mut latency = instrument.as_ref().map_or(0, |s| s.info.latency as usize);
        let instrument_delay = Delay::new(latency);
        let mut inserts = Vec::new();
        for (slot, config) in t.active_inserts() {
            let Some(path) = paths.effects.get(slot).and_then(Option::as_ref) else {
                if partial {
                    continue;
                }
                return Err(format!(
                    "Reconnect or bypass insert {} ({}).",
                    slot + 1,
                    config.name
                ));
            };
            let session = Session::spawn(exe, path, rate, Some(config.clone()))
                .map_err(|e| format!("Insert {} ({}): {e}", slot + 1, config.name))?;
            let delay = session.info.latency as usize;
            latency += delay;
            if latency > MAX_CHAIN_LATENCY {
                return Err(format!(
                    "Total channel delay exceeds {MAX_CHAIN_LATENCY} frames at insert {}.",
                    slot + 1
                ));
            }
            // The input to each insert already includes the upstream latency.
            // Delay its dry tap locally and its source-clock curve cumulatively.
            inserts.push(Insert {
                slot,
                session,
                dry: Delay::new(delay),
                mix: Delay::new(latency),
            });
        }
        if instrument.is_none() && inserts.is_empty() {
            return Ok(None);
        }
        Ok(Some(Self {
            instrument,
            instrument_delay,
            inserts,
            latency,
        }))
    }
    pub fn latency(&self) -> usize {
        self.latency
    }
    pub(crate) fn mix_count(&self) -> usize {
        self.inserts.last().map_or(0, |s| s.slot + 1)
    }
    pub(crate) fn process_mix(
        &mut self,
        input: &Audio,
        reset: bool,
        events: &[NoteEvent],
        mix: &[MixBlock],
    ) -> Result<Audio, String> {
        if reset {
            self.instrument_delay.reset();
        }
        let mut sum = *input;
        if let Some(s) = &mut self.instrument {
            let signal = s.process_notes(&SILENCE, reset, events)?;
            for (dst, synth) in sum.iter_mut().zip(signal) {
                let dry = self.instrument_delay.tick(*dst);
                *dst = [dry[0] + synth[0], dry[1] + synth[1]];
            }
        }
        for insert in &mut self.inserts {
            if reset {
                insert.mix.reset();
                insert.dry.reset();
            }
            let signal = insert
                .session
                .process(&sum, reset)
                .map_err(|e| format!("Insert {}: {e}", insert.slot + 1))?;
            for ((dst, wet), amount) in sum.iter_mut().zip(signal).zip(&mix[insert.slot]) {
                let dry = insert.dry.tick(*dst);
                let amount = insert.mix.tick(*amount);
                *dst = std::array::from_fn(|i| dry[i] * (1. - amount) + wet[i] * amount);
            }
        }
        Ok(sum)
    }
}

/// Compare position as well as state, since even bypassed slots have a curve.
#[derive(Clone)]
pub struct ChannelConfig {
    instrument: Option<MasterEffect>,
    effects: Vec<(usize, MasterEffect)>,
}
impl ChannelConfig {
    pub fn snapshot(track: &Track) -> Self {
        Self {
            instrument: track.active_instrument().cloned(),
            effects: track
                .active_inserts()
                .map(|(i, fx)| (i, fx.clone()))
                .collect(),
        }
    }
    pub fn matches(&self, track: &Track, identity: bool) -> bool {
        let same = |a: &MasterEffect, b: &MasterEffect| {
            if identity {
                a.id == b.id
                    && Arc::ptr_eq(&a.state, &b.state)
                    && Arc::ptr_eq(&a.parameters, &b.parameters)
            } else {
                a == b
            }
        };
        let inst = match (&self.instrument, track.active_instrument()) {
            (None, None) => true,
            (Some(a), Some(b)) => same(a, b),
            _ => false,
        };
        let mut effects = track.active_inserts();
        inst && self.effects.iter().all(|(i, fx)| {
            effects
                .next()
                .is_some_and(|(j, other)| *i == j && same(fx, other))
        }) && effects.next().is_none()
    }
}
pub struct Channels {
    pub(crate) chains: Vec<Option<ChannelChain>>,
    signature: Vec<ChannelConfig>,
    rate: u32,
}
impl Channels {
    /// Monitoring may omit disconnected processors. Never accept this bank for export.
    pub fn available(
        exe: &Path,
        p: &Project,
        paths: &[Paths],
        rate: u32,
    ) -> (Self, Vec<(usize, String)>) {
        let mut errors = Vec::new();
        let fallback = Paths::default();
        let chains = p
            .tracks
            .iter()
            .enumerate()
            .map(|(i, t)| {
                ChannelChain::open(exe, t, paths.get(i).unwrap_or(&fallback), rate, true)
                    .unwrap_or_else(|e| {
                        errors.push((i, e));
                        None
                    })
            })
            .collect();
        (
            Self {
                chains,
                signature: Vec::new(),
                rate,
            },
            errors,
        )
    }
    pub fn matches(&self, p: &Project, rate: u32) -> bool {
        self.rate == rate
            && self.signature.len() == p.tracks.len()
            && self
                .signature
                .iter()
                .zip(&p.tracks)
                .all(|(s, t)| s.matches(t, false))
    }
    pub fn open(exe: &Path, p: &Project, paths: &[Paths], rate: u32) -> Result<Self, String> {
        p.validate()?;
        let mut chains = Vec::new();
        let fallback = Paths::default();
        for (i, t) in p.tracks.iter().enumerate() {
            chains.push(
                ChannelChain::open(exe, t, paths.get(i).unwrap_or(&fallback), rate, false)
                    .map_err(|e| format!("Channel {}: {e}", i + 1))?,
            );
        }
        let signature = p.tracks.iter().map(ChannelConfig::snapshot).collect();
        Ok(Self {
            chains,
            signature,
            rate,
        })
    }
}
