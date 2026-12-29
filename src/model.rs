use serde::{Deserialize, Serialize};
use std::io::Write;
use std::path::Path;
use std::sync::Arc;

pub const MAX_TRACKS: usize = 16;
pub const LANES: usize = 32;
pub const BARS: usize = 128;
pub const STEPS: u8 = 16;
pub const MAX_BARS: u8 = 8;
pub const MAX_NOTES: usize = 4096;
pub const VERSION: u8 = 13;
pub const SECTION_NAME_LIMIT: usize = 32;
/// Timing resolution inside one sixteenth note (96 ticks per quarter).
pub const TICKS_PER_STEP: u8 = 24;
pub const HIT_COUNTS: [u8; 6] = [1, 2, 3, 4, 6, 8];
pub const MAX_EXTERNAL: usize = 10;
pub const MAX_EFFECTS: usize = 10;
pub const MAX_AUDIO_CLIPS: usize = 512;
pub const AUDIO_CLOCK: u32 = 48_000;
pub const MAX_ZONES: usize = 15;
pub const SONG_STEPS: usize = BARS * STEPS as usize;
pub const MAX_CONTROLS: usize = 32768;

#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
pub struct Tempo {
    pub step: usize,
    pub bpm: u16,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Section {
    pub bar: usize,
    pub name: String,
}

impl Section {
    fn valid(&self) -> bool {
        self.bar < BARS
            && !self.name.is_empty()
            && self.name == self.name.trim()
            && !self.name.chars().any(char::is_control)
            && self.name.chars().count() <= SECTION_NAME_LIMIT
    }
}

#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
pub struct Meter {
    pub step: usize,
    pub beats: u8,
    pub unit: u8,
}
impl Meter {
    fn valid(self) -> bool {
        self.step <= SONG_STEPS && self.beats > 0 && matches!(self.unit, 1 | 2 | 4 | 8 | 16)
    }
}

fn edit_marker<T: PartialEq>(
    markers: &mut Vec<T>,
    step: usize,
    key: impl Fn(&T) -> usize,
    value: Option<T>,
) -> bool {
    match (markers.binary_search_by_key(&step, key), value) {
        (Ok(i), Some(v)) if markers[i] != v => markers[i] = v,
        (Err(i), Some(v)) => markers.insert(i, v),
        (Ok(i), None) => {
            markers.remove(i);
        }
        _ => return false,
    }
    true
}

impl Default for Meter {
    fn default() -> Self {
        Self {
            step: 0,
            beats: 4,
            unit: 4,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
pub struct Control {
    pub step: usize,
    pub message: ControlMessage,
}
#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
pub enum ControlMessage {
    Cc(u8, u8),
    Bend(u16),
}
pub const MAX_PATTERNS: usize = 128;
pub const PATTERN_NAME_LIMIT: usize = 48;
pub const PATTERN_COLORS: usize = 8;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Sound {
    Kick,
    Snare,
    Clap,
    Hat,
    OpenHat,
    Rim,
    Bass,
    Keys,
    Pluck,
    Pad,
    Saw,
    Bell,
    Marimba,
    Organ,
    Flute,
    Strings,
    Sample,
    Sub808,
    Punch808,
    Dirt808,
    Kick808,
    Snare808,
    Clap808,
    Hat808,
    Open808,
    Cowbell808,
    FingerBass,
    TinePiano,
    MutedGuitar,
    PulseLead,
    BrightPiano,
    Harp,
    Vibraphone,
    Clarinet,
    SoftBrass,
    ReeseBass,
}
pub const BANK: [Sound; 35] = [
    Sound::Kick,
    Sound::Snare,
    Sound::Clap,
    Sound::Hat,
    Sound::OpenHat,
    Sound::Rim,
    Sound::Bass,
    Sound::Keys,
    Sound::Pluck,
    Sound::Pad,
    Sound::Saw,
    Sound::Bell,
    Sound::Marimba,
    Sound::Organ,
    Sound::Flute,
    Sound::Strings,
    Sound::Sub808,
    Sound::Punch808,
    Sound::Dirt808,
    Sound::Kick808,
    Sound::Snare808,
    Sound::Clap808,
    Sound::Hat808,
    Sound::Open808,
    Sound::Cowbell808,
    Sound::FingerBass,
    Sound::TinePiano,
    Sound::MutedGuitar,
    Sound::PulseLead,
    Sound::BrightPiano,
    Sound::Harp,
    Sound::Vibraphone,
    Sound::Clarinet,
    Sound::SoftBrass,
    Sound::ReeseBass,
];
/// Bank indices in rack order. Keep the six percussion rows above the basses.
pub const KIT_808: [usize; 9] = [19, 20, 21, 22, 23, 24, 16, 17, 18];

impl Sound {
    fn default_choke(self) -> u8 {
        match self {
            Self::Hat808 | Self::Open808 => 7,
            Self::Sub808 | Self::Punch808 | Self::Dirt808 => 8,
            _ => 0,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Kick => "Deep Kick",
            Self::Snare => "Snare",
            Self::Clap => "Clap",
            Self::Hat => "Closed Hat",
            Self::OpenHat => "Open Hat",
            Self::Rim => "Rimshot",
            Self::Bass => "808 Bass",
            Self::Keys => "Soft Keys",
            Self::Pluck => "Glass Pluck",
            Self::Pad => "Air Pad",
            Self::Saw => "Saw Lead",
            Self::Bell => "Bell",
            Self::Marimba => "Marimba",
            Self::Organ => "Tonewheel Organ",
            Self::Flute => "Reed Flute",
            Self::Strings => "Warm Strings",
            Self::Sample => "Sample",
            Self::Sub808 => "808 Sub",
            Self::Punch808 => "808 Punch",
            Self::Dirt808 => "808 Dirt",
            Self::Kick808 => "808 Kick",
            Self::Snare808 => "808 Snare",
            Self::Clap808 => "808 Clap",
            Self::Hat808 => "808 Hat",
            Self::Open808 => "808 Open Hat",
            Self::Cowbell808 => "808 Cowbell",
            Self::FingerBass => "Finger Bass",
            Self::TinePiano => "Tine Piano",
            Self::MutedGuitar => "Muted Guitar",
            Self::PulseLead => "Pulse Lead",
            Self::BrightPiano => "Bright Piano",
            Self::Harp => "Harp",
            Self::Vibraphone => "Vibraphone",
            Self::Clarinet => "Clarinet",
            Self::SoftBrass => "Soft Brass",
            Self::ReeseBass => "Reese Bass",
        }
    }
    pub fn root(self) -> u8 {
        match self {
            Self::Sub808 | Self::Punch808 | Self::Dirt808 => 36,
            Self::Kick808 => 35,
            Self::Snare808 => 40,
            Self::Clap808 => 39,
            Self::Hat808 => 42,
            Self::Open808 => 46,
            Self::Cowbell808 => 56,
            Self::Bass | Self::Kick | Self::FingerBass | Self::ReeseBass => 36,
            Self::SoftBrass => 53,
            Self::Harp | Self::Vibraphone => 67,
            Self::MutedGuitar => 52,
            Self::Hat => 42,
            Self::OpenHat => 46,
            Self::Clap => 39,
            Self::Snare => 38,
            Self::Rim => 37,
            Self::Bell | Self::Pluck | Self::Flute => 72,
            _ => 60,
        }
    }
    pub fn melodic(self) -> bool {
        matches!(
            self,
            Self::Bass
                | Self::FingerBass
                | Self::TinePiano
                | Self::MutedGuitar
                | Self::PulseLead
                | Self::BrightPiano
                | Self::Harp
                | Self::Vibraphone
                | Self::Clarinet
                | Self::SoftBrass
                | Self::ReeseBass
                | Self::Sub808
                | Self::Punch808
                | Self::Dirt808
                | Self::Keys
                | Self::Pluck
                | Self::Pad
                | Self::Saw
                | Self::Bell
                | Self::Marimba
                | Self::Organ
                | Self::Flute
                | Self::Strings
        )
    }
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Sample {
    pub rate: u32,
    pub pcm: Vec<i16>,
    /// Empty for mono, including older saves.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub right: Vec<i16>,
}
impl Sample {
    pub fn validate(&self) -> Result<(), &'static str> {
        if self.pcm.is_empty()
            || !self.right.is_empty() && self.right.len() != self.pcm.len()
            || !(8000..=192000).contains(&self.rate)
            || self.pcm.len() > 30 * self.rate as usize
        {
            return Err("Use equal-length channels at 8–192 kHz up to 30 seconds long.");
        }
        Ok(())
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Insert {
    pub eq: [i8; 3],
    pub threshold: i8,
    pub ratio: u8,
    pub attack: u8,
    pub release: u16,
    pub sidechain: Option<usize>,
    pub wet: u8,
    pub sends: [u8; 2],
}
impl Default for Insert {
    fn default() -> Self {
        Self {
            eq: [0; 3],
            threshold: -18,
            ratio: 1,
            attack: 8,
            release: 160,
            sidechain: None,
            wet: 100,
            sends: [0; 2],
        }
    }
}
impl Insert {
    fn valid(&self, index: usize, count: usize) -> bool {
        self.eq.iter().all(|v| (-12..=12).contains(v))
            && (-60..=0).contains(&self.threshold)
            && (1..=20).contains(&self.ratio)
            && (1..=100).contains(&self.attack)
            && (10..=1000).contains(&self.release)
            && self.sidechain.is_none_or(|i| i < count && i != index)
            && self.wet <= 100
            && self.sends.iter().all(|v| *v <= 100)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Point {
    pub step: usize,
    pub value: i16,
}

/// Absolute SONG positions. Interpolate from the fader at zero unless
/// the first point supplies an explicit starting value.
#[derive(Clone, Default, Debug, PartialEq, Serialize, Deserialize)]
pub struct Lane(pub Vec<Point>);
impl Lane {
    fn valid(&self, min: i16) -> bool {
        self.0.len() <= SONG_STEPS
            && self.0.windows(2).all(|p| p[0].step < p[1].step)
            && self
                .0
                .iter()
                .all(|p| p.step < SONG_STEPS && (min..=100).contains(&p.value))
    }
    pub fn edit(&mut self, step: usize, value: Option<i16>) {
        match (self.0.binary_search_by_key(&step, |p| p.step), value) {
            (Ok(i), Some(v)) => self.0[i].value = v,
            (Ok(i), None) => {
                self.0.remove(i);
            }
            (Err(i), Some(value)) => self.0.insert(i, Point { step, value }),
            _ => {}
        }
    }
    pub fn at(&self, step: usize, initial: i16) -> f32 {
        let n = self.0.partition_point(|p| p.step <= step);
        let a = self.0[..n].last().copied().unwrap_or(Point {
            step: 0,
            value: initial,
        });
        let Some(b) = self.0.get(n) else {
            return a.value as f32;
        };
        a.value as f32
            + (b.value - a.value) as f32 * (step - a.step) as f32 / (b.step - a.step) as f32
    }
}

#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
pub struct Envelope {
    pub enabled: bool,
    pub attack: u16,
    pub decay: u16,
    pub sustain: u8,
    pub release: u16,
}
impl Default for Envelope {
    fn default() -> Self {
        Self {
            enabled: false,
            attack: 5,
            decay: 150,
            sustain: 80,
            release: 200,
        }
    }
}
impl Envelope {
    fn valid(self) -> bool {
        self.attack <= 4000
            && self.decay <= 4000
            && self.sustain <= 100
            && (1..=6000).contains(&self.release)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Processor {
    Drive,
    HighPass,
    LowPass,
    Width,
    Crusher,
    Tremolo,
    SoftClip,
    AutoPan,
    Phaser,
}
impl Processor {
    pub const ALL: [Self; 9] = [
        Self::Drive,
        Self::HighPass,
        Self::LowPass,
        Self::Width,
        Self::Crusher,
        Self::Tremolo,
        Self::SoftClip,
        Self::AutoPan,
        Self::Phaser,
    ];
    pub fn name(self) -> &'static str {
        match self {
            Self::Drive => "Drive",
            Self::HighPass => "High-pass",
            Self::LowPass => "Low-pass",
            Self::Width => "Stereo width",
            Self::Crusher => "Bitcrusher",
            Self::Tremolo => "Tremolo",
            Self::SoftClip => "Soft clipper",
            Self::AutoPan => "Auto pan",
            Self::Phaser => "Phaser",
        }
    }
    pub fn range(self) -> std::ops::RangeInclusive<u16> {
        match self {
            Self::Drive | Self::SoftClip => 0..=30,
            Self::HighPass | Self::LowPass => 20..=20000,
            Self::Width => 0..=200,
            Self::Crusher => 2..=16,
            Self::Tremolo | Self::AutoPan => 1..=200,
            Self::Phaser => 1..=50,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct EffectSlot {
    pub kind: Processor,
    pub amount: u16,
    pub mix: u8,
    pub bypass: bool,
    #[serde(default, skip_serializing_if = "Lane::empty")]
    pub mix_lane: Lane,
}
impl Lane {
    fn empty(&self) -> bool {
        self.0.is_empty()
    }
}
impl EffectSlot {
    pub fn new(kind: Processor) -> Self {
        let amount = match kind {
            Processor::Drive | Processor::SoftClip => 6,
            Processor::HighPass => 120,
            Processor::LowPass => 3000,
            Processor::Width => 140,
            Processor::Crusher => 6,
            Processor::Tremolo => 40,
            Processor::AutoPan => 10,
            Processor::Phaser => 5,
        };
        Self {
            kind,
            amount,
            mix: 100,
            bypass: false,
            mix_lane: Lane::default(),
        }
    }
    fn valid(&self) -> bool {
        self.kind.range().contains(&self.amount) && self.mix <= 100 && self.mix_lane.valid(0)
    }
}

/// Internal insert slots only. External processors, channels and routing
/// never travel with a built-in effect chain.
#[cfg(windows)]
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ChainPreset {
    version: u8,
    slots: Vec<EffectSlot>,
}

#[cfg(windows)]
impl ChainPreset {
    pub fn from_slots(slots: &[EffectSlot]) -> Result<Self, String> {
        let preset = Self {
            version: 1,
            slots: slots.to_vec(),
        };
        preset.validate()?;
        Ok(preset)
    }

    fn validate(&self) -> Result<(), String> {
        if self.version != 1 || !(1..=MAX_EFFECTS).contains(&self.slots.len()) {
            return Err("Choose a version 1 chain with one to ten effects.".into());
        }
        if !self.slots.iter().all(EffectSlot::valid) {
            return Err("Invalid effect settings or wet mix automation.".into());
        }
        Ok(())
    }

    pub fn slots(&self) -> &[EffectSlot] {
        &self.slots
    }

    pub fn install(&self, destination: &mut Vec<EffectSlot>, append: bool) -> Result<(), String> {
        self.validate()?;
        if append {
            if destination.len() + self.slots.len() > MAX_EFFECTS {
                return Err("The combined chain would exceed ten slots.".into());
            }
            destination.extend_from_slice(&self.slots);
        } else {
            destination.clone_from(&self.slots);
        }
        Ok(())
    }

    pub fn save(&self, path: &Path) -> Result<(), String> {
        self.validate()?;
        atomic_write(path, |out| write_portable(out, self))
    }

    pub fn load(path: &Path) -> Result<Self, String> {
        let f = std::fs::File::open(path).map_err(err)?;
        if f.metadata().map_err(err)?.len() > 1024 * 1024 {
            return Err("Effect chain exceeds 1 MB.".into());
        }
        let preset: Self = serde_json::from_reader(std::io::BufReader::new(f)).map_err(err)?;
        preset.validate()?;
        Ok(preset)
    }
}

/// A plug-in and its automation are one item, even across a reorder.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ExternalInsert {
    pub effect: MasterEffect,
    #[serde(default, skip_serializing_if = "Lane::empty")]
    pub mix: Lane,
}
impl ExternalInsert {
    pub fn new(effect: MasterEffect) -> Self {
        Self {
            effect,
            mix: Lane::default(),
        }
    }
    pub fn active(&self) -> Option<&MasterEffect> {
        let fx = &self.effect;
        (!fx.bypass && (fx.wet != 0 || !self.mix.0.is_empty())).then_some(fx)
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Track {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub instrument: Option<MasterEffect>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub external: Vec<ExternalInsert>,
    // Read the two v9 fields without building a second copy of embedded audio.
    #[serde(default, skip_serializing, rename = "plugin_fx")]
    legacy_fx: Option<MasterEffect>,
    #[serde(default, skip_serializing, rename = "plugin_mix")]
    legacy_mix: Lane,
    #[serde(default)]
    pub note_channel: u8,
    /// None feeds the master. Otherwise the post-fader output feeds a channel.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub output: Option<usize>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub chain: Vec<EffectSlot>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub zones: Vec<Zone>,
    #[serde(default, skip_serializing_if = "Sampler::unchanged")]
    pub sampler: Sampler,
    #[serde(default)]
    pub envelope: Envelope,
    #[serde(default)]
    pub insert: Insert,
    #[serde(default)]
    pub level_lane: Lane,
    #[serde(default)]
    pub pan_lane: Lane,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub midi_program: Option<u8>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub controls: Vec<Control>,
    pub name: String,
    #[serde(default)]
    pub custom_name: bool,
    pub sound: Sound,
    pub sample: Option<Arc<Sample>>,
    pub level: u8,
    pub pan: i8,
    pub tune: i8,
    pub decay: u8,
    pub cutoff: u8,
    pub echo: u8,
    #[serde(default)]
    pub choke: u8,
    pub mute: bool,
    pub solo: bool,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Playback {
    #[default]
    OneShot,
    Gate,
    Loop,
    PingPong,
}
impl Playback {
    pub fn repeats(self) -> bool {
        matches!(self, Self::Loop | Self::PingPong)
    }
}

/// Non-destructive range in source frames. The end is exclusive and an
/// omitted end follows the full source through time stretching.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Sampler {
    pub root: u8,
    pub start: u32,
    pub end: Option<u32>,
    pub reverse: bool,
    pub mode: Playback,
    pub slices: u8,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cuts: Option<[u32; 15]>,
}
impl Default for Sampler {
    fn default() -> Self {
        Self {
            root: 60,
            start: 0,
            end: None,
            reverse: false,
            mode: Playback::OneShot,
            slices: 1,
            cuts: None,
        }
    }
}
impl Sampler {
    fn unchanged(&self) -> bool {
        *self == Self::default()
    }
    pub fn stop(self, frames: usize) -> usize {
        self.end.map_or(frames, |end| end as usize)
    }
    pub fn slice_limit(self, frames: usize) -> u8 {
        self.stop(frames)
            .saturating_sub(self.start as usize)
            .min(16)
            .min(108u8.saturating_sub(self.root) as usize) as u8
    }
    pub fn slice_boundary(&self, frames: usize, i: u8) -> usize {
        if i > 0 && i < self.slices {
            if let Some(cuts) = self.cuts.as_ref() {
                return cuts[i as usize - 1] as usize;
            }
        }
        let start = self.start as usize;
        start + (self.stop(frames) - start) * i as usize / self.slices as usize
    }
    pub fn move_cut(&mut self, frames: usize, i: u8, pos: u32) {
        if i == 0 || i >= self.slices {
            return;
        }
        let lo = self.slice_boundary(frames, i - 1) as u32 + 1;
        let hi = self.slice_boundary(frames, i + 1) as u32 - 1;
        if self.cuts.is_none() {
            let mut cuts = [0; 15];
            for j in 1..self.slices {
                cuts[j as usize - 1] = self.slice_boundary(frames, j) as u32;
            }
            self.cuts = Some(cuts);
        }
        self.cuts.as_mut().unwrap()[i as usize - 1] = pos.clamp(lo, hi);
    }
    fn valid(self, sample: Option<&Sample>) -> bool {
        let Some(sample) = sample else {
            return self.unchanged();
        };
        let end = self.stop(sample.pcm.len());
        (12..=107).contains(&self.root)
            && (self.start as usize) < end
            && end <= sample.pcm.len()
            && (1..=self.slice_limit(sample.pcm.len())).contains(&self.slices)
            && self.cuts.is_none_or(|cuts| {
                self.slices > 1
                    && cuts[self.slices as usize - 1..].iter().all(|&x| x == 0)
                    && (0..self.slices).all(|i| {
                        self.slice_boundary(sample.pcm.len(), i)
                            < self.slice_boundary(sample.pcm.len(), i + 1)
                    })
            })
    }
    pub fn rescale(&mut self, old: usize, new: usize) {
        if old == 0 || new == 0 {
            return;
        }
        let scale = |v: u32| ((u64::from(v) * new as u64 + old as u64 / 2) / old as u64) as u32;
        self.start = scale(self.start).min(new as u32 - 1);
        self.end = self.end.map(|v| scale(v).clamp(self.start + 1, new as u32));
        self.slices = self.slices.min(self.slice_limit(new));
        if let Some(mut cuts) = self.cuts.take() {
            let mut last = self.start;
            for i in 1..self.slices {
                let high = self.stop(new) as u32 - u32::from(self.slices - i);
                last = scale(cuts[i as usize - 1]).clamp(last + 1, high);
                cuts[i as usize - 1] = last;
            }
            cuts[self.slices as usize - 1..].fill(0);
            if self.slices > 1 {
                self.cuts = Some(cuts);
            }
        }
    }
}
/// First match wins. The original source handles any notes outside the map.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Zone {
    pub name: String,
    pub sample: Arc<Sample>,
    pub sampler: Sampler,
    pub low: u8,
    pub high: u8,
    pub soft: u8,
    pub hard: u8,
}
impl Zone {
    fn valid(&self) -> bool {
        !self.name.trim().is_empty()
            && self.name.len() <= 512
            && (12..=107).contains(&self.low)
            && (self.low..=107).contains(&self.high)
            && (1..=127).contains(&self.soft)
            && (self.soft..=127).contains(&self.hard)
            && self.sample.validate().is_ok()
            && self.sampler.slices == 1
            && self.sampler.valid(Some(&self.sample))
    }

    pub fn matches(&self, key: u8, velocity: u8) -> bool {
        (self.low..=self.high).contains(&key) && (self.soft..=self.hard).contains(&velocity)
    }
}

fn valid_zones(zones: &[Zone], sound: Sound) -> bool {
    zones.is_empty()
        || (sound == Sound::Sample && zones.len() <= MAX_ZONES && zones.iter().all(Zone::valid))
}

impl Track {
    pub fn active_instrument(&self) -> Option<&MasterEffect> {
        self.instrument.as_ref().filter(|s| !s.bypass)
    }
    pub fn active_inserts(&self) -> impl Iterator<Item = (usize, &MasterEffect)> {
        self.external
            .iter()
            .enumerate()
            .filter_map(|(i, s)| Some((i, s.active()?)))
    }
    fn plugins(&self) -> impl Iterator<Item = &MasterEffect> {
        self.instrument
            .iter()
            .chain(self.external.iter().map(|s| &s.effect))
    }
    pub fn zone_index(&self, key: u8, velocity: u8) -> Option<usize> {
        self.zones.iter().position(|z| z.matches(key, velocity))
    }

    pub fn source(&self, zone: Option<usize>) -> Option<&Sample> {
        match zone {
            Some(i) => self.zones.get(i).map(|z| z.sample.as_ref()),
            None => self.sample.as_deref(),
        }
    }

    pub fn region(&self, zone: Option<usize>) -> &Sampler {
        zone.and_then(|i| self.zones.get(i))
            .map_or(&self.sampler, |z| &z.sampler)
    }

    pub fn add_zone(&mut self, source: Track) -> Result<usize, String> {
        if self.sound != Sound::Sample || self.sample.is_none() {
            return Err("Load a base sample first.".into());
        }
        if self.zones.len() >= MAX_ZONES {
            return Err("All 15 additional sample slots are in use.".into());
        }
        let next = self
            .zones
            .last()
            .map_or(self.root().saturating_add(self.sampler.slices), |z| {
                z.high.saturating_add(1)
            });
        let key = (12..=107)
            .cycle()
            .skip(next.saturating_sub(12) as usize)
            .take(96)
            .find(|&k| self.zones.iter().all(|z| !(z.low..=z.high).contains(&k)))
            .unwrap_or(self.root());
        let zone = Zone {
            name: source.name,
            sample: source.sample.ok_or("Choose a WAV to add a zone.")?,
            sampler: Sampler {
                root: key,
                ..Default::default()
            },
            low: key,
            high: key,
            soft: 1,
            hard: 127,
        };
        if !zone.valid() {
            return Err("Invalid sample zone.".into());
        }
        self.zones.push(zone);
        Ok(self.zones.len() - 1)
    }

    pub fn root(&self) -> u8 {
        if self.sound == Sound::Sample {
            self.sampler.root
        } else {
            self.sound.root()
        }
    }
    pub fn keyboard_root(&self) -> u8 {
        let root = self.root();
        if root > 95 {
            root - 12
        } else {
            root
        }
    }
    pub fn new(sound: Sound) -> Self {
        Self {
            zones: vec![],
            sampler: Sampler::default(),
            envelope: Envelope::default(),
            insert: Insert::default(),
            chain: vec![],
            output: None,
            instrument: None,
            external: Vec::new(),
            legacy_fx: None,
            legacy_mix: Lane::default(),
            note_channel: 0,
            level_lane: Lane::default(),
            pan_lane: Lane::default(),
            midi_program: None,
            controls: vec![],
            name: sound.name().into(),
            custom_name: false,
            sound,
            sample: None,
            level: match sound {
                Sound::Keys | Sound::Pad | Sound::Strings | Sound::Organ => 41,
                Sound::Pluck | Sound::Bell | Sound::Marimba | Sound::Flute => 48,
                Sound::Hat | Sound::OpenHat | Sound::Clap => 56,
                Sound::Hat808 | Sound::Open808 | Sound::Cowbell808 => 48,
                Sound::Clap808 | Sound::Snare808 => 62,
                Sound::Dirt808 => 66,
                Sound::FingerBass => 72,
                Sound::TinePiano => 44,
                Sound::MutedGuitar => 56,
                Sound::PulseLead => 45,
                Sound::BrightPiano | Sound::Vibraphone => 48,
                Sound::Clarinet | Sound::SoftBrass => 43,
                Sound::Harp => 54,
                Sound::ReeseBass => 63,
                _ => 78,
            },
            pan: 0,
            tune: 0,
            decay: 50,
            cutoff: 100,
            echo: if sound.melodic()
                && !matches!(
                    sound,
                    Sound::Bass
                        | Sound::Sub808
                        | Sound::Punch808
                        | Sound::Dirt808
                        | Sound::FingerBass
                        | Sound::ReeseBass
                        | Sound::MutedGuitar
                ) {
                18
            } else {
                0
            },
            choke: sound.default_choke(),
            mute: false,
            solo: false,
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Note {
    #[serde(default)]
    pub delay_ticks: u8,
    #[serde(default = "one_hit")]
    pub hits: u8,
    #[serde(default)]
    pub slide: i8,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tie: Option<u32>,
    pub track: usize,
    pub step: u8,
    pub key: u8,
    pub len: u8,
    pub velocity: u8,
}
fn one_hit() -> u8 {
    1
}

impl Note {
    pub fn timed(self) -> bool {
        self.delay_ticks != 0 || self.hits != 1
    }

    pub fn valid_timing(self) -> bool {
        HIT_COUNTS.contains(&self.hits)
            && self.delay_ticks < TICKS_PER_STEP / self.hits
            && (self.tie.is_none() || !self.timed())
    }

    /// Hit positions within the first step. The final hit uses the rest
    /// of the original gate. No hit crosses into the next step.
    pub fn pulses(self) -> impl Iterator<Item = u8> {
        let stride = TICKS_PER_STEP / self.hits;
        (0..self.hits).map(move |i| self.delay_ticks + i * stride)
    }

    pub fn tick_offset(span: u64, tick: u8) -> u64 {
        (span * u64::from(tick) + u64::from(TICKS_PER_STEP / 2)) / u64::from(TICKS_PER_STEP)
    }

    pub fn new(track: usize, step: u8, key: u8, len: u8) -> Self {
        Self {
            delay_ticks: 0,
            hits: 1,
            slide: 0,
            tie: None,
            track,
            step,
            key,
            len,
            velocity: 100,
        }
    }
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Pattern {
    // Optional presentation metadata. A missing label uses the pattern number.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<u8>,
    #[serde(default = "one_bar")]
    pub bars: u8,
    pub notes: Vec<Note>,
}
fn one_bar() -> u8 {
    1
}
impl Default for Pattern {
    fn default() -> Self {
        Self {
            name: String::new(),
            color: None,
            bars: 1,
            notes: Vec::new(),
        }
    }
}
impl Pattern {
    pub fn label(&self, id: usize) -> String {
        if self.name.is_empty() {
            format!("Pattern {:02}", id + 1)
        } else {
            self.name.clone()
        }
    }

    pub fn steps(&self) -> u8 {
        self.bars * STEPS
    }

    pub fn pad(&mut self, track: usize, step: u8, key: u8, on: bool) {
        let had = self
            .notes
            .iter()
            .any(|n| n.track == track && n.step == step);
        if !on {
            self.notes.retain(|n| n.track != track || n.step != step);
        } else if !had && step < self.steps() && self.notes.len() < MAX_NOTES {
            self.notes.push(Note::new(track, step, key, 1))
        }
    }
    pub fn at(&self, track: usize, step: u8) -> bool {
        self.notes
            .iter()
            .any(|n| n.track == track && n.step == step)
    }
}
pub const STATE_LIMIT: usize = 4 * 1024 * 1024;
pub const CONTROL_LIMIT: usize = 512;
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct EffectValue {
    pub id: u32,
    pub normalized: f64,
}
/// Describes the desired effect. A path is never a project property.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MasterEffect {
    pub id: String,
    pub name: String,
    pub state: Arc<Vec<u8>>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub parameters: Arc<Vec<EffectValue>>,
    pub wet: u8,
    pub bypass: bool,
}
impl MasterEffect {
    pub fn validate(&self) -> Result<(), String> {
        let mut ids = std::collections::BTreeSet::new();
        if self.parameters.len() > CONTROL_LIMIT
            || self.parameters.iter().any(|p| {
                p.id == u32::MAX || !(0.0..=1.0).contains(&p.normalized) || !ids.insert(p.id)
            })
        {
            return Err("Invalid or duplicate effect parameter".into());
        }
        if self.id.is_empty()
            || self.id.len() > 512
            || self.name.is_empty()
            || self.name.len() > 512
            || self.wet > 100
            || self.state.len() > STATE_LIMIT
            || !(self.id.starts_with("CLAP/") || self.id.starts_with("VST3/"))
        {
            return Err("Invalid plug-in or state size".into());
        }
        Ok(())
    }
}
fn validate_rack(
    channel: u8,
    instrument: Option<&MasterEffect>,
    inserts: &[ExternalInsert],
) -> Result<(), String> {
    if channel >= 16 {
        return Err("Invalid instrument MIDI channel.".into());
    }
    if inserts.len() > MAX_EXTERNAL {
        return Err("Too many external inserts.".into());
    }
    if let Some(fx) = instrument {
        fx.validate()?;
    }
    for insert in inserts {
        insert.effect.validate()?;
        if !insert.mix.valid(0) {
            return Err("Invalid external channel wet mix automation.".into());
        }
    }
    Ok(())
}

/// Portable plug-in settings. Never include a path, device or approval.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RackPreset {
    version: u8,
    pub instrument: Option<MasterEffect>,
    pub note_channel: u8,
    pub inserts: Vec<ExternalInsert>,
}

impl RackPreset {
    fn validate(&self) -> Result<(), String> {
        if self.version != 1 || self.instrument.is_none() && self.inserts.is_empty() {
            return Err("Unsupported or empty plug-in rack.".into());
        }
        validate_rack(self.note_channel, self.instrument.as_ref(), &self.inserts)
    }
    pub fn load(path: &Path) -> Result<Self, String> {
        let data = std::fs::File::open(path).map_err(err)?;
        if data.metadata().map_err(err)?.len() > 128 * 1024 * 1024 {
            return Err("Rack exceeds 128 MB.".into());
        }
        let rack: Self = serde_json::from_reader(std::io::BufReader::new(data)).map_err(err)?;
        rack.validate()?;
        Ok(rack)
    }
}

impl Track {
    pub fn save_rack(&self, path: &Path) -> Result<(), String> {
        let rack = RackPreset {
            version: 1,
            instrument: self.instrument.clone(),
            note_channel: self.note_channel,
            inserts: self.external.clone(),
        };
        rack.validate()?;
        atomic_write(path, |out| write_portable(out, &rack))
    }
}

impl Project {
    /// Validate the complete result before the editor commits a single undo step.
    pub fn with_rack(
        &self,
        track: usize,
        rack: &RackPreset,
        instrument: bool,
        effects: bool,
    ) -> Result<Self, String> {
        rack.validate()?;
        if (!instrument && !effects)
            || instrument && rack.instrument.is_none()
            || effects && rack.inserts.is_empty()
        {
            return Err("Choose an instrument or effects present in the rack.".into());
        }
        let mut next = self.clone();
        let destination = next
            .tracks
            .get_mut(track)
            .ok_or("Unknown rack destination.")?;
        if instrument {
            destination.instrument.clone_from(&rack.instrument);
            destination.note_channel = rack.note_channel;
        }
        if effects {
            destination.external.clone_from(&rack.inserts);
        }
        next.validate()?;
        next.check_sample_budget()?;
        Ok(next)
    }
}

/// A second destination on a hardware input channel. With a split, the
/// primary plays below this key and the second plays from this key up.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MidiLayer {
    pub track: usize,
    pub split: Option<u8>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Project {
    #[serde(default)]
    pub midi_routes: [Option<usize>; 16],
    #[serde(default)]
    pub midi_layers: [Option<MidiLayer>; 16],
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub audio_sources: Vec<AudioSource>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub audio_clips: Vec<AudioClip>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub master_fx: Option<MasterEffect>,
    pub version: u8,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tempos: Vec<Tempo>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub meters: Vec<Meter>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub sections: Vec<Section>,
    pub title: String,
    pub tempo: u16,
    pub swing: u8,
    pub master: u8,
    pub tracks: Vec<Track>,
    pub patterns: Vec<Pattern>,
    #[serde(default = "default_lanes")]
    pub lane_names: Vec<String>,
    pub arrangement: Vec<Vec<Option<usize>>>,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AudioSource {
    pub name: String,
    pub sample: Arc<Sample>,
}

/// Placements use grid steps. Source offsets use the offline sample clock, so
/// two adjacent pieces share a precise cut even with a 44.1 kHz recording.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AudioClip {
    pub source: usize,
    pub track: usize,
    pub lane: usize,
    pub start: usize,
    pub steps: usize,
    pub offset: u32,
    pub gain: u8,
    pub fade_in: u16,
    pub fade_out: u16,
}
impl AudioClip {
    pub fn new(source: usize, track: usize, lane: usize, start: usize, steps: usize) -> Self {
        Self {
            source,
            track,
            lane,
            start,
            steps,
            offset: 0,
            gain: 100,
            fade_in: 0,
            fade_out: 0,
        }
    }

    pub fn end(self) -> usize {
        self.start.saturating_add(self.steps)
    }
    fn overlaps(self, lane: usize, start: usize, end: usize) -> bool {
        self.lane == lane && self.start < end && start < self.end()
    }
}
impl Sample {
    pub fn timeline_frames(&self) -> u32 {
        (self.pcm.len() as u64 * AUDIO_CLOCK as u64).div_ceil(self.rate.max(1) as u64) as u32
    }
}

fn default_lanes() -> Vec<String> {
    (1..=LANES).map(|i| format!("Track {i}")).collect()
}
impl Project {
    pub fn uses_channels(&self) -> bool {
        self.tracks
            .iter()
            .any(|t| t.active_instrument().is_some() || t.active_inserts().next().is_some())
    }
    pub fn active_effect(&self) -> Option<&MasterEffect> {
        self.master_fx.as_ref().filter(|e| !e.bypass && e.wet > 0)
    }
    pub fn tempo_at(&self, step: usize) -> u16 {
        let n = self.tempos.partition_point(|t| t.step <= step);
        self.tempos[..n].last().map_or(self.tempo, |t| t.bpm)
    }
    pub fn meter_at(&self, step: usize) -> Meter {
        let n = self.meters.partition_point(|m| m.step <= step);
        self.meters[..n].last().copied().unwrap_or_default()
    }

    pub fn edit_section(&mut self, bar: usize, name: Option<&str>) -> bool {
        let value = name.map(|name| Section {
            bar,
            name: name.trim().to_owned(),
        });
        if value.as_ref().is_some_and(|s| !s.valid()) {
            return false;
        }
        edit_marker(&mut self.sections, bar, |s| s.bar, value)
    }

    /// Sections are fixed to bars. Markers in empty space stay editable
    /// without creating silence past the last playable clip.
    pub fn section_range(&self, bar: usize) -> Option<(usize, usize)> {
        let index = self.sections.binary_search_by_key(&bar, |s| s.bar).ok()?;
        let next = self.sections.get(index + 1).map_or(BARS, |s| s.bar);
        let end = next.min(self.bars());
        (bar < end).then_some((bar, end))
    }

    /// Step zero is the project's base tempo. The end boundary may contain
    /// imported MIDI events but cannot start a new playable section.
    pub fn edit_tempo(&mut self, step: usize, bpm: Option<u16>) -> bool {
        if step > SONG_STEPS || bpm.is_some_and(|v| step == SONG_STEPS || !(40..=240).contains(&v))
        {
            return false;
        }
        if step == 0 {
            let Some(v) = bpm.filter(|&v| v != self.tempo) else {
                return false;
            };
            self.tempo = v;
            return true;
        }
        edit_marker(
            &mut self.tempos,
            step,
            |t| t.step,
            bpm.map(|bpm| Tempo { step, bpm }),
        )
    }

    pub fn edit_meter(&mut self, step: usize, signature: Option<(u8, u8)>) -> bool {
        let meter = signature.map(|(beats, unit)| Meter { step, beats, unit });
        if step > SONG_STEPS || meter.is_some_and(|m| step == SONG_STEPS || !m.valid()) {
            return false;
        }
        edit_marker(&mut self.meters, step, |m| m.step, meter)
    }
    pub fn can_record(&self, pattern: usize) -> Result<(), String> {
        let part = self
            .patterns
            .get(pattern)
            .ok_or("Unknown recording pattern")?;
        if self.tracks.len() >= MAX_TRACKS {
            return Err("Recording needs a free channel. All 16 are in use.".into());
        }
        if part.notes.len() >= MAX_NOTES {
            return Err("Recording needs one free note in the pattern.".into());
        }
        Ok(())
    }

    /// Add a mix as an untriggered sampler. An existing arrangement must
    /// keep playing only the original sources until the user adds a note.
    #[cfg(windows)]
    pub fn add_resample(&mut self, sample: Sample) -> Result<usize, String> {
        let index = self.tracks.len();
        if index >= MAX_TRACKS {
            return Err("Resampling needs a free channel. All 16 are in use.".into());
        }
        sample.validate()?;
        let mut track = Track::new(Sound::Sample);
        track.name = format!("Resample {}", index + 1);
        track.custom_name = true;
        track.sample = Some(Arc::new(sample));
        self.tracks.push(track);
        if let Err(e) = self.validate().and_then(|_| self.check_sample_budget()) {
            self.tracks.pop();
            return Err(e);
        }
        Ok(index)
    }

    /// An embedded sample and one trigger share timing across linked clips,
    /// recovery and offline renders.
    pub fn add_recording(&mut self, pattern: usize, sample: Sample) -> Result<usize, String> {
        self.can_record(pattern)?;
        sample.validate()?;
        let index = self.tracks.len();
        let mut t = Track::new(Sound::Sample);
        t.name = format!("Take {}", index + 1);
        t.custom_name = true;
        t.sample = Some(Arc::new(sample));
        t.cutoff = 100;
        let part = &mut self.patterns[pattern];
        let mut n = Note::new(index, 0, Sound::Sample.root(), part.steps());
        n.velocity = 127;
        self.tracks.push(t);
        part.notes.push(n);
        Ok(index)
    }
    #[cfg(windows)]
    pub fn starter_808(selected: [bool; KIT_808.len()]) -> Result<Self, &'static str> {
        let mut project = Self::empty();
        project.tracks.clear();
        project.add_808(selected)?;
        project.title = "808 Starter".into();
        Ok(project)
    }

    /// Append the entire selection or leave the session untouched. Never put
    /// new voices into a choke group already assigned to an unrelated sound.
    #[cfg(windows)]
    pub fn add_808(&mut self, selected: [bool; KIT_808.len()]) -> Result<usize, &'static str> {
        let first = self.tracks.len();
        let count = selected.iter().filter(|&&include| include).count();
        if count == 0 {
            return Err("Select at least one 808 sound.");
        }
        if first + count > MAX_TRACKS {
            return Err("Too few free channels for the selected 808 sounds.");
        }
        let mut groups = [0; 9];
        for (index, include) in KIT_808.into_iter().zip(selected) {
            if !include {
                continue;
            }
            let mut track = Track::new(BANK[index]);
            let group = track.choke;
            if group != 0 {
                let assigned = &mut groups[group as usize];
                if *assigned == 0 {
                    *assigned = if self.tracks.iter().all(|t| {
                        t.choke != group
                            || (t.instrument.is_none() && t.sound.default_choke() == group)
                    }) {
                        group
                    } else {
                        (1..=8)
                            .find(|&g| self.tracks.iter().all(|t| t.choke != g))
                            .unwrap_or(0)
                    };
                }
                track.choke = *assigned;
            }
            self.tracks.push(track);
        }
        Ok(first)
    }

    pub fn empty() -> Self {
        let tracks = [
            Sound::Kick,
            Sound::Snare,
            Sound::Clap,
            Sound::Hat,
            Sound::OpenHat,
            Sound::Bass,
            Sound::Keys,
            Sound::Pluck,
        ]
        .into_iter()
        .map(Track::new)
        .collect();
        Self {
            version: VERSION,
            audio_sources: vec![],
            audio_clips: vec![],
            master_fx: None,
            midi_routes: [None; 16],
            midi_layers: [None; 16],
            tempos: vec![],
            meters: vec![],
            sections: vec![],
            title: "Untitled".into(),
            tempo: 140,
            swing: 0,
            master: 84,
            tracks,
            patterns: vec![Pattern::default()],
            lane_names: default_lanes(),
            arrangement: vec![vec![None; BARS]; LANES],
        }
    }
    pub fn demo() -> Self {
        let mut p = Self::empty();
        p.title = "After Hours".into();
        p.tempo = 138;
        p.swing = 12;
        p.tracks[3].pan = -16;
        p.tracks[4].pan = 16;
        p.tracks[6].pan = -12;
        p.tracks[7].pan = 19;
        p.tracks[6].cutoff = 75;
        p.tracks[7].echo = 35;
        let mut a = Pattern::default();
        for (t, steps) in [
            (0, &[0, 3, 6, 10, 14][..]),
            (1, &[4, 12]),
            (2, &[4, 9, 12]),
            (3, &[0, 2, 4, 6, 7, 8, 10, 12, 14, 15]),
            (4, &[2, 10]),
        ] {
            for &s in steps {
                let mut n = Note::new(t, s, p.tracks[t].sound.root(), 1);
                if t == 3 {
                    n.velocity = if s % 4 == 0 { 94 } else { 58 }
                }
                a.notes.push(n)
            }
        }
        for (s, key, len) in [(0, 33, 3), (3, 33, 2), (6, 36, 3), (10, 32, 3), (14, 31, 2)] {
            a.notes.push(Note::new(5, s, key, len))
        }
        for (s, chord, dur) in [
            (0, [57, 60, 64, 71], 6),
            (6, [55, 59, 62, 67], 4),
            (10, [52, 56, 59, 64], 6),
        ] {
            for key in chord {
                a.notes.push(Note::new(6, s, key, dur))
            }
        }
        for (s, key, len) in [
            (0, 76, 2),
            (3, 79, 1),
            (5, 83, 2),
            (8, 79, 1),
            (10, 76, 2),
            (13, 71, 1),
            (14, 74, 1),
        ] {
            a.notes.push(Note::new(7, s, key, len))
        }
        let mut intro = a.clone();
        intro.notes.retain(|n| n.track >= 6);
        let mut b = a.clone();
        b.notes.retain(|n| n.track != 7);
        for (s, key, len) in [
            (0, 72, 2),
            (2, 76, 1),
            (5, 79, 2),
            (8, 83, 2),
            (11, 80, 2),
            (14, 76, 1),
            (15, 74, 1),
        ] {
            b.notes.push(Note::new(7, s, key, len))
        }
        let mut fill = b.clone();
        fill.notes.retain(|n| n.step < 12 || n.track != 0);
        for step in [12, 14, 15] {
            fill.notes.push(Note::new(0, step, 36, 1))
        }
        p.patterns = vec![a, intro, b, fill];
        for (bar, id) in [1, 1, 0, 2, 0, 3, 0, 2].into_iter().enumerate() {
            p.arrangement[id][bar] = Some(id)
        }
        p
    }
    pub fn bars(&self) -> usize {
        self.arrangement
            .iter()
            .filter_map(|row| {
                let start = row.iter().rposition(Option::is_some)?;
                Some(start + self.patterns[row[start]?].bars as usize)
            })
            .chain(
                self.audio_clips
                    .iter()
                    .map(|c| c.end().div_ceil(STEPS as usize)),
            )
            .max()
            .unwrap_or(0)
    }
    pub fn audio_at(&self, lane: usize, step: usize) -> Option<usize> {
        self.audio_clips
            .iter()
            .position(|c| c.lane == lane && c.start <= step && step < c.end())
    }
    fn free_of_audio(&self, lane: usize, bar: usize, end: usize) -> bool {
        !self
            .audio_clips
            .iter()
            .any(|c| c.overlaps(lane, bar * STEPS as usize, end * STEPS as usize))
    }
    pub fn fits_audio(&self, c: AudioClip, moving: Option<usize>) -> bool {
        c.lane < LANES
            && c.steps > 0
            && c.end() <= SONG_STEPS
            && (c.start / STEPS as usize..=(c.end() - 1) / STEPS as usize)
                .all(|bar| self.clip_at(c.lane, bar).is_none())
            && self
                .audio_clips
                .iter()
                .enumerate()
                .all(|(i, a)| Some(i) == moving || !a.overlaps(c.lane, c.start, c.end()))
    }
    fn valid_audio(&self, c: AudioClip, moving: Option<usize>) -> bool {
        c.track < self.tracks.len()
            && c.gain <= 200
            && c.fade_in <= 5000
            && c.fade_out <= 5000
            && self
                .audio_sources
                .get(c.source)
                .is_some_and(|s| c.offset < s.sample.timeline_frames())
            && self.fits_audio(c, moving)
    }
    pub fn place_audio(
        &mut self,
        wav: Track,
        track: usize,
        lane: usize,
        start: usize,
        steps: usize,
    ) -> Result<usize, String> {
        let sample = wav.sample.ok_or("Choose a WAV file.")?;
        sample.validate()?;
        let clip = AudioClip::new(self.audio_sources.len(), track, lane, start, steps);
        if track >= self.tracks.len() || wav.name.trim().is_empty() || wav.name.len() > 512 {
            return Err("Invalid audio clip.".into());
        }
        if self.audio_clips.len() >= MAX_AUDIO_CLIPS {
            return Err("The Playlist already has 512 audio clips.".into());
        }
        if !self.fits_audio(clip, None) {
            return Err("Leave enough empty space for the whole WAV.".into());
        }
        self.audio_sources.push(AudioSource {
            name: wav.name,
            sample,
        });
        self.audio_clips.push(clip);
        if let Err(e) = self.check_sample_budget() {
            self.audio_clips.pop();
            self.audio_sources.pop();
            return Err(e);
        }
        Ok(self.audio_clips.len() - 1)
    }
    pub fn edit_audio(&mut self, index: usize, clip: AudioClip, copy: bool) -> Result<(), String> {
        if self
            .audio_clips
            .get(index)
            .is_none_or(|old| old.source != clip.source)
            || !self.valid_audio(clip, (!copy).then_some(index))
        {
            return Err("Check the source offset and leave empty space on the lane.".into());
        }
        if copy {
            if self.audio_clips.len() >= MAX_AUDIO_CLIPS {
                return Err("The Playlist already has 512 audio clips.".into());
            }
            self.audio_clips.push(clip);
        } else {
            self.audio_clips[index] = clip;
        }
        Ok(())
    }
    // Called on the processing worker's private copy. Publish the entire
    // project only after the new source passes the portable save budget.
    #[cfg(windows)]
    pub(crate) fn with_clip_sample(mut self, index: usize, sample: Sample) -> Result<Self, String> {
        sample.validate()?;
        let source = self.audio_clips.get(index).ok_or("Unknown clip.")?.source;
        if self
            .audio_clips
            .iter()
            .enumerate()
            .any(|(i, c)| i != index && c.source == source)
        {
            let name = self.audio_sources[source].name.clone();
            self.audio_clips[index].source = self.audio_sources.len();
            self.audio_sources.push(AudioSource {
                name,
                sample: Arc::new(sample),
            });
        } else {
            self.audio_sources[source].sample = Arc::new(sample);
        }
        self.audio_clips[index].offset = 0;
        self.validate()?;
        self.check_sample_budget()?;
        Ok(self)
    }

    // A cut may have removed the last reference to the source. Restore it
    // only once even if the clipboard contains several cuts of the same WAV.
    #[cfg(windows)]
    pub(crate) fn paste_audio(
        &mut self,
        mut clip: AudioClip,
        source: &AudioSource,
    ) -> Result<(), String> {
        if self.audio_clips.len() >= MAX_AUDIO_CLIPS {
            return Err("The Playlist already has 512 audio clips.".into());
        }
        clip.source = self
            .audio_sources
            .iter()
            .position(|other| {
                Arc::ptr_eq(&other.sample, &source.sample) && other.name == source.name
            })
            .unwrap_or(self.audio_sources.len());
        let restore = clip.source == self.audio_sources.len();
        if restore {
            self.audio_sources.push(source.clone());
        }
        if !self.valid_audio(clip, None) {
            if restore {
                self.audio_sources.pop();
            }
            return Err("Check the mixer channel and make room for the audio clip.".into());
        }
        self.audio_clips.push(clip);
        Ok(())
    }
    pub fn split_audio(&mut self, index: usize, step: usize, elapsed: u32) -> Result<(), String> {
        let mut left = *self.audio_clips.get(index).ok_or("Unknown clip.")?;
        if self.audio_clips.len() >= MAX_AUDIO_CLIPS
            || step <= left.start
            || step >= left.end()
            || elapsed == 0
        {
            return Err("Split inside a clip with space for a new piece.".into());
        }
        let offset = left.offset.saturating_add(elapsed);
        if offset >= self.audio_sources[left.source].sample.timeline_frames() {
            return Err("The recording ends before that cut.".into());
        }
        let right = AudioClip {
            start: step,
            steps: left.end() - step,
            offset,
            fade_in: 0,
            ..left
        };
        left.steps = step - left.start;
        left.fade_out = 0;
        self.audio_clips[index] = left;
        self.audio_clips.push(right);
        Ok(())
    }
    pub fn remove_audio(&mut self, index: usize) {
        if index >= self.audio_clips.len() {
            return;
        }
        let source = self.audio_clips.remove(index).source;
        if !self.audio_clips.iter().any(|c| c.source == source) {
            self.audio_sources.remove(source);
            for c in &mut self.audio_clips {
                if c.source > source {
                    c.source -= 1;
                }
            }
        }
    }
    // A lane stores starts only. Every bar covered by a clip addresses the same start.
    pub fn clip_at(&self, lane: usize, bar: usize) -> Option<(usize, usize)> {
        let row = self.arrangement.get(lane)?;
        let first = (bar + 1).saturating_sub(MAX_BARS as usize);
        let start = first + row.get(first..=bar)?.iter().rposition(Option::is_some)?;
        let id = row[start]?;
        (bar < start + self.patterns[id].bars as usize).then_some((start, id))
    }
    pub fn can_place(
        &self,
        lane: usize,
        bar: usize,
        id: usize,
        moving: Option<(usize, usize)>,
    ) -> bool {
        let Some(pattern) = self.patterns.get(id) else {
            return false;
        };
        let end = bar.saturating_add(pattern.bars as usize);
        lane < LANES
            && end <= BARS
            && self.free_of_audio(lane, bar, end)
            && (bar..end).all(|b| {
                self.clip_at(lane, b)
                    .is_none_or(|(start, _)| Some((lane, start)) == moving)
            })
    }
    pub fn resize_pattern(&mut self, id: usize, bars: u8) -> Result<(), &'static str> {
        if !(1..=MAX_BARS).contains(&bars) || id >= self.patterns.len() {
            return Err("Choose a pattern length from 1 to 8 bars.");
        }
        if self.patterns[id]
            .notes
            .iter()
            .any(|n| n.step + n.len > bars * STEPS)
        {
            return Err("Move or delete notes beyond the new end first.");
        }
        for (row, lane) in self.arrangement.iter().enumerate() {
            for (start, clip) in lane.iter().enumerate() {
                if *clip != Some(id) {
                    continue;
                }
                let end = start + bars as usize;
                if end > BARS
                    || !self.free_of_audio(row, start, end)
                    || lane[start + 1..end].iter().any(Option::is_some)
                {
                    return Err("Make room for this pattern in the Playlist first.");
                }
            }
        }
        self.patterns[id].bars = bars;
        Ok(())
    }
    pub fn audible(&self, i: usize) -> bool {
        let mut selected = !self.tracks.iter().any(|t| t.solo);
        let mut current = i;
        for _ in 0..self.tracks.len() {
            let Some(t) = self.tracks.get(current) else {
                return false;
            };
            if t.mute {
                return false;
            }
            selected |= t.solo;
            let Some(parent) = t.output else {
                return selected;
            };
            current = parent;
        }
        false
    }
    pub fn can_route(&self, source: usize, mut target: usize) -> bool {
        if source >= self.tracks.len() {
            return false;
        }
        for _ in 0..self.tracks.len() {
            if target == source {
                return false;
            }
            let Some(t) = self.tracks.get(target) else {
                return false;
            };
            let Some(parent) = t.output else {
                return true;
            };
            target = parent;
        }
        false
    }
    /// Children precede their bus. Preserve channel order when no routing is set.
    pub fn routing_order(&self) -> [usize; MAX_TRACKS] {
        let mut order = std::array::from_fn(|i| i);
        let mut depth = [0usize; MAX_TRACKS];
        let count = self.tracks.len().min(MAX_TRACKS);
        for (i, d) in depth.iter_mut().take(count).enumerate() {
            let mut cursor = i;
            while *d < count {
                let Some(next) = self.tracks.get(cursor).and_then(|t| t.output) else {
                    break;
                };
                *d += 1;
                cursor = next;
            }
        }
        order[..count].sort_unstable_by_key(|&i| (count - depth[i], i));
        order
    }
    pub fn set_sound(&mut self, i: usize, t: Track) {
        let old = &self.tracks[i];
        let delta = t.root() as i16 - old.root() as i16;
        for a in &mut self.patterns {
            for n in &mut a.notes {
                if n.track == i {
                    n.key = (n.key as i16 + delta).clamp(12, 107) as u8;
                }
            }
        }
        let old = &mut self.tracks[i];
        if !old.custom_name {
            old.name = t.name;
        }
        old.sample = t.sample;
        old.zones = t.zones;
        old.sampler = t.sampler;
        old.midi_program = t.midi_program;
        old.sound = t.sound;
    }
    /// Resolve once per attack. The typing keyboard uses channel 16, outside
    /// the zero-based hardware range. Never double-trigger a shared target.
    pub fn midi_targets(&self, channel: u8, key: u8, focus: usize) -> [Option<usize>; 2] {
        let i = channel as usize;
        let first = self.midi_routes.get(i).copied().flatten().unwrap_or(focus);
        match self.midi_layers.get(i).copied().flatten() {
            Some(MidiLayer { track, split: None }) if track != first => [Some(first), Some(track)],
            Some(MidiLayer {
                track,
                split: Some(at),
            }) if key >= at => [Some(track), None],
            _ => [Some(first), None],
        }
    }

    pub fn remove_track(&mut self, index: usize) {
        if self.tracks.len() == 1 || index >= self.tracks.len() {
            return;
        }
        self.tracks.remove(index);
        for (route, layer) in self.midi_routes.iter_mut().zip(&mut self.midi_layers) {
            if let Some(extra) = layer {
                if extra.track == index {
                    *layer = None;
                } else if extra.track > index {
                    extra.track -= 1;
                }
            }
            match route {
                Some(i) if *i == index => *route = None,
                Some(i) if *i > index => *i -= 1,
                _ => {}
            }
        }
        for c in &mut self.audio_clips {
            if c.track > index {
                c.track -= 1;
            } else if c.track == index {
                c.track = index.min(self.tracks.len() - 1);
            }
        }
        for track in &mut self.tracks {
            track.output = match track.output {
                Some(i) if i == index => None,
                Some(i) if i > index => Some(i - 1),
                output => output,
            };
            track.insert.sidechain = match track.insert.sidechain {
                Some(i) if i == index => None,
                Some(i) if i > index => Some(i - 1),
                source => source,
            };
        }
        for a in &mut self.patterns {
            a.notes.retain(|n| n.track != index);
            for n in &mut a.notes {
                if n.track > index {
                    n.track -= 1
                }
            }
        }
    }
    pub fn validate(&self) -> Result<(), String> {
        if let Some(fx) = &self.master_fx {
            fx.validate()?;
        }
        if self
            .midi_routes
            .iter()
            .flatten()
            .any(|&i| i >= self.tracks.len())
        {
            return Err("Unknown MIDI destination.".into());
        }
        if self.midi_layers.iter().flatten().any(|layer| {
            layer.track >= self.tracks.len()
                || layer.split.is_some_and(|key| !(13..=107).contains(&key))
        }) {
            return Err("Invalid second MIDI destination or split key.".into());
        }
        if self.version != VERSION
            || !(40..=240).contains(&self.tempo)
            || self.swing > 100
            || self.master > 100
            || self.title.len() > 512
            || !(1..=MAX_TRACKS).contains(&self.tracks.len())
            || !(1..=MAX_PATTERNS).contains(&self.patterns.len())
            || self.lane_names.len() != LANES
            || self.lane_names.iter().any(|name| name.len() > 512)
            || self.arrangement.len() != LANES
        {
            return Err("Invalid project settings".into());
        }
        if self.sections.len() > BARS
            || self.sections.windows(2).any(|w| w[0].bar >= w[1].bar)
            || self.sections.iter().any(|s| !s.valid())
        {
            return Err("Invalid Playlist section markers.".into());
        }
        if self.tempos.len() > SONG_STEPS
            || self.meters.len() > SONG_STEPS + 1
            || self.tempos.windows(2).any(|w| w[0].step >= w[1].step)
            || self.meters.windows(2).any(|w| w[0].step >= w[1].step)
            || self
                .tempos
                .iter()
                .any(|t| !(1..=SONG_STEPS).contains(&t.step) || !(40..=240).contains(&t.bpm))
            || self.meters.iter().any(|m| !m.valid())
        {
            return Err("Invalid tempo or meter map".into());
        }
        let mut controls = 0;
        for (index, t) in self.tracks.iter().enumerate() {
            if t.legacy_fx.is_some() || !t.legacy_mix.0.is_empty() {
                return Err("Invalid external insert layout.".into());
            }
            validate_rack(t.note_channel, t.instrument.as_ref(), &t.external)?;
            if t.output
                .is_some_and(|target| !self.can_route(index, target))
            {
                return Err("Invalid channel output or mixer feedback loop.".into());
            }
            if !t.envelope.valid()
                || !t.insert.valid(index, self.tracks.len())
                || t.chain.len() > MAX_EFFECTS
                || !t.chain.iter().all(EffectSlot::valid)
                || !t.level_lane.valid(0)
                || !t.pan_lane.valid(-100)
            {
                return Err("Invalid mixer insert or automation lane".into());
            }
            controls += t.controls.len();
            if controls > MAX_CONTROLS
                || t.midi_program.is_some_and(|program| program > 127)
                || !t.controls.is_sorted_by_key(|e| e.step)
                || t.controls.iter().any(|e| {
                    e.step > SONG_STEPS
                        || match e.message {
                            ControlMessage::Cc(cc, value) => cc > 127 || value > 127,
                            ControlMessage::Bend(value) => value > 16383,
                        }
                })
            {
                return Err("Invalid MIDI program or controller data".into());
            }
            if t.name.len() > 512
                || t.level > 100
                || t.choke > 8
                || t.echo > 100
                || t.decay > 100
                || t.cutoff > 100
                || !(-100..=100).contains(&t.pan)
                || !(-24..=24).contains(&t.tune)
                || (t.sound == Sound::Sample) != t.sample.is_some()
                || !t.sampler.valid(t.sample.as_deref())
                || !valid_zones(&t.zones, t.sound)
                || t.sample.as_ref().is_some_and(|s| s.validate().is_err())
            {
                return Err("Invalid track or sample".into());
            }
        }
        for a in &self.patterns {
            if a.name.chars().count() > PATTERN_NAME_LIMIT
                || a.name.chars().any(char::is_control)
                || a.color.is_some_and(|c| usize::from(c) >= PATTERN_COLORS)
            {
                return Err("Invalid pattern name or color.".into());
            }
            if !(1..=MAX_BARS).contains(&a.bars)
                || a.notes.len() > MAX_NOTES
                || a.notes.iter().any(|n| {
                    n.track >= self.tracks.len()
                        || !n.valid_timing()
                        || !(-24..=24).contains(&n.slide)
                        || n.step >= a.steps()
                        || n.len == 0
                        || n.len > a.steps() - n.step
                        || !(12..=107).contains(&n.key)
                        || !(1..=127).contains(&n.velocity)
                })
            {
                return Err("Invalid note data".into());
            }
        }
        for row in &self.arrangement {
            if row.len() != BARS {
                return Err("Invalid Playlist length".into());
            }
            let mut end = 0;
            for (bar, clip) in row.iter().enumerate() {
                if let Some(id) = clip {
                    let part = self
                        .patterns
                        .get(*id)
                        .ok_or("Unknown pattern in Playlist")?;
                    if bar < end {
                        return Err("Overlapping Playlist clips".into());
                    }
                    end = bar + part.bars as usize;
                    if end > BARS {
                        return Err("Playlist clip ends after bar 128".into());
                    }
                }
            }
        }
        if self.audio_clips.len() > MAX_AUDIO_CLIPS
            || self.audio_sources.len() > self.audio_clips.len()
            || self.audio_sources.iter().enumerate().any(|(i, s)| {
                s.name.trim().is_empty()
                    || s.name.len() > 512
                    || s.sample.validate().is_err()
                    || !self.audio_clips.iter().any(|c| c.source == i)
            })
            || self
                .audio_clips
                .iter()
                .enumerate()
                .any(|(i, &c)| !self.valid_audio(c, Some(i)))
        {
            return Err("Invalid or overlapping Playlist audio.".into());
        }
        Ok(())
    }
    pub fn load(path: &Path) -> Result<Self, String> {
        if path.metadata().map_err(err)?.len() > 128 * 1024 * 1024 {
            return Err("Project larger than 128 MB".into());
        }
        let bytes = std::fs::read(path).map_err(err)?;
        let mut p: Self = serde_json::from_slice(&bytes).map_err(err)?;
        if p.version < 13 && !p.sections.is_empty() {
            return Err("Playlist section markers require project version 13.".into());
        }
        if (1..=11).contains(&p.version) {
            const OLD_LANES: usize = 8;
            if p.arrangement.len() != OLD_LANES
                || p.audio_clips.iter().any(|clip| clip.lane >= OLD_LANES)
            {
                return Err("Older projects require eight Playlist lanes.".into());
            }
            p.arrangement.resize_with(LANES, || vec![None; BARS]);
            // Files without lane names already received the full default list.
            if p.lane_names.len() == OLD_LANES {
                p.lane_names
                    .extend(default_lanes().into_iter().skip(OLD_LANES));
            } else if p.lane_names != default_lanes() {
                return Err("Invalid lane names in older project.".into());
            }
        }
        if p.version < 11 && p.patterns.len() > 32 {
            return Err("More than 32 patterns require project version 11.".into());
        }
        if p.version < 11
            && p.patterns
                .iter()
                .flat_map(|part| &part.notes)
                .any(|n| n.timed())
        {
            return Err("Note delays and rolls require project version 11.".into());
        }
        if matches!(p.version, 10..=12) {
            p.version = VERSION;
        }
        if p.version == 1 {
            if p.patterns.iter().any(|part| part.bars != 1) {
                return Err("Version 1 supports only one-bar patterns".into());
            }
            p.version = 2;
        }
        if p.version < 10 && p.midi_layers.iter().any(Option::is_some) {
            return Err("MIDI layers require version 10.".into());
        }
        if p.version < 10 && p.tracks.iter().any(|t| !t.external.is_empty()) {
            return Err("External insert chains require version 10.".into());
        }
        if p.version == 9 {
            for track in &mut p.tracks {
                if let Some(effect) = track.legacy_fx.take() {
                    track.external.push(ExternalInsert {
                        effect,
                        mix: std::mem::take(&mut track.legacy_mix),
                    });
                }
            }
            p.version = VERSION;
        }
        if matches!(p.version, 2..=8) {
            if p.tracks
                .iter()
                .any(|t| t.instrument.is_some() || t.legacy_fx.is_some() || t.note_channel != 0)
                || p.midi_routes.iter().any(Option::is_some)
            {
                return Err("Channel plug-ins require version 9.".into());
            }
            if p.version < 8 && p.tracks.iter().any(|t| t.output.is_some()) {
                return Err("Channel routing requires project version 8.".into());
            }
            if p.version < 7 && p.tracks.iter().any(|t| !t.chain.is_empty()) {
                return Err("Channel effect chains require project version 7.".into());
            }
            if p.version < 6 && (!p.audio_sources.is_empty() || !p.audio_clips.is_empty()) {
                return Err("Playlist audio requires project version 6.".into());
            }
            if p.version < 5 && p.tracks.iter().any(|t| !t.zones.is_empty()) {
                return Err("Sample zones require project version 5.".into());
            }
            p.version = VERSION;
        }
        p.validate()?;
        Ok(p)
    }
    /// Leave room for notes, automation and effect state. When a large set of
    /// WAVs could reach the limit, check the exact encoded size before Apply.
    pub fn check_sample_budget(&self) -> Result<(), String> {
        let values: usize = self
            .tracks
            .iter()
            .flat_map(|t| t.sample.iter().chain(t.zones.iter().map(|z| &z.sample)))
            .chain(self.audio_sources.iter().map(|s| &s.sample))
            .map(|s| s.pcm.len() + s.right.len())
            .sum();
        let states: usize = self
            .master_fx
            .iter()
            .chain(self.tracks.iter().flat_map(Track::plugins))
            .map(|fx| fx.state.len())
            .sum();
        if values.saturating_add(states) > 10_000_000 {
            write_portable(std::io::sink(), self)?;
        }
        Ok(())
    }
    pub fn save(&self, path: &Path) -> Result<(), String> {
        self.validate()?;
        atomic_write(path, |out| write_portable(out, self))
    }

    /// Publish a complete new copy alongside the current song, without a
    /// check-then-overwrite race between two running editors.
    #[cfg(windows)]
    pub fn save_version(&self, current: &Path) -> Result<std::path::PathBuf, String> {
        use std::os::windows::ffi::OsStrExt;
        use std::sync::atomic::{AtomicU64, Ordering};
        use windows_sys::Win32::Storage::FileSystem::{MoveFileExW, MOVEFILE_WRITE_THROUGH};
        static SERIAL: AtomicU64 = AtomicU64::new(0);
        self.validate()?;
        if current.as_os_str().encode_wide().any(|c| c == 0) {
            return Err("Invalid project path.".into());
        }
        if !current
            .extension()
            .is_some_and(|s| s.eq_ignore_ascii_case("music"))
        {
            return Err("Use Save As to choose a .music file first.".into());
        }
        let stem = current
            .file_stem()
            .and_then(|s| s.to_str())
            .filter(|s| !s.is_empty())
            .ok_or("Choose a valid project name with Save As.")?;
        let (base, first) = match stem.rsplit_once(" - v") {
            Some((base, suffix))
                if !base.is_empty()
                    && suffix.len() >= 3
                    && suffix.bytes().all(|n| n.is_ascii_digit()) =>
            {
                let n = suffix
                    .parse::<u32>()
                    .ok()
                    .and_then(|n| n.checked_add(1))
                    .ok_or("Version number too large. Use Save As.")?;
                (base, n)
            }
            _ => (stem, 2),
        };
        let tmp = current.with_file_name(format!(
            ".music-version-{}-{}.tmp",
            std::process::id(),
            SERIAL.fetch_add(1, Ordering::Relaxed)
        ));
        let wide = |path: &Path| {
            path.as_os_str()
                .encode_wide()
                .chain([0])
                .collect::<Vec<_>>()
        };
        write_and_publish(
            &tmp,
            |out| write_portable(out, self),
            || {
                let source = wide(&tmp);
                for n in (first..=u32::MAX).take(10000) {
                    let destination = current.with_file_name(format!("{base} - v{n:03}.music"));
                    let target = wide(&destination);
                    // Both paths are null-terminated and in the same directory.
                    // Deliberately omit MOVEFILE_REPLACE_EXISTING.
                    if unsafe {
                        MoveFileExW(source.as_ptr(), target.as_ptr(), MOVEFILE_WRITE_THROUGH)
                    } != 0
                    {
                        return Ok(destination);
                    }
                    let error = std::io::Error::last_os_error();
                    if error.kind() != std::io::ErrorKind::AlreadyExists {
                        return Err(err(error));
                    }
                }
                Err("No free version number. Choose a new name with Save As.".into())
            },
        )
    }
}
// Stream rather than building a potentially huge intermediate Vec. Both file
// types have the same size ceiling on read, write and recovery.
struct LimitedWriter<W> {
    out: W,
    remaining: usize,
}
impl<W: Write> Write for LimitedWriter<W> {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        if buf.len() > self.remaining {
            return Err(std::io::Error::other(
                "File exceeds 128 MB. Use shorter WAV samples.",
            ));
        }
        let count = self.out.write(buf)?;
        self.remaining -= count;
        Ok(count)
    }
    fn flush(&mut self) -> std::io::Result<()> {
        self.out.flush()
    }
}
fn write_portable(out: impl Write, value: &impl Serialize) -> Result<(), String> {
    serde_json::to_writer(
        LimitedWriter {
            out,
            remaining: 128 * 1024 * 1024,
        },
        value,
    )
    .map_err(err)
}

pub fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}
pub fn atomic_write(
    path: &Path,
    write: impl FnOnce(&mut std::io::BufWriter<std::fs::File>) -> Result<(), String>,
) -> Result<(), String> {
    let tmp = path.with_extension(format!("{}.tmp", std::process::id()));
    write_and_publish(&tmp, write, || std::fs::rename(&tmp, path).map_err(err))
}

fn write_and_publish<T>(
    tmp: &Path,
    write: impl FnOnce(&mut std::io::BufWriter<std::fs::File>) -> Result<(), String>,
    publish: impl FnOnce() -> Result<T, String>,
) -> Result<T, String> {
    let mut out = std::io::BufWriter::new(std::fs::File::create_new(tmp).map_err(err)?);
    let result = write(&mut out)
        .and_then(|_| out.flush().map_err(err))
        .and_then(|_| out.get_ref().sync_all().map_err(err));
    drop(out);
    let done = result.and_then(|_| publish());
    if done.is_err() {
        let _ = std::fs::remove_file(tmp);
    }
    done
}
pub fn load_wav(path: &Path) -> Result<Track, String> {
    let mut r = hound::WavReader::open(path).map_err(err)?;
    let s = r.spec();
    if !(1..=2).contains(&s.channels)
        || !(8000..=192000).contains(&s.sample_rate)
        || r.duration() > 30 * s.sample_rate
        || r.duration() == 0
        || !(1..=32).contains(&s.bits_per_sample)
    {
        return Err("Use a mono or stereo WAV up to 30 seconds, 8–192 kHz.".into());
    }
    let raw = match s.sample_format {
        hound::SampleFormat::Float => r
            .samples::<f32>()
            .map(|v| v.map(|x| (x.clamp(-1., 1.) * 32767.) as i16))
            .collect::<Result<Vec<_>, _>>(),
        hound::SampleFormat::Int => r
            .samples::<i32>()
            .map(|v| v.map(|x| ((x as i64 * 32768) >> (s.bits_per_sample - 1)) as i16))
            .collect::<Result<Vec<_>, _>>(),
    }
    .map_err(err)?;
    let (pcm, right) = if s.channels == 2 {
        let (pairs, tail) = raw.as_chunks::<2>();
        if !tail.is_empty() {
            return Err("Incomplete stereo WAV frame".into());
        }
        pairs.iter().map(|&[l, r]| (l, r)).unzip()
    } else {
        (raw, vec![])
    };
    let mut t = Track::new(Sound::Sample);
    t.name = path
        .file_stem()
        .unwrap_or_default()
        .to_string_lossy()
        .chars()
        .take(36)
        .collect();
    let sample = Sample {
        rate: s.sample_rate,
        pcm,
        right,
    };
    sample.validate()?;
    t.sample = Some(Arc::new(sample));
    Ok(t)
}

/// Portable instrument settings. Routing, song controls and performance data
/// stay with the destination channel.
#[derive(Serialize, Deserialize)]
struct Preset {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    zones: Vec<Zone>,
    #[serde(default)]
    sampler: Sampler,
    version: u8,
    name: String,
    sound: Sound,
    sample: Option<Arc<Sample>>,
    tune: i8,
    cutoff: u8,
    decay: u8,
    envelope: Envelope,
}
impl Preset {
    fn validate(&self) -> Result<(), String> {
        if !matches!(self.version, 1..=3)
            || (self.version < 3 && !self.zones.is_empty())
            || !valid_zones(&self.zones, self.sound)
            || !self.sampler.valid(self.sample.as_deref())
            || self.name.len() > 512
            || self.name.trim().is_empty()
            || !self.envelope.valid()
            || !(-24..=24).contains(&self.tune)
            || self.cutoff > 100
            || self.decay > 100
            || (self.sound == Sound::Sample) != self.sample.is_some()
            || self.sample.as_ref().is_some_and(|s| s.validate().is_err())
        {
            return Err("Invalid instrument preset".into());
        }
        Ok(())
    }
}
impl Track {
    pub fn save_preset(&self, path: &Path) -> Result<(), String> {
        let preset = Preset {
            version: 3,
            zones: self.zones.clone(),
            sampler: self.sampler,
            name: self.name.clone(),
            sound: self.sound,
            sample: self.sample.clone(),
            tune: self.tune,
            cutoff: self.cutoff,
            decay: self.decay,
            envelope: self.envelope,
        };
        preset.validate()?;
        atomic_write(path, |out| write_portable(out, &preset))
    }
}
impl Project {
    pub fn load_preset(&mut self, track: usize, path: &Path) -> Result<(), String> {
        if track >= self.tracks.len() {
            return Err("Unknown preset destination".into());
        }
        if path.metadata().map_err(err)?.len() > 128 * 1024 * 1024 {
            return Err("Preset exceeds 128 MB".into());
        }
        let data = std::fs::read(path).map_err(err)?;
        let preset: Preset = serde_json::from_slice(&data).map_err(err)?;
        preset.validate()?;
        let mut sound = Track::new(preset.sound);
        sound.sampler = preset.sampler;
        sound.zones = preset.zones;
        sound.sample = preset.sample;
        sound.name = preset.name;
        self.set_sound(track, sound);
        let t = &mut self.tracks[track];
        t.envelope = preset.envelope;
        t.tune = preset.tune;
        t.cutoff = preset.cutoff;
        t.decay = preset.decay;
        Ok(())
    }
}

#[test]
fn size_limit_refuses_the_whole_overflowing_chunk() {
    let mut bytes = Vec::new();
    let mut out = LimitedWriter {
        out: &mut bytes,
        remaining: 5,
    };
    out.write_all(&[1, 2, 3]).unwrap();
    assert!(out.write_all(&[4, 5, 6]).is_err());
    out.write_all(&[4, 5]).unwrap();
    assert_eq!(bytes, [1, 2, 3, 4, 5]);
}
