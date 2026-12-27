//! Windows Playlist edit commands. Blocks are editor snapshots, never song data.
use crate::model::*;

const BAR: usize = STEPS as usize;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Span {
    pub lane: usize,
    pub start: usize,
    pub end: usize,
}

impl Span {
    pub fn shifted(self, lanes: isize, steps: isize) -> Option<Self> {
        let lane = self.lane.checked_add_signed(lanes)?;
        let start = self.start.checked_add_signed(steps)?;
        let end = self.end.checked_add_signed(steps)?;
        (lane < LANES && end <= SONG_STEPS).then_some(Self { lane, start, end })
    }
}

#[derive(Clone)]
enum Content {
    Pattern(usize),
    Audio(usize, AudioClip, AudioSource),
}

#[derive(Clone)]
struct Item {
    span: Span,
    content: Content,
}

/// Pattern references stay linked. Audio snapshots own an Arc to the original
/// samples so that cutting the last placement cannot invalidate a paste.
#[derive(Clone, Default)]
pub struct Block(Vec<Item>);

impl Block {
    /// Inclusive corners, intersecting any part of a clip including its tail.
    pub fn region(p: &Project, a: (usize, usize), b: (usize, usize)) -> Self {
        let lanes = a.0.min(b.0)..=a.0.max(b.0);
        let hit =
            |s: Span| lanes.contains(&s.lane) && s.start <= a.1.max(b.1) && s.end > a.1.min(b.1);
        let mut items = Vec::new();
        for (lane, row) in p.arrangement.iter().enumerate() {
            if !lanes.contains(&lane) {
                continue;
            }
            for (bar, &id) in row.iter().enumerate() {
                let Some(id) = id else { continue };
                let start = bar * BAR;
                let span = Span {
                    lane,
                    start,
                    end: start + usize::from(p.patterns[id].steps()),
                };
                if hit(span) {
                    items.push(Item {
                        span,
                        content: Content::Pattern(id),
                    });
                }
            }
        }
        for (index, &clip) in p.audio_clips.iter().enumerate() {
            let span = Span {
                lane: clip.lane,
                start: clip.start,
                end: clip.end(),
            };
            if hit(span) {
                items.push(Item {
                    span,
                    content: Content::Audio(index, clip, p.audio_sources[clip.source].clone()),
                });
            }
        }
        Self(items)
    }

