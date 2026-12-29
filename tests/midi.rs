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
fn playlist_sections_import_only_whole_bars_and_clean_marker_names() {
    let mid = path("sections-raw");
    let events = [
        0, 0xff, 6, 8, b' ', b'I', b'n', b't', b'r', b'o', 10, b' ', 0, 0x90, 60, 90, 1, 0xff, 6,
        1, b'X', // One tick after the bar must not overwrite Intro.
        119, 0x80, 60, 64, 0x8e, 0x08, 0xff, 6, 1, b'A', // 1,920 ticks, the start of bar 2.
        0, 0xff, 6, 1, b'B', 0, 0xff, 6, 2, b' ', 0, 0, 0xff, 0x2f, 0,
    ];
    fs::write(&mid, format0(&events)).unwrap();
    let p = midi::import(&mid).unwrap();
    assert_eq!(
        p.sections,
        [
            Section {
                bar: 0,
                name: "Intro".into()
            },
            Section {
                bar: 1,
                name: "B".into()
            },
        ]
    );
    fs::remove_file(mid).unwrap();
}

#[test]
fn timing_roll_exports_ordered_midi_note_pairs_in_pattern_and_song() {
    let file = path("roll");
    let mut p = Project::empty();
    p.patterns[0].notes.push(Note {
        delay_ticks: 2,
        hits: 3,
        ..Note::new(3, 0, 42, 1)
    });
    p.arrangement[0][0] = Some(0);
    for mode in [Mode::Pattern(0), Mode::Song] {
        midi::export(&p, mode, &file).unwrap();
        // 480 PPQ, 120 ticks per step. Onsets at 10, 50 and 90. The
        // previous note ends before the new attack at the same tick.
        let pairs = [
            10, 0x99, 42, 100, 40, 0x89, 42, 0, 0, 0x99, 42, 100, 40, 0x89, 42, 0, 0, 0x99, 42,
            100, 30, 0x89, 42, 0,
        ];
        let bytes = fs::read(&file).unwrap();
        assert!(bytes.windows(pairs.len()).any(|x| x == pairs));
        let opened = midi::import(&file).unwrap();
        assert_eq!(
            opened.patterns[0].notes,
            [Note {
                hits: 3,
                delay_ticks: 2,
                ..Note::new(0, 0, 42, 1)
            }]
        );
    }
    fs::remove_file(file).unwrap();
}

