//! Write all stems in a single pass so mute, solo, choke and voice stealing
//! behave exactly as they do during playback.
use super::*;
use std::fs::{self, File};
use std::io::BufWriter;
use std::path::PathBuf;

fn clean(name: &str) -> String {
    name.chars()
        .take(48)
        .map(|c| {
            if c.is_control() || "<>:\"/\\|?*".contains(c) {
                '_'
            } else {
                c
            }
        })
        .collect::<String>()
        .trim_matches([' ', '.'])
        .to_string()
}

struct Bundle {
    staging: PathBuf,
    created: Vec<PathBuf>,
    published: bool,
}
impl Bundle {
    fn new(parent: &Path) -> Result<Self, String> {
        // Exports can overlap in one process, and an interrupted render
        // can leave a previous staging directory behind. Claim a fresh one.
        for index in 0..1000 {
            let staging = parent.join(format!(".music-stems-{}-{index}.tmp", std::process::id()));
            match fs::create_dir(&staging) {
                Ok(()) => {
                    return Ok(Self {
                        staging,
                        created: vec![],
                        published: false,
                    })
                }
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(e) => return Err(err(e)),
            }
        }
        Err("Could not reserve a temporary stem folder.".into())
    }
    fn writer(
        &mut self,
        name: &str,
        float: bool,
    ) -> Result<hound::WavWriter<BufWriter<File>>, String> {
        let path = self.staging.join(name);
        let file = File::create_new(&path).map_err(err)?;
        self.created.push(path);
        hound::WavWriter::new(
            BufWriter::new(file),
            hound::WavSpec {
                channels: 2,
                sample_rate: RATE,
                bits_per_sample: if float { 32 } else { 16 },
                sample_format: if float {
                    hound::SampleFormat::Float
                } else {
                    hound::SampleFormat::Int
                },
            },
        )
        .map_err(err)
    }
    fn publish(mut self, parent: &Path, label: &str) -> Result<PathBuf, String> {
        for i in 1..=999 {
            let path = parent.join(if i == 1 {
                label.into()
            } else {
                format!("{label} ({i})")
            });
            if path.try_exists().map_err(err)? {
                continue;
            }
            // Another export may have published this label since try_exists.
            if let Err(e) = fs::rename(&self.staging, &path) {
                if path.try_exists().map_err(err)? {
                    continue;
                }
                return Err(err(e));
            }
            self.published = true;
            return Ok(path);
        }
        Err("Choose a different export folder.".into())
    }
}
impl Drop for Bundle {
    fn drop(&mut self) {
        if !self.published {
            for path in &self.created {
                let _ = fs::remove_file(path);
            }
            let _ = fs::remove_dir(&self.staging);
        }
    }
}

/// The progress callback runs on the render worker. Returning false cancels
/// the render before any partial bundle is published.
pub fn export_stems(
    p: &Project,
    mode: Mode,
    parent: &Path,
    progress: impl FnMut(u8) -> bool,
) -> Result<PathBuf, String> {
    export_stems_with_effect(p, mode, parent, None, progress)
}
pub fn export_stems_with_effect(
    p: &Project,
    mode: Mode,
    parent: &Path,
    session: Option<Session>,
    progress: impl FnMut(u8) -> bool,
) -> Result<PathBuf, String> {
    export_stems_with_channels(p, mode, parent, session, None, progress)
}
pub fn export_stems_with_channels(
    p: &Project,
    mode: Mode,
    parent: &Path,
    session: Option<Session>,
    channels: Option<crate::host::Channels>,
    mut progress: impl FnMut(u8) -> bool,
) -> Result<PathBuf, String> {
    let frames = render_frames(p, mode)?;
    let mut sources = Offline::new(p, frames, channels)?;
    let mut used = [false; MAX_TRACKS];
    let mut mark = |id: usize| {
        for n in &p.patterns[id].notes {
            used[n.track] = true;
        }
    };
    let tag = match mode {
        Mode::Pattern(i) => {
            mark(i);
            format!("Pattern {}", i + 1)
        }
        Mode::Song => {
            for &id in p.arrangement.iter().flatten().flatten() {
                mark(id);
            }
            for clip in &p.audio_clips {
                used[clip.track] = true;
            }
            "Song".into()
        }
    };
    for (i, u) in used.iter_mut().enumerate().take(p.tracks.len()) {
        *u &= p.audible(i);
    }
    for &i in &p.routing_order()[..p.tracks.len()] {
        if used[i] {
            if let Some(destination) = p.tracks[i].output {
                used[destination] = true;
            }
        }
    }
    let tracks: Vec<_> = (0..p.tracks.len())
        .filter(|&i| used[i] && p.tracks[i].output.is_none())
        .collect();
    if tracks.is_empty() {
        return Err("No audible channels with notes or audio clips in this selection.".into());
    }
    let mut bundle = Bundle::new(parent)?;
    let mut mix = bundle.writer("00 Mix.wav", false)?;
    let mut stems = Vec::new();
    for i in tracks {
        let name = format!("{:02} {}.wav", i + 1, clean(&p.tracks[i].name));
        stems.push((i, bundle.writer(&name, true)?));
    }
    stems.push((MAX_TRACKS, bundle.writer("FX Echo.wav", true)?));
    for (i, name) in ["FX Room.wav", "FX Hall.wav"].iter().enumerate() {
        if p.tracks
            .iter()
            .enumerate()
            .any(|(j, t)| used[j] && t.insert.sends[i] > 0)
        {
            stems.push((MAX_TRACKS + 1 + i, bundle.writer(name, true)?));
        }
    }
    let mut engine = Engine::new(RATE, p);
    let mut taps = [[0.; 2]; MAX_TRACKS + 3];
    render_mix(
        p,
        frames,
        session,
        |frame| {
            if frame.is_multiple_of(4096) && !progress((frame * 100 / frames) as u8) {
                return Err("Stem export cancelled.".into());
            }
            let output = engine.mix_frame(
                p,
                mode,
                true,
                Some(&mut taps),
                Offline::next(&mut sources, p, mode)?,
            );
            for (i, writer) in &mut stems {
                for x in taps[*i] {
                    writer.write_sample(x).map_err(err)?;
                }
            }
            Ok(output)
        },
        |output| {
            for x in output {
                mix.write_sample((x * 32760.).round() as i16).map_err(err)?;
            }
            Ok(())
        },
    )?;
    mix.finalize().map_err(err)?;
    for (_, writer) in stems {
        writer.finalize().map_err(err)?;
    }
    if !progress(100) {
        return Err("Stem export cancelled.".into());
    }
    bundle.publish(parent, &format!("{} - {tag} - Stems", clean(&p.title)))
}

#[test]
fn overlapping_bundles_keep_separate_staging_and_collision_free_names() {
    let root = std::env::temp_dir().join(format!("music-stems-overlap-{}", std::process::id()));
    fs::create_dir(&root).unwrap();
    let mut first = Bundle::new(&root).unwrap();
    let mut second = Bundle::new(&root).unwrap();
    assert_ne!(first.staging, second.staging);
    first.writer("one.wav", false).unwrap().finalize().unwrap();
    second.writer("two.wav", false).unwrap().finalize().unwrap();
    let a = first.publish(&root, "Mix").unwrap();
    let b = second.publish(&root, "Mix").unwrap();
    assert_ne!(a, b);
    fs::remove_file(a.join("one.wav")).unwrap();
    fs::remove_file(b.join("two.wav")).unwrap();
    for dir in [a, b, root] {
        fs::remove_dir(dir).unwrap();
    }
}
