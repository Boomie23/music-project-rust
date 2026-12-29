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
pub struct Block {
    items: Vec<Item>,
    // A named section can begin or end with rests. Preserve them through
    // repeat, copy, paste and nudge until the user edits the selection.
    section: Option<std::ops::Range<usize>>,
}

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
        Self {
            items,
            section: None,
        }
    }

    /// Select only complete placements. A clip shared with an adjacent
    /// section stays put even when the selection is cut or deleted.
    pub fn section(p: &Project, bar: usize) -> (Self, usize) {
        let Some((a, b)) = p.section_range(bar) else {
            return (Self::default(), 0);
        };
        let range = a * BAR..b * BAR;
        let mut group = Self::region(p, (0, range.start), (LANES - 1, range.end - 1));
        let total = group.items.len();
        group
            .items
            .retain(|i| i.span.start >= range.start && i.span.end <= range.end);
        let skipped = total - group.items.len();
        if !group.items.is_empty() {
            group.section = Some(range);
        }
        (group, skipped)
    }

    pub fn spans(&self) -> impl ExactSizeIterator<Item = Span> + '_ {
        self.items.iter().map(|item| item.span)
    }

    pub fn contains(&self, lane: usize, step: usize) -> bool {
        self.spans()
            .any(|s| s.lane == lane && (s.start..s.end).contains(&step))
    }

    pub fn toggle(&mut self, hit: Self) {
        for item in hit.items {
            self.section = None;
            if let Some(i) = self.items.iter().position(|old| old.span == item.span) {
                self.items.swap_remove(i);
            } else {
                self.items.push(item);
            }
        }
    }

    pub fn has_patterns(&self) -> bool {
        self.items
            .iter()
            .any(|i| matches!(i.content, Content::Pattern(_)))
    }

    pub fn start(&self) -> usize {
        if let Some(span) = &self.section {
            return span.start;
        }
        self.spans().map(|s| s.start).min().unwrap_or(0)
    }

    pub fn length(&self) -> usize {
        if let Some(span) = &self.section {
            return span.len();
        }
        let length = self.spans().map(|s| s.end).max().unwrap_or(0) - self.start();
        if self.has_patterns() {
            length.div_ceil(BAR) * BAR
        } else {
            length
        }
    }

    pub fn pattern_starts(&self) -> impl Iterator<Item = (usize, usize, usize)> + '_ {
        self.items.iter().filter_map(|item| match item.content {
            Content::Pattern(id) => Some((item.span.lane, item.span.start / BAR, id)),
            _ => None,
        })
    }

    // Only the occupied grid is needed for a drag preview. Avoid duplicating
    // plug-in states and project data on every pointer movement.
    pub fn fits(&self, p: &Project, lanes: isize, steps: isize, copy: bool) -> bool {
        if self.items.is_empty() || self.has_patterns() && steps % BAR as isize != 0 {
            return false;
        }
        if self.section.as_ref().is_some_and(|span| {
            span.start.checked_add_signed(steps).is_none()
                || span
                    .end
                    .checked_add_signed(steps)
                    .is_none_or(|end| end > SONG_STEPS)
        }) {
            return false;
        }
        let audio_count = self
            .items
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
        if self.items.is_empty() {
            return Err("Select clips in the Playlist first.".into());
        }
        for item in &self.items {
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

    /// Make a variation of each distinct pattern, keeping selected repeats
    /// linked to each other. Unselected repeats keep the original pattern.
    pub fn unique(&self, p: &Project) -> Result<(Project, Self), String> {
        self.check(p, false)?;
        if !self.has_patterns() {
            return Err("Select a pattern clip to make a variation.".into());
        }
        let mut next = p.clone();
        let mut selected = self.clone();
        let mut replacements = [None; MAX_PATTERNS];
        for item in &mut selected.items {
            let Content::Pattern(id) = &mut item.content else {
                continue;
            };
            let replacement = match replacements[*id] {
                Some(i) => i,
                None => {
                    if next.patterns.len() == MAX_PATTERNS {
                        return Err(format!(
                            "Not enough free pattern slots. The limit is {MAX_PATTERNS}."
                        ));
                    }
                    let mut pattern = p.patterns[*id].clone();
                    let i = next.patterns.len();
                    if !pattern.name.is_empty() {
                        let base: String =
                            pattern.name.chars().take(PATTERN_NAME_LIMIT - 5).collect();
                        pattern.name = format!("{base} · {:02}", i + 1);
                    }
                    pattern.color = None;
                    next.patterns.push(pattern);
                    replacements[*id] = Some(i);
                    i
                }
            };
            *id = replacement;
            next.arrangement[item.span.lane][item.span.start / BAR] = Some(replacement);
        }
        next.validate()?;
        next.check_sample_budget()?;
        Ok((next, selected))
    }

    /// Separate one placement without destructively changing its pattern.
    /// A tie continues on its original lane, so two tied parts cannot split.
    pub fn split_channels(&self, p: &Project) -> Result<(Project, Self), String> {
        self.check(p, false)?;
        let Some((lane, bar, id)) = self
            .pattern_starts()
            .next()
            .filter(|_| self.items.len() == 1)
        else {
            return Err("Select one pattern clip to split by channel.".into());
        };
        let pattern = &p.patterns[id];
        let mut tracks = Vec::new();
        let mut tied = None;
        for note in &pattern.notes {
            if !tracks.contains(&note.track) {
                tracks.push(note.track);
            }
            if note.tie.is_some() {
                if tied.is_some_and(|other| other != note.track) {
                    return Err("Multiple channels have tied MIDI notes on this lane.".into());
                }
                tied = Some(note.track);
            }
        }
        if tracks.len() < 2 {
            return Err("Use a pattern with notes on at least two channels.".into());
        }
        if p.patterns.len() + tracks.len() > MAX_PATTERNS {
            return Err(format!(
                "Split needs {} free pattern slots. The limit is {MAX_PATTERNS}.",
                tracks.len()
            ));
        }
        if let Some(track) = tied {
            tracks.retain(|&t| t != track);
            tracks.insert(0, track);
        }
        let mut lanes = std::iter::once(lane).chain(
            (lane + 1..LANES)
                .chain(0..lane)
                .filter(|&row| p.can_place(row, bar, id, None)),
        );
        let mut next = p.clone();
        let mut placements = Vec::new();
        for track in tracks {
            let row = lanes
                .next()
                .ok_or("Leave an empty lane for each additional channel.")?;
            let index = next.patterns.len();
            let name: String = p.tracks[track]
                .name
                .chars()
                .filter(|c| !c.is_control())
                .take(PATTERN_NAME_LIMIT)
                .collect();
            let part = Pattern {
                name,
                color: Some((track % PATTERN_COLORS) as u8),
                bars: pattern.bars,
                notes: pattern
                    .notes
                    .iter()
                    .copied()
                    .filter(|n| n.track == track)
                    .collect(),
            };
            next.patterns.push(part);
            next.arrangement[row][bar] = Some(index);
            placements.push(Item {
                span: Span {
                    lane: row,
                    start: bar * BAR,
                    end: bar * BAR + usize::from(pattern.steps()),
                },
                content: Content::Pattern(index),
            });
        }
        next.validate()?;
        next.check_sample_budget()?;
        Ok((
            next,
            Self {
                items: placements,
                section: self.section.clone(),
            },
        ))
    }

    pub fn removed(&self, p: &Project) -> Result<Project, String> {
        self.check(p, false)?;
        let mut next = p.clone();
        let mut audio = Vec::new();
        for item in &self.items {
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
        if let Some(span) = &mut placed.section {
            span.start = span
                .start
                .checked_add_signed(steps)
                .ok_or("Outside Playlist")?;
            span.end = span
                .end
                .checked_add_signed(steps)
                .ok_or("Outside Playlist")?;
        }
        for item in &mut placed.items {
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
