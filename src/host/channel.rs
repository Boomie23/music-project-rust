//! Trusted paths exist only for this session. Missing inserts keep their
//! positions so later automation always reaches the correct processor.
use super::*;
use crate::model::{Project, Track, MAX_EXTERNAL};
use std::sync::mpsc;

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
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stage {
    Instrument,
    Insert(usize),
    Channel,
}
#[derive(Debug)]
pub struct HostIssue {
    pub stage: Stage,
    pub reason: String,
}

struct Insert {
    slot: usize,
    session: Option<Session>,
    dry: Delay,
    mix: Delay<f32>,
}
pub struct ChannelChain {
    issues: Option<mpsc::Sender<HostIssue>>,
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
        mut live: Option<&mut Vec<HostIssue>>,
    ) -> Result<Option<Self>, String> {
        if t.external.len() > MAX_EXTERNAL {
            return Err("Too many external inserts.".into());
        }
        let instrument = match (t.active_instrument(), paths.instrument.as_ref()) {
            (Some(config), Some(path)) => {
                match Session::instrument(exe, path, rate, Some(config.clone())) {
                    Ok(s) => Some(s),
                    Err(reason) => match &mut live {
                        Some(issues) => {
                            issues.push(HostIssue {
                                stage: Stage::Instrument,
                                reason,
                            });
                            None
                        }
                        None => return Err(reason),
                    },
                }
            }
            (Some(_), None) if live.is_none() => {
                return Err("Reconnect or bypass the channel instrument.".into())
            }
            _ => None,
        };
        let mut latency = instrument.as_ref().map_or(0, |s| s.info.latency as usize);
        let instrument_delay = Delay::new(latency);
        let mut inserts = Vec::new();
        for (slot, config) in t.active_inserts() {
            let Some(path) = paths.effects.get(slot).and_then(Option::as_ref) else {
                if live.is_some() {
                    continue;
                }
                return Err(format!(
                    "Reconnect or bypass insert {} ({}).",
                    slot + 1,
                    config.name
                ));
            };
            let opened =
                Session::spawn(exe, path, rate, Some(config.clone())).and_then(|session| {
                    if latency + session.info.latency as usize > MAX_CHAIN_LATENCY {
                        Err(format!(
                            "Total channel delay exceeds {MAX_CHAIN_LATENCY} frames."
                        ))
                    } else {
                        Ok(session)
                    }
                });
            let session = match opened {
                Ok(s) => s,
                Err(reason) => match &mut live {
                    Some(issues) => {
                        issues.push(HostIssue {
                            stage: Stage::Insert(slot),
                            reason,
                        });
                        continue;
                    }
                    None => return Err(format!("Insert {} ({}): {reason}", slot + 1, config.name)),
                },
            };
            let delay = session.info.latency as usize;
            latency += delay;
            // The input to each insert already includes the upstream latency.
            // Delay its dry tap locally and its source-clock curve cumulatively.
            inserts.push(Insert {
                slot,
                session: Some(session),
                dry: Delay::new(delay),
                mix: Delay::new(latency),
            });
        }
        if instrument.is_none() && inserts.is_empty() {
            return Ok(None);
        }
        Ok(Some(Self {
            issues: None,
            instrument,
            instrument_delay,
            inserts,
            latency,
        }))
    }
    pub fn latency(&self) -> usize {
        self.latency
    }
    // Both endpoints are outside the device callback. Only failed sessions
    // post a message, once, and the UI chooses when to offer a retry.
    pub(crate) fn report_live_issues(&mut self) -> mpsc::Receiver<HostIssue> {
        let (tx, rx) = mpsc::channel();
        self.issues = Some(tx);
        rx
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
        let instrument = self
            .instrument
            .as_mut()
            .map(|s| s.process_notes(&SILENCE, reset, events));
        if instrument.is_some() || !self.instrument_delay.samples.is_empty() {
            let signal = match instrument {
                Some(Ok(signal)) => signal,
                Some(Err(reason)) => {
                    let Some(tx) = &self.issues else {
                        return Err(reason);
                    };
                    self.instrument = None;
                    let _ = tx.send(HostIssue {
                        stage: Stage::Instrument,
                        reason,
                    });
                    SILENCE
                }
                None => SILENCE,
            };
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
            let result = insert.session.as_mut().map(|s| s.process(&sum, reset));
            let signal = match result {
                Some(Ok(signal)) => signal,
                failed => {
                    if let Some(Err(reason)) = failed {
                        let Some(tx) = &self.issues else {
                            return Err(format!("Insert {}: {reason}", insert.slot + 1));
                        };
                        insert.session = None;
                        let _ = tx.send(HostIssue {
                            stage: Stage::Insert(insert.slot),
                            reason,
                        });
                    }
                    // Retain the failed stage's latency until a new setup
                    // replaces this one, preserving downstream automation.
                    for frame in &mut sum {
                        *frame = insert.dry.tick(*frame);
                    }
                    continue;
                }
            };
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
    ) -> (Self, Vec<(usize, HostIssue)>) {
        let mut errors = Vec::new();
        let fallback = Paths::default();
        let chains = p
            .tracks
            .iter()
            .enumerate()
            .map(|(i, t)| {
                let mut issues = Vec::new();
                let chain = ChannelChain::open(
                    exe,
                    t,
                    paths.get(i).unwrap_or(&fallback),
                    rate,
                    Some(&mut issues),
                )
                .unwrap_or_else(|reason| {
                    issues.push(HostIssue {
                        stage: Stage::Channel,
                        reason,
                    });
                    None
                });
                errors.extend(issues.into_iter().map(|issue| (i, issue)));
                chain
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
                ChannelChain::open(exe, t, paths.get(i).unwrap_or(&fallback), rate, None)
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
