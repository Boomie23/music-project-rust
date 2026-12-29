//! Instrument note scheduling and parallel channel latency compensation.
use super::*;
use crate::host::{
    channel::{Delay, MixBlock},
    ChannelChain, Channels, Live, Monitor, NoteEvent, MAX_EVENTS,
};

pub(super) type Inputs = [[f32; 2]; MAX_TRACKS];
/// The dry and wet signals meet inside each worker, before the mixer.
/// Send their blend on the source clock and compensate each stage's delay.
#[derive(Clone, Copy, Default)]
pub(super) struct Blend {
    base: f32,
    start: f32,
    slope: f32,
}
impl Blend {
    pub(super) fn set(&mut self, insert: &ExternalInsert, step: usize, duration: u64) {
        let wet = i16::from(insert.effect.wet);
        self.base = f32::from(wet) * 0.01;
        self.start = insert.mix.at(step, wet) * 0.01;
        self.slope = (insert.mix.at(step + 1, wet) * 0.01 - self.start) / duration.max(1) as f32;
    }
    fn amount(self, elapsed: Option<u64>) -> f32 {
        elapsed.map_or(self.base, |n| {
            (self.start + self.slope * n as f32).clamp(0., 1.)
        })
    }
}
pub(super) struct Events {
    lists: Vec<Vec<NoteEvent>>,
    offset: usize,
    overflow: bool,
    dirty: bool,
}
impl Events {
    pub fn new() -> Self {
        Self {
            lists: (0..MAX_TRACKS)
                .map(|_| Vec::with_capacity(MAX_EVENTS))
                .collect(),
            offset: 0,
            overflow: false,
            dirty: false,
        }
    }
    pub fn push(&mut self, track: usize, channel: u8, key: u8, velocity: u8) {
        self.dirty = true;
        let list = &mut self.lists[track];
        if list.len() < MAX_EVENTS {
            list.push(NoteEvent {
                channel,
                key,
                velocity,
                offset: self.offset as u8,
            });
        } else {
            self.overflow = true;
        }
    }
    pub fn advance(&mut self) {
        self.offset += 1;
        if self.offset == BLOCK {
            self.clear();
        }
    }
    pub fn clear(&mut self) {
        self.offset = 0;
        if self.dirty {
            for v in &mut self.lists {
                v.clear();
            }
            self.dirty = false;
        }
        self.overflow = false;
    }
}

struct Route<T> {
    processor: Option<T>,
    align: Delay,
}
pub struct LiveChannels {
    routes: Vec<Route<Live>>,
    pub latency: usize,
    markers: Vec<Option<(usize, u64)>>,
    frames: usize,
}
impl LiveChannels {
    pub fn prepare(channels: Channels, buffer: usize) -> (Self, Vec<Option<Monitor>>) {
        let (live, monitors): (Vec<_>, Vec<_>) = channels
            .chains
            .into_iter()
            .map(|p| {
                if let Some(chain) = p {
                    let (live, m) = Live::channel(chain, buffer);
                    (Some(live), Some(m))
                } else {
                    (None, None)
                }
            })
            .unzip();
        let latency = monitors
            .iter()
            .flatten()
            .map(|m| m.latency)
            .max()
            .unwrap_or(0);
        let routes = live
            .into_iter()
            .zip(&monitors)
            .map(|(processor, m)| Route {
                processor,
                align: Delay::new(latency - m.as_ref().map_or(0, |m| m.latency)),
            })
            .collect();
        (
            Self {
                routes,
                latency,
                markers: vec![None; latency],
                frames: 0,
            },
            monitors,
        )
    }
    // Delay mixer automation and metronome edges with the audio. The fill
    // counter invalidates old markers immediately on seek without clearing
    // a potentially large buffer on the audio thread.
    pub(super) fn clock(&mut self, marker: Option<(usize, u64)>) -> Option<(usize, u64)> {
        if self.latency == 0 {
            return marker;
        }
        let frame = self.frames;
        self.frames += 1;
        let old = std::mem::replace(&mut self.markers[frame % self.latency], marker);
        if frame < self.latency {
            None
        } else {
            old
        }
    }
    pub(super) fn priming(&self) -> bool {
        self.latency > 0 && self.frames <= self.latency
    }
    pub(super) fn reset(&mut self) {
        self.frames = 0;
        for route in &mut self.routes {
            route.align.reset();
            if let Some(host) = &mut route.processor {
                host.reset();
            }
        }
    }
    pub(super) fn process(
        &mut self,
        values: &mut Inputs,
        events: &Events,
        wet: &[[Blend; MAX_EXTERNAL]; MAX_TRACKS],
        elapsed: Option<u64>,
    ) {
        if events.overflow && events.offset + 1 == BLOCK {
            self.reset();
            *values = [[0.; 2]; MAX_TRACKS];
            return;
        }
        for (i, r) in self.routes.iter_mut().enumerate() {
            let mut v = values[i];
            if let Some(host) = &mut r.processor {
                v = host.process_notes(v, 100, &events.lists[i], |slot| {
                    wet[i][slot].amount(elapsed)
                });
            }
            values[i] = r.align.tick(v);
        }
    }
}

