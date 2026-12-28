use super::*;

/// Offline waveform-similarity overlap-add. One shared alignment for both
/// channels preserves the stereo image, including opposite-polarity samples.
pub fn stretch(source: &Sample, percent: u16) -> Result<Sample, String> {
    source.validate()?;
    if !(50..=200).contains(&percent) {
        return Err("Choose a length from 50% to 200%.".into());
    }
    if percent == 100 {
        return Ok(source.clone());
    }
    let frames = source.pcm.len();
    let target = (frames * percent as usize + 50) / 100;
    overlap_add(source, target, 100, percent as usize)
}

/// Fit to an exact sample boundary without rounding to whole percentages.
#[cfg(windows)]
pub(super) fn fit(source: &Sample, target: usize) -> Result<Sample, String> {
    source.validate()?;
    let frames = source.pcm.len();
    if target < frames.div_ceil(2) || target > frames * 2 {
        return Err("Choose a clip length from 50% to 200% of the audible source.".into());
    }
    if target == frames {
        return Ok(source.clone());
    }
    overlap_add(source, target, frames, target)
}

fn overlap_add(
    source: &Sample,
    target: usize,
    numerator: usize,
    denominator: usize,
) -> Result<Sample, String> {
    let frames = source.pcm.len();
    if target > source.rate as usize * 30 {
        return Err("The stretched sample would exceed 30 seconds.".into());
    }
    if frames < source.rate as usize / 25 {
        return Err("Stretch needs at least 40 ms of audio.".into());
    }
    let hop = (source.rate as usize / 50).min(target / 3).min(frames / 3);
    let stride = (source.rate as usize / 12000).max(1);
    let inputs = [&source.pcm, &source.right];
    let channels = if source.right.is_empty() { 1 } else { 2 };
    let mut output = [
        vec![0; target],
        vec![0; if channels == 2 { target } else { 0 }],
    ];
    let weights: Vec<_> = (0..hop)
        .map(|i| 0.5 - 0.5 * (TAU * 0.5 * i as f32 / hop as f32).cos())
        .collect();
    for pos in (0..target).step_by(hop) {
        let count = (target - pos).min(2 * hop);
        let overlap = count.min(hop);
        let predicted =
            ((pos as u64 * numerator as u64 / denominator as u64) as usize).min(frames - count);
        let mut start = predicted;
        if pos > 0 {
            let lo = predicted.saturating_sub(hop / 3);
            let hi = (predicted + hop / 3).min(frames - count);
            let score = |candidate: usize| {
                let (mut dot, mut energy) = (0f64, 0f64);
                for ch in 0..channels {
                    for i in (0..overlap).step_by((hop / 80).max(1)) {
                        let a = output[ch][pos + i] as f64;
                        let b = inputs[ch][candidate + i] as f64;
                        dot += a * b;
                        energy += a * a + b * b;
                    }
                }
                // A light distance penalty keeps quiet passages on the time grid.
                2. * dot / (1. + energy) - 0.04 * candidate.abs_diff(predicted) as f64 / hop as f64
            };
            let mut best = score(predicted);
            for offset in (lo..=hi).step_by(stride) {
                let correlation = score(offset);
                if correlation > best {
                    best = correlation;
                    start = offset;
                }
            }
            if stride > 1 {
                for offset in start.saturating_sub(stride).max(lo)..=(start + stride).min(hi) {
                    let correlation = score(offset);
                    if correlation > best {
                        best = correlation;
                        start = offset;
                    }
                }
            }
        }
        for ch in 0..channels {
            let out = &mut output[ch][pos..pos + count];
            let input = &inputs[ch][start..start + count];
            let fade = if pos == 0 { 0 } else { overlap };
            for i in 0..fade {
                let a = out[i] as f32;
                out[i] = (a + weights[i] * (input[i] as f32 - a)).round() as i16;
            }
            out[fade..].copy_from_slice(&input[fade..]);
        }
    }
    let [pcm, right] = output;
    Ok(Sample {
        rate: source.rate,
        pcm,
        right,
    })
}
