use music_project::{engine::*, model::*};
fn temp(id: &str) -> std::path::PathBuf {
    std::env::temp_dir().join(format!("music-{}-{}", std::process::id(), id))
}
#[test]
fn exact_long_transport_and_swing() {
    let mut p = Project::demo();
    for sr in [44100, 48000, 96000] {
        for bpm in [40, 117, 138, 240] {
            p.tempo = bpm;
            let end = (128. * 240. * sr as f64 / bpm as f64).round() as u64;
            for swing in [0, 20, 100] {
                p.swing = swing;
                assert_eq!(boundary(2048, sr, &p), end);
                assert!((1..=2048).all(|s| boundary(s, sr, &p) > boundary(s - 1, sr, &p)));
                if swing > 0 {
                    assert!(boundary(1, sr, &p) > boundary(2, sr, &p) / 2)
                }
            }
        }
    }
}
#[test]
fn silence_before_the_first_note_and_after_stop() {
    let mut p = Project::empty();
    p.patterns[0].notes.push(Note::new(0, 3, 36, 1));
    let mut e = Engine::new(RATE, &p);
    let m = Mode::Pattern(0);
    for _ in 0..boundary(3, RATE, &p) {
        assert_eq!(e.frame(&p, m, true), [0.; 2]);
    }
    assert!((0..100).any(|_| e.frame(&p, m, true)[0].abs() > 0.05));
    e.reset(&p, 0);
    assert!((0..100).all(|_| e.frame(&p, m, false) == [0.; 2]))
}
#[test]
fn all_sounds_have_energy() {
    let mut p = Project::empty();
    p.tempo = 170;
    for sound in BANK {
        p.tracks[0] = Track::new(sound);
        let root = sound.root();
        let mut e = Engine::new(RATE, &p);
        e.trigger(&p, Note::new(0, 0, root, 3));
        let mut peak = 0f32;
        for _ in 0..8000 {
            for x in e.frame(&p, Mode::Pattern(0), false) {
                assert!(x.is_finite() && x.abs() <= 1.);
                peak = peak.max(x.abs());
            }
        }
        assert!(peak > 0.01, "{sound:?}");
    }
}
#[test]
fn mixer_mute_solo_pan() {
    let mut p = Project::demo();
    p.tracks[0].solo = true;
    p.tracks[0].pan = -100;
    assert!(!p.audible(1));
    let mut e = Engine::new(RATE, &p);
    let mut peak = 0f32;
    for _ in 0..800 {
        let [l, r] = e.frame(&p, Mode::Pattern(0), true);
        assert_eq!(r, 0.);
        peak = peak.max(l.abs())
    }
    assert!(peak > 0.1);
    p.tracks[0].mute = true;
    e.sync(&p);
    assert_eq!(e.frame(&p, Mode::Pattern(0), true), [0.; 2])
}
#[test]
fn playlist_loop_and_pattern_length() {
    let mut p = Project::empty();
    p.patterns[0].notes.push(Note::new(0, 0, 36, 1));
    p.arrangement[0][1] = Some(0);
    assert_eq!(p.bars(), 2);
    let mut e = Engine::new(8000, &p);
    for _ in 0..boundary(16, 8000, &p) {
        assert_eq!(e.frame(&p, Mode::Song, true), [0.; 2]);
    }
    assert!((0..100).any(|_| e.frame(&p, Mode::Song, true)[0].abs() > 0.05));
    e.reset(&p, 31);
    for _ in 0..=boundary(32, 8000, &p) - boundary(31, 8000, &p) {
        e.frame(&p, Mode::Song, true);
    }
    assert_eq!(e.step, 0)
}
#[test]
fn exported_audio_matches_the_live_engine() {
    let p = Project::demo();
    let path = temp("test.wav");
    export(&p, Mode::Pattern(0), &path).unwrap();
    let mut r = hound::WavReader::open(&path).unwrap();
    assert_eq!(r.spec().sample_rate, RATE);
    assert_eq!(r.spec().channels, 2);
    assert_eq!(r.duration() as u64, boundary(16, RATE, &p));
    let mut e = Engine::new(RATE, &p);
    let mut frames = r.samples::<i16>();
    for _ in 0..boundary(16, RATE, &p) {
        let expected = e.frame(&p, Mode::Pattern(0), true);
        for x in expected {
            assert_eq!(frames.next().unwrap().unwrap(), (x * 32760.).round() as i16)
        }
    }
    drop(r);
    std::fs::remove_file(path).unwrap()
}
#[test]
fn portable_sample_and_project_roundtrip() {
    let wav = temp("sample.wav");
    let file = temp("beat.music");
    let spec = hound::WavSpec {
        channels: 2,
        sample_rate: 44100,
        bits_per_sample: 16,
        sample_format: hound::SampleFormat::Int,
    };
    let mut w = hound::WavWriter::create(&wav, spec).unwrap();
    for x in [32000i16, 30000, -32000, -30000] {
        w.write_sample(x).unwrap()
    }
    w.finalize().unwrap();
    let mut p = Project::demo();
    let sample = load_wav(&wav).unwrap();
    assert_eq!(sample.sample.as_ref().unwrap().pcm, vec![31000, -31000]);
    p.set_sound(0, sample);
    p.save(&file).unwrap();
    std::fs::remove_file(wav).unwrap();
    assert_eq!(Project::load(&file).unwrap(), p);
    p.tempo = 95;
    p.save(&file).unwrap();
    assert_eq!(Project::load(&file).unwrap(), p);
    std::fs::remove_file(file).unwrap()
}
#[test]
fn damaged_projects_cannot_overwrite_saved_work() {
    let path = temp("saved.music");
    let mut p = Project::demo();
    p.save(&path).unwrap();
    p.patterns[0].notes[0].track = 1000;
    assert!(p.save(&path).is_err());
    assert_eq!(Project::load(&path).unwrap(), Project::demo());
    std::fs::remove_file(path).unwrap();
    let mut p = Project::empty();
    p.arrangement[0][0] = Some(999);
    assert!(p.validate().is_err())
}
#[test]
fn remove_channel_keeps_instruments_aligned() {
    let mut p = Project::demo();
    let old = p.patterns[0].notes.iter().filter(|n| n.track == 6).count();
    p.remove_track(1);
    p.validate().unwrap();
    assert_eq!(p.tracks[5].sound, Sound::Keys);
    assert_eq!(
        p.patterns[0].notes.iter().filter(|n| n.track == 5).count(),
        old
    );
    for _ in 0..16 {
        p.remove_track(0)
    }
    assert_eq!(p.tracks.len(), 1);
    p.validate().unwrap()
}