/// A second source clock runs ahead of the mix by the slowest channel.
/// Only one block plus delay lines are stored, even for long arrangements.
pub(super) struct Offline {
    ahead: Engine,
    routes: Vec<Route<ChannelChain>>,
    block: Vec<Inputs>,
    mixes: Vec<Vec<MixBlock>>,
    position: usize,
    remaining: u64,
    skip: usize,
}
impl Offline {
    pub fn new(
        p: &Project,
        frames: u64,
        channels: Option<Channels>,
    ) -> Result<Option<Self>, String> {
        if !p.uses_channels() {
            return Ok(None);
        }
        let channels = channels
            .filter(|s| s.matches(p, RATE))
            .ok_or("Reconnect channel plug-ins or explicitly bypass them before export.")?;
        let skip = channels
            .chains
            .iter()
            .flatten()
            .map(ChannelChain::latency)
            .max()
            .unwrap_or(0);
        let routes = channels
            .chains
            .into_iter()
            .map(|processor| {
                let align = Delay::new(skip - processor.as_ref().map_or(0, ChannelChain::latency));
                Route { processor, align }
            })
            .collect();
        Ok(Some(Self {
            routes,
            ahead: Engine::new(RATE, p),
            block: vec![[[0.; 2]; MAX_TRACKS]; BLOCK],
            mixes: p
                .tracks
                .iter()
                .map(|t| vec![[0.; BLOCK]; t.external.len()])
                .collect(),
            position: BLOCK,
            remaining: frames,
            skip,
        }))
    }
    pub fn next(
        this: &mut Option<Self>,
        p: &Project,
        mode: Mode,
    ) -> Result<Option<Inputs>, String> {
        let Some(bank) = this else { return Ok(None) };
        while bank.position == BLOCK {
            bank.ahead.events.clear();
            for (i, row) in bank.block.iter_mut().enumerate() {
                bank.ahead.events.offset = i;
                *row = if bank.remaining > 0 {
                    bank.remaining -= 1;
                    let row = bank.ahead.raw(p, mode, true);
                    let elapsed = bank.ahead.wet_elapsed(mode, true);
                    for (dst, blend) in bank.mixes.iter_mut().zip(&bank.ahead.blends) {
                        for (mix, curve) in dst.iter_mut().zip(blend) {
                            mix[i] = curve.amount(elapsed);
                        }
                    }
                    row
                } else {
                    [[0.; 2]; MAX_TRACKS]
                };
            }
            if bank.ahead.events.overflow {
                return Err("Too many simultaneous instrument events.".into());
            }
            for (i, route) in bank.routes.iter_mut().enumerate() {
                let dry = std::array::from_fn(|j| bank.block[j][i]);
                let output = if let Some(chain) = &mut route.processor {
                    chain.process_mix(&dry, false, &bank.ahead.events.lists[i], &bank.mixes[i])?
                } else {
                    dry
                };
                for (row, v) in bank.block.iter_mut().zip(output) {
                    row[i] = route.align.tick(v);
                }
            }
            bank.position = bank.skip.min(BLOCK);
            bank.skip -= bank.position;
        }
        let row = bank.block[bank.position];
        bank.position += 1;
        Ok(Some(row))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn delayed_bank(p: &Project, latency: usize) -> LiveChannels {
        LiveChannels {
            routes: p
                .tracks
                .iter()
                .map(|_| Route {
                    processor: None,
                    align: Delay::new(latency),
                })
                .collect(),
            latency,
            markers: vec![None; latency],
            frames: 0,
        }
    }

    #[test]
    fn recording_compensates_channel_delay_from_count_in_through_last_frame() {
        let mut p = Project::empty();
        p.tempo = 240;
        p.patterns[0].notes.push(Note::new(0, 0, 45, 2));
        p.patterns[0].notes.push(Note::new(1, 15, 48, 1));
        let latency = 4419;
        let mode = Mode::Pattern(0);
        for count_in in [true, false] {
            let baseline = CapturePlan::new(&p, 0, RATE, count_in, 12).unwrap();
            let plan = baseline.with_channel_latency(latency);
            assert_eq!(plan.beat(0), None);
            assert_eq!(plan.beat(latency), baseline.beat(0));
            let mut reference = Engine::new(RATE, &p);
            let mut e = Engine::new(RATE, &p);
            e.replace_channels(Some(delayed_bank(&p, latency)));
            let tape = Tape::new(RATE);
            let reference_tape = Tape::new(RATE);
            let start = plan.lead + plan.offset;
            let end = start + plan.length;
            for frame in 0..end + 8 {
                let input = if frame == start {
                    0.25
                } else if frame + 1 == end {
                    -0.5
                } else {
                    0.
                };
                let sample = e.capture_frame(&p, mode, plan, frame, input, &tape);
                let want = if frame < latency {
                    [0.; 2]
                } else {
                    reference.capture_frame(
                        &p,
                        mode,
                        baseline,
                        frame - latency,
                        0.,
                        &reference_tape,
                    )
                };
                assert_eq!(sample, want, "count-in {count_in}, frame {frame}");
            }
            assert_eq!(e.heard_position(0), plan.length as u64);
            assert_eq!(e.heard_position(300), plan.length as u64 - 300);
            let pcm = tape.read(plan.captured(end + 8));
            assert_eq!(pcm.len(), plan.length);
            assert_eq!(pcm[0], 8192);
            assert_eq!(pcm[plan.length - 1], -16384);
        }
    }
    #[test]
    fn roll_events_follow_swung_step_frames_tempo_map_and_resets() {
        let mut p = Project::empty();
        p.tempo = 197;
        p.tempos.push(Tempo { step: 2, bpm: 105 });
        p.swing = 61;
        p.tracks[0].instrument = Some(MasterEffect {
            id: "CLAP/probe".into(),
            name: "Timing probe".into(),
            state: Default::default(),
            parameters: Default::default(),
            wet: 100,
            bypass: false,
        });
        p.arrangement[0][0] = Some(0);
        p.patterns[0].notes = vec![
            Note {
                delay_ticks: 2,
                hits: 3,
                ..Note::new(0, 1, 42, 2)
            },
            Note {
                delay_ticks: 1,
                hits: 8,
                ..Note::new(0, 1, 45, 1)
            },
            Note::new(0, 1, 49, 1),
            Note {
                delay_ticks: 23,
                ..Note::new(0, 3, 52, 1)
            },
        ];
        p.validate().unwrap();
        for rate in [44100, RATE, 96000] {
            for mode in [Mode::Pattern(0), Mode::Song] {
                let at = |i| {
                    if mode == Mode::Song {
                        song_boundary(i, rate, &p)
                    } else {
                        boundary(i, rate, &p)
                    }
                };
                let sub = |i, t| at(i) + ((at(i + 1) - at(i)) * t + 12) / 24;
                let mut e = Engine::new(rate, &p);
                let mut events = vec![];
                for frame in 0..=at(4) {
                    let start = e.events.lists[0].len();
                    e.raw(&p, mode, true);
                    for event in &e.events.lists[0][start..] {
                        assert_eq!(event.offset, frame as u8);
                        events.push((frame, event.key, event.velocity));
                    }
                    e.events.advance();
                }
                for (key, ticks, end) in [
                    (42, &[2, 10, 18][..], 3),
                    (45, &[1, 4, 7, 10, 13, 16, 19, 22][..], 2),
                    (49, &[0][..], 2),
                    (52, &[23][..], 4),
                ] {
                    let mut expected = vec![];
                    for (i, &tick) in ticks.iter().enumerate() {
                        let step = if key == 52 { 3 } else { 1 };
                        expected.push((sub(step, tick), key, 100));
                        expected.push((
                            ticks.get(i + 1).map_or(at(end), |&t| sub(step, t)),
                            key,
                            0,
                        ));
                    }
                    let got = events
                        .iter()
                        .copied()
                        .filter(|v| v.1 == key)
                        .collect::<Vec<_>>();
                    assert_eq!(got, expected, "{rate} Hz, key {key}");
                }
                e.reset(&p, 1);
                e.raw(&p, mode, true);
                assert_ne!(e.pulse_at, u64::MAX);
                e.reset(&p, 5);
                for _ in 0..at(1) {
                    e.raw(&p, mode, true);
                    assert!(e.events.lists[0].is_empty());
                }
            }
        }
    }

    #[test]
    fn instrument_ties_retrigger_and_mapped_gate_use_sample_offsets() {
        let mut p = Project::empty();
        p.tempo = 193;
        p.swing = 31;
        p.tempos.push(Tempo { step: 16, bpm: 175 });
        p.tracks[0].instrument = Some(MasterEffect {
            id: "CLAP/probe".into(),
            name: "Note probe".into(),
            state: Default::default(),
            parameters: Default::default(),
            wet: 100,
            bypass: false,
        });
        p.tracks[0].note_channel = 14;
        p.arrangement[0][0] = Some(0);
        p.arrangement[0][1] = Some(1);
        p.patterns.push(Pattern::default());
        p.patterns[0].notes.push(Note {
            tie: Some(3),
            ..Note::new(0, 14, 60, 2)
        });
        p.patterns[1].notes.push(Note {
            tie: Some(3),
            ..Note::new(0, 0, 60, 2)
        });
        p.patterns[1].notes.push(Note {
            velocity: 91,
            ..Note::new(0, 2, 60, 1)
        });
        p.validate().unwrap();
        let mut e = Engine::new(RATE, &p);
        let mut notes = vec![];
        let at = |step| song_boundary(step, RATE, &p);
        for frame in 0..=at(19) {
            let start = e.events.lists[0].len();
            e.raw(&p, Mode::Song, true);
            for event in &e.events.lists[0][start..] {
                assert_eq!(event.offset, frame as u8);
                assert_eq!((event.channel, event.key), (14, 60));
                notes.push((frame, event.velocity));
            }
            e.events.advance();
        }
        assert_eq!(
            notes,
            [(at(14), 100), (at(18), 0), (at(18), 91), (at(19), 0)]
        );
        e.monitor(&p, 0, 9, 65, 112);
        e.reset(&p, 10);
        assert!(e.events.lists[0].is_empty());
        e.monitor(&p, 0, 9, 65, 0);
        assert!(e.events.lists[0].is_empty());
    }
    #[test]
    fn full_pattern_gate_releases_before_the_first_attack_of_each_loop() {
        let mut p = Project::empty();
        p.tempo = 237;
        p.tracks[0].instrument = Some(MasterEffect {
            id: "CLAP/probe".into(),
            name: "Loop probe".into(),
            state: Default::default(),
            parameters: Default::default(),
            wet: 100,
            bypass: false,
        });
        p.patterns[0].notes.push(Note::new(0, 0, 60, 16));
        p.arrangement[0][1] = Some(0);
        for mode in [Mode::Pattern(0), Mode::Song] {
            let mut e = Engine::new(RATE, &p);
            let start = if mode == Mode::Song { 16 } else { 0 };
            e.song_loop = Some((1, 2));
            e.reset(&p, start);
            let mut starts = 0;
            let mut held = false;
            for _ in 0..=boundary(32, RATE, &p) + 2 {
                let i = e.events.lists[0].len();
                e.raw(&p, mode, true);
                for n in &e.events.lists[0][i..] {
                    assert_eq!(held, n.velocity == 0);
                    held = n.velocity != 0;
                    starts += usize::from(held);
                }
                e.events.advance();
            }
            assert!(held && starts == 3);
        }
    }
    #[test]
    fn live_delay_preserves_automation_cc_click_and_repeated_seeks() {
        let mut p = Project::empty();
        p.tempo = 240;
        p.arrangement[0][0] = Some(0);
        p.patterns[0].notes.push(Note::new(0, 1, 55, 2));
        p.tracks[0].level_lane.edit(3, Some(12));
        p.tracks[0].pan_lane.edit(2, Some(-46));
        p.tracks[0].chain.push(EffectSlot::new(Processor::Tremolo));
        p.tracks[0].chain[0].mix_lane.edit(4, Some(5));
        p.tracks[0].controls.push(Control {
            step: 2,
            message: ControlMessage::Cc(7, 15),
        });
        let mut dry = Engine::new(RATE, &p);
        let mut delayed = Engine::new(RATE, &p);
        let latency = 4419;
        delayed.replace_channels(Some(delayed_bank(&p, latency)));
        for start in [0, 1, 0] {
            dry.reset(&p, start);
            delayed.reset(&p, start);
            dry.click = true;
            delayed.click = true;
            for frame in 0..19_000 {
                let got = delayed.frame(&p, Mode::Song, true);
                let want = if frame < latency {
                    [0.; 2]
                } else {
                    dry.frame(&p, Mode::Song, true)
                };
                assert_eq!(got, want, "start {start} frame {frame}");
            }
        }
    }
}