#[test]
fn timing_roll_round_trips_all_counts_and_preserves_uneven_velocities() {
    let file = path("roll-variants");
    let mut p = Project::empty();
    p.patterns[0].bars = 2;
    for (step, hits) in HIT_COUNTS.into_iter().enumerate() {
        p.patterns[0].notes.push(Note {
            hits,
            delay_ticks: TICKS_PER_STEP / hits - 1,
            ..Note::new(0, step as u8 * 2, 36, 2)
        });
    }
    p.patterns[0].notes.push(Note {
        hits: 8,
        delay_ticks: 2,
        ..Note::new(0, 31, 36, 1)
    });
    midi::export(&p, Mode::Pattern(0), &file).unwrap();
    let reopened = midi::import(&file).unwrap();
    assert_eq!(reopened.patterns[0].notes, p.patterns[0].notes);
    assert_eq!(reopened.bars(), 2);
    fs::write(
        &file,
        format0(&[
            0, 0x99, 42, 110, 60, 0x89, 42, 0, 0, 0x99, 42, 60, 60, 0x89, 42, 0, 0, 0xff, 0x2f, 0,
        ]),
    )
    .unwrap();
    let different = midi::import(&file).unwrap();
    let notes = &different.patterns[0].notes;
    assert_eq!(notes.len(), 2);
    assert_eq!((notes[0].velocity, notes[1].velocity), (110, 60));
    assert_eq!(
        (notes[1].step, notes[1].delay_ticks, notes[1].hits),
        (0, 12, 1)
    );
    fs::remove_file(file).unwrap();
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
    for sound in [
        Sound::Keys,
        Sound::Pad,
        Sound::Bell,
        Sound::Pluck,
        Sound::Marimba,
        Sound::Organ,
        Sound::Flute,
        Sound::Strings,
        Sound::FingerBass,
        Sound::TinePiano,
        Sound::MutedGuitar,
        Sound::PulseLead,
    ] {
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
fn expanded_bank_uses_distinct_midi_programs_and_preserves_timing() {
    let file = path("expanded-bank");
    let voices = [
        (Sound::BrightPiano, 1),
        (Sound::Harp, 46),
        (Sound::Vibraphone, 11),
        (Sound::Clarinet, 71),
        (Sound::SoftBrass, 61),
        (Sound::ReeseBass, 87),
    ];
    let mut p = Project::empty();
    p.tracks = voices.iter().map(|(sound, _)| Track::new(*sound)).collect();
    for (i, t) in p.tracks.iter().enumerate() {
        p.patterns[0].notes.push(Note {
            delay_ticks: i as u8,
            hits: 3,
            ..Note::new(i, 2, t.root(), 4)
        });
    }
    midi::export(&p, Mode::Pattern(0), &file).unwrap();
    let reopened = midi::import(&file).unwrap();
    assert_eq!(reopened.patterns[0].notes, p.patterns[0].notes);
    assert_eq!(reopened.tracks.len(), voices.len());
    for (track, (sound, program)) in reopened.tracks.iter().zip(voices) {
        assert_eq!(track.sound, sound);
        assert_eq!(track.midi_program, Some(program));
    }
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
    let tie = p.patterns[0].notes[0].tie;
    assert!(tie.is_some());
    assert_eq!(
        p.patterns[0].notes[0],
        Note {
            tie,
            velocity: 77,
            ..Note::new(0, 127, 64, 1)
        }
    );
    assert_eq!(
        p.patterns[1].notes[0],
        Note {
            tie,
            velocity: 77,
            ..Note::new(0, 0, 64, 1)
        }
    );
    midi::export(&p, Mode::Song, &file).unwrap();
    let roundtrip = midi::import(&file).unwrap();
    assert_eq!(roundtrip.patterns, p.patterns);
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

#[test]
fn meter_tempo_controls_and_unmapped_program_survive_project_and_song_export() {
    let midi_file = path("conductor");
    let project = midi_file.with_extension("music");
    fs::write(
        &midi_file,
        format0(&[
            0, 0xff, 0x58, 4, 3, 2, 24, 8, 0, 0xc0, 74, 0, 0xb0, 7, 111, 0, 10, 64, 0, 0x90, 60,
            99, 0x83, 0x60, 0xff, 0x51, 3, 15, 66, 64, 0, 0xff, 0x58, 4, 6, 3, 24, 8, 0, 0xe0, 0,
            96, 0, 0xb0, 64, 127, 120, 0x80, 60, 80, 120, 0xb0, 64, 0, 0, 0xff, 0x2f, 0,
        ]),
    )
    .unwrap();
    let p = midi::import(&midi_file).unwrap();
    assert_eq!(p.tempo, 120);
    assert_eq!(p.tempos, [Tempo { step: 4, bpm: 60 }]);
    assert_eq!(
        p.meter_at(0),
        Meter {
            step: 0,
            beats: 3,
            unit: 4
        }
    );
    assert_eq!(
        p.meter_at(4),
        Meter {
            step: 4,
            beats: 6,
            unit: 8
        }
    );
    assert_eq!(p.tracks[0].midi_program, Some(74));
    assert_eq!(p.tracks[0].sound, Sound::Keys);
    assert_eq!(p.tracks[0].controls.len(), 5);
    assert_eq!(
        p.tracks[0].controls[2],
        Control {
            step: 4,
            message: ControlMessage::Bend(12288)
        }
    );
    p.save(&project).unwrap();
    let saved = Project::load(&project).unwrap();
    assert_eq!(p, saved);
    midi::export(&saved, Mode::Song, &midi_file).unwrap();
    let q = midi::import(&midi_file).unwrap();
    assert_eq!(p.tempos, q.tempos);
    assert_eq!(p.meters, q.meters);
    assert_eq!(p.tracks[0].controls, q.tracks[0].controls);
    assert_eq!(q.tracks[0].midi_program, Some(74));
    midi::export(&saved, Mode::Pattern(0), &midi_file).unwrap();
    let single = midi::import(&midi_file).unwrap();
    assert!(single.tempos.is_empty() && single.tracks[0].controls.is_empty());
    assert_eq!(single.meter_at(0), Meter::default());
    fs::remove_file(project).unwrap();
    fs::remove_file(midi_file).unwrap();
}

#[test]
fn bad_meter_or_tempo_rejected_even_with_playable_notes() {
    let file = path("invalid-conductor");
    for event in [
        &[0, 0xff, 0x58, 4, 3, 5, 24, 8][..],
        &[0, 0xff, 0x58, 4, 0, 2, 24, 8],
        &[0, 0xff, 0x51, 3, 0, 1, 1],
    ] {
        let mut bytes = event.to_vec();
        bytes.extend_from_slice(&[0, 0x90, 60, 100, 120, 0x80, 60, 0, 0, 0xff, 0x2f, 0]);
        fs::write(&file, format0(&bytes)).unwrap();
        assert!(midi::import(&file).is_err());
    }
    fs::remove_file(file).unwrap();
}
