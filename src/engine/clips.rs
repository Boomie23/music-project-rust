//! Grid placements with independent source clocks. Never allocate in playback.
use super::*;

#[cfg(windows)]
#[derive(Clone, Copy, PartialEq)]
pub enum ClipTransform {
    Reverse,
    Fit,
}

/// Process an independent placement on a worker. Convert the chosen
/// source region to the Playlist clock first so split offsets are exact.
/// Mixer settings, clip gain and fades remain editable and are applied once.
#[cfg(windows)]
pub fn transform_clip(
    mut p: Project,
    index: usize,
    draft: AudioClip,
    transform: ClipTransform,
) -> Result<Project, String> {
    p.validate()?;
    let original = *p.audio_clips.get(index).ok_or("Unknown clip.")?;
    if original.start != draft.start || original.lane != draft.lane {
        return Err("Move the clip separately before processing its audio.".into());
    }
    p.edit_audio(index, draft, false)?;
    let source = &p.audio_sources[draft.source].sample;
    let start = song_boundary(draft.start, RATE, &p);
    let duration = |end| (song_boundary(end, RATE, &p) - start) as usize;
    let target = duration(draft.end());
    let region = match transform {
        ClipTransform::Fit => duration(original.end()),
        ClipTransform::Reverse => target,
    };
    let length = region.min((source.timeline_frames() - draft.offset) as usize);
    let offset = draft.offset as usize;
    let extract = |samples: &[i16]| {
        if samples.is_empty() {
            return vec![];
        }
        let mut channel = (offset..offset + length)
            .map(|frame| {
                let position = frame as f64 * source.rate as f64 / RATE as f64;
                let i = position as usize;
                let a = samples[i] as f32;
                let b = samples.get(i + 1).copied().unwrap_or_default() as f32;
                (a + (b - a) * position.fract() as f32).round() as i16
            })
            .collect::<Vec<_>>();
        if transform == ClipTransform::Reverse {
            channel.reverse();
        }
        channel
    };
    let mut sample = Sample {
        rate: RATE,
        pcm: extract(&source.pcm),
        right: extract(&source.right),
    };
    if transform == ClipTransform::Fit {
        sample = stretch::fit(&sample, target)?;
    }
    p.with_clip_sample(index, sample)
}

/// A newly dropped recording occupies the smallest whole number of steps
/// containing it, including tempo changes and swing.
pub fn clip_steps(p: &Project, start: usize, sample: &Sample) -> Result<usize, String> {
    if start >= SONG_STEPS {
        return Err("Drop inside the Playlist.".into());
    }
    sample.validate()?;
    let end = song_boundary(start, RATE, p) + u64::from(sample.timeline_frames());
    let mut lo = start + 1;
    let mut hi = SONG_STEPS + 1;
    while lo < hi {
        let mid = (lo + hi) / 2;
        if song_boundary(mid, RATE, p) < end {
            lo = mid + 1;
        } else {
            hi = mid;
        }
    }
    if lo > SONG_STEPS {
        return Err("This recording would extend past bar 128.".into());
    }
    Ok(lo - start)
}

pub fn cut_audio(p: &mut Project, index: usize, step: usize) -> Result<(), String> {
    let c = p.audio_clips.get(index).ok_or("Unknown clip.")?;
    if step <= c.start || step >= c.end() {
        return Err("Choose a grid line inside the recording.".into());
    }
    let elapsed = song_boundary(step, RATE, p) - song_boundary(c.start, RATE, p);
    p.split_audio(index, step, elapsed as u32)
}

#[derive(Clone, Copy, Default)]
struct Cursor {
    source: usize,
    track: usize,
    elapsed: u64,
    duration: u64,
    offset: u32,
    fade_in: u64,
    fade_out: u64,
    gain: f32,
}

#[derive(Default)]
pub(super) struct Timeline {
    playing: [Cursor; LANES],
    count: usize,
}
impl Timeline {
    /// At most one clip can play on each lane. Lookup runs at step boundaries
    /// and on edits. Rebuilding positions also handles transport seeks and loops.
    pub fn locate(&mut self, p: &Project, step: usize, rate: u32, times: &[u64]) {
        self.count = 0;
        let time = |i: usize| {
            if p.tempos.is_empty() {
                boundary(i, rate, p)
            } else {
                times[i]
            }
        };
        for c in &p.audio_clips {
            if c.start > step || c.end() <= step {
                continue;
            }
            let origin = time(c.start);
            let remaining = p.audio_sources[c.source].sample.timeline_frames() - c.offset;
            let natural = (remaining as u64 * rate as u64).div_ceil(RATE as u64);
            self.playing[self.count] = Cursor {
                source: c.source,
                track: c.track,
                offset: c.offset,
                elapsed: time(step) - origin,
                duration: natural.min(time(c.end()) - origin),
                fade_in: c.fade_in as u64 * rate as u64 / 1000,
                fade_out: c.fade_out as u64 * rate as u64 / 1000,
                gain: c.gain as f32 * 0.01,
            };
            self.count += 1;
        }
    }

    pub fn mix(&self, p: &Project, rate: u32, delta: u64, out: &mut [[f32; 2]; MAX_TRACKS]) {
        for c in &self.playing[..self.count] {
            let frame = c.elapsed + delta;
            if frame >= c.duration {
                continue;
            }
            let sample = &p.audio_sources[c.source].sample;
            // Keep the numerator integral through a split at the export rate.
            let position = (frame * RATE as u64 + c.offset as u64 * rate as u64) as f64
                * sample.rate as f64
                / (rate as f64 * RATE as f64);
            let i = position as usize;
            if i >= sample.pcm.len() {
                continue;
            }
            let frac = position.fract() as f32;
            let mut gain = c.gain / 32768.;
            if frame < c.fade_in {
                gain *= frame as f32 / c.fade_in as f32;
            }
            let left = c.duration - 1 - frame;
            if left < c.fade_out {
                gain *= left as f32 / c.fade_out as f32;
            }
            let read = |data: &[i16]| {
                let a = data[i] as f32;
                let b = data.get(i + 1).copied().unwrap_or_default() as f32;
                (a + (b - a) * frac) * gain
            };
            let l = read(&sample.pcm);
            out[c.track][0] += l;
            out[c.track][1] += if sample.right.is_empty() {
                l
            } else {
                read(&sample.right)
            };
        }
    }
}
