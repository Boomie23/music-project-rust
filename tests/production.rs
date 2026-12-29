use music_project::{engine::*, model::*};
fn temp(id: &str) -> std::path::PathBuf {
    std::env::temp_dir().join(format!("music-{}-{}", std::process::id(), id))
}

fn legacy_layout(file: &mut serde_json::Value, version: u8) {
    file["version"] = version.into();
    for field in ["lane_names", "arrangement"] {
        file[field].as_array_mut().unwrap().truncate(8);
    }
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
fn quiet_tail_filtered_percussion_settles_without_reset() {
    for rate in [44100, 48000, 96000] {
        let mut p = Project::empty();
        p.tracks.truncate(2);
        p.tracks[0] = Track::new(Sound::Hat);
        p.tracks[0].cutoff = 15;
        p.tracks[0].output = Some(1);
        p.tracks[0].insert.eq = [2, -1, 3];
        p.tracks[1].insert.eq = [-4, 1, 2];
        p.validate().unwrap();
        let mut engine = Engine::new(rate, &p);
        let mode = Mode::Pattern(0);
        let hit = Note::new(0, 0, Sound::Hat.root(), 1);
        engine.trigger(&p, hit);
        let onset: Vec<_> = (0..256).map(|_| engine.frame(&p, mode, false)).collect();
        assert!(onset.iter().flatten().any(|s| s.abs() > 0.001));
        for _ in 256..rate / 2 {
            engine.frame(&p, mode, false);
        }
        for _ in 0..512 {
            assert_eq!(engine.frame(&p, mode, false), [0.; 2], "rate {rate}");
        }
        engine.trigger(&p, hit);
        for expected in onset {
            assert_eq!(engine.frame(&p, mode, false), expected);
        }
    }
}

#[test]
fn timing_roll_migrates_v10_rejects_bad_fields_and_exports_exactly() {
    let file = temp("note-roll.music");
    let wave = temp("note-roll.wav");
    let mut p = Project::empty();
    p.swing = 47;
    p.tempo = 163;
    p.patterns[0].notes.push(Note::new(3, 1, 42, 1));
    p.arrangement[0][0] = Some(0);
    let mut legacy = serde_json::to_value(&p).unwrap();
    legacy_layout(&mut legacy, 10);
    let old = legacy["patterns"][0]["notes"][0].as_object_mut().unwrap();
    old.remove("hits");
    old.remove("delay_ticks");
    let previous = serde_json::to_vec(&legacy).unwrap();
    std::fs::write(&file, &previous).unwrap();
    assert_eq!(Project::load(&file).unwrap(), p);
    assert_eq!(std::fs::read(&file).unwrap(), previous);
    for (version, hits, delay, tie) in [
        (10, 2, 0, None),
        (11, 0, 0, None),
        (11, 5, 0, None),
        (11, 8, 3, None),
        (11, 1, 24, None),
        (11, 2, 0, Some(1)),
    ] {
        let mut bad = legacy.clone();
        bad["version"] = version.into();
        let n = &mut bad["patterns"][0]["notes"][0];
        n["hits"] = hits.into();
        n["delay_ticks"] = delay.into();
        n["tie"] = serde_json::json!(tie);
        std::fs::write(&file, serde_json::to_vec(&bad).unwrap()).unwrap();
        assert!(Project::load(&file).is_err());
    }
    p.patterns[0].notes[0].hits = 4;
    p.patterns[0].notes[0].delay_ticks = 3;
    p.save(&file).unwrap();
    let opened = Project::load(&file).unwrap();
    assert_eq!(opened, p);
    for mode in [Mode::Pattern(0), Mode::Song] {
        export(&opened, mode, &wave).unwrap();
        let mut wav = hound::WavReader::open(&wave).unwrap();
        let mut engine = Engine::new(RATE, &p);
        let start = boundary(1, RATE, &p);
        let span = boundary(2, RATE, &p) - start;
        let first = start + (span * 3 + 12) / 24;
        let mut expected = Engine::new(RATE, &p);
        let mut samples = wav.samples::<i16>();
        let mut audible = false;
        for i in 0..boundary(16, RATE, &p) {
            if [3, 9, 15, 21]
                .iter()
                .any(|tick| i == start + (span * tick + 12) / 24)
            {
                expected.trigger(&p, Note::new(3, 1, 42, 1));
            }
            let frame = engine.frame(&p, mode, true);
            assert_eq!(frame, expected.frame(&p, mode, false));
            if i < first {
                assert_eq!(frame, [0.; 2]);
            }
            for value in frame {
                let pcm = samples.next().unwrap().unwrap();
                audible |= pcm != 0;
                assert_eq!(pcm, (value * 32760.).round() as i16);
            }
        }
        assert!(audible && samples.next().is_none());
    }
    std::fs::remove_file(file).unwrap();
    std::fs::remove_file(wave).unwrap();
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
fn named_demo_reopens_and_renders_the_same_complete_stereo_mix() {
    let song = temp("named-demo.music");
    let before = temp("demo-original.wav");
    let after = temp("demo-reopened.wav");
    let mut p = Project::demo();
    export(&p, Mode::Song, &before).unwrap();
    for (bar, name) in [(0, "Intro"), (2, "Main"), (5, "Fill"), (6, "Return")] {
        assert!(p.edit_section(bar, Some(name)));
    }
    p.save(&song).unwrap();
    let reopened = Project::load(&song).unwrap();
    assert_eq!(p, reopened);
    export(&reopened, Mode::Song, &after).unwrap();
    assert!(std::fs::read(&before).unwrap() == std::fs::read(&after).unwrap());
    let reader = hound::WavReader::open(&after).unwrap();
    assert_eq!(reader.spec().sample_rate, 48_000);
    assert_eq!(reader.spec().channels, 2);
    assert_eq!(reader.spec().bits_per_sample, 16);
    assert_eq!(reader.duration(), 667_826);
    let mut peaks = [0; 2];
    for (i, sample) in reader.into_samples::<i16>().enumerate() {
        peaks[i % 2] = peaks[i % 2].max(sample.unwrap().unsigned_abs());
    }
    assert!(peaks.iter().all(|v| (1..32767).contains(v)), "{peaks:?}");
    for path in [song, before, after] {
        std::fs::remove_file(path).unwrap();
    }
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
    assert_eq!(sample.sample.as_ref().unwrap().pcm, vec![32000, -32000]);
    assert_eq!(sample.sample.as_ref().unwrap().right, vec![30000, -30000]);
    p.set_sound(0, sample);
    p.save(&file).unwrap();
    std::fs::remove_file(wav).unwrap();
    assert_eq!(Project::load(&file).unwrap(), p);
    let mut legacy = serde_json::to_value(&p).unwrap();
    legacy_layout(&mut legacy, 3);
    let data = serde_json::to_vec(&legacy).unwrap();
    std::fs::write(&file, &data).unwrap();
    assert_eq!(Project::load(&file).unwrap(), p);
    assert_eq!(std::fs::read(&file).unwrap(), data);
    let preset = temp("sampler.preset");
    let settings = Sampler {
        root: 48,
        slices: 1,
        cuts: None,
        start: 1,
        end: Some(2),
        reverse: true,
        mode: Playback::PingPong,
    };
    p.tracks[0].sampler = settings;
    p.tracks[0].save_preset(&preset).unwrap();
    let mut restored = Project::empty();
    restored.load_preset(1, &preset).unwrap();
    assert_eq!(restored.tracks[1].sampler, settings);
    std::fs::remove_file(preset).unwrap();
    for invalid in [
        Sampler {
            start: 2,
            ..settings
        },
        Sampler {
            end: Some(3),
            ..settings
        },
        Sampler {
            root: 108,
            ..settings
        },
    ] {
        restored.tracks[1].sampler = invalid;
        assert!(restored.validate().is_err());
    }
    let mut resized = settings;
    resized.rescale(2, 1);
    assert_eq!((resized.start, resized.end), (0, Some(1)));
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

#[test]
fn old_files_migrate_and_bad_layouts_are_rejected() {
    let path = temp("v1.music");
    let mut legacy = serde_json::to_value(Project::demo()).unwrap();
    legacy_layout(&mut legacy, 1);
    legacy.as_object_mut().unwrap().remove("lane_names");
    for track in legacy["tracks"].as_array_mut().unwrap() {
        for field in ["choke", "custom_name"] {
            track.as_object_mut().unwrap().remove(field);
        }
    }
    for pattern in legacy["patterns"].as_array_mut().unwrap() {
        pattern.as_object_mut().unwrap().remove("bars");
    }
    std::fs::write(&path, legacy.to_string()).unwrap();
    let mut p = Project::load(&path).unwrap();
    assert_eq!(p, Project::demo());
    legacy["version"] = 99.into();
    std::fs::write(&path, legacy.to_string()).unwrap();
    assert!(Project::load(&path).is_err());
    std::fs::remove_file(path).unwrap();

    assert!(p.resize_pattern(1, 2).is_err());
    assert_eq!(p, Project::demo());
    p.arrangement[1][1] = None;
    p.resize_pattern(1, 4).unwrap();
    assert_eq!(p.clip_at(1, 3), Some((0, 1)));
    assert_eq!(p.clip_at(1, 4), None);
    assert!(!p.can_place(1, 2, 0, None));
    assert!(p.can_place(1, 2, 1, Some((1, 0))));
    p.arrangement[1][2] = Some(0);
    assert!(p.validate().is_err());
    p.arrangement[1][2] = None;
    p.arrangement[2][127] = Some(1);
    assert!(p.validate().is_err());
    p.arrangement[2][127] = None;
    p.patterns[1].notes.push(Note::new(1, 63, 38, 1));
    assert!(p.resize_pattern(1, 3).is_err());
    p.validate().unwrap();
    p.patterns[1].notes.last_mut().unwrap().len = 2;
    assert!(p.validate().is_err());
    for bars in [0, MAX_BARS + 1, 255] {
        p.patterns[1].bars = bars;
        assert!(p.validate().is_err());
    }
}

#[test]
fn four_bar_melody_and_drums_roundtrip_and_render_32_bars() {
    let mut p = Project::empty();
    p.tempo = 217;
    p.swing = 37;
    p.tracks[6].echo = 0;
    p.tracks[6].pan = -100;
    p.tracks[0].pan = 100;
    p.resize_pattern(0, 4).unwrap();
    for (step, key) in [(3, 60), (21, 64), (42, 62), (63, 67)] {
        p.patterns[0].notes.push(Note::new(6, step, key, 1));
    }
    p.patterns.push(Pattern::default());
    p.patterns[1].pad(0, 0, 36, true);
    for bar in 0..32 {
        if bar % 4 == 0 {
            p.arrangement[0][bar] = Some(0);
        }
        p.arrangement[1][bar] = Some(1);
    }
    let file = temp("suite.music");
    p.save(&file).unwrap();
    let song = Project::load(&file).unwrap();
    std::fs::remove_file(file).unwrap();
    assert_eq!(song, p);
    assert_eq!(song.bars(), 32);
    assert_eq!(Mode::Pattern(0).bars(&song), 4);
    let wav = temp("suite.wav");
    for (mode, bars) in [(Mode::Pattern(0), 4), (Mode::Song, 32)] {
        export(&song, mode, &wav).unwrap();
        let mut reader = hound::WavReader::open(&wav).unwrap();
        assert_eq!(reader.duration() as u64, boundary(bars * 16, RATE, &song));
        for bar in 0..bars {
            for (step, channel) in [([3, 5, 10, 15][bar % 4], 0), (0, 1)] {
                let frame = boundary(bar * 16 + step, RATE, &song) as u32;
                reader.seek(frame.saturating_sub(1)).unwrap();
                let mut samples = reader.samples::<i16>().skip(channel).step_by(2);
                if frame > 0 {
                    assert!(samples.next().unwrap().unwrap().abs() <= 1);
                }
                assert_eq!(
                    samples.take(100).any(|x| x.unwrap().abs() > 100),
                    channel == 0 || mode == Mode::Song
                );
            }
        }
        drop(reader);
        std::fs::remove_file(&wav).unwrap();
    }
    p.arrangement[1].fill(None);
    assert_eq!(p.bars(), 32);
}

#[test]
fn loop_wraps_at_the_selected_bar_and_preserves_pattern_offset() {
    let mut p = Project::empty();
    p.resize_pattern(0, 4).unwrap();
    p.patterns[0].pad(0, 16, 36, true);
    p.arrangement[0][0] = Some(0);
    let mut engine = Engine::new(8000, &p);
    engine.song_loop = Some((1, 3));
    engine.reset(&p, 16);
    let start = boundary(16, 8000, &p);
    let mut peak = 0f32;
    for frame in start..boundary(48, 8000, &p) {
        let sample = engine.frame(&p, Mode::Song, true);
        peak = peak.max(sample[0].abs());
        if frame == start {
            assert_eq!(engine.step, 16);
        }
    }
    assert!(peak > 0.1);
    assert_eq!(engine.step, 47);
    assert!((0..100).any(|_| engine.frame(&p, Mode::Song, true)[0].abs() > 0.05));
    assert_eq!(engine.step, 16);
    engine.reset(&p, 0);
    engine.frame(&p, Mode::Pattern(0), true);
    assert_eq!(engine.step, 0);
}

#[test]
fn choke_groups_release_active_voices_without_muted_tracks_cutting_in() {
    let mut p = Project::empty();
    p.tracks[4].pan = -100;
    p.tracks[3].pan = 100;
    p.tracks[4].choke = 3;
    let tail = |p: &Project| {
        let mut engine = Engine::new(RATE, p);
        let mode = Mode::Pattern(0);
        engine.trigger(p, Note::new(4, 0, 46, 1));
        for _ in 0..1000 {
            engine.frame(p, mode, false);
        }
        engine.trigger(p, Note::new(3, 0, 42, 1));
        let mut tail = 0f32;
        for i in 0..800 {
            let frame = engine.frame(p, mode, false);
            if i >= 200 {
                tail = tail.max(frame[0].abs());
            }
        }
        tail
    };
    assert!(tail(&p) > 0.01);
    p.tracks[3].choke = 3;
    assert!(tail(&p) < 0.0001);
    p.tracks[3].mute = true;
    assert!(tail(&p) > 0.01);
    p.tracks[3].choke = 9;
    assert!(p.validate().is_err());
}

#[test]
fn recording_grid_follows_swing_and_keeps_absolute_loop_position() {
    let mut p = Project::empty();
    p.tempo = 120;
    p.swing = 100;
    for rate in [44100, 48000, 96000] {
        for snap in [1, 2, 4] {
            for step in (0..256).step_by(snap) {
                let left = boundary(step, rate, &p);
                let right = boundary(step + snap, rate, &p);
                let midpoint = (left + right).div_ceil(2);
                assert_eq!(nearest_step(midpoint - 1, rate, &p, snap as u8), step);
                assert_eq!(nearest_step(midpoint, rate, &p, snap as u8), step + snap);
            }
        }
    }
}

#[test]
fn releasing_a_monitored_chord_leaves_the_sequence_playing() {
    let mut p = Project::empty();
    p.tracks[6].echo = 0;
    p.tracks[6].sound = Sound::Saw;
    let mut live = Engine::new(RATE, &p);
    let mut reference = Engine::new(RATE, &p);
    let note = Note::new(6, 0, 60, 16);
    for engine in [&mut live, &mut reference] {
        engine.trigger(&p, note);
    }
    live.monitor(&p, 6, 0, 60, 90);
    live.monitor(&p, 6, 0, 64, 100);
    let mode = Mode::Pattern(0);
    let mut delta = 0.;
    for _ in 0..1000 {
        delta += (live.frame(&p, mode, false)[0] - reference.frame(&p, mode, false)[0]).abs();
    }
    assert!(delta > 1.);
    live.monitor(&p, 6, 0, 60, 0);
    live.monitor(&p, 6, 0, 64, 0);
    let mut signal = 0.;
    for i in 0..RATE {
        let a = live.frame(&p, mode, false);
        let b = reference.frame(&p, mode, false);
        if i > RATE / 2 {
            assert_eq!(a, b);
            signal += a[0].abs();
        }
    }
    assert!(signal > 1.);
}

#[test]
fn input_rate_preserves_time_and_interpolates_in_both_directions() {
    for (source, target) in [
        (44100, 48000),
        (48000, 44100),
        (96000, 48000),
        (48000, 48000),
    ] {
        let mut converter = InputRate::new(source, target);
        let mut frames = 0;
        for i in 0..=source {
            converter.push(i as f32 / source as f32, |x| {
                assert!((x - frames as f32 / target as f32).abs() < 0.0001);
                frames += 1;
            });
        }
        assert_eq!(frames, target + 1);
    }
}

#[test]
fn simulated_input_count_in_loopback_and_embedded_take_round_trip() {
    let mut p = Project::empty();
    p.tempo = 137;
    p.swing = 65;
    let rate = 44100;
    let plan = CapturePlan::new(&p, 0, rate, true, 23).unwrap();
    let mut engine = Engine::new(rate, &p);
    let tape = Tape::new(rate);
    tape.start(7);
    let marker = boundary(3, rate, &p) as usize;
    let stop = plan.lead + plan.offset + plan.length;
    let mut heard_count = false;
    for frame in 0..stop + 512 {
        let signal = if frame == plan.lead + plan.offset + marker || frame == stop - 1 {
            0.5
        } else {
            0.
        };
        let out = engine.capture_frame(&p, Mode::Pattern(0), plan, frame, signal, &tape);
        if frame < plan.lead {
            assert_eq!(engine.position(), 0);
            heard_count |= out[0].abs() > 0.01;
        } else {
            assert_eq!(out, [0., 0.]);
        }
    }
    assert!(heard_count);
    assert_eq!(engine.position(), plan.length as u64);
    assert_eq!(plan.beat(0), Some(1));
    assert_eq!(plan.beat(plan.lead - 1), Some(4));
    assert_eq!(plan.beat(plan.lead), None);
    tape.publish(stop + 512);
    assert_eq!(tape.progress(6), 0);
    let pcm = tape.read(plan.captured(tape.progress(7)));
    assert_eq!(pcm.len(), plan.length);
    assert_eq!(pcm.iter().position(|&x| x != 0), Some(marker));
    assert_eq!(pcm.last(), Some(&16384));
    let take = Sample {
        rate,
        pcm,
        right: vec![],
    };
    let index = p.add_recording(0, take.clone()).unwrap();
    p.add_recording(0, take).unwrap();
    assert_eq!(p.patterns[0].notes.len(), 2);
    p.arrangement[0][0] = Some(0);
    let project = temp("input.music");
    let audio = temp("input.wav");
    p.save(&project).unwrap();
    let loaded = Project::load(&project).unwrap();
    assert_eq!(loaded, p);
    assert_eq!(
        loaded.tracks[index].sample.as_ref().unwrap().pcm[marker],
        16384
    );
    export(&loaded, Mode::Song, &audio).unwrap();
    let mut wav = hound::WavReader::open(&audio).unwrap();
    assert_eq!(wav.duration() as u64, boundary(16, RATE, &p));
    let onset = wav.samples::<i16>().position(|x| x.unwrap() != 0).unwrap() / 2;
    assert!(onset.abs_diff(boundary(3, RATE, &p) as usize) <= 2);
    drop(wav);
    std::fs::remove_file(audio).unwrap();
    std::fs::remove_file(project).unwrap();
}

#[test]
fn trimming_keeps_synchronization_unless_moved_and_fades_do_not_mutate_source() {
    let source = Sample {
        right: vec![-1000; 12],
        rate: 48000,
        pcm: vec![1000; 12],
    };
    let mut edits = TakeEdits {
        start: 2,
        end: 10,
        fade_in: 2,
        fade_out: 2,
        align_start: false,
    };
    assert_eq!(
        edits.render(&source).unwrap().pcm,
        [0, 0, 0, 500, 1000, 1000, 1000, 1000, 500, 0]
    );
    edits.align_start = true;
    assert_eq!(
        edits.render(&source).unwrap().right,
        [0, -500, -1000, -1000, -1000, -1000, -500, 0]
    );
    assert_eq!(
        edits.render(&source).unwrap().pcm,
        [0, 500, 1000, 1000, 1000, 1000, 500, 0]
    );
    for end in [0, 2, 13] {
        edits.end = end;
        assert!(edits.render(&source).is_err());
    }
    assert_eq!(source.pcm, vec![1000; 12]);
}

#[test]
fn invalid_takes_leave_the_project_unchanged() {
    let mut p = Project::empty();
    p.tempo = 40;
    p.resize_pattern(0, 8).unwrap();
    assert!(CapturePlan::new(&p, 0, 48000, false, 0).is_err());
    let original = p.clone();
    for sample in [
        Sample {
            rate: 8000,
            right: vec![],
            pcm: vec![],
        },
        Sample {
            rate: 8000,
            right: vec![],
            pcm: vec![0; 240001],
        },
        Sample {
            rate: 0,
            right: vec![],
            pcm: vec![1],
        },
    ] {
        assert!(p.add_recording(0, sample).is_err());
        assert_eq!(p, original);
    }
    p.tracks.resize(MAX_TRACKS, Track::new(Sound::Keys));
    assert!(p.can_record(0).is_err());
    p.tracks.pop();
    p.patterns[0].notes = vec![Note::new(0, 0, 60, 1); MAX_NOTES];
    assert!(p.can_record(0).is_err());
}

#[test]
fn stems_align_and_reconstruct_mix_with_shared_returns_automation_and_chokes() {
    use std::fs;
    let parent = temp("stem-set");
    fs::create_dir(&parent).unwrap();
    let mut p = Project::empty();
    p.tempo = 240;
    p.title = "../Bad:name?".into();
    p.tracks[0].name = "A/B".into();
    p.tracks[1].name = "A:B".into();
    p.tracks[0].choke = 1;
    p.tracks[1].choke = 1;
    p.tracks[1].pan = 50;
    p.tracks[1].echo = 60;
    p.tracks[1].insert.sends = [65, 90];
    p.tracks[0].insert.eq = [5, -3, 2];
    p.tracks[0].insert.ratio = 4;
    p.tracks[1].pan_lane.edit(20, Some(-20));
    p.tracks[0].level_lane.edit(17, Some(92));
    p.tracks[2].mute = true;
    p.patterns[0].notes = vec![
        Note::new(0, 0, 36, 1),
        Note::new(1, 1, 38, 1),
        Note::new(2, 2, 39, 1),
    ];
    p.arrangement[0][1] = Some(0);
    let mut percents = vec![];
    let dir = export_stems(&p, Mode::Song, &parent, |n| {
        percents.push(n);
        true
    })
    .unwrap();
    assert_eq!(dir.parent(), Some(parent.as_path()));
    assert_eq!(percents.first(), Some(&0));
    assert_eq!(percents.last(), Some(&100));
    assert!(percents.is_sorted());
    let names = [
        "01 A_B.wav",
        "02 A_B.wav",
        "FX Echo.wav",
        "FX Room.wav",
        "FX Hall.wav",
    ];
    assert_eq!(fs::read_dir(&dir).unwrap().count(), 6);
    let n = boundary(32, RATE, &p) as usize;
    let mut sum = vec![0f32; n * 2];
    for name in names {
        let mut reader = hound::WavReader::open(dir.join(name)).unwrap();
        assert_eq!(reader.duration() as usize, n);
        assert_eq!(reader.spec().sample_format, hound::SampleFormat::Float);
        let mut peak = 0f32;
        for (i, s) in reader.samples::<f32>().enumerate() {
            let v = s.unwrap();
            if i < n {
                assert_eq!(v, 0.);
            }
            peak = peak.max(v.abs());
            sum[i] += v;
        }
        assert!(peak > 0.01);
    }
    let reference = parent.join("ordinary.wav");
    export(&p, Mode::Song, &reference).unwrap();
    let mix = dir.join("00 Mix.wav");
    assert_eq!(fs::read(&reference).unwrap(), fs::read(&mix).unwrap());
    for (sample, raw) in hound::WavReader::open(&mix)
        .unwrap()
        .samples::<i16>()
        .zip(sum)
    {
        let expected = (raw * p.master as f32 * 0.0105).tanh();
        assert_eq!(sample.unwrap(), (expected * 32760.).round() as i16);
    }
    let other = export_stems(&p, Mode::Song, &parent, |_| true).unwrap();
    assert_ne!(dir, other);
    for folder in [dir, other] {
        for name in names.into_iter().chain(["00 Mix.wav"]) {
            fs::remove_file(folder.join(name)).unwrap();
        }
        fs::remove_dir(folder).unwrap();
    }
    fs::remove_file(reference).unwrap();
    fs::remove_dir(parent).unwrap();
}

#[test]
fn cancelled_or_invalid_stem_export_leaves_existing_files_intact() {
    use std::fs;
    let parent = temp("cancel-stems");
    fs::create_dir(&parent).unwrap();
    let marker = parent.join("unchanged.txt");
    fs::write(&marker, b"existing").unwrap();
    let mut p = Project::empty();
    assert!(export_stems(&p, Mode::Song, &parent, |_| true).is_err());
    assert!(export_stems(&p, Mode::Pattern(0), &parent, |_| true).is_err());
    p.patterns[0].notes.push(Note::new(0, 0, 36, 1));
    let err = export_stems(&p, Mode::Pattern(0), &parent, |n| n < 20).unwrap_err();
    assert!(err.contains("cancelled"));
    assert_eq!(fs::read_dir(&parent).unwrap().count(), 1);
    assert_eq!(fs::read(&marker).unwrap(), b"existing");
    fs::remove_file(marker).unwrap();
    fs::remove_dir(parent).unwrap();
}

#[test]
fn version_two_migrates_and_malformed_automation_cannot_replace_it() {
    let file = temp("v2.music");
    let p = Project::demo();
    let mut legacy = serde_json::to_value(&p).unwrap();
    legacy_layout(&mut legacy, 2);
    std::fs::write(&file, legacy.to_string()).unwrap();
    let mut loaded = Project::load(&file).unwrap();
    assert_eq!(loaded, p);
    loaded.meters = vec![Meter {
        step: 0,
        beats: 3,
        unit: 0,
    }];
    assert!(loaded.save(&file).is_err());
    loaded = p.clone();
    loaded.tempos = vec![Tempo { step: 3, bpm: 140 }, Tempo { step: 1, bpm: 120 }];
    assert!(loaded.save(&file).is_err());
    loaded = p.clone();
    loaded.tracks[0].controls.push(Control {
        step: 0,
        message: ControlMessage::Cc(7, 128),
    });
    assert!(loaded.save(&file).is_err());
    assert_eq!(Project::load(&file).unwrap(), p);
    std::fs::remove_file(file).unwrap();
}
#[test]
fn playlist_sections_migrate_validate_and_keep_original_files() {
    let file = temp("sections.music");
    let mut p = Project::empty();
    p.arrangement[31][6] = Some(0);
    let mut old = serde_json::to_value(&p).unwrap();
    old["version"] = 12.into();
    let bytes = serde_json::to_vec(&old).unwrap();
    std::fs::write(&file, &bytes).unwrap();
    assert_eq!(Project::load(&file).unwrap(), p);
    assert_eq!(std::fs::read(&file).unwrap(), bytes);
    assert!(p.edit_section(5, Some("  Hook  ")));
    assert!(!p.edit_section(5, Some("Hook")));
    assert!(p.edit_section(1, Some("Verse")));
    assert!(p.edit_section(127, Some("Later")));
    assert_eq!(p.section_range(1), Some((1, 5)));
    assert_eq!(p.section_range(5), Some((5, 7)));
    assert_eq!(p.section_range(2), None);
    assert_eq!(p.section_range(127), None);
    assert!(!p.edit_section(128, Some("Past end")));
    assert!(!p.edit_section(1, Some(" \t ")));
    assert!(!p.edit_section(1, Some("A\nB")));
    assert!(!p.edit_section(1, Some(&"é".repeat(SECTION_NAME_LIMIT + 1))));
    assert_eq!(p.sections[0].name, "Verse");
    assert!(p.edit_section(1, Some("Verse 2")));
    assert!(p.edit_section(5, None));
    assert_eq!(p.section_range(1), Some((1, 7)));
    assert_eq!(p.bars(), 7);
    p.save(&file).unwrap();
    assert_eq!(Project::load(&file).unwrap(), p);
    for kind in [
        "legacy",
        "past",
        "duplicate",
        "descending",
        "control",
        "space",
        "long",
    ] {
        let mut bad = serde_json::to_value(&p).unwrap();
        match kind {
            "legacy" => bad["version"] = 12.into(),
            "past" => bad["sections"][1]["bar"] = BARS.into(),
            "duplicate" => bad["sections"][1]["bar"] = 1.into(),
            "descending" => bad["sections"][1]["bar"] = 0.into(),
            "control" => bad["sections"][1]["name"] = "One\nTwo".into(),
            "space" => bad["sections"][1]["name"] = "  ".into(),
            _ => bad["sections"][1]["name"] = "a".repeat(SECTION_NAME_LIMIT + 1).into(),
        }
        std::fs::write(&file, serde_json::to_vec(&bad).unwrap()).unwrap();
        assert!(Project::load(&file).is_err(), "{kind}");
    }
    std::fs::remove_file(file).unwrap();
}

#[cfg(windows)]
#[test]
fn playlist_section_clipboard_keeps_silent_steps_and_checks_full_span_at_edges() {
    use music_project::arrange::Block;
    let mut p = Project::empty();
    p.edit_section(3, Some("Drum break"));
    p.edit_section(5, Some("Lead"));
    p.arrangement[0][6] = Some(0);
    p.place_audio(zone_sample("Hit", 2000, -1800, 9000), 2, 31, 51, 2)
        .unwrap();
    p.place_audio(zone_sample("Tail", 2100, -1500, 8000), 2, 30, 79, 3)
        .unwrap();
    let (mut clip, skipped) = Block::section(&p, 3);
    assert_eq!(skipped, 1);
    assert_eq!((clip.start(), clip.length()), (48, 32));
    assert_eq!(clip.spans().len(), 1);
    assert!(!clip.fits(&p, 0, -49, true));
    assert!(!clip.fits(&p, 0, isize::MAX, true));
    assert!(!clip.fits(&p, 0, isize::MIN, true));
    assert!(!clip.fits(&p, 0, (SONG_STEPS - 79) as isize, true));
    let (mut paste, placed) = clip.placed(&p, 0, -48, true).unwrap();
    assert_eq!(placed.start(), 0);
    assert_eq!(placed.length(), 32);
    assert!(paste.audio_at(31, 3).is_some());
    assert_eq!(paste.audio_sources.len(), 2);
    let (last, end) = placed
        .placed(&paste, 0, (SONG_STEPS - 32) as isize, true)
        .unwrap();
    assert!(last.audio_at(31, SONG_STEPS - 29).is_some());
    assert_eq!(end.start(), SONG_STEPS - 32);
    assert!(end.placed(&last, 0, 32, true).is_err());
    assert_eq!(last.sections, p.sections);
    let file = temp("section-rests.music");
    last.save(&file).unwrap();
    assert_eq!(Project::load(&file).unwrap(), last);
    std::fs::remove_file(file).unwrap();
    clip.toggle(Block::region(&p, (31, 51), (31, 51)));
    assert_eq!((clip.start(), clip.length()), (0, 0));
    paste.edit_section(0, Some("Start"));
    let (mut group, _) = Block::section(&paste, 0);
    group.toggle(Block::region(&paste, (31, 51), (31, 51)));
    assert_eq!(group.start(), 3);
    assert_eq!(group.length(), 50);
}

#[cfg(windows)]
#[test]
fn playlist_sections_survive_midi_and_export_the_exact_selected_audio() {
    use music_project::midi;
    let file = temp("sections-export.music");
    let full = temp("sections-full.wav");
    let clip = temp("sections-clip.wav");
    let mid = temp("sections.mid");
    let mut p = Project::empty();
    p.patterns[0].notes.push(Note::new(0, 0, 36, 1));
    p.arrangement[0][..3].fill(Some(0));
    p.edit_tempo(16, Some(196));
    p.edit_meter(16, Some((7, 8)));
    p.swing = 35;
    export(&p, Mode::Song, &full).unwrap();
    p.edit_section(0, Some("Intro"));
    p.edit_section(1, Some("Refrão"));
    p.edit_section(2, Some(&"🎹".repeat(SECTION_NAME_LIMIT)));
    p.edit_section(3, Some("Future"));
    p.save(&file).unwrap();
    let saved = Project::load(&file).unwrap();
    let range = saved.section_range(1).unwrap();
    export_song_range(&saved, range, &clip, None, None).unwrap();
    let samples = |path| {
        hound::WavReader::open(path)
            .unwrap()
            .into_samples::<i16>()
            .map(Result::unwrap)
            .collect::<Vec<_>>()
    };
    let start = song_boundary(16, RATE, &p) as usize * 2;
    let end = song_boundary(32, RATE, &p) as usize * 2;
    let audio = samples(&clip);
    assert!(audio.iter().any(|&s| s != 0));
    assert!(audio == samples(&full)[start..end]);
    midi::export(&saved, Mode::Song, &mid).unwrap();
    let reopened = midi::import(&mid).unwrap();
    assert_eq!(reopened.sections, p.sections[..3]);
    assert_eq!(reopened.tempos, p.tempos);
    assert_eq!(reopened.meter_at(16), p.meter_at(16));
    midi::export(&saved, Mode::Pattern(0), &mid).unwrap();
    assert!(midi::import(&mid).unwrap().sections.is_empty());
    for path in [file, full, clip, mid] {
        std::fs::remove_file(path).unwrap();
    }
}

#[test]
fn playlist_conductor_edits_are_ordered_and_reject_invalid_changes() {
    let mut p = Project::empty();
    assert!(p.edit_tempo(SONG_STEPS - 1, Some(40)));
    assert!(p.edit_tempo(2, Some(240)));
    assert!(p.edit_tempo(2, Some(186)));
    assert!(p.edit_meter(15, Some((7, 8))));
    assert!(p.edit_meter(0, Some((3, 4))));
    assert!(p.edit_meter(15, Some((9, 16))));
    assert_eq!(p.tempo_at(1), p.tempo);
    assert_eq!(p.tempo_at(2), 186);
    assert_eq!(p.tempo_at(SONG_STEPS - 1), 40);
    assert_eq!(p.meter_at(14).beats, 3);
    assert_eq!(p.meter_at(15).unit, 16);
    assert_eq!(p.bars(), 0);
    p.validate().unwrap();
    let before = p.clone();
    for step in [0, 1, 2, SONG_STEPS - 1] {
        assert!(!p.edit_tempo(step, Some(39)));
        assert!(!p.edit_tempo(step, Some(241)));
        assert!(!p.edit_meter(step, Some((0, 4))));
        assert!(!p.edit_meter(step, Some((4, 3))));
    }
    for step in [SONG_STEPS, SONG_STEPS + 1, usize::MAX] {
        assert!(!p.edit_tempo(step, Some(100)));
        assert!(!p.edit_meter(step, Some((2, 2))));
    }
    assert!(!p.edit_tempo(0, None));
    assert!(!p.edit_tempo(2, Some(186)));
    assert!(!p.edit_meter(15, Some((9, 16))));
    assert_eq!(p, before);
    assert!(p.edit_tempo(2, None));
    assert!(p.edit_meter(0, None));
    assert_eq!(p.tempo_at(2), p.tempo);
    assert_eq!(p.meter_at(0), Meter::default());
    assert_eq!(p.meter_at(15).beats, 9);
    assert!(!p.edit_meter(0, None));
    assert!(!p.edit_tempo(2, None));
    p.validate().unwrap();
}

#[test]
fn playlist_conductor_reopens_and_renders_exact_song_pattern_and_midi_lengths() {
    use music_project::midi;
    let mut p = Project::empty();
    p.patterns[0].notes.push(Note::new(0, 0, 36, 1));
    p.arrangement[0][0] = Some(0);
    p.edit_tempo(0, Some(120));
    p.edit_tempo(4, Some(60));
    p.edit_tempo(12, Some(240));
    p.edit_meter(0, Some((4, 4)));
    p.edit_meter(4, Some((6, 8)));
    p.edit_meter(12, Some((3, 4)));
    let file = temp("conductor.music");
    let wav = temp("conductor.wav");
    let mid = temp("conductor.mid");
    p.save(&file).unwrap();
    let saved = Project::load(&file).unwrap();
    assert_eq!(saved, p);
    // 4 steps at 120 BPM + 8 at 60 + 4 at 240 = 2.75 seconds.
    for (mode, frames) in [(Mode::Song, RATE * 11 / 4), (Mode::Pattern(0), RATE * 2)] {
        export(&saved, mode, &wav).unwrap();
        let mut reader = hound::WavReader::open(&wav).unwrap();
        assert_eq!(reader.duration(), frames);
        assert_eq!(reader.spec().channels, 2);
        assert!(reader.samples::<i16>().any(|v| v.unwrap() != 0));
        midi::export(&saved, mode, &mid).unwrap();
        let imported = midi::import(&mid).unwrap();
        assert_eq!(imported.tempo, saved.tempo);
        if mode == Mode::Song {
            assert_eq!(imported.tempos, saved.tempos);
            assert_eq!(imported.meters, saved.meters);
        } else {
            assert!(imported.tempos.is_empty());
            assert_eq!(imported.meters, [Meter::default()]);
        }
    }
    for path in [file, wav, mid] {
        std::fs::remove_file(path).unwrap();
    }
}

#[test]
fn tempo_map_tracks_song_clock_across_loops_and_wav() {
    let mut p = Project::empty();
    p.tempo = 120;
    p.tempos.push(Tempo { step: 4, bpm: 60 });
    p.arrangement[0][0] = Some(0);
    assert_eq!(song_boundary(16, RATE, &p), RATE as u64 * 7 / 2);
    let mut e = Engine::new(RATE, &p);
    for pass in 0..2 {
        for step in 0..16 {
            let time = pass * song_boundary(16, RATE, &p) + song_boundary(step, RATE, &p);
            while e.position() < time {
                e.frame(&p, Mode::Song, true);
            }
            e.frame(&p, Mode::Song, true);
            assert_eq!(e.step, step);
        }
    }
    let file = temp("tempo.wav");
    for (mode, frames) in [(Mode::Song, RATE * 7 / 2), (Mode::Pattern(0), RATE * 2)] {
        export(&p, mode, &file).unwrap();
        assert_eq!(hound::WavReader::open(&file).unwrap().duration(), frames);
    }
    std::fs::remove_file(file).unwrap();
}

#[cfg(windows)]
#[test]
fn resample_pattern_and_loop_are_identical_to_export_and_portable() {
    let mut p = Project::empty();
    p.tempo = 240;
    p.arrangement[0][0] = Some(0);
    p.arrangement[0][1] = Some(0);
    p.tempos.push(Tempo { step: 17, bpm: 217 });
    p.patterns[0].notes.push(Note::new(0, 3, 60, 2));
    p.tracks[0].chain.push(EffectSlot::new(Processor::Drive));
    p.tracks[0].pan_lane.edit(17, Some(-70));
    let wave = temp("resample-ref.wav");
    let file = temp("resampled.music");
    for (mode, bars) in [(Mode::Pattern(0), None), (Mode::Song, Some((1, 2)))] {
        if let Some(range) = bars {
            export_song_range(&p, range, &wave, None, None).unwrap();
        } else {
            export(&p, mode, &wave).unwrap();
        }
        let progress = &mut Vec::new();
        let sample = resample_mix(&p, mode, bars, None, None, |pc| {
            progress.push(pc);
            true
        })
        .unwrap();
        assert_eq!(progress.first(), Some(&0));
        assert_eq!(progress.last(), Some(&100));
        assert!(progress.windows(2).all(|pair| pair[0] <= pair[1]));
        let reference = hound::WavReader::open(&wave)
            .unwrap()
            .into_samples::<i16>()
            .map(Result::unwrap)
            .collect::<Vec<_>>();
        assert!(sample.pcm.iter().eq(reference.iter().step_by(2)));
        assert!(sample.right.iter().eq(reference.iter().skip(1).step_by(2)));
        let mut next = p.clone();
        let added = next.add_resample(sample).unwrap();
        assert_eq!(added, p.tracks.len());
        assert_eq!(next.patterns, p.patterns);
        assert_eq!(next.arrangement, p.arrangement);
        next.save(&file).unwrap();
        let reopened = Project::load(&file).unwrap();
        assert!(reopened == next);
        let mut old = Engine::new(RATE, &p);
        let mut new = Engine::new(RATE, &reopened);
        for _ in 0..song_boundary(32, RATE, &p) {
            assert_eq!(
                old.frame(&p, Mode::Song, true),
                new.frame(&reopened, Mode::Song, true)
            );
        }
        let mut test = reopened;
        test.patterns[0].notes = vec![Note::new(added, 0, test.tracks[added].root(), 16)];
        let mut player = Engine::new(RATE, &test);
        assert!((0..RATE).any(|_| player.frame(&test, Mode::Pattern(0), true) != [0., 0.]));
    }
    for path in [file, wave] {
        std::fs::remove_file(path).unwrap();
    }
}

#[cfg(windows)]
#[test]
fn resample_refuses_silence_overlength_bad_selections_and_cancellation() {
    let mut p = Project::empty();
    p.tempo = 120;
    p.arrangement[0][0] = Some(0);
    p.arrangement[0][15] = Some(0);
    assert!(
        resample_mix(&p, Mode::Pattern(0), None, None, None, |_| true)
            .unwrap_err()
            .contains("silent")
    );
    p.patterns[0].notes.push(Note::new(0, 0, 60, 1));
    let capture = |mode, bars| resample_mix(&p, mode, bars, None, None, |_| true);
    assert!(capture(Mode::Song, Some((0, 16)))
        .unwrap_err()
        .contains("30 seconds"));
    assert!(capture(Mode::Song, None).is_err());
    assert!(capture(Mode::Song, Some((1, 0))).is_err());
    assert!(capture(Mode::Pattern(0), Some((0, 1))).is_err());
    assert!(capture(Mode::Pattern(90), None).is_err());
    for stop in [0, 26, 100] {
        let error =
            resample_mix(&p, Mode::Song, Some((15, 16)), None, None, |pc| pc < stop).unwrap_err();
        assert!(error.contains("cancelled"));
    }
    let mut bank = p.clone();
    bank.tracks
        .resize_with(MAX_TRACKS, || Track::new(Sound::Keys));
    let sample = capture(Mode::Pattern(0), None).unwrap();
    assert!(bank.add_resample(sample).is_err());
    assert_eq!(bank.tracks.len(), MAX_TRACKS);
    bank.validate().unwrap();
}

#[cfg(windows)]
#[test]
fn playlist_loop_wav_keeps_leading_sustain_and_exact_tempo_boundaries() {
    let mut p = Project::empty();
    p.tempo = 171;
    p.swing = 37;
    p.tempos.push(Tempo { step: 11, bpm: 149 });
    p.tempos.push(Tempo { step: 23, bpm: 193 });
    p.tracks[6].sound = Sound::Saw;
    p.tracks[6].pan_lane.edit(20, Some(40));
    p.arrangement[0][0] = Some(0);
    p.patterns[0].bars = 3;
    p.patterns[0].notes.push(Note::new(6, 12, 60, 25));
    let song = temp("ruler.music");
    let full = temp("ruler-full.wav");
    let cut = temp("ruler-cut.wav");
    p.save(&song).unwrap();
    let p = Project::load(&song).unwrap();
    export(&p, Mode::Song, &full).unwrap();
    let pcm = |path: &std::path::Path| {
        hound::WavReader::open(path)
            .unwrap()
            .into_samples::<i16>()
            .map(Result::unwrap)
            .collect::<Vec<_>>()
    };
    let reference = pcm(&full);
    let at = |bar| song_boundary(bar * 16, RATE, &p) as usize * 2;
    assert!(reference[at(1)..at(1) + 128].iter().any(|&v| v != 0));
    for (a, b) in [(1, 2), (0, 1), (1, 3), (0, 3)] {
        export_song_range(&p, (a, b), &cut, None, None).unwrap();
        let samples = pcm(&cut);
        assert_eq!(samples.len(), at(b) - at(a));
        assert!(samples == reference[at(a)..at(b)], "bars {a}..{b}");
    }
    let existing = std::fs::read(&cut).unwrap();
    for range in [(1, 1), (2, 1), (0, 4), (0, usize::MAX)] {
        assert!(export_song_range(&p, range, &cut, None, None).is_err());
        assert!(std::fs::read(&cut).unwrap() == existing);
    }
    for path in [song, full, cut] {
        std::fs::remove_file(path).unwrap();
    }
}

#[test]
fn linked_sustain_matches_an_unsplit_note_across_clip_boundary() {
    let mut p = Project::empty();
    p.tempo = 200;
    p.tracks[6].sound = Sound::Saw;
    p.arrangement[0][0] = Some(0);
    p.arrangement[0][1] = Some(1);
    p.patterns.push(Pattern::default());
    p.patterns[0].notes.push(Note {
        tie: Some(3),
        ..Note::new(6, 14, 60, 2)
    });
    p.patterns[1].notes.push(Note {
        tie: Some(3),
        ..Note::new(6, 0, 60, 4)
    });
    let mut one = p.clone();
    one.arrangement[0][1] = None;
    one.patterns[0].bars = 2;
    one.patterns[0].notes[0] = Note::new(6, 14, 60, 6);
    let mut a = Engine::new(8000, &p);
    let mut b = Engine::new(8000, &one);
    for frame in 0..boundary(32, 8000, &p) {
        if frame == boundary(15, 8000, &p) {
            a.sync(&p);
        }
        assert_eq!(
            a.frame(&p, Mode::Song, true),
            b.frame(&one, Mode::Song, true)
        );
    }
}

#[test]
fn song_controllers_hold_release_pan_and_mute_a_note() {
    let mut p = Project::empty();
    p.tempo = 120;
    p.tracks[6].sound = Sound::Saw;
    p.tracks[6].echo = 0;
    p.tracks[6].controls = vec![
        Control {
            step: 0,
            message: ControlMessage::Cc(64, 127),
        },
        Control {
            step: 0,
            message: ControlMessage::Cc(10, 0),
        },
        Control {
            step: 6,
            message: ControlMessage::Cc(7, 0),
        },
        Control {
            step: 7,
            message: ControlMessage::Cc(64, 0),
        },
        Control {
            step: 12,
            message: ControlMessage::Cc(7, 127),
        },
    ];
    p.patterns[0].notes.push(Note::new(6, 0, 60, 1));
    p.arrangement[0][0] = Some(0);
    let mut e = Engine::new(8000, &p);
    let mut audible = false;
    for i in 0..16000 {
        let [l, r] = e.frame(&p, Mode::Song, true);
        assert_eq!(r, 0.);
        if (5000..6000).contains(&i) {
            audible |= l.abs() > 0.01;
        }
        if i >= 6000 {
            assert!(l.abs() < 0.0001);
        }
    }
    assert!(audible);
}

#[test]
fn mixer_saves_reindexes_and_validates_sidechains_and_curves() {
    let mut p = Project::empty();
    p.tracks[4].insert = Insert {
        eq: [-12, 7, 10],
        ratio: 4,
        sidechain: Some(2),
        sends: [33, 75],
        ..Default::default()
    };
    let lane = &mut p.tracks[4].pan_lane;
    lane.edit(10, Some(-30));
    lane.edit(0, Some(60));
    lane.edit(10, Some(-60));
    assert_eq!(lane.at(5, 0), 0.);
    assert_eq!(lane.at(11, 0), -60.);
    let file = temp("insert.music");
    p.save(&file).unwrap();
    assert_eq!(Project::load(&file).unwrap(), p);
    p.remove_track(1);
    assert_eq!(p.tracks[3].insert.sidechain, Some(1));
    p.remove_track(1);
    assert_eq!(p.tracks[2].insert.sidechain, None);
    p.validate().unwrap();
    for invalid in [2, usize::MAX] {
        p.tracks[2].insert.sidechain = Some(invalid);
        assert!(p.save(&file).is_err());
    }
    p.tracks[2].insert.sidechain = None;
    p.tracks[2].insert.release = 0;
    assert!(p.validate().is_err());
    p.tracks[2].insert.release = 10;
    p.tracks[2].level_lane.edit(SONG_STEPS, Some(77));
    assert!(p.validate().is_err());
    p.tracks[2].level_lane.edit(SONG_STEPS, None);
    p.tracks[2].level_lane.edit(2, Some(-1));
    assert!(p.validate().is_err());
    p.tracks[2].level_lane.edit(2, Some(30));
    p.tracks[2].pan_lane.0.reverse();
    assert!(p.validate().is_err());
    assert_eq!(Project::load(&file).unwrap().tracks.len(), 8);
    std::fs::remove_file(file).unwrap();
}

#[test]
fn sidechain_works_pre_fader_in_either_direction_and_respects_bypass() {
    fn energy(p: &Project) -> f32 {
        let mut engine = Engine::new(RATE, p);
        (0..4096)
            .map(|_| engine.frame(p, Mode::Pattern(0), true)[0].powi(2))
            .sum()
    }
    let mut p = Project::empty();
    p.tracks[0].level = 0;
    p.patterns[0].notes = vec![Note::new(0, 0, 36, 1), Note::new(6, 0, 60, 8)];
    let clean = energy(&p);
    assert!(clean > 0.1);
    p.tracks[6].insert = Insert {
        ratio: 10,
        threshold: -38,
        attack: 1,
        sidechain: Some(0),
        ..Default::default()
    };
    let ducked = energy(&p);
    assert!(ducked < clean * 0.3);
    p.tracks.swap(0, 6);
    p.patterns[0].notes[0].track = 6;
    p.patterns[0].notes[1].track = 0;
    p.tracks[0].insert.sidechain = Some(6);
    assert_eq!(energy(&p), ducked);
    p.tracks[0].insert.wet = 0;
    assert_eq!(energy(&p), clean);
    p.tracks[0].insert.wet = 100;
    p.tracks[6].mute = true;
    assert_eq!(energy(&p), clean);
}

#[test]
fn song_automation_survives_seek_and_reset_without_leaking_into_pattern_playback() {
    let mut p = Project::empty();
    p.patterns[0].notes.push(Note::new(0, 4, 36, 1));
    p.arrangement[0][0] = Some(0);
    p.tracks[0].level_lane.edit(2, Some(0));
    p.tracks[0].level_lane.edit(8, Some(0));
    p.tracks[0].insert.sends = [100, 100];
    let mut engine = Engine::new(RATE, &p);
    engine.reset(&p, 4);
    assert!((0..4000).all(|_| engine.frame(&p, Mode::Song, true) == [0.; 2]));
    engine.reset(&p, 4);
    assert!((0..4000).any(|_| engine.frame(&p, Mode::Pattern(0), true)[0].abs() > 0.01));
    engine.reset(&p, 0);
    assert!((0..4096).all(|_| engine.frame(&p, Mode::Song, true) == [0.; 2]));
}

#[test]
fn stereo_phase_survives_inserts_and_a_portable_preset() {
    let source = Sample {
        rate: RATE,
        pcm: vec![12000; 4800],
        right: vec![-12000; 4800],
    };
    let mut p = Project::empty();
    let index = p.add_recording(0, source).unwrap();
    let t = &mut p.tracks[index];
    t.envelope.enabled = true;
    t.insert.ratio = 5;
    t.insert.eq = [3, -5, 2];
    let mut e = Engine::new(RATE, &p);
    let mut peak = 0f32;
    for _ in 0..4800 {
        let [l, r] = e.frame(&p, Mode::Pattern(0), true);
        assert!((l + r).abs() < 0.00001);
        peak = peak.max(l.abs());
    }
    assert!(peak > 0.02);
    let file = temp("stereo.sound");
    p.tracks[index].save_preset(&file).unwrap();
    let mut destination = Project::empty();
    destination.tracks[0].level = 23;
    destination.tracks[0].level_lane.edit(0, Some(56));
    destination.patterns[0].notes.push(Note::new(0, 0, 36, 1));
    destination.load_preset(0, &file).unwrap();
    let t = &destination.tracks[0];
    assert_eq!(t.level, 23);
    assert_eq!(t.level_lane.at(0, 23), 56.);
    assert_eq!(t.insert, Insert::default());
    assert_eq!(t.sample, p.tracks[index].sample);
    assert!(t.envelope.enabled);
    assert_eq!(destination.patterns[0].notes[0].key, Sound::Sample.root());
    destination.validate().unwrap();
    let original = destination.clone();
    let mut invalid: serde_json::Value =
        serde_json::from_slice(&std::fs::read(&file).unwrap()).unwrap();
    invalid["sample"]["right"] = serde_json::json!([0]);
    std::fs::write(&file, serde_json::to_vec(&invalid).unwrap()).unwrap();
    assert!(destination.load_preset(0, &file).is_err());
    assert_eq!(destination, original);
    std::fs::remove_file(file).unwrap();
}

#[test]
fn stretch_preserves_channel_alignment_length_and_repetition_period() {
    // A repeating diagnostic ramp exposes a resampling pitch shift.
    let pcm: Vec<i16> = (0..24000).map(|i| ((i % 97) * 200 - 9600) as i16).collect();
    let right = pcm.iter().map(|x| -*x).collect();
    let source = Sample {
        rate: RATE,
        pcm,
        right,
    };
    for percent in [50, 87, 100, 150, 200] {
        let result = stretch(&source, percent).unwrap();
        assert_eq!(result.pcm.len(), 240 * percent as usize);
        assert_eq!(result.pcm.len(), result.right.len());
        assert!(result
            .pcm
            .iter()
            .zip(&result.right)
            .all(|(&x, &y)| (x + y).abs() <= 1));
        let resets = result
            .pcm
            .windows(2)
            .filter(|v| v[0] - v[1] > 10000)
            .count();
        assert!(
            resets.abs_diff(result.pcm.len() / 97) < 4,
            "{percent}% had {resets} resets"
        );
        if percent == 100 {
            assert_eq!(result, source);
        }
    }
    for percent in [49, 201] {
        assert!(stretch(&source, percent).is_err());
    }
    let mut mono = Sample {
        rate: 8000,
        pcm: vec![0; 319],
        right: vec![],
    };
    assert!(stretch(&mono, 150).is_err());
    mono.pcm.resize(320, 0);
    assert_eq!(stretch(&mono, 50).unwrap().pcm.len(), 160);
    mono.pcm.resize(120001, 0);
    assert!(stretch(&mono, 200).is_err());
}

#[test]
fn envelopes_gate_samples_and_preserve_earlier_project_defaults() {
    let mut p = Project::empty();
    let i = p
        .add_recording(
            0,
            Sample {
                rate: RATE,
                pcm: vec![16384; RATE as usize],
                right: vec![],
            },
        )
        .unwrap();
    p.patterns[0].notes[0].len = 1;
    p.tracks[i].envelope = Envelope {
        enabled: true,
        attack: 20,
        decay: 20,
        sustain: 50,
        release: 10,
    };
    let mut engine = Engine::new(RATE, &p);
    let gate = boundary(1, RATE, &p) as usize;
    let data: Vec<_> = (0..gate + 1200)
        .map(|_| engine.frame(&p, Mode::Pattern(0), true)[0])
        .collect();
    assert!(data[100] < data[950] * 0.15);
    assert!(data[2000] < data[950] * 0.55);
    assert!(data[gate + 200] < data[2000] * 0.7);
    assert!(data[gate + 1000].abs() < 0.0001);
    let mut data = serde_json::to_value(&p).unwrap();
    let track = data["tracks"][i].as_object_mut().unwrap();
    for field in ["envelope", "insert", "pan_lane", "level_lane"] {
        track.remove(field);
    }
    data["patterns"][0]["notes"][0]
        .as_object_mut()
        .unwrap()
        .remove("slide");
    let restored: Project = serde_json::from_value(data).unwrap();
    restored.validate().unwrap();
    assert_eq!(restored.tracks[i].envelope, Envelope::default());
    assert_eq!(restored.patterns[0].notes[0].slide, 0);
    p.tracks[i].envelope.release = 0;
    assert!(p.validate().is_err());
}

#[test]
fn per_note_slide_changes_playback_and_rejects_bad_ranges() {
    let mut p = Project::empty();
    p.patterns[0].notes.push(Note::new(6, 0, 60, 2));
    let render = |p: &Project| {
        let mut engine = Engine::new(RATE, p);
        (0..4096)
            .map(|_| engine.frame(p, Mode::Pattern(0), true)[0])
            .collect::<Vec<_>>()
    };
    let flat = render(&p);
    p.patterns[0].notes[0].slide = 12;
    let up = render(&p);
    assert!(up.iter().zip(&flat).any(|(x, y)| (x - y).abs() > 0.05));
    let file = temp("slide.music");
    p.save(&file).unwrap();
    assert_eq!(render(&Project::load(&file).unwrap()), up);
    std::fs::remove_file(file).unwrap();
    p.patterns[0].notes[0].slide = -25;
    assert!(p.validate().is_err());
}

fn budget_project() -> Project {
    let mut p = Project::demo();
    for (i, t) in p.tracks.iter_mut().enumerate() {
        t.insert.sends = [25, 30];
        t.insert.ratio = 3;
        t.insert.eq = [1, -1, 1];
        t.pan_lane.edit(64, Some(40));
        if i != 0 {
            t.insert.sidechain = Some(0);
        }
    }
    p
}

fn reference_mix(p: &Project, name: &str) -> Vec<i16> {
    let file = temp(name);
    export(p, Mode::Song, &file).unwrap();
    let reference: Vec<_> = hound::WavReader::open(&file)
        .unwrap()
        .samples::<i16>()
        .collect::<Result<_, _>>()
        .unwrap();
    std::fs::remove_file(file).unwrap();
    reference
}

// Read the render thread's cumulative kernel and user time only at the
// edges of a benchmark, outside every timed block and the device callback.
#[cfg(windows)]
fn render_thread_seconds() -> f64 {
    use windows_sys::Win32::{
        Foundation::FILETIME,
        System::Threading::{GetCurrentThread, GetThreadTimes},
    };
    let [mut creation, mut exit, mut kernel, mut user] = [FILETIME::default(); 4];
    // SAFETY: the pseudo handle stays on this thread. All four outputs
    // point to distinct, initialized FILETIME values for the whole call.
    let ok = unsafe {
        GetThreadTimes(
            GetCurrentThread(),
            &mut creation,
            &mut exit,
            &mut kernel,
            &mut user,
        )
    };
    assert_ne!(
        ok,
        0,
        "GetThreadTimes failed: {}",
        std::io::Error::last_os_error()
    );
    let ticks = |v: FILETIME| (u64::from(v.dwHighDateTime) << 32) | u64::from(v.dwLowDateTime);
    (ticks(kernel) + ticks(user)) as f64 / 10_000_000.
}

fn time_blocks(p: &Project, reference: &[i16], frames: usize) {
    let mut engine = Engine::new(RATE, p);
    let mut timings = Vec::with_capacity(reference.len().div_ceil(2 * frames));
    let mut block = vec![[0.; 2]; frames];
    #[cfg(windows)]
    let start = (std::time::Instant::now(), render_thread_seconds());
    for expected in reference.chunks(frames * 2) {
        let begin = std::time::Instant::now();
        for frame in &mut block {
            *frame = engine.frame(p, Mode::Song, true);
        }
        let elapsed = begin.elapsed().as_secs_f64();
        timings.push(100. * elapsed * RATE as f64 / frames as f64);
        for (x, y) in block.iter().flatten().zip(expected) {
            assert_eq!((*x * 32760.).round() as i16, *y);
        }
    }
    // The full pass includes PCM checks. Kernel accounting is coarser
    // than Instant, so it cannot identify why an individual block was late.
    #[cfg(windows)]
    let totals = (
        start.0.elapsed().as_secs_f64(),
        render_thread_seconds() - start.1,
    );
    timings.sort_by(f64::total_cmp);
    let n = timings.len();
    println!("{frames:4} frames    {n:5} blocks    mean {:5.2}%    p99 {:5.2}%    p99.9 {:5.2}%    max {:5.2}%    missed {}    exact PCM",
            timings.iter().sum::<f64>()/n as f64,timings[n*99/100],timings[n*999/1000],timings[n-1],
            timings.iter().filter(|x|**x>100.).count());
    #[cfg(windows)]
    println!(
        "    Full pass including PCM checks    wall {:.3} s    thread CPU {:.3} s",
        totals.0, totals.1
    );
}

#[test]
#[ignore = "Measure with a release build on an otherwise idle PC"]
fn render_budget_and_pcm_parity() {
    let p = budget_project();
    let reference = reference_mix(&p, "budget-reference.wav");
    for frames in [64, 128, 256, 480, 512, 1024, 2048] {
        time_blocks(&p, &reference, frames);
    }
}

#[test]
#[ignore = "Measure 64-frame scheduling with a concurrent WAV export in release"]
fn short_block_contention() {
    let p = budget_project();
    let reference = reference_mix(&p, "contention-reference.wav");
    print!("Alone    ");
    time_blocks(&p, &reference, 64);
    let start = std::sync::Barrier::new(2);
    std::thread::scope(|scope| {
        let worker = scope.spawn(|| {
            start.wait();
            reference_mix(&p, "contention-worker.wav")
        });
        print!("With WAV ");
        start.wait();
        time_blocks(&p, &reference, 64);
        assert!(reference == worker.join().unwrap());
    });
}

#[cfg(windows)]
#[test]
#[ignore = "Measure a populated Windows 808 rack at 64 frames and the observed 480-frame period"]
fn windows_instrument_rack_budget() {
    let mut p = Project::starter_808([true; KIT_808.len()]).unwrap();
    p.tracks.extend(
        [
            Sound::FingerBass,
            Sound::TinePiano,
            Sound::MutedGuitar,
            Sound::PulseLead,
        ]
        .map(Track::new),
    );
    // Trigger every voice at its own root. Stagger retriggers and hammer
    // velocities to exercise chokes, envelopes and both stereo returns.
    for (i, track) in p.tracks.iter_mut().enumerate() {
        track.insert.eq = [-1, 2, 1];
        track.insert.sends = [15, 20];
        let pitched = track.sound.melodic();
        let interval = if pitched { 4 } else { 2 };
        for step in (i as u8 % interval..STEPS).step_by(interval as usize) {
            let mut n = Note::new(i, step, track.root(), interval.min(STEPS - step));
            n.velocity = if step < 8 { 110 } else { 75 };
            if pitched {
                n.slide = if step < 8 { 12 } else { -12 };
            }
            p.patterns[0].notes.push(n);
        }
    }
    p.arrangement[0][..4].fill(Some(0));
    let reference = reference_mix(&p, "windows-rack-budget.wav");
    assert!(reference.iter().any(|&v| v != 0));
    for frames in [64, 480] {
        print!("808 rack ");
        time_blocks(&p, &reference, frames);
    }
}

fn flp_fixture(version: u8, stride: usize) -> Vec<u8> {
    flp_fixture_lane(version, stride, 2)
}

fn flp_fixture_lane(version: u8, stride: usize, lane: u16) -> Vec<u8> {
    fn event(bytes: &mut Vec<u8>, id: u8, data: &[u8]) {
        bytes.push(id);
        if id >= 192 {
            let mut size = data.len();
            while size >= 128 {
                bytes.push(size as u8 | 128);
                size >>= 7;
            }
            bytes.push(size as u8);
        }
        bytes.extend(data);
    }
    let mut body = Vec::new();
    event(&mut body, 199, format!("{version}.1.0\0").as_bytes());
    event(&mut body, 156, &125500u32.to_le_bytes());
    event(&mut body, 65, &9u16.to_le_bytes());
    event(
        &mut body,
        201,
        &"Unknown FX"
            .encode_utf16()
            .flat_map(u16::to_le_bytes)
            .collect::<Vec<_>>(),
    );
    event(&mut body, 213, &[0; 300]);
    let mut note = [0u8; 24];
    note[0..4].copy_from_slice(&48u32.to_le_bytes());
    note[8] = 96;
    note[12] = 64;
    note[21] = 97;
    event(&mut body, 224, &note);
    note[4] = 8;
    event(&mut body, 224, &note);
    let mut clip = vec![0u8; stride];
    clip[0..4].copy_from_slice(&384u32.to_le_bytes());
    clip[4..6].copy_from_slice(&20480u16.to_le_bytes());
    clip[6..8].copy_from_slice(&20489u16.to_le_bytes());
    clip[8..12].copy_from_slice(&384u32.to_le_bytes());
    clip[12..14].copy_from_slice(&(499u16 - lane).to_le_bytes());
    let mut playlist = clip.clone();
    clip[6..8].fill(0);
    playlist.extend(&clip);
    event(&mut body, 233, &playlist);
    event(&mut body, 233, &clip);
    let mut file = b"FLhd".to_vec();
    file.extend(6u32.to_le_bytes());
    for x in [0u16, 1, 96] {
        file.extend(x.to_le_bytes());
    }
    file.extend(b"FLdt");
    file.extend((body.len() as u32).to_le_bytes());
    file.extend(body);
    file
}

#[test]
fn extended_playlist_flp_import_keeps_lane_32_and_reports_lane_33() {
    use music_project::flp;
    let last = flp::parse(&flp_fixture_lane(21, 60, 31)).unwrap();
    assert_eq!(last.project.clip_at(31, 1), Some((1, 0)));
    let past = flp::parse(&flp_fixture_lane(21, 60, 32)).unwrap();
    assert_eq!(past.clips, 0);
    assert_eq!(past.omitted_clips, last.omitted_clips + 1);
}

#[test]
fn structural_flp_import_is_read_only_and_reports_unsupported_data() {
    use music_project::flp;
    let input = temp("source.flp");
    let output = temp("imported.music");
    for (version, stride) in [(20, 32), (21, 60), (24, 80), (25, 80), (26, 88)] {
        let bytes = flp_fixture(version, stride);
        std::fs::write(&input, &bytes).unwrap();
        let report = flp::import(&input).unwrap();
        assert_eq!(
            (
                report.notes,
                report.clips,
                report.omitted_notes,
                report.omitted_clips,
                report.extra_arrangements
            ),
            (1, 1, 1, 1, 1)
        );
        assert!(report.unsupported.contains("Unknown FX"));
        let p = report.project;
        assert_eq!(p.tempo, 126);
        assert!(p.tracks[0].mute);
        assert_eq!(
            p.patterns[0].notes[0],
            Note {
                velocity: 97,
                ..Note::new(0, 2, 64, 4)
            }
        );
        assert_eq!(p.clip_at(2, 1), Some((1, 0)));
        p.save(&output).unwrap();
        assert_eq!(Project::load(&output).unwrap(), p);
        assert_eq!(std::fs::read(&input).unwrap(), bytes);
    }
    std::fs::remove_file(input).unwrap();
    std::fs::remove_file(output).unwrap();
}

#[test]
fn flp_truncation_unknown_versions_and_invalid_lengths_fail_safely() {
    use music_project::flp;
    let bytes = flp_fixture(21, 60);
    for end in 0..bytes.len() {
        assert!(flp::parse(&bytes[..end]).is_err());
    }
    assert!(flp::parse(&flp_fixture(10, 32)).is_err());
    assert!(flp::parse(&flp_fixture(21, 32)).is_err());
    for suffix in [
        &[224, 24, 1][..],
        &[199, 255, 255, 255, 255, 255],
        &[65, 0],
        &[172, 0, 0],
        &[224, 1, 0],
    ] {
        let mut bad = bytes.clone();
        bad.extend(suffix);
        let len = (bad.len() - 22) as u32;
        bad[18..22].copy_from_slice(&len.to_le_bytes());
        assert!(flp::parse(&bad).is_err());
    }
}

#[test]
fn master_effect_is_data_only_on_reopen_and_requires_explicit_bypass_or_reconnect() {
    let mut project = Project::empty();
    project.master_fx = Some(MasterEffect {
        id: "CLAP/local.fixture".into(),
        parameters: Default::default(),
        name: "Fixture".into(),
        state: vec![0, 255, 1].into(),
        wet: 100,
        bypass: false,
    });
    let path = temp("master.music");
    let output = temp("master.wav");
    project.save(&path).unwrap();
    assert_eq!(Project::load(&path).unwrap(), project);
    assert!(export(&project, Mode::Pattern(0), &output).is_err());
    assert!(!output.exists());
    project.master_fx.as_mut().unwrap().bypass = true;
    export(&project, Mode::Pattern(0), &output).unwrap();
    project.master_fx.as_mut().unwrap().wet = 101;
    assert!(project.validate().is_err());
    project.master_fx.as_mut().unwrap().wet = 0;
    project.master_fx.as_mut().unwrap().state = vec![0; STATE_LIMIT + 1].into();
    assert!(project.save(&path).is_err());
    std::fs::remove_file(path).unwrap();
    std::fs::remove_file(output).unwrap();
}

#[test]
fn older_effects_have_no_overrides_and_invalid_parameter_lists_are_rejected() {
    let mut fx: MasterEffect = serde_json::from_str(
        r#"{"id":"VST3/old","name":"Example","wet":90,"bypass":false,"state":[10]}"#,
    )
    .unwrap();
    assert!(fx.parameters.is_empty());
    assert!(fx.validate().is_ok());
    assert!(!serde_json::to_string(&fx).unwrap().contains("parameters"));
    let value = EffectValue {
        id: 1,
        normalized: 0.25,
    };
    for values in [
        vec![value, value],
        vec![EffectValue {
            id: u32::MAX,
            ..value
        }],
        vec![EffectValue {
            normalized: 1.5,
            ..value
        }],
        vec![EffectValue {
            normalized: -0.1,
            ..value
        }],
        vec![EffectValue {
            normalized: f64::NAN,
            ..value
        }],
        (0..=CONTROL_LIMIT)
            .map(|id| EffectValue {
                id: id as u32,
                ..value
            })
            .collect(),
    ] {
        fx.parameters = values.into();
        assert!(fx.validate().is_err());
    }
    fx.parameters = vec![value].into();
    assert_eq!(
        serde_json::from_slice::<MasterEffect>(&serde_json::to_vec(&fx).unwrap()).unwrap(),
        fx
    );
}

#[cfg(windows)]
#[test]
fn kit_808_starter_round_trip_and_playback_match_stereo_export() {
    let mut project = Project::starter_808([true; KIT_808.len()]).unwrap();
    assert_eq!(project.tempo, 140);
    assert_eq!(project.tracks.len(), 9);
    assert!(project.patterns[0].notes.is_empty());
    assert_eq!(project.bars(), 0);
    assert_eq!(
        project.tracks.iter().map(|t| t.sound).collect::<Vec<_>>(),
        [
            Sound::Kick808,
            Sound::Snare808,
            Sound::Clap808,
            Sound::Hat808,
            Sound::Open808,
            Sound::Cowbell808,
            Sound::Sub808,
            Sound::Punch808,
            Sound::Dirt808
        ]
    );
    project.validate().unwrap();
    for (i, track) in project.tracks.iter().enumerate() {
        project.patterns[0]
            .notes
            .push(Note::new(i, i as u8, track.root(), 2));
    }
    // Two connected bass notes use the same length and semitone fields
    // that the Piano Roll's Slide to next command writes.
    project.patterns[0].notes.push(Note {
        slide: 12,
        ..Note::new(6, 10, 36, 3)
    });
    project.patterns[0].notes.push(Note::new(6, 13, 48, 2));
    let path = temp("kit-starter.music");
    let wav = temp("kit-starter.wav");
    project.save(&path).unwrap();
    let loaded = Project::load(&path).unwrap();
    assert_eq!(project, loaded);
    let mode = Mode::Pattern(0);
    export(&loaded, mode, &wav).unwrap();
    let mut file = hound::WavReader::open(&wav).unwrap();
    assert_eq!(file.spec().channels, 2);
    assert_eq!(u64::from(file.duration()), boundary(16, RATE, &loaded));
    let mut engine = Engine::new(RATE, &project);
    let mut samples = file.samples::<i16>();
    let mut audible = false;
    for _ in 0..boundary(16, RATE, &project) {
        for value in engine.frame(&project, mode, true) {
            let sample = samples.next().unwrap().unwrap();
            audible |= sample != 0;
            assert_eq!(sample, (value * 32760.).round() as i16);
        }
    }
    assert!(audible && samples.next().is_none());
    std::fs::remove_file(path).unwrap();
    std::fs::remove_file(wav).unwrap();
}

#[cfg(windows)]
#[test]
fn kit_808_exact_capacity_atomic_failure_and_shared_cut_groups() {
    let mut p = Project::demo();
    p.tracks[0].choke = 7;
    p.tracks[1].choke = 8;
    let original = p.clone();
    let none = [false; KIT_808.len()];
    let all = [true; KIT_808.len()];
    assert!(Project::starter_808(none).is_err());
    assert!(p.add_808(none).is_err());
    assert!(p.add_808(all).is_err());
    assert_eq!(p, original);
    let mut eight = all;
    eight[0] = false;
    let first = p.add_808(eight).unwrap();
    assert_eq!(p.tracks.len(), MAX_TRACKS);
    assert_eq!(p.tracks[..first], original.tracks);
    let hats = p.tracks[first + 2].choke;
    let bass = p.tracks[first + 5].choke;
    assert!(hats != bass && (1..=6).contains(&hats) && (1..=6).contains(&bass));
    assert_eq!(p.tracks[first + 3].choke, hats);
    assert!(p.tracks[first + 5..].iter().all(|t| t.choke == bass));
    p.validate().unwrap();
    let mut busy = Project::empty();
    for (i, t) in busy.tracks.iter_mut().enumerate() {
        t.choke = i as u8 + 1;
    }
    busy.add_808(eight).unwrap();
    assert!(busy.tracks[8..].iter().all(|t| t.choke == 0));
}

#[test]
fn kit_808_pitch_octaves_slides_and_choke_defaults() {
    for sound in [Sound::Sub808, Sound::Punch808, Sound::Dirt808] {
        let mut p = Project::empty();
        p.tracks[0] = Track::new(sound);
        assert_eq!((p.tracks[0].choke, p.tracks[0].echo), (8, 0));
        let crossings = |key, slide| {
            let mut e = Engine::new(RATE, &p);
            e.trigger(
                &p,
                Note {
                    slide,
                    ..Note::new(0, 0, key, 16)
                },
            );
            let mut last = 0.;
            let mut total = 0;
            for frame in 0..RATE {
                let [l, r] = e.frame(&p, Mode::Pattern(0), false);
                assert!(l.is_finite() && r.is_finite() && l.abs() <= 1.);
                if frame >= RATE / 2 && last < 0. && l >= 0. {
                    total += 1;
                }
                last = l;
            }
            total
        };
        let root = crossings(36, 0);
        let octave = crossings(48, 0);
        assert!(
            (32..=34).contains(&root) && (64..=67).contains(&octave),
            "{sound:?}: {root}, {octave}"
        );
        assert!((root + 1..octave).contains(&crossings(36, 12)));
    }
    assert_eq!(Track::new(Sound::Hat808).choke, 7);
    assert_eq!(Track::new(Sound::Open808).choke, 7);
    assert_eq!(Track::new(Sound::Bass).choke, 0);
}

#[test]
fn new_pitched_voices_follow_octaves_dynamics_and_decay() {
    let voices = [
        Sound::FingerBass,
        Sound::TinePiano,
        Sound::MutedGuitar,
        Sound::PulseLead,
        Sound::BrightPiano,
        Sound::Harp,
        Sound::Vibraphone,
        Sound::Clarinet,
        Sound::SoftBrass,
        Sound::ReeseBass,
    ];
    for sound in voices {
        let mut p = Project::empty();
        let mut track = Track::new(sound);
        track.echo = 0;
        p.tracks = vec![track];
        let render = |key, velocity, slide, rate| {
            let mut e = Engine::new(rate, &p);
            e.trigger(
                &p,
                Note {
                    velocity,
                    slide,
                    ..Note::new(0, 0, key, if slide == 0 { 16 } else { 3 })
                },
            );
            (0..rate / 2)
                .map(|_| {
                    let stereo = e.frame(&p, Mode::Pattern(0), false);
                    assert!(stereo.iter().all(|v| v.is_finite() && v.abs() <= 1.));
                    stereo[0]
                })
                .collect::<Vec<_>>()
        };
        let rms =
            |data: &[f32]| (data.iter().map(|x| x * x).sum::<f32>() / data.len() as f32).sqrt();
        for (key, hz) in [(69, 440.), (81, 880.)] {
            let wave = render(key, 120, 0, RATE);
            let energy = |frequency: f32| {
                let mut re = 0.;
                let mut im = 0.;
                for (i, &v) in wave[..RATE as usize / 10].iter().enumerate() {
                    let phase = std::f32::consts::TAU * frequency * i as f32 / RATE as f32;
                    re += v * phase.cos();
                    im += v * phase.sin();
                }
                re * re + im * im
            };
            assert!(energy(hz) > 25. * energy(hz * 0.75), "{sound:?} at {hz} Hz");
            let attack = rms(&wave[..2400]);
            assert!(attack > 0.01 && attack > 2. * rms(&render(key, 40, 0, RATE)[..2400]));
            let tail = rms(&wave[21600..]);
            match sound {
                Sound::MutedGuitar => assert!(tail < 0.04 * attack),
                Sound::PulseLead | Sound::Clarinet | Sound::SoftBrass | Sound::ReeseBass => {
                    assert!(tail > 0.8 * attack, "{sound:?} at {hz} Hz");
                }
                _ => assert!(
                    tail > 0.25 * attack && tail < 0.85 * attack,
                    "{sound:?} at {hz} Hz, tail/attack = {}",
                    tail / attack
                ),
            }
        }
        // The highest key bent up two octaves crosses partial cutoffs.
        for rate in [44100, 96000] {
            render(107, 127, 24, rate);
        }
    }
}

#[test]
fn expanded_instruments_keep_their_voice_on_reopen_and_render() {
    assert_eq!(BANK.iter().filter(|s| s.melodic()).count(), 23);
    assert_eq!(BANK.len(), 35);
    let path = temp("voices.music");
    let wav = temp("voices.wav");
    let mut peaks = Vec::new();
    for sound in &BANK[12..] {
        let mut p = Project::empty();
        p.tempo = 240;
        let mut track = Track::new(*sound);
        track.echo = 0;
        peaks.push(music_project::engine::peaks(&track));
        p.tracks = vec![track];
        p.patterns[0].notes.push(Note::new(0, 0, sound.root(), 4));
        p.save(&path).unwrap();
        let loaded = Project::load(&path).unwrap();
        assert_eq!(loaded, p);
        let mode = Mode::Pattern(0);
        export(&loaded, mode, &wav).unwrap();
        let mut file = hound::WavReader::open(&wav).unwrap();
        let mut e = Engine::new(RATE, &loaded);
        let mut samples = file.samples::<i16>();
        for _ in 0..RATE {
            for sample in e.frame(&loaded, mode, true) {
                assert_eq!(
                    samples.next().unwrap().unwrap(),
                    (sample * 32760.).round() as i16
                );
            }
        }
        assert!(samples.next().is_none());
    }
    for (i, p) in peaks.iter().enumerate() {
        assert!(!peaks[..i].contains(p));
    }
    std::fs::remove_file(path).unwrap();
    std::fs::remove_file(wav).unwrap();
}

#[test]
fn slices_preserve_pitch_isolate_channels_and_render_like_playback() {
    let mut p = Project::empty();
    let mut t = Track::new(Sound::Sample);
    let mut pcm = vec![0; 2003];
    let mut right = pcm.clone();
    pcm[1..1001].fill(14000);
    right[1001..2002].fill(-14000);
    t.sample = Some(
        Sample {
            rate: RATE,
            pcm,
            right,
        }
        .into(),
    );
    t.sampler = Sampler {
        start: 1,
        end: Some(2002),
        slices: 2,
        reverse: true,
        mode: Playback::Loop,
        ..Default::default()
    };
    assert_eq!(t.sampler.slice_boundary(2003, 1), 1001);
    p.set_sound(0, t);
    p.patterns[0].notes = vec![
        Note::new(0, 0, 60, 1),
        Note::new(0, 2, 61, 1),
        Note::new(0, 4, 62, 1),
    ];
    let file = temp("sliced.music");
    let wav = temp("sliced.wav");
    p.save(&file).unwrap();
    let loaded = Project::load(&file).unwrap();
    assert_eq!(loaded, p);
    export(&loaded, Mode::Pattern(0), &wav).unwrap();
    let mut reader = hound::WavReader::open(&wav).unwrap();
    let mut samples = reader.samples::<i16>();
    let mut e = Engine::new(RATE, &p);
    let checks = [0, 2, 4].map(|step| boundary(step, RATE, &p) + 2500);
    for i in 0..boundary(16, RATE, &p) {
        let frame = e.frame(&p, Mode::Pattern(0), true);
        for x in frame {
            assert_eq!(
                samples.next().unwrap().unwrap(),
                (x * 32760.).round() as i16
            );
        }
        if i == checks[0] {
            assert!(frame[0] > 0.01 && frame[1].abs() < 0.0001, "{frame:?}");
        }
        if i == checks[1] {
            assert!(frame[1] < -0.01 && frame[0].abs() < 0.0001, "{frame:?}");
        }
        if i == checks[2] {
            assert_eq!(frame, [0.; 2]);
        }
    }
    drop(reader);
    std::fs::remove_file(file).unwrap();
    std::fs::remove_file(wav).unwrap();
    for count in [0, 17] {
        p.tracks[0].sampler.slices = count;
        assert!(p.validate().is_err());
    }
    p.tracks[0].sampler.slices = 2;
    p.tracks[0].sampler.root = 107;
    assert!(p.validate().is_err());
}

#[test]
fn detect_stereo_attacks_drag_save_and_rescale() {
    let mut sample = Sample {
        rate: 48000,
        pcm: vec![0; 18000],
        right: vec![0; 18000],
    };
    let mut settings = Sampler {
        start: 500,
        end: Some(17000),
        slices: 2,
        ..Default::default()
    };
    settings.move_cut(18000, 1, 7000);
    let original = settings;
    assert!(!detect_hits(&sample, &mut settings));
    assert_eq!(settings, original);
    sample.pcm[100] = 16000;
    sample.pcm[901..1100].fill(20000);
    sample.right[4500..4900].fill(-14000);
    sample.pcm[12001..12400].fill(18000);
    sample.right[17500] = 16000;
    assert!(detect_hits(&sample, &mut settings));
    assert_eq!(settings.slices, 3);
    assert_eq!(&settings.cuts.unwrap()[..2], &[4500, 12001]);
    settings.move_cut(18000, 1, 15000);
    assert_eq!(settings.slice_boundary(18000, 1), 12000);
    settings.move_cut(18000, 1, 4600);
    let mut t = Track::new(Sound::Sample);
    t.sample = Some(sample.into());
    t.sampler = settings;
    let mut p = Project::empty();
    p.set_sound(0, t);
    let file = temp("detected.music");
    p.save(&file).unwrap();
    assert_eq!(Project::load(&file).unwrap(), p);
    p.tracks[0].sampler.cuts.as_mut().unwrap()[1] = 4600;
    assert!(p.save(&file).is_err());
    assert_eq!(Project::load(&file).unwrap().tracks[0].sampler, settings);
    std::fs::remove_file(file).unwrap();
    settings.rescale(18000, 9000);
    assert_eq!(&settings.cuts.unwrap()[..2], &[2300, 6001]);
    settings.rescale(9000, 2);
    assert_eq!(settings.slices, 2);
    assert_eq!(settings.slice_boundary(2, 1), 1);
    settings.rescale(2, 1);
    assert_eq!(settings.cuts, None);
}

fn zone_sample(name: &str, left: i16, right: i16, frames: usize) -> Track {
    let mut t = Track::new(Sound::Sample);
    t.name = name.into();
    t.sample = Some(
        Sample {
            rate: RATE,
            pcm: vec![left; frames],
            right: vec![right; frames],
        }
        .into(),
    );
    t
}

#[test]
fn zone_velocity_and_pitch_route_the_same_in_saved_patterns_and_exports() {
    let mut p = Project::empty();
    let mut t = zone_sample("Base", 12000, 12000, 6000);
    t.add_zone(zone_sample("Soft", 24000, 0, 500)).unwrap();
    t.add_zone(zone_sample("Hard", 0, 20000, 2000)).unwrap();
    for z in &mut t.zones {
        z.low = 60;
        z.high = 72;
        z.sampler.root = 60;
    }
    t.zones[0].hard = 63;
    t.zones[0].sampler.mode = Playback::Loop;
    t.zones[1].soft = 64;
    assert_eq!(t.zone_index(60, 1), Some(0));
    assert_eq!(t.zone_index(72, 63), Some(0));
    assert_eq!(t.zone_index(60, 64), Some(1));
    assert_eq!(t.zone_index(72, 127), Some(1));
    assert_eq!(t.zone_index(59, 63), None);
    assert_eq!(t.zone_index(73, 64), None);
    assert_eq!(t.zone_index(60, 0), None);
    p.set_sound(0, t);
    p.patterns[0].notes = [(60, 63), (60, 64), (72, 127), (59, 100)]
        .into_iter()
        .enumerate()
        .map(|(i, (key, velocity))| Note {
            velocity,
            ..Note::new(0, 2 * i as u8, key, 1)
        })
        .collect();
    let file = temp("zones.music");
    let preset = temp("zones.sound");
    let wav = temp("zones.wav");
    p.save(&file).unwrap();
    let loaded = Project::load(&file).unwrap();
    assert_eq!(p, loaded);
    p.tracks[0].save_preset(&preset).unwrap();
    let mut second = Project::empty();
    second.tracks[1].pan = -20;
    second.load_preset(1, &preset).unwrap();
    assert_eq!(second.tracks[1].zones, p.tracks[0].zones);
    assert_eq!(second.tracks[1].pan, -20);
    second.set_sound(1, Track::new(Sound::Kick));
    assert!(second.tracks[1].zones.is_empty());
    export(&loaded, Mode::Pattern(0), &wav).unwrap();
    let mut reader = hound::WavReader::open(&wav).unwrap();
    let mut samples = reader.samples::<i16>();
    let mut e = Engine::new(RATE, &p);
    let at = [0, 2, 4, 6].map(|step| boundary(step, RATE, &p));
    for i in 0..boundary(16, RATE, &p) {
        let f = e.frame(&p, Mode::Pattern(0), true);
        for x in f {
            assert_eq!(
                samples.next().unwrap().unwrap(),
                (x * 32760.).round() as i16
            );
        }
        if i == at[0] + 3000 {
            assert!(f[0] > 0.01 && f[1].abs() < 0.0001);
        }
        if i == at[1] + 1500 || i == at[2] + 500 {
            assert!(f[1] > 0.01 && f[0].abs() < 0.0001);
        }
        if i == at[2] + 1500 {
            assert_eq!(f, [0.; 2]);
        }
        if i == at[3] + 500 {
            assert!(f[0] > 0.01 && f[1] > 0.01);
        }
    }
    drop(reader);
    for path in [file, preset, wav] {
        std::fs::remove_file(path).unwrap();
    }
}

#[test]
fn zone_limits_invalid_ranges_old_versions_and_priority() {
    let mut t = zone_sample("Original", 0, 0, 12);
    t.sampler.root = 107;
    for _ in 0..MAX_ZONES {
        t.add_zone(zone_sample("Test", 1000, 0, 20)).unwrap();
    }
    assert_eq!(t.zones[0].low, 12);
    let full = t.clone();
    assert!(t.add_zone(zone_sample("Overflow", 0, 0, 32)).is_err());
    assert_eq!(full, t);
    t.zones.truncate(2);
    t.zones[0].high = 107;
    assert_eq!(t.zone_index(13, 100), Some(0));
    t.zones.swap(0, 1);
    assert_eq!(t.zone_index(13, 100), Some(0));
    assert_eq!(t.zone_index(14, 100), Some(1));
    let mut p = Project::empty();
    p.set_sound(0, t);
    let file = temp("invalid-zone.music");
    let sound = temp("invalid-zone.sound");
    p.save(&file).unwrap();
    p.tracks[0].save_preset(&sound).unwrap();
    for (field, val) in [("low", 108), ("high", 11), ("soft", 0), ("hard", 128)] {
        let mut bad = serde_json::to_value(&p).unwrap();
        bad["tracks"][0]["zones"][0][field] = val.into();
        let broken: Project = serde_json::from_value(bad).unwrap();
        assert!(broken.save(&file).is_err());
        assert!(broken.tracks[0].save_preset(&sound).is_err());
    }
    assert_eq!(p, Project::load(&file).unwrap());
    let mut preset: serde_json::Value =
        serde_json::from_slice(&std::fs::read(&sound).unwrap()).unwrap();
    preset["version"] = 2.into();
    std::fs::write(&sound, serde_json::to_vec(&preset).unwrap()).unwrap();
    let saved = p.clone();
    assert!(p.load_preset(0, &sound).is_err());
    assert_eq!(p, saved);
    preset.as_object_mut().unwrap().remove("zones");
    std::fs::write(&sound, serde_json::to_vec(&preset).unwrap()).unwrap();
    p.load_preset(0, &sound).unwrap();
    assert!(p.tracks[0].zones.is_empty());
    let mut old = serde_json::to_value(&p).unwrap();
    legacy_layout(&mut old, 4);
    let data = serde_json::to_vec(&old).unwrap();
    std::fs::write(&file, &data).unwrap();
    assert_eq!(Project::load(&file).unwrap(), p);
    assert_eq!(data, std::fs::read(&file).unwrap());
    std::fs::remove_file(file).unwrap();
    std::fs::remove_file(sound).unwrap();
}

#[cfg(windows)]
#[test]
fn playlist_variations_split_channels_reopen_and_preserve_song_audio() {
    use music_project::arrange::Block;
    let mut p = Project::empty();
    p.tempo = 222;
    p.patterns[0].name = "Opening".into();
    p.patterns[0].color = Some(4);
    p.patterns[0].notes = vec![
        Note::new(0, 0, 36, 1),
        Note::new(5, 3, 44, 4),
        Note::new(1, 8, 38, 1),
        Note::new(5, 11, 45, 2),
    ];
    p.arrangement[0][0] = Some(0);
    p.arrangement[0][1] = Some(0);
    p.arrangement[0][2] = Some(0);
    p.place_audio(zone_sample("Accent", 4000, 2000, 5000), 4, 1, 6, 2)
        .unwrap();
    let original = reference_mix(&p, "before-channel-split.wav");
    let first = Block::region(&p, (0, 0), (0, 15));
    let (split, parts) = first.split_channels(&p).unwrap();
    assert_eq!(parts.spans().len(), 3);
    assert_eq!(split.patterns.len(), 4);
    assert_eq!(split.patterns[0], p.patterns[0]);
    assert_eq!(split.arrangement[0][1], Some(0));
    assert_eq!(split.arrangement[1][0], None);
    assert_eq!(split.arrangement[2][0], Some(2));
    assert_eq!(split.patterns[2].name, p.tracks[5].name);
    assert_eq!(split.patterns[2].color, Some(5));
    assert!(split.patterns[2].notes.iter().all(|n| n.track == 5));
    assert_eq!(split.patterns[2].notes.len(), 2);
    let linked = Block::region(&split, (0, 16), (0, 32));
    let (mut unique, variations) = linked.unique(&split).unwrap();
    assert_eq!(unique.patterns.len(), 5);
    assert_eq!(variations.pattern_starts().count(), 2);
    assert_eq!(unique.arrangement[0][1..3], [Some(4), Some(4)]);
    assert_ne!(unique.patterns[4].name, unique.patterns[0].name);
    let file = temp("named-parts.music");
    unique.save(&file).unwrap();
    let reopened = Project::load(&file).unwrap();
    std::fs::remove_file(file).unwrap();
    assert_eq!(unique, reopened);
    assert_eq!(original, reference_mix(&reopened, "split-reopened.wav"));
    unique.patterns[4].notes.clear();
    assert_eq!(unique.patterns[0], p.patterns[0]);
    assert_ne!(original, reference_mix(&unique, "after-unique-edit.wav"));
}

#[cfg(windows)]
#[test]
fn playlist_split_respects_ties_limits_and_unavailable_lanes() {
    use music_project::arrange::Block;
    let mut p = Project::empty();
    p.patterns[0].notes = vec![Note::new(1, 0, 48, 1), Note::new(2, 0, 50, 16)];
    p.patterns[0].notes[1].tie = Some(12);
    p.arrangement[6][0] = Some(0);
    let clip = Block::region(&p, (6, 0), (6, 2));
    let (split, _) = clip.split_channels(&p).unwrap();
    assert_eq!(split.arrangement[6][0], Some(1));
    assert_eq!(split.patterns[1].notes[0].tie, Some(12));
    p.patterns[0].notes[0].tie = Some(8);
    assert!(clip.split_channels(&p).is_err());
    p.patterns[0].notes[0].tie = None;
    for row in &mut p.arrangement {
        row[0] = Some(0);
    }
    assert!(clip.split_channels(&p).is_err());
    p.arrangement[0][0] = None;
    p.patterns.resize(MAX_PATTERNS, Pattern::default());
    let before = p.clone();
    assert!(clip.split_channels(&p).is_err());
    assert!(clip.unique(&p).is_err());
    assert_eq!(p, before);
}

#[test]
fn last_pattern_slot_reopens_and_renders_in_pat_and_song_with_capacity_checks() {
    let path = temp("pattern-128.music");
    let pat = temp("pattern-128.wav");
    let song = temp("pattern-128-song.wav");
    let mut p = Project::empty();
    p.patterns.resize(128, Pattern::default());
    p.patterns[127].notes.push(Note {
        hits: 3,
        delay_ticks: 2,
        ..Note::new(3, 0, 42, 1)
    });
    p.arrangement[0][0] = Some(127);
    p.save(&path).unwrap();
    let saved = std::fs::read(&path).unwrap();
    let reopened = Project::load(&path).unwrap();
    assert_eq!(p, reopened);
    export(&reopened, Mode::Pattern(127), &pat).unwrap();
    export(&reopened, Mode::Song, &song).unwrap();
    assert_eq!(std::fs::read(&pat).unwrap(), std::fs::read(&song).unwrap());
    assert!(hound::WavReader::open(&pat)
        .unwrap()
        .samples::<i16>()
        .any(|s| s.unwrap() != 0));
    p.patterns.push(Pattern::default());
    assert!(p.save(&path).is_err());
    assert_eq!(std::fs::read(&path).unwrap(), saved);
    let mut old = Project::empty();
    old.version = 10;
    old.lane_names.truncate(8);
    old.arrangement.truncate(8);
    old.patterns.resize(32, Pattern::default());
    std::fs::write(&path, serde_json::to_vec(&old).unwrap()).unwrap();
    assert_eq!(Project::load(&path).unwrap().patterns.len(), 32);
    old.patterns.push(Pattern::default());
    std::fs::write(&path, serde_json::to_vec(&old).unwrap()).unwrap();
    assert!(Project::load(&path).is_err());
    for file in [pat, song, path] {
        std::fs::remove_file(file).unwrap();
    }
}

#[cfg(windows)]
#[test]
fn pattern_labels_are_optional_in_old_saves_and_reject_invalid_values() {
    let p = Project::empty();
    let file = temp("pattern-metadata.music");
    let mut json = serde_json::to_value(&p).unwrap();
    let part = &json["patterns"][0];
    assert!(part.get("name").is_none() && part.get("color").is_none());
    legacy_layout(&mut json, 1);
    std::fs::write(&file, serde_json::to_vec(&json).unwrap()).unwrap();
    assert_eq!(Project::load(&file).unwrap(), p);
    json = serde_json::to_value(&p).unwrap();
    for (field, val) in [
        ("name", serde_json::json!("two\nlines")),
        ("name", serde_json::json!("a".repeat(49))),
        ("color", serde_json::json!(8)),
    ] {
        let mut bad = json.clone();
        bad["patterns"][0][field] = val;
        std::fs::write(&file, serde_json::to_vec(&bad).unwrap()).unwrap();
        assert!(Project::load(&file).is_err());
    }
    std::fs::remove_file(file).unwrap();
}

#[cfg(windows)]
#[test]
fn playlist_block_duplicate_cut_and_paste_keep_shared_audio_and_exact_mix() {
    use music_project::arrange::Block;
    let mut p = Project::empty();
    p.tempo = 230;
    p.patterns[0].notes.push(Note::new(0, 0, 36, 1));
    p.arrangement[0][0] = Some(0);
    p.place_audio(zone_sample("Stereo", 12000, -10000, 24000), 3, 1, 3, 8)
        .unwrap();
    p.audio_clips[0].gain = 72;
    p.audio_clips[0].fade_in = 5;
    p.audio_clips[0].fade_out = 10;
    cut_audio(&mut p, 0, 6).unwrap();
    let group = Block::region(&p, (0, 0), (1, 10));
    assert_eq!(group.length(), 16);
    let (twice, second) = group.placed(&p, 0, 16, true).unwrap();
    assert_eq!(twice.audio_sources.len(), 1);
    assert_eq!(twice.audio_clips.len(), 4);
    assert_eq!(twice.audio_clips[3].offset, p.audio_clips[1].offset);
    assert_eq!(second.removed(&twice).unwrap(), p);
    let all = Block::region(&twice, (0, 0), (1, 31));
    let cut = all.removed(&twice).unwrap();
    assert!(cut.audio_sources.is_empty());
    let (pasted, _) = all.placed(&cut, 0, 0, true).unwrap();
    assert_eq!(pasted, twice);
    let path = temp("windows-group.music");
    pasted.save(&path).unwrap();
    let loaded = Project::load(&path).unwrap();
    std::fs::remove_file(path).unwrap();
    assert_eq!(loaded, pasted);
    let pcm = reference_mix(&loaded, "windows-group.wav");
    let mut engine = Engine::new(RATE, &loaded);
    let mut peaks = [0_i32; 2];
    let boundary = song_boundary(16, RATE, &loaded) as usize;
    let (stereo, remainder) = pcm.as_chunks::<2>();
    assert!(remainder.is_empty());
    for (i, pair) in stereo.iter().enumerate() {
        let frame = engine.frame(&loaded, Mode::Song, true);
        for (f, &v) in frame.into_iter().zip(pair) {
            assert_eq!((f * 32760.).round() as i16, v);
            let peak = &mut peaks[usize::from(i >= boundary)];
            *peak = (*peak).max(i32::from(v).abs());
        }
    }
    assert!(peaks.iter().all(|&x| x > 100));
}

#[cfg(windows)]
#[test]
fn playlist_group_bounds_conflicts_and_non_aligned_audio_are_atomic() {
    use music_project::arrange::Block;
    let mut p = Project::empty();
    p.patterns[0].bars = 2;
    p.arrangement[0][1] = Some(0);
    p.place_audio(zone_sample("A", 1200, -1300, 4000), 2, 1, 11, 2)
        .unwrap();
    p.place_audio(zone_sample("B", 1200, -1300, 4000), 1, 1, 43, 1)
        .unwrap();
    let group = Block::region(&p, (1, 12), (0, 32));
    assert_eq!(group.spans().len(), 2);
    assert_eq!(group.length(), 48);
    let before = p.clone();
    for (lane, step, copy) in [
        (0, 32, true),
        (0, 32, false),
        (-1, 0, false),
        (LANES as isize - 1, 0, false),
        (0, 1, false),
        (0, -16, false),
        (0, SONG_STEPS as isize, true),
        (0, 16, true),
    ] {
        assert!(!group.fits(&p, lane, step, copy));
        assert!(group.placed(&p, lane, step, copy).is_err());
    }
    assert_eq!(p, before);
    let (last, _) = group.placed(&p, LANES as isize - 2, 0, false).unwrap();
    assert_eq!(last.clip_at(30, 2), Some((1, 0)));
    assert_eq!(last.audio_at(31, 11), Some(0));
    last.validate().unwrap();
    let (moved, _) = group.placed(&p, 0, 16, false).unwrap();
    assert_eq!(moved.clip_at(0, 3), Some((2, 0)));
    assert_eq!(moved.audio_at(1, 27), Some(0));
    let one = Block::region(&p, (1, 11), (1, 11));
    let (nudged, _) = one.placed(&p, 0, 1, false).unwrap();
    assert_eq!(nudged.audio_clips[0].start, 12);
    assert!(one.removed(&nudged).is_err());
    let cut = one.removed(&p).unwrap();
    assert_eq!(cut.audio_sources[0].name, "B");
    let (restored, _) = one.placed(&cut, 0, 0, true).unwrap();
    assert_eq!(
        restored.audio_sources[restored.audio_clips[1].source].name,
        "A"
    );
    restored.validate().unwrap();
}

#[test]
fn extended_playlist_all_audio_lanes_mix_simultaneously() {
    let mut p = Project::empty();
    let mut reference = p.clone();
    reference
        .place_audio(zone_sample("Sum", 16384, -8192, 4000), 0, 0, 0, 1)
        .unwrap();
    for lane in 0..LANES {
        p.place_audio(zone_sample("Part", 512, -256, 4000), 0, lane, 0, 1)
            .unwrap();
    }
    p.validate().unwrap();
    for rate in [44100, RATE, 96000] {
        let mut engine = Engine::new(rate, &p);
        let mut expected = Engine::new(rate, &reference);
        for _ in 0..boundary(2, rate, &p) {
            assert_eq!(
                engine.frame(&p, Mode::Song, true),
                expected.frame(&reference, Mode::Song, true)
            );
        }
    }
}

#[test]
fn extended_playlist_migrates_eight_lanes_and_preserves_mix_and_rejects_bad_rows() {
    let file = temp("lanes.music");
    let reference = temp("lanes-before.wav");
    let wave = temp("lanes-after.wav");
    let mut p = Project::empty();
    p.lane_names[6] = "Percussion".into();
    p.patterns[0].notes.push(Note {
        delay_ticks: 2,
        hits: 3,
        ..Note::new(3, 0, 42, 1)
    });
    p.arrangement[6][0] = Some(0);
    p.place_audio(zone_sample("Wave", 1200, -1300, 4000), 2, 7, 0, 2)
        .unwrap();
    export(&p, Mode::Song, &reference).unwrap();
    let mut old = serde_json::to_value(&p).unwrap();
    legacy_layout(&mut old, 11);
    let bytes = serde_json::to_vec(&old).unwrap();
    std::fs::write(&file, &bytes).unwrap();
    assert_eq!(Project::load(&file).unwrap(), p);
    assert_eq!(std::fs::read(&file).unwrap(), bytes);
    for field in ["lane_names", "arrangement", "audio_clips", "version"] {
        let mut bad = old.clone();
        match field {
            "audio_clips" => bad[field][0]["lane"] = 8.into(),
            "version" => bad[field] = VERSION.into(),
            _ => {
                bad[field].as_array_mut().unwrap().pop();
            }
        }
        std::fs::write(&file, serde_json::to_vec(&bad).unwrap()).unwrap();
        assert!(Project::load(&file).is_err(), "{field}");
    }
    p.arrangement.swap(6, 30);
    p.lane_names.swap(6, 30);
    p.audio_clips[0].lane = 31;
    p.save(&file).unwrap();
    let reopened = Project::load(&file).unwrap();
    assert_eq!(p, reopened);
    export(&reopened, Mode::Song, &wave).unwrap();
    assert_eq!(
        std::fs::read(&wave).unwrap(),
        std::fs::read(&reference).unwrap()
    );
    for path in [file, wave, reference] {
        std::fs::remove_file(path).unwrap();
    }
}

#[test]
fn playlist_stereo_splits_preserve_pcm_tempo_steps_reopen_and_stems() {
    let mut p = Project::empty();
    p.tempo = 137;
    p.swing = 33;
    p.tempos = vec![Tempo { step: 4, bpm: 111 }];
    let mut wav = Track::new(Sound::Sample);
    wav.sample = Some(
        Sample {
            rate: 44100,
            pcm: (0..44100).map(|i| (i % 1000 * 20) as i16).collect(),
            right: vec![-8000; 44100],
        }
        .into(),
    );
    let steps = clip_steps(&p, 2, wav.sample.as_ref().unwrap()).unwrap();
    assert!(steps > 4);
    p.place_audio(wav, 0, 1, 2, steps).unwrap();
    let mut reference = Engine::new(RATE, &p);
    cut_audio(&mut p, 0, 5).unwrap();
    assert_eq!(p.audio_sources.len(), 1);
    assert_eq!(
        p.audio_clips[1].offset as u64,
        song_boundary(5, RATE, &p) - song_boundary(2, RATE, &p)
    );
    assert_eq!(p.audio_at(1, 4), Some(0));
    assert_eq!(p.audio_at(1, 5), Some(1));
    let file = temp("clip-split.music");
    let audio = temp("clip-song.wav");
    let folder = temp("clip-stems");
    p.save(&file).unwrap();
    let reloaded = Project::load(&file).unwrap();
    assert_eq!(p, reloaded);
    let mut uncut = p.clone();
    uncut.audio_clips[0].steps = steps;
    uncut.remove_audio(1);
    let mut sliced = Engine::new(RATE, &reloaded);
    export(&reloaded, Mode::Song, &audio).unwrap();
    let mut reader = hound::WavReader::open(&audio).unwrap();
    let mut pcm = reader.samples::<i16>();
    let on = song_boundary(2, RATE, &p);
    let mid = song_boundary(5, RATE, &p);
    for i in 0..song_boundary(16, RATE, &p) {
        let f = sliced.frame(&reloaded, Mode::Song, true);
        assert_eq!(f, reference.frame(&uncut, Mode::Song, true), "at {i}");
        for x in f {
            assert_eq!(pcm.next().unwrap().unwrap(), (x * 32760.).round() as i16);
        }
        if i < on {
            assert_eq!(f, [0.; 2]);
        }
        if i == mid {
            assert!(f[0] > 0. && f[1] < 0.);
        }
    }
    drop(reader);
    std::fs::create_dir(&folder).unwrap();
    let bundle = export_stems(&p, Mode::Song, &folder, |_| true).unwrap();
    assert_eq!(
        std::fs::read(bundle.join("00 Mix.wav")).unwrap(),
        std::fs::read(&audio).unwrap()
    );
    assert!(std::fs::read_dir(&bundle).unwrap().any(|e| e
        .unwrap()
        .file_name()
        .to_string_lossy()
        .starts_with("01 ")));
    let mut pat = Engine::new(RATE, &p);
    for _ in 0..mid {
        assert_eq!(pat.frame(&p, Mode::Pattern(0), true), [0.; 2]);
    }
    for path in [file, audio] {
        std::fs::remove_file(path).unwrap();
    }
    std::fs::remove_dir_all(folder).unwrap();
}

#[cfg(windows)]
#[test]
fn clip_transform_fit_matches_exact_tempo_span_and_reopens_with_shared_original() {
    let mut p = Project::empty();
    p.tempo = 137;
    p.swing = 29;
    p.tempos = vec![Tempo { step: 4, bpm: 111 }];
    let mut t = Track::new(Sound::Sample);
    let left = (0..44100)
        .map(|i| (i % 80 * 200 - 8000) as i16)
        .collect::<Vec<_>>();
    let right = left.iter().map(|x| -*x).collect();
    t.sample = Some(
        Sample {
            rate: 44100,
            pcm: left,
            right,
        }
        .into(),
    );
    p.place_audio(t, 0, 1, 2, 8).unwrap();
    cut_audio(&mut p, 0, 5).unwrap();
    let original = p.audio_clips[1];
    let edit = AudioClip {
        steps: 7,
        gain: 72,
        track: 1,
        fade_in: 2,
        fade_out: 7,
        ..original
    };
    let result = transform_clip(p.clone(), 1, edit, ClipTransform::Fit).unwrap();
    assert_eq!(result.audio_clips[0], p.audio_clips[0]);
    assert_eq!(result.audio_sources.len(), 2);
    assert!(std::sync::Arc::ptr_eq(
        &result.audio_sources[0].sample,
        &p.audio_sources[0].sample
    ));
    assert_eq!(
        result.audio_clips[1],
        AudioClip {
            source: 1,
            offset: 0,
            ..edit
        }
    );
    let sample = &result.audio_sources[1].sample;
    assert_eq!(sample.rate, RATE);
    let exact = song_boundary(edit.end(), RATE, &p) - song_boundary(edit.start, RATE, &p);
    assert_eq!(sample.pcm.len() as u64, exact);
    assert_eq!(sample.pcm.len(), sample.right.len());
    assert!(sample
        .pcm
        .iter()
        .zip(&sample.right)
        .all(|(a, b)| (a + b).abs() <= 1));
    // Resampling a 44.1 kHz ramp can spread the reset across two frames.
    // Count rising zero crossings instead of assuming a one-frame drop.
    let periods = sample
        .pcm
        .windows(2)
        .filter(|pair| pair[0] < 0 && pair[1] >= 0)
        .count();
    let expected = exact * 44100 / (RATE as u64 * 80);
    assert!(
        periods.abs_diff(expected as usize) < 8,
        "got {periods}, expected {expected}"
    );
    let file = temp("fitted-clip.music");
    let wave = temp("fitted-clip.wav");
    result.save(&file).unwrap();
    let loaded = Project::load(&file).unwrap();
    assert!(loaded == result);
    export(&loaded, Mode::Song, &wave).unwrap();
    let mut live = Engine::new(RATE, &loaded);
    let mut reader = hound::WavReader::open(&wave).unwrap();
    let mut samples = reader.samples::<i16>();
    let mut audible = false;
    for frame in 0..song_boundary(16, RATE, &loaded) {
        for value in live.frame(&loaded, Mode::Song, true) {
            let expected = (value * 32760.).round() as i16;
            if frame > song_boundary(edit.start, RATE, &loaded) {
                audible |= expected != 0;
            }
            assert_eq!(samples.next().unwrap().unwrap(), expected);
        }
    }
    assert!(audible && samples.next().is_none());
    drop(reader);
    for path in [file, wave] {
        std::fs::remove_file(path).unwrap();
    }
}

#[cfg(windows)]
#[test]
fn clip_transform_reverse_trims_at_offset_and_rejects_bad_drafts() {
    let mut p = Project::empty();
    p.tempo = 120;
    let mut t = Track::new(Sound::Sample);
    t.sample = Some(
        Sample {
            rate: RATE,
            pcm: (0..20000).collect(),
            right: (0..20000).map(|v| -v).collect(),
        }
        .into(),
    );
    p.place_audio(t, 0, 1, 0, 3).unwrap();
    p.arrangement[1][1] = Some(0);
    let c = AudioClip {
        offset: 145,
        steps: 2,
        ..p.audio_clips[0]
    };
    let result = transform_clip(p.clone(), 0, c, ClipTransform::Reverse).unwrap();
    assert_eq!(result.audio_sources.len(), 1);
    assert_eq!(result.audio_clips[0].offset, 0);
    let s = &result.audio_sources[0].sample;
    assert_eq!(s.pcm.len(), 12000);
    assert!(s.pcm.iter().copied().eq((145..12145).rev()));
    assert!(s.right.iter().copied().eq((145..12145).rev().map(|v| -v)));
    for bad in [
        AudioClip { offset: 20000, ..c },
        AudioClip { steps: 0, ..c },
        AudioClip { steps: 17, ..c },
        AudioClip { source: 7, ..c },
        AudioClip { track: 999, ..c },
    ] {
        assert!(transform_clip(p.clone(), 0, bad, ClipTransform::Reverse).is_err());
    }
    assert!(transform_clip(
        p.clone(),
        0,
        AudioClip { steps: 1, ..c },
        ClipTransform::Fit
    )
    .is_err());
    assert!(transform_clip(
        p.clone(),
        0,
        AudioClip { steps: 7, ..c },
        ClipTransform::Fit
    )
    .is_err());
    assert!(transform_clip(p.clone(), 500, c, ClipTransform::Reverse).is_err());
    assert_eq!(p.audio_sources[0].sample.pcm[0], 0);
    assert_eq!(p.audio_clips[0].offset, 0);
    p.validate().unwrap();
}

#[test]
fn playlist_audio_bounds_copy_route_fades_and_old_project() {
    let mut p = Project::empty();
    p.tempo = 120;
    let sample = zone_sample("Test", 24000, -12000, 24000);
    assert!(clip_steps(&p, SONG_STEPS - 2, sample.sample.as_ref().unwrap()).is_err());
    p.arrangement[0][0] = Some(0);
    assert!(p.place_audio(sample.clone(), 0, 0, 15, 4).is_err());
    assert!(p.audio_sources.is_empty());
    p.place_audio(sample, 2, 0, 16, 4).unwrap();
    assert!(p.resize_pattern(0, 2).is_err());
    assert!(!p.can_place(0, 1, 0, None));
    let original = p.audio_clips[0];
    assert!(p.edit_audio(0, original, true).is_err());
    assert!(p
        .edit_audio(
            0,
            AudioClip {
                start: usize::MAX,
                ..original
            },
            false
        )
        .is_err());
    assert!(p
        .edit_audio(
            0,
            AudioClip {
                offset: 24000,
                ..original
            },
            false
        )
        .is_err());
    assert!(cut_audio(&mut p, 0, 20).is_err());
    assert_eq!(p.audio_clips, [original]);
    p.edit_audio(
        0,
        AudioClip {
            start: 32,
            fade_in: 100,
            fade_out: 100,
            ..original
        },
        true,
    )
    .unwrap();
    assert_eq!(p.bars(), 3);
    assert_eq!(p.audio_sources.len(), 1);
    p.remove_track(1);
    assert!(p.audio_clips.iter().all(|c| c.track == 1));
    p.remove_track(1);
    p.validate().unwrap();
    for rate in [44100, 48000, 96000] {
        let mut engine = Engine::new(rate, &p);
        engine.reset(&p, 32);
        assert_eq!(engine.frame(&p, Mode::Song, true), [0.; 2]);
        let mut peak = 0f32;
        for _ in 1..rate / 2 - 1 {
            let frame = engine.frame(&p, Mode::Song, true);
            peak = peak.max(frame[0]);
        }
        let end = engine.frame(&p, Mode::Song, true);
        assert!(peak > 0.1 && end[0].abs() < 0.001);
        assert!(engine.frame(&p, Mode::Song, false)[0].abs() < 0.001);
    }
    let file = temp("clip-bounds.music");
    p.save(&file).unwrap();
    let mut broken = p.clone();
    broken.audio_clips[0].lane = LANES;
    assert!(broken.save(&file).is_err());
    assert_eq!(Project::load(&file).unwrap(), p);
    p.remove_audio(1);
    p.remove_audio(0);
    assert_eq!(p.bars(), 1);
    assert!(p.audio_sources.is_empty());
    let mut old = serde_json::to_value(&p).unwrap();
    legacy_layout(&mut old, 5);
    std::fs::write(&file, serde_json::to_vec(&old).unwrap()).unwrap();
    assert_eq!(Project::load(&file).unwrap(), p);
    std::fs::remove_file(file).unwrap();
}

#[test]
#[cfg(windows)]
fn portable_chain_round_trips_all_slots_and_rejects_bad_data_atomically() {
    let file = temp("builtin.chain");
    let mut slots: Vec<_> = Processor::ALL.into_iter().map(EffectSlot::new).collect();
    slots.push(EffectSlot::new(Processor::Drive));
    slots[1].bypass = true;
    slots[2].mix = 46;
    for slot in &mut slots {
        for step in 0..SONG_STEPS {
            slot.mix_lane.edit(step, Some((step % 101) as i16));
        }
    }
    let preset = ChainPreset::from_slots(&slots).unwrap();
    preset.save(&file).unwrap();
    let loaded = ChainPreset::load(&file).unwrap();
    assert_eq!(loaded, preset);
    let mut destination = vec![EffectSlot::new(Processor::Width)];
    let before = destination.clone();
    assert!(loaded.install(&mut destination, true).is_err());
    assert_eq!(destination, before);
    loaded.install(&mut destination, false).unwrap();
    assert_eq!(destination, slots);
    assert!(ChainPreset::from_slots(&[]).is_err());
    slots.push(EffectSlot::new(Processor::AutoPan));
    assert!(ChainPreset::from_slots(&slots).is_err());
    let mut small = EffectSlot::new(Processor::AutoPan);
    small.mix_lane.edit(3, Some(91));
    let base = serde_json::to_value(ChainPreset::from_slots(&[small]).unwrap()).unwrap();
    for field in [
        "version", "path", "slots", "amount", "mix", "mix_lane", "kind",
    ] {
        let mut bad = base.clone();
        match field {
            "version" => bad[field] = 2.into(),
            "path" => bad[field] = "unexpected".into(),
            "slots" => bad[field] = serde_json::json!([]),
            "amount" => bad["slots"][0][field] = 0.into(),
            "mix" => bad["slots"][0][field] = 101.into(),
            "kind" => bad["slots"][0][field] = "Unknown".into(),
            _ => {
                let points = bad["slots"][0][field].as_array_mut().unwrap();
                points.push(points[0].clone());
            }
        }
        std::fs::write(&file, serde_json::to_vec(&bad).unwrap()).unwrap();
        assert!(ChainPreset::load(&file).is_err(), "{field}");
    }
    std::fs::write(&file, vec![0; 1024 * 1024 + 1]).unwrap();
    assert!(ChainPreset::load(&file).unwrap_err().contains("1 MB"));
    std::fs::remove_file(file).unwrap();
}

#[test]
fn expanded_effects_follow_song_automation_save_reopen_and_wav() {
    let path = temp("expanded-chain.music");
    let wave = temp("expanded-chain.wav");
    let mut p = Project::empty();
    p.tempo = 240;
    p.arrangement[31][0] = Some(0);
    p.tracks[0] = Track::new(Sound::ReeseBass);
    p.patterns[0].notes.push(Note {
        delay_ticks: 2,
        hits: 3,
        ..Note::new(0, 0, 36, 16)
    });
    for kind in [Processor::SoftClip, Processor::Phaser, Processor::AutoPan] {
        let mut slot = EffectSlot::new(kind);
        slot.mix_lane.edit(0, Some(0));
        slot.mix_lane.edit(4, Some(100));
        p.tracks[0].chain.push(slot);
        p.tracks[0].chain.last_mut().unwrap().amount = *kind.range().end() + 1;
        assert!(p.validate().is_err());
        p.tracks[0].chain.last_mut().unwrap().amount = EffectSlot::new(kind).amount;
    }
    p.save(&path).unwrap();
    let reopened = Project::load(&path).unwrap();
    assert_eq!(p, reopened);
    export(&reopened, Mode::Song, &wave).unwrap();
    let mut engine = Engine::new(RATE, &p);
    let mut samples = hound::WavReader::open(&wave).unwrap().into_samples::<i16>();
    let mut stereo = false;
    for _ in 0..RATE {
        let frame = engine.frame(&p, Mode::Song, true);
        stereo |= (frame[0] - frame[1]).abs() > 0.01;
        for channel in frame {
            assert_eq!(
                samples.next().unwrap().unwrap(),
                (channel * 32760.).round() as i16
            );
        }
    }
    assert!(stereo && samples.next().is_none());
    drop(samples);
    std::fs::remove_file(path).unwrap();
    std::fs::remove_file(wave).unwrap();
}

#[test]
fn chain_dsp_order_bypass_mute_and_per_slot_automation() {
    let mut p = Project::empty();
    p.tempo = 120;
    p.place_audio(zone_sample("Chain", 18000, -9000, 48000), 0, 0, 0, 8)
        .unwrap();
    let render = |p: &Project| {
        let mut engine = Engine::new(RATE, p);
        (0..16000)
            .map(|_| engine.frame(p, Mode::Song, true))
            .collect::<Vec<_>>()
    };
    let dry = render(&p);
    for kind in Processor::ALL {
        let mut slot = EffectSlot::new(kind);
        if kind == Processor::Crusher {
            slot.amount = 3;
        }
        p.tracks[0].chain = vec![slot];
        let wet = render(&p);
        assert!(wet.iter().flatten().all(|v| v.is_finite()));
        assert_ne!(dry, wet, "{kind:?}");
        p.tracks[0].chain[0].bypass = true;
        assert_eq!(dry, render(&p));
        p.tracks[0].chain[0].bypass = false;
        p.tracks[0].chain[0].mix = 0;
        assert_eq!(dry, render(&p));
    }
    let mut width = EffectSlot::new(Processor::Width);
    width.amount = 0;
    width.mix_lane.edit(0, Some(0));
    width.mix_lane.edit(2, Some(100));
    p.tracks[0].chain = vec![width, EffectSlot::new(Processor::Drive)];
    let automated = render(&p);
    assert!(automated[100][1] < 0.);
    assert_eq!(automated[14500][0], automated[14500][1]);
    p.tracks[0].chain.swap(0, 1);
    let reversed = render(&p);
    assert!((automated[14500][0] - reversed[14500][0]).abs() > 0.001);
    let file = temp("chain.music");
    let audio = temp("chain.wav");
    p.save(&file).unwrap();
    let saved = Project::load(&file).unwrap();
    assert_eq!(p, saved);
    export(&saved, Mode::Song, &audio).unwrap();
    let mut reader = hound::WavReader::open(&audio).unwrap();
    for (got, want) in reader.samples::<i16>().zip(reversed.iter().flatten()) {
        assert_eq!(got.unwrap(), (want * 32760.).round() as i16);
    }
    drop(reader);
    p.tracks[0].mute = true;
    assert!(render(&p).iter().all(|v| *v == [0.; 2]));
    std::fs::remove_file(audio).unwrap();
    std::fs::remove_file(file).unwrap();
}

#[test]
fn channel_effect_limits_and_version_six_migration() {
    let mut p = Project::empty();
    p.place_audio(zone_sample("Legacy", 1000, 0, 1500), 0, 0, 0, 1)
        .unwrap();
    let file = temp("version-six.music");
    let mut legacy = serde_json::to_value(&p).unwrap();
    legacy_layout(&mut legacy, 6);
    std::fs::write(&file, serde_json::to_vec(&legacy).unwrap()).unwrap();
    assert_eq!(p, Project::load(&file).unwrap());
    let saved = p.clone();
    p.tracks[0].chain = vec![EffectSlot::new(Processor::Crusher); MAX_EFFECTS];
    p.validate().unwrap();
    p.tracks[0].chain.push(EffectSlot::new(Processor::Drive));
    assert!(p.save(&file).is_err());
    p.tracks[0].chain.truncate(1);
    p.tracks[0].chain[0].amount = 1;
    assert!(p.save(&file).is_err());
    p.tracks[0].chain[0].amount = 16;
    p.tracks[0].chain[0].mix_lane.edit(SONG_STEPS, Some(-1));
    assert!(p.save(&file).is_err());
    assert_eq!(saved, Project::load(&file).unwrap());
    std::fs::remove_file(file).unwrap();
}

#[test]
fn routed_groups_are_order_independent_solo_safe_and_export_only_final_stems() {
    let mut p = Project::empty();
    p.tempo = 200;
    for t in &mut p.tracks {
        t.echo = 0;
        t.level = 90;
    }
    // Route to channels on both sides of the source in the channel list.
    p.tracks[0].output = Some(1);
    p.tracks[2].output = Some(1);
    p.tracks[1].output = Some(3);
    p.tracks[1].chain.push(EffectSlot::new(Processor::Drive));
    p.tracks[1].insert.eq = [2, 0, -1];
    p.tracks[3].name = "Group".into();
    p.place_audio(zone_sample("Left", 6000, 0, 5000), 0, 0, 0, 2)
        .unwrap();
    p.place_audio(zone_sample("Right", 0, 9000, 5000), 2, 1, 0, 2)
        .unwrap();
    p.validate().unwrap();
    assert!(!p.can_route(1, 1));
    assert!(!p.can_route(3, 0));
    assert!(!p.can_route(3, 2));
    assert!(p.can_route(2, 0));
    let frame = |p: &Project| {
        let mut e = Engine::new(RATE, p);
        for _ in 0..500 {
            e.frame(p, Mode::Song, true);
        }
        e.frame(p, Mode::Song, true)
    };
    let both = frame(&p);
    assert!(both[0] > 0.01 && both[1] > 0.01);
    p.tracks[1].solo = true;
    assert_eq!(frame(&p), both);
    p.tracks[1].solo = false;
    p.tracks[0].solo = true;
    assert_eq!(frame(&p), [both[0], 0.]);
    p.tracks[0].solo = false;
    p.tracks[3].mute = true;
    assert_eq!(frame(&p), [0.; 2]);
    p.tracks[3].mute = false;
    let file = temp("groups.music");
    let folder = temp("groups-stems");
    p.save(&file).unwrap();
    let mut bad = p.clone();
    bad.tracks[3].output = Some(2);
    assert!(bad.save(&file).is_err());
    bad.tracks[3].output = Some(99);
    assert!(bad.validate().is_err());
    let saved = Project::load(&file).unwrap();
    assert_eq!(saved, p);
    std::fs::create_dir(&folder).unwrap();
    let dir = export_stems(&saved, Mode::Song, &folder, |_| true).unwrap();
    let mut reader = hound::WavReader::open(dir.join("04 Group.wav")).unwrap();
    let mut mix = hound::WavReader::open(dir.join("00 Mix.wav")).unwrap();
    assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 3);
    for (sample, expected) in reader.samples::<f32>().zip(mix.samples::<i16>()) {
        let y = (sample.unwrap() * p.master as f32 * 0.0105).tanh();
        assert_eq!((y * 32760.).round() as i16, expected.unwrap());
    }
    drop(reader);
    drop(mix);
    std::fs::remove_dir_all(folder).unwrap();
    p.remove_track(1);
    assert!(p.tracks[0].output.is_none() && p.tracks[1].output.is_none());
    p.validate().unwrap();
    let mut old = serde_json::to_value(&p).unwrap();
    legacy_layout(&mut old, 7);
    std::fs::write(&file, serde_json::to_vec(&old).unwrap()).unwrap();
    assert_eq!(p, Project::load(&file).unwrap());
    std::fs::remove_file(file).unwrap();
}

#[test]
fn version_nine_channel_state_routes_and_disconnected_exports() {
    let path = temp("channels-v9.music");
    let wave = temp("channels-v9.wav");
    let mut legacy = serde_json::to_value(Project::empty()).unwrap();
    legacy_layout(&mut legacy, 8);
    legacy.as_object_mut().unwrap().remove("midi_routes");
    for t in legacy["tracks"].as_array_mut().unwrap() {
        t.as_object_mut().unwrap().remove("note_channel");
    }
    std::fs::write(&path, legacy.to_string()).unwrap();
    let mut p = Project::load(&path).unwrap();
    assert_eq!(p, Project::empty());
    let plugin = MasterEffect {
        id: "VST3/test".into(),
        name: "Absent".into(),
        state: vec![37].into(),
        parameters: Default::default(),
        wet: 100,
        bypass: false,
    };
    p.tracks[0].instrument = Some(plugin.clone());
    p.tracks[0].external.push(ExternalInsert::new(plugin));
    p.midi_routes[7] = Some(0);
    p.tracks[0].note_channel = 15;
    p.patterns[0].notes.push(Note::new(0, 0, 45, 2));
    p.save(&path).unwrap();
    assert_eq!(Project::load(&path).unwrap(), p);
    let mut broken = p.clone();
    broken.tracks[0].note_channel = 16;
    assert!(broken.save(&path).is_err());
    broken = p.clone();
    broken.tracks[0].external[0].effect.id.clear();
    assert!(broken.save(&path).is_err());
    broken = p.clone();
    broken.tracks[0].external[0].mix.edit(3, Some(101));
    assert!(broken.save(&path).is_err());
    broken.tracks[0].external[0].mix.edit(3, Some(52));
    let copy = broken.tracks[0].external[0].clone();
    broken.tracks[0].external.resize(MAX_EXTERNAL + 1, copy);
    assert!(broken.save(&path).is_err());
    assert_eq!(Project::load(&path).unwrap(), p);
    std::fs::write(&wave, b"existing").unwrap();
    assert!(export(&p, Mode::Pattern(0), &wave).is_err());
    assert_eq!(std::fs::read(&wave).unwrap(), b"existing");
    p.tracks[0].instrument.as_mut().unwrap().bypass = true;
    p.tracks[0].external[0].effect.wet = 0;
    export(&p, Mode::Pattern(0), &wave).unwrap();
    assert!(hound::WavReader::open(&wave)
        .unwrap()
        .samples::<i16>()
        .any(|s| s.unwrap() != 0));
    let mut old = serde_json::to_value(p).unwrap();
    legacy_layout(&mut old, 8);
    std::fs::write(&path, old.to_string()).unwrap();
    assert!(Project::load(&path).is_err());
    std::fs::remove_file(path).unwrap();
    std::fs::remove_file(wave).unwrap();
}

#[test]
fn version_nine_insert_migrates_with_its_lane_and_never_uses_ambiguous_chains() {
    let path = temp("migrate-external.music");
    let mut baseline = Project::empty();
    let mut old = serde_json::to_value(&baseline).unwrap();
    legacy_layout(&mut old, 9);
    let fx = MasterEffect {
        id: "CLAP/legacy".into(),
        name: "Legacy".into(),
        state: vec![0, 12, 17, 255].into(),
        parameters: vec![EffectValue {
            id: 27,
            normalized: 0.75,
        }]
        .into(),
        wet: 0,
        bypass: false,
    };
    let mut mix = Lane::default();
    mix.edit(4, Some(91));
    old["tracks"][2]["plugin_fx"] = serde_json::to_value(&fx).unwrap();
    old["tracks"][2]["plugin_mix"] = serde_json::to_value(&mix).unwrap();
    let saved = serde_json::to_vec(&old).unwrap();
    std::fs::write(&path, &saved).unwrap();
    baseline.tracks[2]
        .external
        .push(ExternalInsert { effect: fx, mix });
    let mut loaded = Project::load(&path).unwrap();
    assert_eq!(loaded, baseline);
    assert_eq!(std::fs::read(&path).unwrap(), saved);
    assert!(loaded.uses_channels());
    let insert = loaded.tracks[2].external[0].clone();
    loaded.tracks[2].external.resize(MAX_EXTERNAL, insert);
    loaded.tracks[2].external[7].effect.bypass = true;
    loaded.tracks[2].external[9].mix.edit(7, Some(11));
    loaded.save(&path).unwrap();
    assert_eq!(Project::load(&path).unwrap(), loaded);
    let json: serde_json::Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    assert_eq!(json["version"], VERSION);
    assert!(json["tracks"][2].get("plugin_fx").is_none());
    assert!(json["tracks"][2].get("plugin_mix").is_none());
    let invalid = |value: &serde_json::Value| {
        std::fs::write(&path, serde_json::to_vec(value).unwrap()).unwrap();
        assert!(Project::load(&path).is_err());
    };
    let mut ambiguous = old.clone();
    ambiguous["tracks"][2]["external"] = json["tracks"][2]["external"].clone();
    invalid(&ambiguous);
    ambiguous["version"] = 10.into();
    invalid(&ambiguous);
    old["tracks"][2]
        .as_object_mut()
        .unwrap()
        .remove("plugin_fx");
    invalid(&old);
    std::fs::remove_file(path).unwrap();
}

#[test]
fn midi_layer_targets_validate_migrate_and_follow_track_removals() {
    let path = temp("midi-layers.music");
    let mut p = Project::empty();
    p.midi_routes[0] = Some(5);
    let mut old = serde_json::to_value(&p).unwrap();
    legacy_layout(&mut old, 9);
    old.as_object_mut().unwrap().remove("midi_layers");
    std::fs::write(&path, serde_json::to_vec(&old).unwrap()).unwrap();
    assert_eq!(Project::load(&path).unwrap(), p);

    p.midi_layers[0] = Some(MidiLayer {
        track: 7,
        split: None,
    });
    p.midi_layers[15] = Some(MidiLayer {
        track: 6,
        split: Some(60),
    });
    p.validate().unwrap();
    assert_eq!(p.midi_targets(0, 60, 3), [Some(5), Some(7)]);
    assert_eq!(p.midi_targets(16, 60, 3), [Some(3), None]);
    assert_eq!(p.midi_targets(15, 59, 2), [Some(2), None]);
    assert_eq!(p.midi_targets(15, 60, 2), [Some(6), None]);
    old["midi_layers"] = serde_json::to_value(p.midi_layers).unwrap();
    std::fs::write(&path, serde_json::to_vec(&old).unwrap()).unwrap();
    assert!(Project::load(&path).is_err());
    p.remove_track(5);
    assert_eq!(p.midi_routes[0], None);
    assert_eq!(p.midi_targets(0, 60, 6), [Some(6), None]);
    assert_eq!(p.midi_targets(0, 60, 2), [Some(2), Some(6)]);
    p.remove_track(5);
    assert_eq!(p.midi_layers[15], None);
    assert_eq!(p.midi_layers[0].unwrap().track, 5);
    p.save(&path).unwrap();
    let good = p.clone();
    for (track, at) in [(0, 12), (0, 108), (6, 60)] {
        p.midi_layers[0] = Some(MidiLayer {
            track,
            split: Some(at),
        });
        assert!(p.save(&path).is_err());
        assert_eq!(Project::load(&path).unwrap(), good);
    }
    std::fs::remove_file(path).unwrap();
}

#[test]
fn rack_files_are_atomic_validated_and_selective() {
    let path = temp("external.rack");
    let mut p = Project::demo();
    let t = &mut p.tracks[0];
    assert!(t.save_rack(&path).is_err());
    let fx = MasterEffect {
        id: "CLAP/probe".into(),
        name: "Test".into(),
        state: vec![111].into(),
        parameters: vec![EffectValue {
            id: 55,
            normalized: 0.6,
        }]
        .into(),
        wet: 55,
        bypass: false,
    };
    t.instrument = Some(fx.clone());
    t.note_channel = 13;
    t.external.push(ExternalInsert::new(fx));
    t.external[0].mix.edit(7, Some(69));
    t.save_rack(&path).unwrap();
    let good = std::fs::read(&path).unwrap();
    let rack = RackPreset::load(&path).unwrap();
    assert_eq!(rack.instrument, t.instrument);
    assert_eq!(rack.inserts, t.external);
    let mut bad = t.clone();
    bad.external.resize(MAX_EXTERNAL + 1, t.external[0].clone());
    assert!(bad.save_rack(&path).is_err());
    assert_eq!(good, std::fs::read(&path).unwrap());
    assert!(p.with_rack(90, &rack, true, true).is_err());
    assert!(p.with_rack(1, &rack, false, false).is_err());
    for (instrument, effects) in [(true, false), (false, true), (true, true)] {
        let next = p.with_rack(1, &rack, instrument, effects).unwrap();
        let mut expected = p.clone();
        if instrument {
            expected.tracks[1].instrument = p.tracks[0].instrument.clone();
            expected.tracks[1].note_channel = 13;
        }
        if effects {
            expected.tracks[1].external = p.tracks[0].external.clone();
        }
        assert_eq!(next, expected);
    }
    let base: serde_json::Value = serde_json::from_slice(&good).unwrap();
    for field in [
        "version",
        "path",
        "note_channel",
        "wet",
        "parameter",
        "automation",
        "empty",
    ] {
        let mut json = base.clone();
        match field {
            "version" => json[field] = 2.into(),
            "path" => json[field] = "not-a-module".into(),
            "note_channel" => json[field] = 16.into(),
            "wet" => json["inserts"][0]["effect"][field] = 101.into(),
            "parameter" => json["instrument"]["parameters"][0]["normalized"] = 1.1.into(),
            "automation" => json["inserts"][0]["mix"] = serde_json::json!([[9, 500]]),
            _ => {
                json["instrument"] = serde_json::Value::Null;
                json["inserts"] = serde_json::json!([]);
            }
        }
        std::fs::write(&path, json.to_string()).unwrap();
        assert!(RackPreset::load(&path).is_err(), "{field}");
    }
    std::fs::remove_file(path).unwrap();
}

#[cfg(windows)]
#[test]
fn browser_preview_resamples_stereo_and_stays_out_of_portable_projects() {
    let source = temp("preview source.wav");
    let file = temp("portable-wav.music");
    let rendered = temp("portable-wav.wav");
    let mut writer = hound::WavWriter::create(
        &source,
        hound::WavSpec {
            channels: 2,
            sample_rate: 24000,
            bits_per_sample: 16,
            sample_format: hound::SampleFormat::Int,
        },
    )
    .unwrap();
    for i in 0..2400 {
        writer
            .write_sample(if i % 2 == 0 { 16384_i16 } else { 0 })
            .unwrap();
        writer.write_sample(-8192_i16).unwrap();
    }
    writer.finalize().unwrap();
    let track = load_wav(&source).unwrap();
    let sample = track.sample.as_ref().unwrap();
    let mut audition = SamplePreview::new(sample.clone(), RATE).unwrap();
    let mut a = [0.; 2];
    audition.mix(&mut a);
    assert_eq!(a, [0.125, -0.0625]);
    let mut b = [0.; 2];
    audition.mix(&mut b);
    assert_eq!(b, [0.0625, -0.0625]);
    for _ in 2..4800 {
        assert!(!audition.finished());
        audition.mix(&mut [0.; 2]);
    }
    assert!(audition.finished());
    let mut dry = [0.1, 0.2];
    audition.mix(&mut dry);
    assert_eq!(dry, [0.1, 0.2]);
    assert!(SamplePreview::new(sample.clone(), 0).is_err());
    let mut p = Project::empty();
    p.set_sound(0, track);
    p.patterns[0]
        .notes
        .push(Note::new(0, 0, p.tracks[0].root(), 4));
    p.save(&file).unwrap();
    std::fs::remove_file(&source).unwrap();
    let path_json = serde_json::to_string(&source).unwrap();
    assert!(!std::fs::read_to_string(&file).unwrap().contains(&path_json));
    let reopened = Project::load(&file).unwrap();
    assert_eq!(reopened, p);
    let mode = Mode::Pattern(0);
    export(&reopened, mode, &rendered).unwrap();
    let mut synth = Engine::new(RATE, &reopened);
    let mut wav = hound::WavReader::open(&rendered).unwrap();
    assert_eq!(u64::from(wav.duration()), boundary(16, RATE, &reopened));
    assert_eq!(wav.spec().channels, 2);
    let mut peak = 0;
    for (sample, expected) in wav
        .samples::<i16>()
        .zip((0..boundary(16, RATE, &reopened)).flat_map(|_| synth.frame(&reopened, mode, true)))
    {
        let sample = sample.unwrap();
        peak = peak.max(sample.unsigned_abs());
        assert_eq!(sample, (expected * 32760.).round() as i16);
    }
    assert!(peak > 100);
    drop(wav);
    std::fs::remove_file(rendered).unwrap();
    std::fs::remove_file(file).unwrap();
}

#[cfg(windows)]
#[test]
fn windows_numbered_versions_are_portable_non_overwriting_and_race_safe() {
    use std::fs;
    let dir = temp("versioned mix");
    fs::create_dir(&dir).unwrap();
    let original = dir.join("Mélodie.music");
    let existing = dir.join("Mélodie - v002.music");
    let p = Project::demo();
    p.save(&original).unwrap();
    fs::write(&existing, b"previous mix").unwrap();
    let mut next = p.clone();
    next.tempo = 137;
    let (a, b) = std::thread::scope(|s| {
        let first = s.spawn(|| next.save_version(&original).unwrap());
        let second = s.spawn(|| next.save_version(&original).unwrap());
        (first.join().unwrap(), second.join().unwrap())
    });
    let mut versions = [a, b];
    versions.sort();
    assert_eq!(
        versions,
        [
            dir.join("Mélodie - v003.music"),
            dir.join("Mélodie - v004.music")
        ]
    );
    for path in &versions {
        assert_eq!(Project::load(path).unwrap(), next);
    }
    let final_path = next.save_version(&versions[1]).unwrap();
    assert_eq!(final_path, dir.join("Mélodie - v005.music"));
    let reopened = Project::load(&final_path).unwrap();
    assert_eq!(reopened, next);
    assert_eq!(Project::load(&original).unwrap(), p);
    assert_eq!(fs::read(&existing).unwrap(), b"previous mix");
    let wave = dir.join("version.wav");
    export(&reopened, Mode::Song, &wave).unwrap();
    let mut reader = hound::WavReader::open(&wave).unwrap();
    let mut engine = Engine::new(RATE, &reopened);
    let mut actual = reader.samples::<i16>();
    for _ in 0..4096 {
        for sample in engine.frame(&reopened, Mode::Song, true) {
            assert_eq!(
                actual.next().unwrap().unwrap(),
                (sample * 32760.).round() as i16
            );
        }
    }
    drop(reader);
    assert!(p.save_version(&dir.join("wrong.wav")).is_err());
    assert!(p.save_version(&dir.join("x - v4294967295.music")).is_err());
    next.tempo = 0;
    assert!(next.save_version(&final_path).is_err());
    assert_eq!(fs::read_dir(&dir).unwrap().count(), 6);
    for f in [original, existing, final_path, wave]
        .into_iter()
        .chain(versions)
    {
        fs::remove_file(f).unwrap();
    }
    fs::remove_dir(dir).unwrap();
}