    pub fn spans(&self) -> impl ExactSizeIterator<Item = Span> + '_ {
        self.0.iter().map(|item| item.span)
    }

    pub fn contains(&self, lane: usize, step: usize) -> bool {
        self.spans()
            .any(|s| s.lane == lane && (s.start..s.end).contains(&step))
    }

    pub fn toggle(&mut self, hit: Self) {
        for item in hit.0 {
            if let Some(i) = self.0.iter().position(|old| old.span == item.span) {
                self.0.swap_remove(i);
            } else {
                self.0.push(item);
            }
        }
    }

    pub fn has_patterns(&self) -> bool {
        self.0
            .iter()
            .any(|i| matches!(i.content, Content::Pattern(_)))
    }

    pub fn start(&self) -> usize {
        self.spans().map(|s| s.start).min().unwrap_or(0)
    }

    pub fn length(&self) -> usize {
        let length = self.spans().map(|s| s.end).max().unwrap_or(0) - self.start();
        if self.has_patterns() {
            length.div_ceil(BAR) * BAR
        } else {
            length
        }
    }

    pub fn pattern_starts(&self) -> impl Iterator<Item = (usize, usize, usize)> + '_ {
        self.0.iter().filter_map(|item| match item.content {
            Content::Pattern(id) => Some((item.span.lane, item.span.start / BAR, id)),
            _ => None,
        })
    }

    // Only the occupied grid is needed for a drag preview. Avoid duplicating
    // plug-in states and project data on every pointer movement.
    pub fn fits(&self, p: &Project, lanes: isize, steps: isize, copy: bool) -> bool {
        if self.0.is_empty() || self.has_patterns() && steps % BAR as isize != 0 {
            return false;
        }
        let audio_count = self
            .0
            .iter()
            .filter(|i| matches!(i.content, Content::Audio(..)))
            .count();
        if copy && audio_count + p.audio_clips.len() > MAX_AUDIO_CLIPS {
            return false;
        }
        let mut occupied = [[false; SONG_STEPS]; LANES];
        for (row, lane) in p.arrangement.iter().enumerate() {
            for (bar, &id) in lane.iter().enumerate() {
                if let Some(id) = id {
                    let start = bar * BAR;
                    occupied[row][start..start + usize::from(p.patterns[id].steps())].fill(true);
                }
            }
        }
        for clip in &p.audio_clips {
            occupied[clip.lane][clip.start..clip.end()].fill(true);
        }
        if !copy {
            for s in self.spans() {
                occupied[s.lane][s.start..s.end].fill(false);
            }
        }
        self.spans().all(|s| {
            s.shifted(lanes, steps)
                .is_some_and(|dest| !occupied[dest.lane][dest.start..dest.end].contains(&true))
        })
    }

    fn check(&self, p: &Project, copy: bool) -> Result<(), String> {
        if self.0.is_empty() {
            return Err("Select clips in the Playlist first.".into());
        }
        for item in &self.0 {
            let s = item.span;
            let valid = match &item.content {
                Content::Pattern(id) => {
                    p.patterns
                        .get(*id)
                        .is_some_and(|pat| usize::from(pat.steps()) == s.end - s.start)
                        && (copy || p.arrangement[s.lane][s.start / BAR] == Some(*id))
                }
                Content::Audio(i, clip, source) => {
                    copy || (p.audio_clips.get(*i) == Some(clip)
                        && std::sync::Arc::ptr_eq(
                            &p.audio_sources[clip.source].sample,
                            &source.sample,
                        ))
                }
            };
            if !valid {
                return Err("The clips changed. Select them again.".into());
            }
        }
        Ok(())
    }

    pub fn removed(&self, p: &Project) -> Result<Project, String> {
        self.check(p, false)?;
        let mut next = p.clone();
        let mut audio = Vec::new();
        for item in &self.0 {
            match item.content {
                Content::Pattern(_) => {
                    next.arrangement[item.span.lane][item.span.start / BAR] = None
                }
                Content::Audio(i, ..) => audio.push(i),
            }
        }
        audio.sort_unstable();
        for index in audio.into_iter().rev() {
            next.remove_audio(index);
        }
        next.validate()?;
        Ok(next)
    }

    /// Build the complete result before the editor commits its one undo step.
    pub fn placed(
        &self,
        p: &Project,
        lanes: isize,
        steps: isize,
        copy: bool,
    ) -> Result<(Project, Self), String> {
        self.check(p, copy)?;
        if !self.fits(p, lanes, steps, copy) {
            return Err("Leave room for all clips within the Playlist.".into());
        }
        let mut next = p.clone();
        if !copy {
            for (lane, bar, _) in self.pattern_starts() {
                next.arrangement[lane][bar] = None;
            }
        }
        let mut placed = self.clone();
        for item in &mut placed.0 {
            let s = item.span.shifted(lanes, steps).ok_or("Outside Playlist")?;
            item.span = s;
            match &mut item.content {
                Content::Pattern(id) => next.arrangement[s.lane][s.start / BAR] = Some(*id),
                Content::Audio(i, clip, source) => {
                    clip.lane = s.lane;
                    clip.start = s.start;
                    if copy {
                        *i = next.audio_clips.len();
                        next.paste_audio(*clip, source)?;
                        *clip = next.audio_clips[*i];
                    } else {
                        next.audio_clips[*i] = *clip;
                    }
                }
            }
        }
        next.validate()?;
        if copy {
            next.check_sample_budget()?;
        }
        Ok((next, placed))
    }
}
