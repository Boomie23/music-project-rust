//! Generate a portable 32-bar song and a MIDI exchange copy in a new directory.
//! Run with cargo run --release --locked --example arrangement -- <new-folder>
use music_project::{engine::Mode, midi, model::*};
use std::path::PathBuf;

fn song() -> Project {
    let mut p = Project::empty();
    p.title = "Glass Harbour".into();
    p.tempo = 116;
    p.swing = 22;
    p.master = 76;
    p.tracks[3].choke = 1;
    p.tracks[4].choke = 1;
    p.tracks[3].pan = -18;
    p.tracks[4].pan = 24;
    p.tracks[6].level = 34;
    p.tracks[6].cutoff = 71;
    p.tracks[7].level = 38;
    p.tracks[7].echo = 36;
    for (lane, name) in ["Keys", "Melody", "Sub bass", "Drums", "Hats"]
        .iter()
        .enumerate()
    {
        p.lane_names[lane] = name.to_string();
    }
    let long = || Pattern {
        bars: 4,
        ..Pattern::default()
    };
    let (mut keys, mut lead, mut bass) = (long(), long(), long());
    for (bar, (root, chord, melody)) in [
        (33, [57, 60, 64, 71], [76, 79, 81, 83, 79]),
        (29, [57, 60, 65, 69], [77, 76, 72, 76, 79]),
        (36, [55, 59, 64, 67], [76, 79, 83, 84, 83]),
        (28, [55, 59, 62, 64], [79, 76, 74, 71, 76]),
    ]
    .into_iter()
    .enumerate()
    {
        let start = bar as u8 * STEPS;
        for key in chord {
            for (step, len, velocity) in [(0, 6, 84), (7, 3, 61), (12, 4, 72)] {
                keys.notes.push(Note {
                    velocity,
                    ..Note::new(6, start + step, key, len)
                });
            }
        }
        for (i, key) in melody.into_iter().enumerate() {
            let step = [0, 3, 6, 10, 14][i];
            lead.notes.push(Note {
                velocity: [99, 72, 82, 91, 61][i],
                ..Note::new(7, start + step, key, 2)
            });
        }
        for (step, key, len) in [
            (0, root, 5),
            (6, root + 12, 2),
            (10, root, 3),
            (14, root + 7, 2),
        ] {
            bass.notes.push(Note::new(5, start + step, key, len));
        }
    }
    let mut beat = Pattern::default();
    for step in [0, 6, 10, 15] {
        beat.pad(0, step, 36, true);
    }
    for step in [4, 12] {
        beat.pad(2, step, 39, true);
    }
    let mut fill = beat.clone();
    for step in [11, 13, 14, 15] {
        fill.pad(1, step, 38, true);
    }
    let mut hats = Pattern::default();
    for step in [0, 2, 4, 6, 7, 8, 10, 12, 14, 15] {
        let open = step == 6 || step == 14;
        hats.notes.push(Note {
            velocity: if step % 4 == 0 { 80 } else { 55 },
            ..Note::new(
                if open { 4 } else { 3 },
                step,
                if open { 46 } else { 42 },
                1,
            )
        });
    }
    p.patterns = vec![keys, lead, bass, beat, fill, hats];
    for bar in 0..32 {
        if bar % 4 == 0 {
            p.arrangement[0][bar] = Some(0);
            if matches!(bar, 4 | 8 | 12 | 20 | 24 | 28) {
                p.arrangement[1][bar] = Some(1);
            }
            if matches!(bar, 4 | 8 | 12 | 20 | 24) {
                p.arrangement[2][bar] = Some(2);
            }
        }
        if (4..16).contains(&bar) || (20..28).contains(&bar) {
            p.arrangement[3][bar] = Some(if bar % 8 == 7 || bar == 27 { 4 } else { 3 });
        }
        if (2..16).contains(&bar) || (18..30).contains(&bar) {
            p.arrangement[4][bar] = Some(5);
        }
    }
    p
}

fn main() -> Result<(), String> {
    let out = std::env::args_os()
        .nth(1)
        .map(PathBuf::from)
        .ok_or("Pass a new output directory.")?;
    std::fs::create_dir(&out).map_err(err)?;
    let project = song();
    let file = out.join("Glass-Harbour.music");
    let mid = out.join("Glass-Harbour.mid");
    project.save(&file)?;
    let reopened = Project::load(&file)?;
    assert_eq!(reopened, project);
    midi::export(&reopened, Mode::Song, &mid)?;
    assert_eq!(midi::import(&mid)?.bars(), 32);
    Ok(())
}
