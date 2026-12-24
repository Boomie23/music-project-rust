use super::*;

/// Precompute at most 128 bars on a map edit. Round absolute boundaries,
/// never individual step durations. PAT always uses the base tempo.
pub(super) fn fill_times(out: &mut [u64], p: &Project, rate: u32) {
    let mut elapsed = 0.;
    let mut bpm = p.tempo;
    let mut changes = p.tempos.iter().peekable();
    let mut origin = 0.;
    for (i, frame) in out.iter_mut().enumerate() {
        let grid = i as f64
            + if i % 2 == 1 {
                p.swing as f64 * 0.0045
            } else {
                0.
            };
        let now = elapsed + (grid - origin) * 15. * rate as f64 / bpm as f64;
        *frame = now.round() as u64;
        if changes.peek().is_some_and(|t| t.step == i) {
            bpm = changes.next().unwrap().bpm;
            origin = grid;
            elapsed = now;
        }
    }
}

pub fn song_boundary(step: usize, rate: u32, p: &Project) -> u64 {
    if p.tempos.is_empty() {
        return boundary(step, rate, p);
    }
    let mut times = [0; SONG_STEPS + 1];
    let last = step.min(SONG_STEPS);
    fill_times(&mut times[..=last], p, rate);
    times[last]
}

#[derive(Clone, Copy)]
pub(super) struct Performance {
    cursor: usize,
    volume: f32,
    expression: f32,
    pan: f32,
    pub bend: f32,
    pub pedal: bool,
}
impl Default for Performance {
    fn default() -> Self {
        Self {
            cursor: 0,
            volume: 1.,
            expression: 1.,
            pan: 0.,
            bend: 1.,
            pedal: false,
        }
    }
}
impl Performance {
    pub fn advance(&mut self, step: usize, events: &[Control]) {
        while let Some(c) = events.get(self.cursor) {
            if c.step > step {
                break;
            }
            self.cursor += 1;
            match c.message {
                ControlMessage::Cc(7, v) => self.volume = v as f32 / 127.,
                ControlMessage::Cc(11, v) => self.expression = v as f32 / 127.,
                ControlMessage::Cc(10, v) => {
                    self.pan = (v as f32 - 64.) / if v < 64 { 64. } else { 63. }
                }
                ControlMessage::Cc(64, v) => self.pedal = v >= 64,
                ControlMessage::Bend(v) => self.bend = 2f32.powf((v as f32 - 8192.) / (8192. * 6.)),
                ControlMessage::Cc(121, _) => {
                    self.expression = 1.;
                    self.bend = 1.;
                    self.pedal = false;
                }
                _ => {}
            }
        }
    }
    pub fn levels(&self) -> (f32, f32) {
        let v = self.volume * self.expression;
        (v * (1. - self.pan.max(0.)), v * (1. + self.pan.min(0.)))
    }
}
