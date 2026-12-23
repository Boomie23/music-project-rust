use music_project::{engine::Mode, midi, model::*};
use std::fs;

fn path(id: &str) -> std::path::PathBuf {
    std::env::temp_dir().join(format!("music-midi-{}-{id}.mid", std::process::id()))
}
fn format0(events: &[u8]) -> Vec<u8> {
    let mut bytes = b"MThd\0\0\0\x06\0\0\0\x01\x01\xe0MTrk".to_vec();
    bytes.extend_from_slice(&(events.len() as u32).to_be_bytes());
    bytes.extend_from_slice(events);
    bytes
}
#[test]
fn program_changes_apply_at_note_on_and_round_trip() {
    let file = path("programs");
    fs::write(
        &file,
        format0(&[
            0, 0xc0, 38, 0, 0x90, 60, 100, 120, 0xc0, 81, 0, 0x90, 64, 80, 120, 0x80, 60, 0, 0, 64,
            0, 0, 0xff, 0x2f, 0,
        ]),
    )
    .unwrap();
    let mut p = midi::import(&file).unwrap();
    assert_eq!(p.tracks[0].sound, Sound::Bass);
    assert_eq!(p.tracks[1].sound, Sound::Saw);
    assert_eq!(p.patterns[0].notes[0], Note::new(0, 0, 60, 2));
    for sound in [Sound::Keys, Sound::Pad, Sound::Bell, Sound::Pluck] {
        let track = p.tracks.len();
        p.tracks.push(Track::new(sound));
        p.patterns[0].notes.push(Note::new(track, 2, 67, 1));
    }
    midi::export(&p, Mode::Pattern(0), &file).unwrap();
    let q = midi::import(&file).unwrap();
    assert!(p
        .tracks
        .iter()
        .map(|t| t.sound)
        .eq(q.tracks.iter().map(|t| t.sound)));
    assert_eq!(p.patterns[0].notes, q.patterns[0].notes);
    fs::remove_file(file).unwrap();
}

#[test]
fn import_running_status_velocity_zero_and_ignored_events() {
    let file = path("running");
    fs::write(
        &file,
        format0(&[
            0, 0xff, 0x51, 3, 7, 161, 32, // 120 BPM
            0, 0xc0, 10, 0, 0xb0, 7, 99, // program and volume
            0, 0x90, 60, 101, 0, 64, 80, // chord, running status
            0x83, 0x60, 60, 0, 0, 64, 0, // one beat later
            0, 0x99, 36, 95, 120, 0x89, 36, 0, 0, 0xff, 0x2f, 0,
        ]),
    )
    .unwrap();
    let p = midi::import(&file).unwrap();
    assert_eq!((p.bars(), p.tempo, p.tracks.len()), (1, 120, 2));
    assert_eq!(p.tracks[0].sound, Sound::Keys);
    assert_eq!(p.tracks[1].sound, Sound::Kick);
    let notes = &p.patterns[0].notes;
    assert_eq!(notes.len(), 3);
    assert_eq!(
        notes[0],
        Note {
            velocity: 101,
            ..Note::new(0, 0, 60, 4)
        }
    );
    assert_eq!(
        notes[1],
        Note {
            velocity: 80,
            ..Note::new(0, 0, 64, 4)
        }
    );
    assert_eq!(
        notes[2],
        Note {
            velocity: 95,
            ..Note::new(1, 4, 36, 1)
        }
    );
    fs::remove_file(file).unwrap();
}
#[test]
fn export_song_and_pattern_preserves_swing_velocities_and_empty_bars() {
    let file = path("song");
    let mut p = Project::empty();
    p.tempo = 137;
    p.swing = 100;
    p.resize_pattern(0, 4).unwrap();
    p.patterns[0].notes.push(Note {
        velocity: 97,
        ..Note::new(6, 1, 71, 7)
    });
    p.patterns[0].notes.push(Note::new(0, 60, 36, 1));
    p.arrangement[0][3] = Some(0);
    p.arrangement[0][28] = Some(0);
    for mode in [Mode::Pattern(0), Mode::Song] {
        midi::export(&p, mode, &file).unwrap();
        let data = fs::read(&file).unwrap();
        assert_eq!(&data[0..14], b"MThd\0\0\0\x06\0\x01\0\x03\x01\xe0");
        if mode == Mode::Pattern(0) {
            // 120 ticks per step + 54 of swing. Key 71, velocity 97, ends at tick 960.
            assert!(data
                .windows(10)
                .any(|s| s == [0x81, 46, 0x90, 71, 97, 0x86, 18, 0x80, 71, 0]));
        }
        let q = midi::import(&file).unwrap();
        assert_eq!(q.tempo, p.tempo);
        assert_eq!(q.bars(), mode.bars(&p));
        assert_eq!(q.tracks.len(), 2);
        let mut positions = vec![];
        for (i, part) in q.patterns.iter().enumerate() {
            for n in &part.notes {
                if n.key == 71 {
                    positions.push((i * 128 + n.step as usize, n.len, n.velocity));
                }
            }
        }
        if mode == Mode::Song {
            assert_eq!(positions, [(49, 7, 97), (449, 7, 97)])
        } else {
            assert_eq!(positions, [(1, 7, 97)])
        }
    }
    fs::remove_file(file).unwrap();
}
#[test]
fn split_sustained_notes_and_reject_truncated_or_unsupported_midi() {
    let file = path("split");
    // 15,240 ticks (step 127) and a 240 tick sustain straddle an eight-bar boundary.
    let bytes = format0(&[
        0xf7, 0x08, 0x90, 64, 77, 0x81, 0x70, 0x80, 64, 0, 0, 0xff, 0x2f, 0,
    ]);
    fs::write(&file, &bytes).unwrap();
    let p = midi::import(&file).unwrap();
    assert_eq!(p.bars(), 9);
    assert_eq!(
        p.patterns[0].notes[0],
        Note {
            velocity: 77,
            ..Note::new(0, 127, 64, 1)
        }
    );
    assert_eq!(
        p.patterns[1].notes[0],
        Note {
            velocity: 77,
            ..Note::new(0, 0, 64, 1)
        }
    );
    for n in 0..bytes.len() {
        fs::write(&file, &bytes[..n]).unwrap();
        assert!(midi::import(&file).is_err());
    }
    for body in [
        &[0x81, 0x81, 0x81, 0x81, 0x01][..],
        &[0, 0x90, 60, 100, 0, 0xff, 0x2f, 0],
        &[0, 0xff, 0x58, 4, 3, 2, 24, 8, 0, 0xff, 0x2f, 0],
        &[0, 0xff, 0x51, 3, 0, 0, 0],
        &[0, 0x90, 60, 0xff],
        &[0, 60, 120],
    ] {
        fs::write(&file, format0(body)).unwrap();
        assert!(midi::import(&file).is_err());
    }
    let previous = fs::read(&file).unwrap();
    assert!(midi::export(&Project::empty(), Mode::Song, &file).is_err());
    assert_eq!(fs::read(&file).unwrap(), previous);
    fs::remove_file(file).unwrap();
}
