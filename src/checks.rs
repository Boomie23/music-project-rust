use super::*;
use egui::{pos2, vec2, Context, Event, Modifiers, PointerButton, Pos2, RawInput, Rect};

#[cfg(target_os = "linux")]
#[test]
fn linux_file_dialog_preserves_the_approved_path_and_reports_missing_zenity() {
    use std::os::unix::{ffi::OsStrExt, process::ExitStatusExt};
    use std::process::{ExitStatus, Output};
    let response = |code, bytes: &[u8]| {
        Ok(Output {
            status: ExitStatus::from_raw(code << 8),
            stdout: bytes.to_vec(),
            stderr: Vec::new(),
        })
    };
    let mut status = "Ready".to_string();
    let path = dialog_selection(response(0, b"/tmp/\xff music \n"), &mut status).unwrap();
    assert_eq!(path.as_os_str().as_bytes(), b"/tmp/\xff music ");
    assert!(dialog_selection(response(1, b"/tmp/ignored"), &mut status).is_none());
    assert_eq!(status, "Ready");
    assert!(dialog_selection(Err(std::io::ErrorKind::NotFound.into()), &mut status).is_none());
    assert!(status.contains("Install Zenity"));
    assert!(dialog_selection(response(0, b"\n"), &mut status).is_none());
    assert!(status.contains("empty path"));
}

fn frame(app: &mut Studio, c: &Context, events: Vec<Event>, size: [f32; 2]) -> egui::FullOutput {
    let input = RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(size[0], size[1]))),
        events,
        ..Default::default()
    };
    c.run(input, |ctx| app.tick(ctx))
}
fn click(app: &mut Studio, c: &Context, x: f32, y: f32, button: PointerButton) {
    let pos = pos2(x, y);
    for pressed in [true, false] {
        let events = vec![
            Event::PointerMoved(pos),
            Event::PointerButton {
                pos,
                button,
                pressed,
                modifiers: Modifiers::NONE,
            },
        ];
        frame(app, c, events, [1280., 820.]);
    }
}
#[test]
fn edit_rack_undo_piano_and_arrange() {
    let mut a = Studio::new(Project::empty(), false);
    let c = Context::default();
    let l = PointerButton::Primary;
    let r = PointerButton::Secondary;
    frame(&mut a, &c, vec![], [1280., 820.]);
    click(&mut a, &c, 468., 190., l);
    assert!(a.project.patterns[0].at(0, 0));
    click(&mut a, &c, 468., 190., r);
    assert!(!a.project.patterns[0].at(0, 0));
    a.travel(false);
    assert!(a.project.patterns[0].at(0, 0));
    click(&mut a, &c, 385., 105., l);
    assert!(a.view == View::Piano);
    click(&mut a, &c, 500., 280., l);
    assert_eq!(a.project.patterns[0].notes.len(), 2);
    click(&mut a, &c, 490., 105., l);
    assert!(a.view == View::Playlist);
    click(&mut a, &c, 365., 241., l);
    assert_eq!(a.project.bars(), 1);
    click(&mut a, &c, 565., 105., l);
    assert!(a.view == View::Mixer);
    a.project.validate().unwrap();
}
#[test]
fn layouts_draw_at_minimum_and_desktop_size() {
    let mut app = Studio::new(Project::demo(), false);
    for view in [View::Rack, View::Piano, View::Mixer, View::Playlist] {
        app.goto(view);
        for size in [[1050., 690.], [1280., 820.], [1920., 1080.]] {
            let ctx = Context::default();
            let output = frame(&mut app, &ctx, vec![], size);
            let shapes = ctx.tessellate(output.shapes, output.pixels_per_point);
            assert!(!shapes.is_empty());
            assert!(shapes.iter().all(|s| s.clip_rect.is_finite()));
        }
    }
}
#[test]
fn patterns_are_independent() {
    let mut app = Studio::new(Project::demo(), false);
    let old = app.project.clone();
    app.add_pattern(true);
    let id = app.pattern;
    app.project.patterns[id].notes.clear();
    assert_eq!(old.patterns[0], app.project.patterns[0]);
    app.travel(false);
    assert_eq!(app.project, old);
}

fn drag(app: &mut Studio, c: &Context, from: Pos2, to: Pos2, modifiers: Modifiers) {
    for (pos, pressed) in [(from, Some(true)), (to, None), (to, Some(false))] {
        let mut events = vec![Event::PointerMoved(pos)];
        if let Some(pressed) = pressed {
            events.push(Event::PointerButton {
                pos,
                button: PointerButton::Primary,
                pressed,
                modifiers,
            });
        }
        let input = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1280., 820.))),
            events,
            modifiers,
            ..Default::default()
        };
        let _ = c.run(input, |ctx| app.tick(ctx));
    }
}

#[test]
fn edit_second_bar_paint_move_and_loop_whole_clips() {
    let c = Context::default();
    let mut a = Studio::new(Project::empty(), false);
    frame(&mut a, &c, vec![], [1280., 820.]);
    let l = PointerButton::Primary;
    click(&mut a, &c, 960., 100., l);
    assert_eq!(a.project.patterns[0].bars, 2);
    click(&mut a, &c, 416., 150., l);
    click(&mut a, &c, 468., 190., l);
    assert!(a.project.patterns[0].at(0, 16));
    click(&mut a, &c, 865., 100., l);
    assert_eq!(a.project.patterns[0].bars, 2);
    a.goto(View::Playlist);
    drag(
        &mut a,
        &c,
        pos2(350., 240.),
        pos2(760., 240.),
        Modifiers::NONE,
    );
    assert_eq!(a.project.bars(), 4);
    assert_eq!(a.project.clip_at(0, 3), Some((2, 0)));
    drag(
        &mut a,
        &c,
        pos2(485., 240.),
        pos2(950., 310.),
        Modifiers::NONE,
    );
    assert_eq!(a.project.clip_at(1, 5), Some((4, 0)));
    assert_eq!(a.project.clip_at(0, 1), None);
    let unchanged = a.project.clone();
    drag(
        &mut a,
        &c,
        pos2(810., 310.),
        pos2(650., 240.),
        Modifiers::NONE,
    );
    assert_eq!(a.project, unchanged);
    drag(
        &mut a,
        &c,
        pos2(480., 195.),
        pos2(750., 195.),
        Modifiers::NONE,
    );
    assert_eq!(a.transport.song_loop, Some((1, 4)));
    assert_eq!(a.step, 16);
    click(&mut a, &c, 480., 195., PointerButton::Secondary);
    assert_eq!(a.transport.song_loop, None);
    click(&mut a, &c, 950., 310., PointerButton::Secondary);
    assert_eq!(a.project.bars(), 4);
    a.travel(false);
    assert_eq!(a.project, unchanged);
    click(&mut a, &c, 966., 154., l);
    assert_eq!(a.visible_bars, 16);
    a.project.validate().unwrap();
}

fn press(a: &mut Studio, c: &Context, key: egui::Key, modifiers: Modifiers) {
    for pressed in [true, false] {
        let input = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1280., 820.))),
            events: vec![Event::Key {
                key,
                physical_key: None,
                pressed,
                repeat: false,
                modifiers,
            }],
            modifiers,
            ..Default::default()
        };
        let _ = c.run(input, |ctx| a.tick(ctx));
    }
}

#[cfg(windows)]
#[test]
fn resample_to_rack_supports_pattern_selection_cancel_and_undo_at_both_sizes() {
    for size in [[1050., 690.], [1280., 820.]] {
        let ui = RollScreen::new(size);
        let mut p = Project::empty();
        p.tempo = 240;
        p.arrangement[0][0] = Some(0);
        p.arrangement[0][1] = Some(0);
        p.patterns[0].notes.push(Note::new(0, 2, 60, 1));
        let mut a = Studio::new(p.clone(), false);
        a.goto(View::Playlist);
        let shortcut =
            |a: &mut Studio| ui.key(a, egui::Key::R, Modifiers::COMMAND | Modifiers::ALT);
        let wait = |a: &mut Studio| {
            let start = std::time::Instant::now();
            while a.is_resampling() {
                ui.send(a, vec![], Modifiers::NONE);
                assert!(start.elapsed() < Duration::from_secs(15));
                std::thread::sleep(Duration::from_millis(2));
            }
        };
        shortcut(&mut a);
        assert!(!a.is_resampling() && a.status.contains("ruler"));
        a.transport.song_loop = Some((1, 2));
        tap_label(&mut a, &ui.ctx, size, "Resample");
        wait(&mut a);
        assert!(a.view == View::Rack);
        assert_eq!(a.track, p.tracks.len());
        assert_eq!(a.undo.len(), 1);
        assert_eq!(
            a.project.tracks[a.track].sample.as_ref().unwrap().pcm.len(),
            48000
        );
        assert_eq!(a.project.patterns, p.patterns);
        a.travel(false);
        assert!(a.project == p);
        a.goto(View::Piano);
        shortcut(&mut a);
        wait(&mut a);
        assert_eq!(a.project.tracks.len(), p.tracks.len() + 1);
        a.travel(false);
        a.resample();
        ui.key(&mut a, egui::Key::Escape, Modifiers::NONE);
        assert!(!a.is_resampling() && a.project == p && a.undo.is_empty());
        a.resample();
        a.project.master = 15;
        wait(&mut a);
        assert_eq!(a.project.master, 15);
        assert_eq!(a.project.tracks.len(), p.tracks.len());
        a.project
            .tracks
            .resize_with(MAX_TRACKS, || Track::new(Sound::Keys));
        shortcut(&mut a);
        assert!(!a.is_resampling() && a.undo.is_empty() && a.status.contains("free channel"));
    }
}

#[cfg(windows)]
#[test]
fn playlist_loop_wav_shortcut_button_and_worker_at_both_sizes() {
    for size in [[1050., 690.], [1280., 820.]] {
        let c = Context::default();
        let mut p = Project::empty();
        p.tempo = 240;
        p.arrangement[0][0] = Some(0);
        p.arrangement[0][1] = Some(0);
        p.patterns[0].notes.push(Note::new(0, 0, 60, 2));
        let mut a = Studio::new(p.clone(), false);
        a.goto(View::Playlist);
        frame(&mut a, &c, vec![], size);
        let shortcut = |a: &mut Studio| {
            for pressed in [true, false] {
                frame(
                    a,
                    &c,
                    vec![Event::Key {
                        key: egui::Key::R,
                        physical_key: None,
                        pressed,
                        repeat: false,
                        modifiers: Modifiers::COMMAND,
                    }],
                    size,
                );
            }
        };
        shortcut(&mut a);
        assert!(a.status.contains("ruler"));
        assert!(a.exporting.is_none());
        a.transport.song_loop = Some((1, 2));
        // Keep a job pending so both controls can be exercised without a native dialog.
        let (_pending, rx) = mpsc::channel();
        a.exporting = Some(rx);
        shortcut(&mut a);
        assert!(a.status.contains("current export"));
        a.status.clear();
        tap_label(&mut a, &c, size, "Loop WAV");
        assert!(a.status.contains("current export"));
        a.exporting = None;
        let path = std::env::temp_dir().join(format!("loop-ui-{}.wav", std::process::id()));
        a.render_file(path.clone(), FileRender::Loop(1, 2), "Bar 2");
        a.transport.song_loop = None;
        a.transport.mode = Mode::Pattern(0);
        a.exporting
            .take()
            .unwrap()
            .recv_timeout(std::time::Duration::from_secs(15))
            .unwrap()
            .unwrap();
        assert_eq!(
            hound::WavReader::open(&path).unwrap().duration(),
            engine::RATE
        );
        std::fs::remove_file(path).unwrap();
        assert_eq!(a.project, p);
        assert!(a.undo.is_empty());
    }
}

#[test]
fn lasso_duplicate_transpose_and_paste_follow_snap_and_undo() {
    let c = Context::default();
    let mut a = Studio::new(Project::empty(), false);
    a.goto(View::Piano);
    frame(&mut a, &c, vec![], [1280., 820.]);
    let l = PointerButton::Primary;
    click(&mut a, &c, 550., 155., l);
    assert_eq!(a.roll.snap, 2);
    click(&mut a, &c, 370., 335., l);
    click(&mut a, &c, 445., 397., l);
    assert_eq!(a.project.patterns[0].notes[0].step, 0);
    assert_eq!(a.project.patterns[0].notes[1].step, 2);
    assert_eq!(a.project.patterns[0].notes[1].len, 2);
    drag(
        &mut a,
        &c,
        pos2(300., 285.),
        pos2(510., 420.),
        Modifiers::COMMAND,
    );
    assert_eq!(a.roll.selected.len(), 2);
    let initial = a.project.clone();
    press(&mut a, &c, egui::Key::B, Modifiers::COMMAND);
    assert_eq!(a.project.patterns[0].notes[2].step, 4);
    let pitch = initial.patterns[0].notes[0].key;
    press(&mut a, &c, egui::Key::ArrowUp, Modifiers::COMMAND);
    assert_eq!(a.project.patterns[0].notes[0].key, pitch);
    assert_eq!(a.project.patterns[0].notes[2].key, pitch + 12);
    let output = frame(&mut a, &c, vec![Event::Copy], [1280., 820.]);
    let clipboard = output
        .platform_output
        .commands
        .into_iter()
        .find_map(|cmd| match cmd {
            egui::OutputCommand::CopyText(text) => Some(text),
            _ => None,
        })
        .unwrap();
    click(&mut a, &c, 802., 190., l);
    assert_eq!(a.roll.cursor, 8);
    frame(&mut a, &c, vec![Event::Paste(clipboard)], [1280., 820.]);
    assert_eq!(a.project.patterns[0].notes[4].step, 8);
    assert_eq!(a.project.patterns[0].notes[5].step, 10);
    let pasted = a.project.clone();
    press(&mut a, &c, egui::Key::Delete, Modifiers::NONE);
    assert_eq!(a.project.patterns[0].notes.len(), 4);
    a.travel(false);
    assert_eq!(a.project, pasted);
    assert!(a.roll.selected.is_empty());
    for _ in 0..3 {
        a.travel(false);
    }
    assert_eq!(a.project, initial);
}

#[test]
fn grouped_drag_is_one_edit_and_preserves_intervals_at_limits() {
    let c = Context::default();
    let mut a = Studio::new(Project::empty(), false);
    a.project.patterns[0].notes = vec![
        Note::new(0, 0, 36, 2),
        Note::new(0, 5, 40, 4),
        Note::new(1, 1, 39, 1),
    ];
    a.goto(View::Piano);
    a.top = 45;
    let initial = a.project.clone();
    frame(&mut a, &c, vec![], [1280., 820.]);
    press(&mut a, &c, egui::Key::A, Modifiers::COMMAND);
    drag(
        &mut a,
        &c,
        pos2(311., 474.),
        pos2(1240., 445.),
        Modifiers::NONE,
    );
    assert_eq!(a.project.patterns[0].notes[0].step, 7);
    assert_eq!(a.project.patterns[0].notes[1].step, 12);
    assert_eq!(a.project.patterns[0].notes[2], initial.patterns[0].notes[2]);
    assert_eq!(a.undo.len(), 1);
    a.insert_notes(true);
    assert_eq!(a.undo.len(), 1);
    a.travel(false);
    assert_eq!(a.project, initial);
    a.add_track(Track::new(Sound::Keys));
    a.travel(false);
    assert_eq!(a.project, initial);
    assert!(a.track < a.project.tracks.len());
}

#[test]
fn drag_sound_and_drop_wav_preserve_custom_channel_and_mix() {
    let c = Context::default();
    let mut a = Studio::new(Project::demo(), false);
    a.project.tracks[0].custom_name = true;
    a.project.tracks[0].name = "Low end".into();
    a.project.tracks[0].choke = 2;
    a.project.tracks[0].cutoff = 47;
    let old = a.project.clone();
    frame(&mut a, &c, vec![], [1280., 820.]);
    drag(
        &mut a,
        &c,
        pos2(90., 220.),
        pos2(350., 192.),
        Modifiers::NONE,
    );
    assert_eq!(a.project.tracks[0].sound, Sound::Snare);
    assert_eq!(a.project.tracks[0].name, "Low end");
    assert_eq!(a.project.tracks[0].choke, 2);
    assert_eq!(a.project.tracks[0].cutoff, 47);
    a.travel(false);
    assert_eq!(a.project, old);
    let path = std::env::temp_dir().join(format!("music-drop-{}.wav", std::process::id()));
    let mut writer = hound::WavWriter::create(
        &path,
        hound::WavSpec {
            channels: 1,
            sample_rate: 44100,
            bits_per_sample: 16,
            sample_format: hound::SampleFormat::Int,
        },
    )
    .unwrap();
    writer.write_sample(24000_i16).unwrap();
    writer.finalize().unwrap();
    let input = RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1280., 820.))),
        events: vec![Event::PointerMoved(pos2(350., 192.))],
        dropped_files: vec![egui::DroppedFile {
            path: Some(path.clone()),
            ..Default::default()
        }],
        ..Default::default()
    };
    let _ = c.run(input, |ctx| a.tick(ctx));
    std::fs::remove_file(path).unwrap();
    assert_eq!(a.project.tracks.len(), 8);
    assert_eq!(a.project.tracks[0].sound, Sound::Sample);
    assert_eq!(a.project.tracks[0].name, "Low end");
    assert_eq!(a.project.tracks[0].sample.as_ref().unwrap().pcm, [24000]);
    a.project.validate().unwrap();
    a.travel(false);
    assert_eq!(a.project, old);
}

#[test]
fn midi_open_respects_unsaved_edits_and_never_uses_the_midi_file_as_a_save_path() {
    let path = std::env::temp_dir().join(format!("music-open-{}.midi", std::process::id()));
    music_project::midi::export(&Project::demo(), Mode::Song, &path).unwrap();
    let mut app = Studio::new(Project::empty(), false);
    app.before();
    app.project.title = "Keep this".into();
    app.pending_drop = Some(path.clone());
    app.act(Action::Load);
    assert!(matches!(app.confirm, Some(Action::Load)));
    assert_eq!(app.project.title, "Keep this");
    app.run(Action::Load);
    assert_eq!(app.project.bars(), 8);
    assert_eq!(app.project.tempo, 138);
    assert!(app.path.is_none() && app.dirty && app.view == View::Playlist);
    let imported = app.project.clone();
    std::fs::write(&path, b"invalid").unwrap();
    app.pending_drop = Some(path.clone());
    app.run(Action::Load);
    assert_eq!(app.project, imported);
    assert!(app.dirty);
    std::fs::remove_file(path).unwrap();
}

fn capture(app: &mut Studio, audio: &mut engine::Engine, step: usize, messages: &[[u8; 3]]) {
    let end = engine::boundary(step, engine::RATE, &app.project);
    while audio.position() < end {
        audio.frame(&app.project, app.transport.mode, true);
    }
    app.transport.track = app.track;
    let mut buffer = app.live.input.lock().unwrap();
    for message in messages {
        buffer.receive(message);
    }
    buffer.process(audio, &app.project, app.transport, 0);
    drop(buffer);
    app.read_input();
}

#[test]
fn midi_overdub_survives_loop_stop_undo_reopen_and_render() {
    let mut app = Studio::new(Project::empty(), false);
    app.project.swing = 80;
    app.select(6);
    let initial = app.project.clone();
    let mut audio = engine::Engine::new(engine::RATE, &initial);
    app.begin_take(engine::RATE);
    capture(
        &mut app,
        &mut audio,
        15,
        &[
            [0x90, 60, 107],
            [0x91, 60, 55],
            [0x90, 108, 80],
            [0xb0, 66, 100],
        ],
    );
    capture(&mut app, &mut audio, 16, &[[0x81, 60, 30]]);
    capture(&mut app, &mut audio, 18, &[[0x90, 60, 0], [0x90, 65, 91]]);
    capture(&mut app, &mut audio, 21, &[]);
    app.finish_take();
    assert!(app.dirty && !app.live.recording() && !app.transport.running);
    let notes = &app.project.patterns[0].notes;
    assert_eq!(notes.len(), 4);
    for &(i, step, len, key, velocity) in &[
        (0, 15, 1, 60, 55),
        (1, 15, 1, 60, 107),
        (2, 0, 2, 60, 107),
        (3, 2, 3, 65, 91),
    ] {
        assert_eq!(
            notes[i],
            Note {
                velocity,
                ..Note::new(6, step, key, len)
            }
        );
    }
    assert_eq!(app.undo.len(), 1);
    let recorded = app.project.clone();
    app.travel(false);
    assert_eq!(app.project, initial);
    app.travel(true);
    assert_eq!(app.project, recorded);
    let file = std::env::temp_dir().join(format!("music-take-{}.music", std::process::id()));
    recorded.save(&file).unwrap();
    let reopened = Project::load(&file).unwrap();
    assert_eq!(reopened, recorded);
    let wave = file.with_extension("wav");
    engine::export(&reopened, Mode::Pattern(0), &wave).unwrap();
    let mut reader = hound::WavReader::open(&wave).unwrap();
    assert_eq!(
        reader.duration() as u64,
        engine::boundary(16, engine::RATE, &reopened)
    );
    assert!(reader
        .samples::<i16>()
        .any(|s| s.unwrap().unsigned_abs() > 100));
    drop(reader);
    std::fs::remove_file(file).unwrap();
    std::fs::remove_file(wave).unwrap();
}

#[test]
fn keyboard_take_snap_and_edit_lock_at_both_sizes() {
    for size in [[1050., 690.], [1280., 820.]] {
        let c = Context::default();
        let mut app = Studio::new(Project::empty(), false);
        app.live.dialog = true;
        frame(&mut app, &c, vec![], size);
        app.live.dialog = false;
        app.roll.snap = 4;
        let mut audio = engine::Engine::new(engine::RATE, &app.project);
        let key = |key, pressed, repeat| Event::Key {
            key,
            physical_key: None,
            pressed,
            repeat,
            modifiers: Modifiers::NONE,
        };
        // egui computes repeats from held keys. Seed the initial R press without
        // opening a hardware stream, then run the same take against our test clock.
        let _ = c.run(
            RawInput {
                events: vec![key(egui::Key::R, true, false)],
                ..Default::default()
            },
            |_| {},
        );
        app.begin_take(engine::RATE);
        frame(&mut app, &c, vec![key(egui::Key::Z, true, false)], size);
        capture(&mut app, &mut audio, 3, &[]);
        frame(
            &mut app,
            &c,
            vec![
                key(egui::Key::R, true, true),
                key(egui::Key::F5, true, false),
            ],
            size,
        );
        assert!(app.live.recording() && app.view == View::Piano);
        frame(&mut app, &c, vec![key(egui::Key::Z, false, false)], size);
        capture(&mut app, &mut audio, 4, &[]);
        let pos = pos2(size[0] - 55., size[1] - 15.);
        for pressed in [true, false] {
            frame(
                &mut app,
                &c,
                vec![
                    Event::PointerMoved(pos),
                    Event::PointerButton {
                        pos,
                        button: PointerButton::Primary,
                        pressed,
                        modifiers: Modifiers::NONE,
                    },
                ],
                size,
            );
        }
        assert!(!app.live.recording());
        assert_eq!(app.project.patterns[0].notes, [Note::new(0, 4, 36, 4)]);
        app.begin_take(engine::RATE);
        app.finish_take();
        assert_eq!(app.undo.len(), 1);
    }
}

#[test]
fn wrapped_note_requires_two_free_slots_and_overflow_stops_capture() {
    let mut app = Studio::new(Project::empty(), false);
    app.project.patterns[0].notes = vec![Note::new(0, 4, 36, 1); MAX_NOTES - 1];
    let mut audio = engine::Engine::new(engine::RATE, &app.project);
    app.begin_take(engine::RATE);
    capture(&mut app, &mut audio, 15, &[[0x90, 61, 110]]);
    capture(&mut app, &mut audio, 17, &[[0x80, 61, 0]]);
    assert!(!app.live.recording());
    assert_eq!(app.project.patterns[0].notes.len(), MAX_NOTES - 1);
    assert!(app.undo.is_empty());
    assert!(app.status.contains("full"));
    app.begin_take(engine::RATE);
    capture(&mut app, &mut audio, 17, &[[0x80, 61, 0]; 513]);
    assert!(!app.live.recording() && app.status.contains("overloaded"));
    assert!(app.undo.is_empty());
}

#[test]
fn midi_overflow_drops_old_attacks_and_stop_flushes_a_final_tap() {
    let mut app = Studio::new(Project::empty(), false);
    let mut audio = engine::Engine::new(engine::RATE, &app.project);
    {
        let mut input = app.live.input.lock().unwrap();
        for _ in 0..513 {
            input.receive(&[0x90, 60, 127]);
        }
    }
    app.read_input();
    assert!(app.status.contains("overloaded"));
    capture(&mut app, &mut audio, 0, &[]);
    for _ in 0..512 {
        assert_eq!(
            audio.frame(&app.project, app.transport.mode, false),
            [0.; 2]
        );
    }
    app.begin_take(engine::RATE);
    app.live.input.lock().unwrap().receive(&[0x90, 60, 100]);
    app.finish_take();
    assert_eq!(app.project.patterns[0].notes, [Note::new(0, 0, 60, 1)]);
}

#[test]
fn audio_panel_is_modal_and_preserves_music_at_both_sizes() {
    for size in [[1050., 690.], [1280., 820.]] {
        let c = Context::default();
        let mut app = Studio::new(Project::empty(), false);
        let original = app.project.clone();
        let pos = pos2(77., size[1] - 14.);
        for pressed in [true, false] {
            frame(
                &mut app,
                &c,
                vec![
                    Event::PointerMoved(pos),
                    Event::PointerButton {
                        pos,
                        button: PointerButton::Primary,
                        pressed,
                        modifiers: Modifiers::NONE,
                    },
                ],
                size,
            );
        }
        assert!(app.audio.open);
        assert!(app.audio.draft.input.is_none());
        app.audio.draft.input = Some(device::Endpoint::Default);
        app.audio.draft.frames = Some(128);
        let out = frame(&mut app, &c, vec![], size);
        assert!(out.shapes.iter().all(|shape| shape.clip_rect.is_finite()));
        press(&mut app, &c, egui::Key::F5, Modifiers::NONE);
        assert!(app.view == View::Rack);
        app.audio.draft.output =
            device::Endpoint::Named("missing test endpoint".into(), usize::MAX);
        app.apply_audio();
        assert!(!app.audio.error.is_empty());
        assert!(app.audio.active == device::Settings::default());
        press(&mut app, &c, egui::Key::Escape, Modifiers::NONE);
        assert!(!app.audio.open);
        assert_eq!(app.project, original);
        assert!(app.undo.is_empty() && !app.dirty);
    }
}

#[test]
fn audio_review_is_modal_and_commits_as_one_undoable_overdub() {
    for size in [[1050., 690.], [1280., 820.]] {
        let mut app = Studio::new(Project::empty(), false);
        let c = Context::default();
        let initial = app.project.clone();
        press(&mut app, &c, egui::Key::R, Modifiers::SHIFT);
        assert!(app.recorder.open && !app.live.recording());
        assert!(app.capture_plan().is_err());
        app.recorder.review = Some(takes::Review::new(Sample {
            right: vec![],
            rate: 48000,
            pcm: vec![250; 5000],
        }));
        frame(&mut app, &c, vec![], size);
        press(&mut app, &c, egui::Key::Escape, Modifiers::NONE);
        assert!(app.recorder.review.is_some());
        assert_eq!(app.project, initial);
        app.commit_capture();
        assert_eq!(app.project.tracks.len(), initial.tracks.len() + 1);
        assert_eq!(app.track, initial.tracks.len());
        assert!(app.dirty && app.undo.len() == 1 && !app.recorder.open);
        assert_eq!(app.project.patterns[0].notes[0].track, app.track);
        let kept = app.project.clone();
        app.travel(false);
        assert_eq!(app.project, initial);
        app.travel(true);
        assert_eq!(app.project, kept);
    }
}

#[test]
fn quick_add_search_preview_replace_undo_and_transport_shortcuts() {
    use egui::Key::*;
    for size in [[1050., 690.], [1280., 820.]] {
        let c = Context::default();
        let mut a = Studio::new(Project::empty(), false);
        let original = a.project.clone();
        frame(&mut a, &c, vec![], size);
        press(&mut a, &c, F8, Modifiers::NONE);
        frame(&mut a, &c, vec![Event::Text("Hat".into())], size);
        press(&mut a, &c, ArrowDown, Modifiers::NONE);
        assert!(matches!(a.preview, Some(Audition::Bank(4))));
        press(&mut a, &c, Enter, Modifiers::NONE);
        assert!(a.picker.is_none());
        assert_eq!(a.project.tracks.last().unwrap().sound, Sound::OpenHat);
        a.travel(false);
        assert_eq!(a.project, original);
        a.goto(View::Piano);
        press(&mut a, &c, F, Modifiers::COMMAND);
        frame(&mut a, &c, vec![Event::Text("bass 808".into())], size);
        press(&mut a, &c, Enter, Modifiers::SHIFT);
        assert_eq!(a.project.tracks[a.track].sound, Sound::Bass);
        assert_eq!(a.undo.len(), 1);
        a.travel(false);
        assert_eq!(a.project, original);
        press(&mut a, &c, F8, Modifiers::NONE);
        frame(&mut a, &c, vec![Event::Text("no match".into())], size);
        press(&mut a, &c, Enter, Modifiers::NONE);
        press(&mut a, &c, L, Modifiers::NONE);
        assert!(a.picker.is_some() && a.transport.mode == Mode::Pattern(0));
        press(&mut a, &c, Escape, Modifiers::NONE);
        press(&mut a, &c, L, Modifiers::NONE);
        assert!(a.transport.mode == Mode::Song && a.view == View::Piano);
        assert_eq!(a.project, original);
    }
}

#[test]
fn mixer_fx_preview_cancel_lane_edit_and_undo_at_both_sizes() {
    for size in [[1050., 690.], [1280., 820.]] {
        let c = Context::default();
        let mut a = Studio::new(Project::empty(), false);
        a.goto(View::Mixer);
        let original = a.project.clone();
        let tap = |a: &mut Studio, pos: Pos2, button| {
            for pressed in [true, false] {
                frame(
                    a,
                    &c,
                    vec![
                        Event::PointerMoved(pos),
                        Event::PointerButton {
                            pos,
                            button,
                            pressed,
                            modifiers: Modifiers::NONE,
                        },
                    ],
                    size,
                );
            }
        };
        let x = 224. + (size[0] - 244.) / 6.;
        frame(&mut a, &c, vec![], size);
        tap(&mut a, pos2(x, 194.), PointerButton::Primary);
        a.fx.as_mut().unwrap().draft.tracks[0].insert.ratio = 5;
        frame(&mut a, &c, vec![], size);
        assert_eq!(a.project, original);
        press(&mut a, &c, egui::Key::Escape, Modifiers::NONE);
        assert!(a.fx.is_none() && a.undo.is_empty());
        frame(&mut a, &c, vec![], size);
        tap(&mut a, pos2(x, 271.), PointerButton::Secondary);
        assert!(a.fx.is_some());
        for _ in 0..3 {
            frame(&mut a, &c, vec![], size);
        }
        tap(
            &mut a,
            pos2(size[0] / 2., size[1] / 2.),
            PointerButton::Primary,
        );
        assert_eq!(a.fx.as_ref().unwrap().draft.tracks[0].level_lane.0.len(), 1);
        assert_eq!(a.project, original);
        a.close_fx(true);
        assert_eq!(a.project.tracks[0].level_lane.0.len(), 1);
        assert_eq!(a.undo.len(), 1);
        a.travel(false);
        assert_eq!(a.project, original);
        press(&mut a, &c, egui::Key::F8, Modifiers::NONE);
        frame(&mut a, &c, vec![Event::Text("compressor".into())], size);
        press(&mut a, &c, egui::Key::Enter, Modifiers::NONE);
        assert!(a.fx.is_some() && a.picker.is_none());
    }
}

#[test]
fn sound_editor_and_selected_note_slides_are_undoable() {
    for size in [[1050., 690.], [1280., 820.]] {
        let c = Context::default();
        let mut a = Studio::new(Project::empty(), false);
        a.project.patterns[0].notes = vec![Note::new(6, 0, 60, 2), Note::new(6, 0, 64, 2)];
        a.select(6);
        let original = a.project.clone();
        let tap = |a: &mut Studio, x, y| {
            let pos = pos2(x, y);
            for pressed in [true, false] {
                frame(
                    a,
                    &c,
                    vec![
                        Event::PointerMoved(pos),
                        Event::PointerButton {
                            pos,
                            button: PointerButton::Primary,
                            pressed,
                            modifiers: Modifiers::NONE,
                        },
                    ],
                    size,
                );
            }
        };
        frame(&mut a, &c, vec![], size);
        tap(
            &mut a,
            244. + (size[0] - 244.) * 0.34 + 190.,
            size[1] - 170.,
        );
        frame(&mut a, &c, vec![], size);
        a.fx.as_mut().unwrap().draft.tracks[6].envelope.enabled = true;
        a.close_fx(true);
        assert!(a.project.tracks[6].envelope.enabled);
        a.travel(false);
        assert_eq!(a.project, original);
        a.goto(View::Piano);
        a.roll.selected.insert(1);
        frame(&mut a, &c, vec![], size);
        tap(&mut a, 249., size[1] - 58.);
        assert!(a.roll.slides);
        tap(&mut a, 310., size[1] - 88.);
        assert_eq!(a.project.patterns[0].notes[0].slide, 0);
        assert_eq!(a.project.patterns[0].notes[1].slide, 12);
        a.travel(false);
        assert_eq!(a.project, original);
    }
}

#[cfg(windows)]
#[test]
fn humanize_preserves_timing_bounds_chords_and_separate_accents() {
    let source = vec![
        Note {
            velocity: 1,
            ..Note::new(0, 0, 36, 1)
        },
        Note {
            velocity: 127,
            hits: 4,
            ..Note::new(0, 0, 40, 1)
        },
        Note {
            delay_ticks: 2,
            hits: 8,
            ..Note::new(0, 2, 42, 1)
        },
        Note::new(0, 3, 42, 1),
        Note {
            delay_ticks: 6,
            ..Note::new(0, 3, 42, 1)
        },
        Note {
            tie: Some(7),
            ..Note::new(0, 15, 42, 1)
        },
        Note::new(1, 0, 36, 1),
    ];
    let mut different = false;
    for variation in 1..=128 {
        let mut settings = harmony::Humanize {
            velocity: 48,
            delay: 12,
            together: true,
            variation,
        };
        let mut notes = source.clone();
        settings.edit(&mut notes, 0, &Default::default());
        assert_eq!(notes[0].delay_ticks, notes[1].delay_ticks);
        assert_eq!(notes[2].delay_ticks, 2);
        assert_eq!((notes[3].delay_ticks, notes[4].delay_ticks), (0, 6));
        assert_eq!(notes[5..], source[5..]);
        assert!(notes.iter().zip(&source).all(|(n, old)| n.valid_timing()
            && n.hits == old.hits
            && (1..=127).contains(&n.velocity)
            && n.velocity.abs_diff(old.velocity) <= settings.velocity));
        settings.together = false;
        let mut loose = source.clone();
        settings.edit(&mut loose, 0, &Default::default());
        different |= loose[0].delay_ticks != loose[1].delay_ticks;
        assert!(notes
            .iter()
            .zip(loose)
            .all(|(n, m)| n.velocity == m.velocity && m.valid_timing()));
    }
    assert!(different);
}

#[cfg(windows)]
#[test]
fn humanize_previews_from_original_and_applies_one_undo_at_both_sizes() {
    for size in [[1050., 690.], [1280., 820.]] {
        let ui = RollScreen::new(size);
        let mut p = Project::empty();
        p.patterns[0].notes = (0..16).map(|step| Note::new(3, step, 42, 1)).collect();
        p.patterns[0].notes[0].tie = Some(2);
        p.patterns[0].notes[5].hits = 3;
        p.patterns[0].notes.push(Note::new(0, 0, 36, 1));
        p.arrangement[0][0] = Some(0);
        let mut a = Studio::new(p.clone(), false);
        a.select(3);
        a.goto(View::Piano);
        a.transport.mode = Mode::Song;
        a.seek(6);
        let tap = |a: &mut Studio, name| tap_label(a, &ui.ctx, size, name);
        a.roll.selected.extend(0..10);
        ui.key(&mut a, egui::Key::H, Modifiers::ALT);
        a.preview_pattern_notes(p.patterns[0].notes.clone(), 1);
        tap(&mut a, "New variation");
        let draft = a.playback_project().clone();
        let notes = &draft.patterns[0].notes;
        assert_ne!(draft, p);
        assert_eq!(notes[0], p.patterns[0].notes[0]);
        assert_eq!(notes[5].hits, 3);
        assert_eq!(notes[10..], p.patterns[0].notes[10..]);
        assert_eq!(a.project, p);
        assert!(a.undo.is_empty() && !a.dirty);
        tap(&mut a, "Keep velocities");
        assert!(a.playback_project().patterns[0]
            .notes
            .iter()
            .all(|n| n.velocity == 100));
        tap(&mut a, "Keep timing");
        assert_eq!(a.playback_project(), &p);
        tap(&mut a, "Apply variation");
        assert!(a.picker.is_some() && a.undo.is_empty());
        ui.key(&mut a, egui::Key::Escape, Modifiers::NONE);
        assert!(a.rhythm_preview.is_none() && !a.transport.running && a.step == 6);
        assert_eq!(a.project, p);
        ui.key(&mut a, egui::Key::T, Modifiers::COMMAND);
        tap(&mut a, "Humanize   Alt+H");
        tap(&mut a, "New variation");
        tap(&mut a, "Apply variation");
        assert_eq!(a.project, draft);
        assert_eq!(a.undo.len(), 1);
        assert_eq!(a.roll.selected.len(), 10);
        let path = std::env::temp_dir().join(format!("humanized-{}.music", std::process::id()));
        a.project.save(&path).unwrap();
        assert_eq!(Project::load(&path).unwrap(), draft);
        std::fs::remove_file(path).unwrap();
        a.travel(false);
        assert_eq!(a.project, p);
        a.travel(true);
        assert_eq!(a.project, draft);
    }
}

#[cfg(windows)]
#[test]
fn timing_roll_dialog_respects_selection_undo_and_ties_at_both_sizes() {
    for size in [[1050., 690.], [1280., 820.]] {
        let ui = RollScreen::new(size);
        let mut p = Project::empty();
        p.patterns[0].notes = vec![
            Note::new(0, 0, 36, 1),
            Note {
                delay_ticks: 2,
                ..Note::new(3, 1, 42, 1)
            },
            Note::new(3, 3, 42, 1),
            Note {
                tie: Some(5),
                ..Note::new(3, 15, 44, 1)
            },
        ];
        let mut a = Studio::new(p.clone(), false);
        a.select(3);
        a.goto(View::Piano);
        a.roll.selected.insert(1);
        let open = |a: &mut Studio| ui.key(a, egui::Key::R, Modifiers::ALT);
        let tap = |a: &mut Studio, name| tap_label(a, &ui.ctx, size, name);
        a.transport.mode = Mode::Song;
        a.seek(6);
        open(&mut a);
        // Supply a preview without requesting the physical audio device.
        a.preview_pattern_notes(p.patterns[0].notes.clone(), 1);
        tap(&mut a, "×4");
        assert_eq!(a.playback_project().patterns[0].notes[1].hits, 4);
        assert_eq!(a.project, p);
        tap(&mut a, "Cancel   Esc");
        assert!(a.rhythm_preview.is_none() && !a.transport.running);
        assert!(a.transport.mode == Mode::Song && a.step == 6);
        assert_eq!(a.project, p);
        assert!(a.undo.is_empty() && !a.dirty);
        ui.key(&mut a, egui::Key::T, Modifiers::COMMAND);
        tap(&mut a, "Timing and rolls   Alt+R");
        tap(&mut a, "×3");
        tap(&mut a, "Apply timing");
        let mut rolled = p.clone();
        rolled.patterns[0].notes[1].hits = 3;
        assert_eq!(a.project, rolled);
        assert!(a.roll.selected.contains(&1) && a.undo.len() == 1);
        open(&mut a);
        tap(&mut a, "On grid");
        tap(&mut a, "Apply timing");
        assert!(!a.project.patterns[0].notes[1].timed());
        a.travel(false);
        assert_eq!(a.project, rolled);
        a.travel(false);
        assert_eq!(a.project, p);
        a.roll.selected.clear();
        open(&mut a);
        tap(&mut a, "×8");
        tap(&mut a, "Apply timing");
        assert_eq!(a.project, p);
        assert!(a.picker.is_some() && a.undo.is_empty());
        ui.key(&mut a, egui::Key::Escape, Modifiers::NONE);
        assert!(a.picker.is_none());
    }
}

#[cfg(windows)]
#[test]
fn timing_quantize_rounds_delayed_attacks_and_preserves_rolls_and_end_bounds() {
    let mut p = Project::empty();
    p.patterns[0].notes = vec![
        Note {
            delay_ticks: 13,
            ..Note::new(0, 0, 36, 1)
        },
        Note {
            delay_ticks: 3,
            hits: 6,
            ..Note::new(0, 4, 36, 1)
        },
        Note {
            delay_ticks: 23,
            ..Note::new(0, 15, 36, 1)
        },
    ];
    let mut a = Studio::new(p.clone(), false);
    a.goto(View::Piano);
    a.roll.snap = 1;
    RollScreen::new([1050., 690.]).key(&mut a, egui::Key::Q, Modifiers::COMMAND);
    let notes = &a.project.patterns[0].notes;
    assert_eq!(notes.iter().map(|n| n.step).collect::<Vec<_>>(), [1, 4, 15]);
    assert!(notes.iter().all(|n| n.delay_ticks == 0));
    assert_eq!(notes[1].hits, 6);
    a.project.validate().unwrap();
    a.travel(false);
    assert_eq!(a.project, p);
}

#[cfg(windows)]
#[test]
fn slide_to_next_handles_selection_reopen_and_undo_at_both_sizes() {
    for size in [[1050., 690.], [1280., 820.]] {
        let ui = RollScreen::new(size);
        let mut p = Project::starter_808([true; KIT_808.len()]).unwrap();
        p.patterns[0].notes = vec![
            Note::new(6, 8, 33, 2),
            Note::new(0, 2, 35, 1),
            Note::new(6, 0, 36, 1),
            Note::new(6, 4, 43, 6),
        ];
        let mut a = Studio::new(p.clone(), false);
        a.select(6);
        a.goto(View::Piano);
        a.roll.selected.insert(2);
        let glide = |a: &mut Studio| ui.key(a, egui::Key::L, Modifiers::COMMAND | Modifiers::SHIFT);
        glide(&mut a);
        assert!(a.roll.slides && a.dirty);
        assert_eq!(a.roll.selected.iter().copied().collect::<Vec<_>>(), [2]);
        let mut expected = p.clone();
        expected.patterns[0].notes[2].len = 4;
        expected.patterns[0].notes[2].slide = 7;
        assert_eq!(a.project, expected);
        let out = frame(&mut a, &ui.ctx, vec![], size);
        let from = ui.point(0., (a.top - 36) as f32 + 0.5);
        let to = ui.point(0.25, (a.top - 43) as f32 + 0.5);
        assert!(out.shapes.iter().any(|s| matches!(&s.shape,
            egui::Shape::LineSegment {points: [start, end], ..}
            if start.distance(from) < 0.1 && end.distance(to) < 0.1
                && s.clip_rect.contains(to)
        )));
        glide(&mut a);
        assert_eq!(a.undo.len(), 1);
        a.travel(false);
        assert_eq!(a.project, p);
        a.roll.selected.clear();
        ui.key(&mut a, egui::Key::T, Modifiers::COMMAND);
        tap_label(&mut a, &ui.ctx, size, "Slide to next   Ctrl+Shift+L");
        expected.patterns[0].notes[3].len = 4;
        expected.patterns[0].notes[3].slide = -10;
        assert_eq!(a.project, expected);
        assert!(!a.note_tools && a.undo.len() == 1 && a.redo.is_empty());
        let path = std::env::temp_dir().join(format!("slide-next-{}.music", std::process::id()));
        a.project.save(&path).unwrap();
        assert_eq!(Project::load(&path).unwrap(), expected);
        std::fs::remove_file(path).unwrap();
        a.travel(false);
        assert_eq!(a.project, p);
        a.travel(true);
        assert_eq!(a.project, expected);
    }
}

#[cfg(windows)]
#[test]
fn slide_to_next_rejects_ambiguous_or_unplayable_targets_atomically() {
    let ui = RollScreen::new([1050., 690.]);
    let mut a = Studio::new(Project::empty(), false);
    a.goto(View::Piano);
    let glide = |a: &mut Studio| ui.key(a, egui::Key::L, Modifiers::COMMAND | Modifiers::SHIFT);
    let part = &mut a.project.patterns[0];
    part.bars = MAX_BARS;
    part.notes = vec![
        Note::new(0, 0, 35, 1),
        Note::new(0, 4, 37, 1),
        Note::new(5, 0, 36, 1),
        Note::new(5, 64, 60, 1),
        Note::new(5, 127, 35, 1),
    ];
    glide(&mut a);
    assert!(a.status.contains("pitched"));
    a.select(5);
    let rejected = |a: &mut Studio, word: &str| {
        let before = a.project.clone();
        glide(a);
        assert!(a.status.contains(word), "{}", a.status);
        assert_eq!(a.project, before);
        assert!(!a.dirty && a.undo.is_empty());
    };
    rejected(&mut a, "24 semitones");
    a.project.patterns[0].notes[4].key = 36;
    a.project.patterns[0].notes[4].tie = Some(3);
    rejected(&mut a, "ties");
    a.project.patterns[0].notes[4].tie = None;
    a.project.patterns[0].notes.push(Note::new(5, 127, 48, 1));
    rejected(&mut a, "chords");
    a.project.patterns[0].notes.pop();
    a.roll.selected.insert(4);
    rejected(&mut a, "later note");
    a.roll.selected.clear();
    glide(&mut a);
    let notes = &a.project.patterns[0].notes;
    assert_eq!((notes[2].len, notes[2].slide), (64, 24));
    assert_eq!((notes[3].len, notes[3].slide), (63, -24));
    assert_eq!(notes[4].slide, 0);
    a.project.validate().unwrap();
}

#[test]
fn plugin_browser_blocks_edits_and_preserves_selection() {
    for size in [[1050., 690.], [1280., 820.]] {
        let c = Context::default();
        let mut a = Studio::new(Project::empty(), false);
        a.select(4);
        press(&mut a, &c, egui::Key::F11, Modifiers::NONE);
        assert!(a.plugins.open);
        frame(&mut a, &c, vec![], size);
        press(&mut a, &c, egui::Key::F5, Modifiers::NONE);
        assert!(a.view == View::Rack);
        press(&mut a, &c, egui::Key::Escape, Modifiers::NONE);
        assert!(!a.plugins.open && a.track == 4 && !a.dirty);
    }
}

#[test]
fn flp_review_cancel_and_accept_preserve_source_and_request_save_as() {
    for size in [[1050., 690.], [1280., 820.]] {
        let mut a = Studio::new(Project::demo(), false);
        let c = Context::default();
        let original = a.project.clone();
        let report = || music_project::flp::Import {
            project: Project::empty(),
            notes: 1,
            clips: 0,
            omitted_notes: 0,
            omitted_clips: 0,
            extra_arrangements: 0,
            unsupported: ["Unknown effect".to_string()].into_iter().collect(),
        };
        a.flp = Some(report());
        frame(&mut a, &c, vec![], size);
        press(&mut a, &c, egui::Key::Escape, Modifiers::NONE);
        assert!(a.flp.is_none() && !a.dirty);
        assert_eq!(a.project, original);
        a.flp = Some(report());
        a.accept_flp();
        assert!(a.dirty && a.path.is_none() && a.flp.is_none());
        assert_eq!(a.project, Project::empty());
    }
}

#[test]
fn reopened_master_is_disconnected_even_during_recovery_and_undo() {
    for size in [[1050., 690.], [1280., 820.]] {
        let c = Context::default();
        let mut a = Studio::new(Project::empty(), false);
        let mut p = Project::empty();
        p.master_fx = Some(MasterEffect {
            id: "VST3/test".into(),
            parameters: Arc::default(),
            name: "Local effect".into(),
            state: vec![0, 1].into(),
            wet: 80,
            bypass: false,
        });
        a.reset(p.clone(), None);
        a.plugins.open = true;
        for _ in 0..2 {
            frame(&mut a, &c, vec![], size);
        }
        assert!(!a.master.busy() && a.master.exporter(&a.project).is_none());
        assert_eq!(a.project, p);
        a.before();
        a.project.master_fx = None;
        a.travel(false);
        frame(&mut a, &c, vec![], size);
        assert!(a.master.exporter(&a.project).is_none());
        assert_eq!(a.project, p);
    }
}

#[test]
fn shortcuts_keep_the_modifiers_present_at_key_down() {
    use egui::Key;
    let chord = |key| {
        [true, false]
            .into_iter()
            .map(|pressed| Event::Key {
                key,
                pressed,
                physical_key: None,
                repeat: false,
                modifiers: if pressed {
                    Modifiers::COMMAND
                } else {
                    Modifiers::NONE
                },
            })
            .collect()
    };
    for size in [[1050., 690.], [1280., 820.]] {
        let ctx = Context::default();
        let mut a = Studio::new(Project::demo(), false);
        a.dirty = true;
        frame(&mut a, &ctx, chord(Key::O), size);
        assert!(matches!(a.confirm, Some(Action::Load)));
        a.confirm = None;
        a.goto(View::Piano);
        frame(&mut a, &ctx, chord(Key::A), size);
        assert!(!a.roll.selected.is_empty());
        let original = a.project.clone();
        a.before();
        a.project.tempo += 1;
        frame(&mut a, &ctx, chord(Key::Z), size);
        assert_eq!(a.project, original);
        assert!(a.preview.is_none());
    }
}

#[test]
fn save_dialog_never_redirects_to_an_unconfirmed_sibling() {
    let mut status = String::new();
    for ext in ["music", "wav", "mid", "sound"] {
        let path = PathBuf::from(format!("My file.2.{}", ext.to_uppercase()));
        assert_eq!(
            confirmed_destination(path.clone(), ext, &mut status),
            Some(path)
        );
        for other in ["My file.txt", "My file", "My file.flp", "My file.music.bak"] {
            status.clear();
            assert!(confirmed_destination(other.into(), ext, &mut status).is_none());
            assert!(status.contains(ext));
        }
    }
    assert!(confirmed_destination("test.MIDI".into(), "mid", &mut status).is_some());
}

#[test]
fn guide_fits_at_both_sizes_and_does_not_play_or_edit_while_searching() {
    for size in [[1050., 690.], [1280., 820.]] {
        let c = Context::default();
        let mut a = Studio::new(Project::empty(), false);
        let before = a.project.clone();
        let press = |key| {
            [true, false]
                .into_iter()
                .map(|pressed| Event::Key {
                    key,
                    physical_key: None,
                    pressed,
                    repeat: false,
                    modifiers: Modifiers::NONE,
                })
                .collect()
        };
        frame(&mut a, &c, press(egui::Key::F1), size);
        assert!(a.help);
        for topic in 0..8 {
            a.guide.topic = topic;
            frame(&mut a, &c, vec![], size);
            let rect = c
                .memory(|m| m.area_rect(egui::Id::new("Music Project     /     User guide")))
                .unwrap();
            assert!(
                rect.left() >= 0.
                    && rect.top() >= 0.
                    && rect.right() <= size[0]
                    && rect.bottom() <= size[1],
                "{rect:?}"
            );
        }
        a.guide.search = "Shift+R".into();
        frame(&mut a, &c, press(egui::Key::Space), size);
        assert!(!a.transport.running && a.device.is_none() && a.help);
        frame(&mut a, &c, press(egui::Key::Escape), size);
        assert!(!a.help && a.undo.is_empty());
        assert_eq!(before, a.project);
    }
}

#[test]
fn kit_808_switch_adds_drums_and_basses_at_both_sizes() {
    for size in [[1050., 690.], [1280., 820.]] {
        let ctx = Context::default();
        let mut a = Studio::new(Project::empty(), false);
        let before = a.project.clone();
        tap_label(&mut a, &ctx, size, "808 Kit");
        assert!(a.kit_808 && a.undo.is_empty());
        let row = ((size[1] - 330.) / 12.).clamp(28., 45.);
        for (i, sound) in [
            (0, Sound::Kick808),
            (5, Sound::Cowbell808),
            (6, Sound::Sub808),
            (7, Sound::Punch808),
            (8, Sound::Dirt808),
        ] {
            let pos = pos2(
                175.,
                159. + (i as f32 + 0.5) * row + if i >= 6 { 37. } else { 0. },
            );
            for pressed in [true, false] {
                frame(
                    &mut a,
                    &ctx,
                    vec![
                        Event::PointerMoved(pos),
                        Event::PointerButton {
                            pos,
                            button: PointerButton::Primary,
                            pressed,
                            modifiers: Modifiers::NONE,
                        },
                    ],
                    size,
                );
            }
            assert_eq!(a.project.tracks.last().unwrap().sound, sound);
            a.travel(false);
            assert_eq!(a.project, before);
        }
        tap_label(&mut a, &ctx, size, "808 Kit");
        assert!(!a.kit_808);
    }
}

#[cfg(windows)]
#[test]
fn kit_808_picker_previews_adds_and_undoes_one_selection_at_both_sizes() {
    for size in [[1050., 690.], [1280., 820.]] {
        let ui = RollScreen::new(size);
        let mut a = Studio::new(Project::demo(), false);
        let before = a.project.clone();
        let tap = |a: &mut Studio, name| tap_label(a, &ui.ctx, size, name);
        tap(&mut a, "Load…");
        tap(&mut a, "Preview");
        assert!(matches!(a.preview, Some(Audition::Bank(18))));
        tap(&mut a, "Add to rack");
        assert!(a.picker.is_some() && a.undo.is_empty() && !a.dirty);
        tap(&mut a, "None");
        tap(&mut a, "New 808 project");
        assert!(a.picker.is_some());
        tap(&mut a, "Drums only");
        tap(&mut a, "808 Dirt");
        tap(&mut a, "Add to rack");
        assert!(a.picker.is_none() && a.kit_808 && a.dirty);
        assert_eq!(a.undo.len(), 1);
        assert_eq!(a.project.tracks.len(), 15);
        assert_eq!(a.track, 8);
        assert_eq!(a.project.tracks[8].sound, Sound::Kick808);
        assert_eq!(a.project.tracks[14].sound, Sound::Dirt808);
        assert_eq!(a.project.patterns, before.patterns);
        let after = a.project.clone();
        ui.key(&mut a, egui::Key::Z, Modifiers::COMMAND);
        assert_eq!(a.project, before);
        assert!(a.track < a.project.tracks.len());
        ui.key(&mut a, egui::Key::Y, Modifiers::COMMAND);
        assert_eq!(a.project, after);
        ui.key(&mut a, egui::Key::F8, Modifiers::NONE);
        tap(&mut a, "Load 808 Kit");
        tap(&mut a, "Basses only");
        ui.key(&mut a, egui::Key::Escape, Modifiers::NONE);
        assert!(a.picker.is_none());
        assert_eq!(a.project, after);
        assert_eq!(a.undo.len(), 1);
    }
}

#[cfg(windows)]
#[test]
fn kit_808_new_guards_unsaved_work_and_resets_the_rack_at_both_sizes() {
    for size in [[1050., 690.], [1280., 820.]] {
        let ui = RollScreen::new(size);
        let mut a = Studio::new(Project::demo(), false);
        a.goto(View::Playlist);
        a.before();
        a.project.tempo += 1;
        a.path = Some("original.music".into());
        let before = a.project.clone();
        let tap = |a: &mut Studio, name| tap_label(a, &ui.ctx, size, name);
        let new_kit =
            |a: &mut Studio| ui.key(a, egui::Key::N, Modifiers::COMMAND | Modifiers::SHIFT);
        new_kit(&mut a);
        assert!(matches!(a.confirm, Some(Action::New808(_))));
        tap(&mut a, "Cancel");
        assert!(a.confirm.is_none() && a.dirty && a.undo.len() == 1);
        assert_eq!(a.project, before);
        assert_eq!(a.path, Some("original.music".into()));
        tap(&mut a, "Load…");
        tap(&mut a, "Basses only");
        tap(&mut a, "New 808 project");
        assert!(a.confirm.is_some() && a.picker.is_none());
        assert_eq!(a.project, before);
        tap(&mut a, "Discard changes");
        assert_eq!(a.project.tracks.len(), 3);
        assert!(a.project.tracks.iter().all(|t| t.sound.melodic()));
        assert!(a.view == View::Rack && a.transport.mode == Mode::Pattern(0));
        assert!(a.undo.is_empty() && !a.dirty && a.path.is_none());
        assert!(a.kit_808 && a.track == 0 && a.scroll == 0);
        new_kit(&mut a);
        assert_eq!(a.project.tracks.len(), 9);
        assert!(a.project.patterns[0].notes.is_empty());
        ui.key(&mut a, egui::Key::N, Modifiers::COMMAND);
        assert_eq!(a.project, Project::empty());
        assert!(!a.kit_808);
    }
}

#[test]
fn browser_audition_all_sounds_share_one_mixer_channel() {
    let previews = device::preview_projects();
    assert_eq!(previews.len(), BANK.len());
    assert!(previews.len() > MAX_TRACKS);
    let mut e = engine::Engine::new(engine::RATE, &previews[0]);
    for (p, sound) in previews.iter().zip(BANK) {
        assert_eq!(p.tracks.len(), 1);
        assert_eq!(p.tracks[0].sound, sound);
        p.validate().unwrap();
        e.reset(p, 0);
        e.trigger(p, Note::new(0, 0, sound.root(), 4));
        assert!(
            (0..4000).any(|_| e.frame(p, Mode::Pattern(0), false)[0].abs() > 0.005),
            "{sound:?}"
        );
    }
}

#[test]
fn instrument_pages_and_picker_reach_the_entire_bank() {
    for size in [[1050., 690.], [1280., 820.]] {
        let ctx = Context::default();
        let mut a = Studio::new(Project::empty(), false);
        let original = a.project.clone();
        frame(&mut a, &ctx, vec![], size);
        let tap = |a: &mut Studio, pos: Pos2| {
            for pressed in [true, false] {
                frame(
                    a,
                    &ctx,
                    vec![
                        Event::PointerMoved(pos),
                        Event::PointerButton {
                            pos,
                            button: PointerButton::Primary,
                            pressed,
                            modifiers: Modifiers::NONE,
                        },
                    ],
                    size,
                );
            }
        };
        let row = ((size[1] - 330.) / 12.).clamp(28., 45.);
        tap(&mut a, pos2(178., 180. + row * 6.));
        assert_eq!(a.instrument_scroll, 4);
        tap(&mut a, pos2(175., 196. + row * 11.5));
        assert_eq!(a.project.tracks.last().unwrap().sound, Sound::Strings);
        a.travel(false);
        assert_eq!(a.project, original);
        tap(&mut a, pos2(145., 180. + row * 6.));
        assert_eq!(a.instrument_scroll, 0);
        for kit in [false, true] {
            if kit {
                tap_label(&mut a, &ctx, size, "808 Kit");
            }
            for _ in 0..5 {
                tap(&mut a, pos2(178., 180. + row * 6.));
            }
            assert_eq!(a.instrument_scroll, 17);
            tap(&mut a, pos2(175., 196. + row * 11.5));
            assert_eq!(a.project.tracks.last().unwrap().sound, Sound::ReeseBass);
            a.travel(false);
            assert_eq!(a.project, original);
        }
        for sound in &BANK[12..] {
            press(&mut a, &ctx, egui::Key::F8, Modifiers::NONE);
            frame(&mut a, &ctx, vec![Event::Text(sound.name().into())], size);
            press(&mut a, &ctx, egui::Key::Enter, Modifiers::NONE);
            assert_eq!(a.project.tracks[a.track].sound, *sound);
            a.travel(false);
        }
    }
}

#[test]
fn sampler_trim_apply_cancel_undo() {
    for size in [[1050., 690.], [1280., 820.]] {
        let c = Context::default();
        let mut p = Project::empty();
        let mut t = Track::new(Sound::Sample);
        t.sample = Some(
            Sample {
                pcm: vec![500; 1000],
                right: vec![],
                rate: 44100,
            }
            .into(),
        );
        t.sampler.slices = 16;
        p.set_sound(0, t);
        let mut a = Studio::new(p.clone(), false);
        let tap = |a: &mut Studio, pos: Pos2| {
            for pressed in [true, false] {
                frame(
                    a,
                    &c,
                    vec![
                        Event::PointerMoved(pos),
                        Event::PointerButton {
                            pos,
                            button: PointerButton::Primary,
                            pressed,
                            modifiers: Modifiers::NONE,
                        },
                    ],
                    size,
                );
            }
        };
        for apply in [false, true] {
            frame(&mut a, &c, vec![], size);
            tap(
                &mut a,
                pos2(244. + (size[0] - 244.) * 0.34 + 190., size[1] - 170.),
            );
            for _ in 0..4 {
                frame(&mut a, &c, vec![], size);
            }
            let rect = c
                .memory(|m| m.area_rect(egui::Id::new("Mixer insert")))
                .unwrap();
            assert!(
                rect.top() >= 0.
                    && rect.bottom() <= size[1]
                    && rect.left() >= 0.
                    && rect.right() <= size[0]
            );
            tap(&mut a, rect.min + egui::vec2(15., 142.));
            assert!(a.fx.as_ref().unwrap().draft.tracks[0].sampler.start > 0);
            assert_eq!(a.project, p);
            a.close_fx(apply);
            assert_eq!(a.undo.len(), usize::from(apply));
            if apply {
                a.travel(false);
            }
            assert_eq!(a.project, p);
        }
    }
}

fn tap_label(a: &mut Studio, c: &Context, size: [f32; 2], label: &str) {
    tap_label_output(a, c, size, label);
}

fn tap_label_output(a: &mut Studio, c: &Context, size: [f32; 2], label: &str) -> egui::FullOutput {
    for _ in 0..3 {
        frame(a, c, vec![], size);
    }
    let mut out = frame(a, c, vec![], size);
    let pos = out
        .shapes
        .iter()
        .rev()
        .find_map(|s| match &s.shape {
            egui::Shape::Text(t) if t.galley.text() == label => {
                Some(t.visual_bounding_rect().center())
            }
            _ => None,
        })
        .unwrap_or_else(|| panic!("Missing label {label}"));
    assert!(Rect::from_min_size(Pos2::ZERO, size.into()).contains(pos));
    for pressed in [true, false] {
        out = frame(
            a,
            c,
            vec![
                Event::PointerMoved(pos),
                Event::PointerButton {
                    pos,
                    button: PointerButton::Primary,
                    pressed,
                    modifiers: Modifiers::NONE,
                },
            ],
            size,
        );
    }
    out
}

#[cfg(windows)]
#[test]
#[ignore = "Silent 808 editing on the default and alternate Windows outputs, about 25 seconds"]
fn windows_output_smoke_sustained_808_edits_across_routes() {
    use device::Endpoint;
    use std::time::{Duration, Instant};
    let mut p = Project::starter_808([true; KIT_808.len()]).unwrap();
    p.master = 0;
    p.tracks.extend(
        [
            Sound::FingerBass,
            Sound::TinePiano,
            Sound::MutedGuitar,
            Sound::PulseLead,
        ]
        .map(Track::new),
    );
    for (i, track) in p.tracks.iter_mut().enumerate() {
        track.insert.eq = [-1, 2, 1];
        track.insert.sends = [15, 20];
        let interval = if track.sound.melodic() { 4 } else { 2 };
        for step in (i as u8 % interval..STEPS).step_by(interval as usize) {
            let mut n = Note::new(i, step, track.root(), interval.min(STEPS - step));
            if track.sound.melodic() {
                n.slide = if step < 8 { 12 } else { -12 };
            } else if track.sound == Sound::Hat808 {
                n.hits = 3;
            }
            p.patterns[0].notes.push(n);
        }
    }
    p.tracks[0].chain.push(EffectSlot::new(Processor::SoftClip));
    p.arrangement[LANES - 1][..4].fill(Some(0));
    p.validate().unwrap();
    let mut a = Studio::new(p, true);
    let default = &a.device.as_ref().expect("Windows output required").output;
    let choices = device::enumerate(false).unwrap();
    let second = choices
        .into_iter()
        .find(|e| matches!(e, Endpoint::Named(name,_) if name != default));
    let distinct = second.is_some();
    let mut previous = None;
    for (route, output) in [
        Endpoint::Default,
        second.unwrap_or(Endpoint::Default),
        Endpoint::Default,
    ]
    .into_iter()
    .enumerate()
    {
        if route > 0 {
            a.audio.draft.output = output;
            a.apply_audio();
            assert!(a.audio.error.is_empty(), "{}", a.audio.error);
            assert!(!a.transport.running);
        }
        let d = a.device.as_ref().unwrap();
        assert_ne!(previous, Some(d.instance));
        previous = Some(d.instance);
        assert!(d.io.stream.is_none());
        d.io.stats.reset();
        a.transport.mode = Mode::Song;
        a.seek(0);
        a.transport.running = true;
        let ctx = Context::default();
        let size = if route == 1 {
            [1050., 690.]
        } else {
            [1280., 820.]
        };
        let start = Instant::now();
        let mut edits = 0usize;
        let mut farthest = 0;
        let mut heard = [false; MAX_TRACKS];
        while start.elapsed() < Duration::from_secs(8) {
            // Exercise the same project handoff as a held editor gesture.
            let notes = &mut a.project.patterns[0].notes;
            let index = edits % notes.len();
            notes[index].velocity = 70 + (edits % 58) as u8;
            notes[index].delay_ticks = (edits % 6) as u8;
            a.project.tracks[0].chain[0].mix = (edits % 101) as u8;
            a.project.tracks[3].pan = (edits % 101) as i8 - 50;
            a.revision = true;
            frame(&mut a, &ctx, vec![], size);
            assert!(a.device.is_some() && a.transport.running, "{}", a.status);
            assert_eq!(a.levels[MAX_TRACKS], 0.);
            for (hit, &level) in heard.iter_mut().zip(&a.levels) {
                *hit |= level > 0.;
            }
            farthest = farthest.max(a.step);
            edits += 1;
            std::thread::sleep(Duration::from_millis(32));
        }
        a.project.validate().unwrap();
        assert!(farthest >= 16 && edits >= 32);
        assert!(
            heard[..a.project.tracks.len()].iter().all(|&yes| yes),
            "{heard:?}"
        );
        let d = a.device.as_ref().unwrap();
        let stats = &d.io.stats;
        let (interval, work) = stats.longest_interval();
        assert!(interval > 0 && stats.callbacks.load(Relaxed) > 20);
        println!("808 route {route}, distinct alternate {distinct}, {edits} updates, {} Hz, {} frames, {} callbacks, {} late, {} estimated gaps, longest {interval} us, prior work {work} us, peak work {} us",
            d.rate,stats.frames.load(Relaxed),stats.callbacks.load(Relaxed),
            stats.over_budget.load(Relaxed),stats.underruns.load(Relaxed),stats.peak_work_us.load(Relaxed));
    }
}

#[cfg(windows)]
#[test]
#[ignore = "Starts the default Windows output silently and checks F10 at both sizes"]
fn windows_output_smoke_copies_active_stats_without_project_details() {
    let mut original = Project::empty();
    original.title = "Private project title".into();
    let mut a = Studio::new(original.clone(), true);
    for size in [[1050., 690.], [1280., 820.]] {
        let device = a.device.as_ref().expect("Windows audio output is required");
        for _ in 0..100 {
            if device.io.stats.callbacks.load(Relaxed) >= 2 {
                break;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        assert!(device.io.stats.callbacks.load(Relaxed) >= 2);
        let c = Context::default();
        a.audio.show();
        a.audio.draft.frames = Some(64);
        let result = tap_label_output(&mut a, &c, size, "Copy stats");
        let text = result
            .platform_output
            .commands
            .into_iter()
            .find_map(|command| match command {
                egui::OutputCommand::CopyText(text) => Some(text),
                _ => None,
            })
            .expect("F10 should issue a clipboard command");
        assert!(text.contains("Auto →") && text.contains("Over budget"));
        assert!(text.contains("Longest interval") && text.contains("Prior work"));
        assert!(!text.contains(&original.title));
        assert!(!text.contains(&a.device.as_ref().unwrap().output));
        tap_label(&mut a, &c, size, "Reset counts");
        tap_label(&mut a, &c, size, "Close");
        assert!(!a.audio.open && !a.dirty && a.undo.is_empty());
        assert_eq!(a.project, original);
    }
}

#[test]
fn zone_map_drop_and_edit_at_both_sizes() {
    let path = std::env::temp_dir().join(format!("music-zone-drop-{}.wav", std::process::id()));
    let mut writer = hound::WavWriter::create(
        &path,
        hound::WavSpec {
            channels: 1,
            sample_rate: 44100,
            bits_per_sample: 16,
            sample_format: hound::SampleFormat::Int,
        },
    )
    .unwrap();
    for _ in 0..1000 {
        writer.write_sample(15000_i16).unwrap();
    }
    writer.finalize().unwrap();
    for size in [[1050., 690.], [1280., 820.]] {
        let mut p = Project::empty();
        p.set_sound(0, load_wav(&path).unwrap());
        let mut a = Studio::new(p.clone(), false);
        let c = Context::default();
        let tap = |a: &mut Studio, label| tap_label(a, &c, size, label);
        let send = |a: &mut Studio, paths: Vec<PathBuf>| {
            let input = RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, size.into())),
                dropped_files: paths
                    .into_iter()
                    .map(|path| egui::DroppedFile {
                        path: Some(path),
                        ..Default::default()
                    })
                    .collect(),
                ..Default::default()
            };
            let _ = c.run(input, |ctx| a.tick(ctx));
        };
        tap(&mut a, "Sound");
        tap(&mut a, "Zones");
        send(&mut a, vec![path.clone(), path.with_extension("missing")]);
        assert_eq!(a.fx.as_ref().unwrap().draft, p);
        send(&mut a, vec![path.clone(), path.clone()]);
        assert_eq!(a.fx.as_ref().unwrap().draft.tracks[0].zones.len(), 2);
        tap(&mut a, "Soft");
        tap(&mut a, "All keys");
        tap(&mut a, "Move up");
        tap(&mut a, "Edit playback");
        tap(&mut a, "Loop");
        tap(&mut a, "Reverse");
        tap(&mut a, "Back to map");
        tap(&mut a, "Preview map");
        assert!(matches!(a.preview, Some(Audition::Mapped(0, 62, 63))));
        let rect = c
            .memory(|m| m.area_rect(egui::Id::new("Mixer insert")))
            .unwrap();
        assert!(
            rect.top() >= 0.
                && rect.bottom() <= size[1]
                && rect.left() >= 0.
                && rect.right() <= size[0]
        );
        assert_eq!(a.project, p);
        tap(&mut a, "Apply changes");
        assert!(a.fx.is_none());
        let z = &a.project.tracks[0].zones[0];
        assert_eq!((z.low, z.high, z.soft, z.hard), (12, 107, 1, 63));
        assert_eq!(z.sampler.mode, Playback::Loop);
        assert!(z.sampler.reverse);
        a.project.validate().unwrap();
        assert_eq!(a.undo.len(), 1);
        let edited = a.project.clone();
        tap(&mut a, "Sound");
        tap(&mut a, "Zones");
        tap(&mut a, "Remove zone");
        tap(&mut a, "Cancel   Esc");
        assert_eq!(a.project, edited);
        a.travel(false);
        assert_eq!(a.project, p);
        a.travel(true);
        assert_eq!(a.project, edited);
    }
    std::fs::remove_file(path).unwrap();
}

#[cfg(windows)]
#[test]
fn rack_graph_draws_reverses_resets_and_reopens_at_both_sizes() {
    for size in [[1050., 690.], [1280., 820.]] {
        let c = Context::default();
        let mut p = Project::empty();
        p.patterns[0].bars = 2;
        p.patterns[0].notes.push(Note::new(0, 0, 36, 1));
        p.tracks[0] = Track::new(Sound::Keys);
        p.arrangement[0][0] = Some(0);
        let mut a = Studio::new(p.clone(), false);
        a.rack_bar = 1;
        tap_label(&mut a, &c, size, "Graph");
        let left = PointerButton::Primary;
        let right = PointerButton::Secondary;
        let plain = Modifiers::NONE;
        let add = Modifiers::SHIFT;
        let point = |step: usize, value: f32| {
            pos2(
                444. + (step as f32 + 0.5) * (size[0] - 464.) / 16.,
                size[1] - 194. + 27. + 106. * (1. - value),
            )
        };
        let stroke = |a: &mut Studio, from, to, button, modifiers| {
            for (pos, pressed) in [(from, true), (to, false)] {
                let _ = c.run(
                    RawInput {
                        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, size.into())),
                        modifiers,
                        events: vec![
                            Event::PointerMoved(pos),
                            Event::PointerButton {
                                pos,
                                button,
                                pressed,
                                modifiers,
                            },
                        ],
                        ..Default::default()
                    },
                    |ctx| a.tick(ctx),
                );
            }
        };
        stroke(&mut a, point(7, 0.999), point(4, 0.001), left, plain);
        assert!(a.undo.is_empty() && !a.dirty);
        stroke(&mut a, point(7, 0.999), point(4, 0.001), left, add);
        assert_eq!(a.undo.len(), 1);
        let mut added = a.project.patterns[0].notes[1..].to_vec();
        added.sort_by_key(|n| n.step);
        assert_eq!(
            added
                .iter()
                .map(|n| (n.step, n.velocity))
                .collect::<Vec<_>>(),
            [(20, 1), (21, 43), (22, 85), (23, 127)]
        );
        let painted = a.project.clone();
        stroke(&mut a, point(4, 0.5), point(7, 0.3), right, plain);
        assert!(a.project.patterns[0]
            .notes
            .iter()
            .all(|n| n.velocity == 100));
        assert_eq!(a.undo.len(), 2);
        a.travel(false);
        assert_eq!(a.project, painted);
        a.rack_bar = 1;
        tap_label(&mut a, &c, size, "Pitch");
        stroke(&mut a, point(4, 0.75), point(7, 0.75), left, plain);
        let root = a.project.tracks[0].root();
        assert!(a.project.patterns[0].notes[1..]
            .iter()
            .all(|n| n.key == root + 6));
        tap_label(&mut a, &c, size, "Length");
        stroke(&mut a, point(15, 0.999), point(14, 0.999), left, add);
        assert_eq!(
            a.project.patterns[0]
                .notes
                .iter()
                .find(|n| n.step == 30)
                .unwrap()
                .len,
            2
        );
        assert_eq!(
            a.project.patterns[0]
                .notes
                .iter()
                .find(|n| n.step == 31)
                .unwrap()
                .len,
            1
        );
        tap_label(&mut a, &c, size, "Slide");
        stroke(&mut a, point(7, 0.25), point(4, 0.75), left, plain);
        assert_eq!(a.project.patterns[0].notes[1].slide, -12);
        assert_eq!(a.project.patterns[0].notes[4].slide, 12);
        assert_eq!(a.project.patterns[0].notes[0], p.patterns[0].notes[0]);
        assert_eq!(a.undo.len(), 4);
        let file = std::env::temp_dir().join(format!("music-graph-{}.music", std::process::id()));
        a.project.save(&file).unwrap();
        let loaded = Project::load(&file).unwrap();
        std::fs::remove_file(file).unwrap();
        assert_eq!(loaded, a.project);
        a.project.validate().unwrap();
        let before = a.project.clone();
        tap_label(&mut a, &c, size, "→");
        assert_eq!(a.project, before);
        assert_eq!(a.undo.len(), 4);
        for _ in 0..4 {
            a.travel(false);
        }
        assert_eq!(a.project, p);
    }
}

#[cfg(windows)]
#[test]
fn rhythm_fill_preview_follows_the_draft_and_restores_transport() {
    let ui = RollScreen::new([1050., 690.]);
    let mut p = Project::starter_808([true; KIT_808.len()]).unwrap();
    p.patterns[0].bars = 2;
    p.arrangement[0][0] = Some(0);
    let mut a = Studio::new(p.clone(), false);
    a.transport.mode = Mode::Song;
    a.transport.running = true;
    a.seek(6);
    a.rack_bar = 1;
    let tap = |a: &mut Studio, name| tap_label(a, &ui.ctx, ui.size, name);
    let open = |a: &mut Studio| {
        ui.key(a, egui::Key::D, Modifiers::COMMAND);
        // Supply the initial preview without opening a physical audio output.
        a.preview_rhythm(vec![Note::new(0, 16, 35, 1)]);
        assert!(a.transport.running && a.transport.mode == Mode::Pattern(0));
        assert_eq!(a.step, 16);
    };
    open(&mut a);
    let generation = a.transport.generation;
    tap(&mut a, "Offbeat");
    assert_eq!(a.transport.generation, generation);
    assert_eq!(a.project, p);
    assert!(!a.dirty && a.undo.is_empty());
    let draft = a.playback_project().clone();
    assert_eq!(
        draft.patterns[0]
            .notes
            .iter()
            .map(|n| n.step)
            .collect::<Vec<_>>(),
        [18, 22, 26, 30]
    );
    ui.key(&mut a, egui::Key::Escape, Modifiers::NONE);
    assert_eq!(a.playback_project(), &p);
    assert!(a.transport.running && a.transport.mode == Mode::Song);
    assert_eq!(a.step, 6);
    open(&mut a);
    ui.key(&mut a, egui::Key::H, Modifiers::COMMAND);
    assert!(!a.transport.running && a.rhythm_preview.is_none());
    tap(&mut a, "Cancel   Esc");
    assert!(!a.transport.running && a.project == p);
    open(&mut a);
    tap(&mut a, "Offbeat");
    tap(&mut a, "Apply rhythm");
    assert!(a.rhythm_preview.is_none() && !a.transport.running);
    assert!(a.transport.mode == Mode::Song && a.step == 6);
    assert_eq!(a.project, draft);
    assert_eq!(a.undo.len(), 1);
    let path = std::env::temp_dir().join(format!("rhythm-preview-{}.wav", std::process::id()));
    let mode = Mode::Pattern(0);
    engine::export(&a.project, mode, &path).unwrap();
    let mut engine = engine::Engine::new(engine::RATE, &draft);
    let mut wav = hound::WavReader::open(&path).unwrap();
    let mut samples = wav.samples::<i16>();
    let mut audible = false;
    for _ in 0..engine::boundary(32, engine::RATE, &draft) {
        for sample in engine.frame(&draft, mode, true) {
            let recorded = samples.next().unwrap().unwrap();
            audible |= recorded != 0;
            assert_eq!(recorded, (sample * 32760.).round() as i16);
        }
    }
    assert!(samples.next().is_none() && audible);
    drop(wav);
    std::fs::remove_file(path).unwrap();
}

#[cfg(windows)]
#[test]
fn rhythm_fill_is_scoped_undoable_and_portable_at_both_sizes() {
    for size in [[1050., 690.], [1280., 820.]] {
        let ui = RollScreen::new(size);
        let mut p = Project::starter_808([true; KIT_808.len()]).unwrap();
        p.patterns[0].bars = 2;
        p.patterns[0].notes = vec![
            Note::new(3, 0, 42, 1),
            Note::new(3, 16, 43, 4),
            Note::new(3, 16, 45, 1),
            Note::new(1, 21, 40, 1),
        ];
        let mut a = Studio::new(p.clone(), false);
        a.select(3);
        a.rack_bar = 1;
        let tap = |a: &mut Studio, name| tap_label(a, &ui.ctx, size, name);
        let open = |a: &mut Studio| ui.key(a, egui::Key::D, Modifiers::COMMAND);
        tap(&mut a, "…");
        tap(&mut a, "Whole pattern");
        tap(&mut a, "Replace notes");
        tap(&mut a, "Cancel   Esc");
        assert!(a.picker.is_none() && !a.dirty && a.undo.is_empty());
        assert_eq!(a.project, p);
        open(&mut a);
        tap(&mut a, "3-3-2");
        tap(&mut a, "Apply rhythm");
        assert!(a.picker.is_none() && a.dirty && a.undo.len() == 1);
        let notes = &a.project.patterns[0].notes;
        assert_eq!(notes[..4], p.patterns[0].notes);
        assert_eq!(
            notes[4..]
                .iter()
                .map(|n| (n.step, n.velocity))
                .collect::<Vec<_>>(),
            [(22, 72), (24, 108), (27, 72), (30, 72)]
        );
        assert!(notes[4..]
            .iter()
            .all(|n| n.track == 3 && n.key == 42 && n.len == 1));
        ui.key(&mut a, egui::Key::Z, Modifiers::COMMAND);
        assert_eq!(a.project, p);
        open(&mut a);
        tap(&mut a, "Offbeat");
        tap(&mut a, "Replace notes");
        tap(&mut a, "Whole pattern");
        tap(&mut a, "Apply rhythm");
        let after = a.project.clone();
        assert_eq!(a.undo.len(), 1);
        let notes = &after.patterns[0].notes;
        assert_eq!(notes[0], p.patterns[0].notes[3]);
        assert_eq!(
            notes[1..].iter().map(|n| n.step).collect::<Vec<_>>(),
            [2, 6, 10, 14, 18, 22, 26, 30]
        );
        let file = std::env::temp_dir().join(format!("rack-rhythm-{}.music", std::process::id()));
        after.save(&file).unwrap();
        assert_eq!(Project::load(&file).unwrap(), after);
        std::fs::remove_file(file).unwrap();
        a.travel(false);
        assert_eq!(a.project, p);
        a.travel(true);
        assert_eq!(a.project, after);
    }
}

#[cfg(windows)]
#[test]
fn rack_graph_rotates_and_fills_only_the_shown_bar_and_preserves_chords() {
    let c = Context::default();
    let mut p = Project::empty();
    p.patterns[0].bars = 2;
    p.patterns[0].notes = vec![
        Note::new(0, 0, 36, 1),
        Note::new(0, 16, 48, 1),
        Note::new(0, 16, 55, 1),
        Note::new(1, 16, 43, 1),
    ];
    let mut a = Studio::new(p.clone(), false);
    a.rack_bar = 1;
    press(&mut a, &c, egui::Key::K, Modifiers::COMMAND);
    tap_label(&mut a, &c, [1280., 820.], "Pitch");
    drag(
        &mut a,
        &c,
        pos2(461., 666.),
        pos2(461., 666.),
        Modifiers::NONE,
    );
    let notes = &a.project.patterns[0].notes;
    assert_ne!(notes[1].key, 48);
    assert_eq!(notes[2].key - notes[1].key, 7);
    press(&mut a, &c, egui::Key::ArrowLeft, Modifiers::COMMAND);
    let notes = &a.project.patterns[0].notes;
    assert_eq!((notes[1].step, notes[2].step), (31, 31));
    assert_eq!(notes[0], p.patterns[0].notes[0]);
    assert_eq!(notes[3], p.patterns[0].notes[3]);
    tap_label(&mut a, &c, [1280., 820.], "2");
    tap_label(&mut a, &c, [1280., 820.], "2");
    assert_eq!(a.project.patterns[0].notes.len(), 12);
    assert_eq!(a.undo.len(), 3);
    for _ in 0..3 {
        a.travel(false);
    }
    assert_eq!(a.project, p);
    a.project.patterns[0]
        .notes
        .resize(MAX_NOTES - 1, Note::new(1, 0, 40, 1));
    let full = a.project.clone();
    tap_label(&mut a, &c, [1280., 820.], "Fill every 4");
    assert_eq!(a.project, full);
    assert!(a.undo.is_empty());
}

#[cfg(windows)]
#[test]
fn pattern_picker_finds_the_last_slot_filters_and_pages_at_both_sizes() {
    use egui::Key::*;
    for size in [[1050., 690.], [1280., 820.]] {
        let ui = RollScreen::new(size);
        let mut p = Project::empty();
        p.patterns.resize(MAX_PATTERNS - 1, Pattern::default());
        p.patterns[63].notes.push(Note::new(0, 0, 36, 1));
        p.patterns[121].notes.push(Note::new(3, 0, 42, 1));
        p.arrangement[0][0] = Some(63);
        let mut a = Studio::new(p.clone(), false);
        let key = |a: &mut Studio, k| ui.key(a, k, Modifiers::NONE);
        let tap = |a: &mut Studio, label| tap_label(a, &ui.ctx, size, label);
        key(&mut a, F4);
        frame(
            &mut a,
            &ui.ctx,
            vec![Event::Text("Last pattern".into())],
            size,
        );
        key(&mut a, Enter);
        assert_eq!(a.pattern, 127);
        assert_eq!(a.project.patterns[127].name, "Last pattern");
        key(&mut a, F4);
        assert!(a.picker.is_none() && a.status.contains("128"));
        key(&mut a, F3);
        key(&mut a, PageUp);
        key(&mut a, Enter);
        assert_eq!(a.pattern, 119);
        key(&mut a, F3);
        tap(&mut a, "In Playlist");
        tap(&mut a, "Piano Roll");
        assert_eq!(a.pattern, 63);
        key(&mut a, F3);
        tap(&mut a, "Unused ideas");
        key(&mut a, Enter);
        assert_eq!(a.pattern, 121);
        key(&mut a, F3);
        tap(&mut a, "In Playlist");
        frame(&mut a, &ui.ctx, vec![Event::Text("128".into())], size);
        key(&mut a, Enter);
        assert!(a.picker.is_some());
        tap(&mut a, "Empty");
        key(&mut a, Enter);
        assert_eq!(a.pattern, 127);
        assert_eq!(a.undo.len(), 1);
        a.travel(false);
        assert_eq!(a.project, p);
        assert_eq!(a.pattern, 126);
        a.project.validate().unwrap();
    }
}

#[cfg(windows)]
#[test]
fn windows_pattern_picker_variations_and_split_are_undoable_at_both_sizes() {
    use egui::Key::*;
    for size in [[1050., 690.], [1280., 820.]] {
        let c = Context::default();
        let mut p = Project::empty();
        p.patterns[0].notes = vec![Note::new(0, 0, 36, 1), Note::new(3, 8, 48, 1)];
        p.arrangement[0][0] = Some(0);
        p.arrangement[1][1] = Some(0);
        let mut a = Studio::new(p.clone(), false);
        let key = |a: &mut Studio, key| {
            for pressed in [true, false] {
                frame(
                    a,
                    &c,
                    vec![Event::Key {
                        key,
                        physical_key: None,
                        pressed,
                        repeat: false,
                        modifiers: Modifiers::NONE,
                    }],
                    size,
                );
            }
        };
        let fits = |a: &mut Studio, title: &str| {
            for _ in 0..3 {
                frame(a, &c, vec![], size);
            }
            let rect = c.memory(|m| m.area_rect(egui::Id::new(title))).unwrap();
            assert!(
                rect.left() >= 0.
                    && rect.top() >= 0.
                    && rect.right() <= size[0]
                    && rect.bottom() <= size[1],
                "{title} {rect:?}"
            );
        };
        key(&mut a, F4);
        fits(&mut a, "New pattern");
        frame(&mut a, &c, vec![Event::Text("Do not keep".into())], size);
        key(&mut a, Escape);
        assert!(a.undo.is_empty() && !a.dirty);
        key(&mut a, F2);
        fits(&mut a, "Pattern name and color");
        frame(&mut a, &c, vec![Event::Text("Main beat".into())], size);
        tap_label(&mut a, &c, size, "Apply   Enter");
        assert_eq!(a.project.patterns[0].name, "Main beat");
        assert_eq!(a.undo.len(), 1);
        key(&mut a, F4);
        frame(&mut a, &c, vec![Event::Text("Strings".into())], size);
        key(&mut a, Enter);
        assert_eq!(a.pattern, 1);
        assert_eq!(a.project.patterns[1].name, "Strings");
        key(&mut a, F3);
        fits(&mut a, "Patterns");
        frame(&mut a, &c, vec![Event::Text("kick MAIN".into())], size);
        key(&mut a, Enter);
        assert_eq!(a.pattern, 0);
        assert!(a.picker.is_none() && a.undo.len() == 2);
        a.goto(View::Playlist);
        let before = a.project.clone();
        let hit = pos2(360., 240.);
        let select = |a: &mut Studio| {
            for pressed in [true, false] {
                frame(
                    a,
                    &c,
                    vec![
                        Event::PointerMoved(hit),
                        Event::PointerButton {
                            pos: hit,
                            button: PointerButton::Primary,
                            pressed,
                            modifiers: Modifiers::NONE,
                        },
                    ],
                    size,
                );
            }
            assert!(
                a.view == View::Playlist,
                "Single click switched out of Playlist"
            );
            assert_eq!(a.clips.selected.spans().len(), 1, "{}", a.status);
        };
        select(&mut a);
        tap_label(
            &mut a,
            &c,
            size,
            if size[0] < 1180. {
                "Unique"
            } else {
                "Make unique"
            },
        );
        assert_eq!(a.project.arrangement[0][0], Some(2));
        assert_eq!(a.project.arrangement[1][1], Some(0));
        assert_eq!(a.undo.len(), 3);
        assert_eq!(a.pattern, 2);
        a.travel(false);
        assert_eq!(a.project, before);
        select(&mut a);
        tap_label(
            &mut a,
            &c,
            size,
            if size[0] < 1180. {
                "Split"
            } else {
                "Split by ch."
            },
        );
        assert_eq!(a.project.patterns.len(), 4);
        assert_eq!(a.clips.selected.spans().len(), 2);
        assert_eq!(a.project.patterns[3].name, a.project.tracks[3].name);
        a.project.validate().unwrap();
        a.travel(false);
        assert_eq!(a.project, before);
        a.travel(false);
        a.travel(false);
        assert_eq!(a.project, p);
        a.project.patterns.resize(MAX_PATTERNS, Pattern::default());
        key(&mut a, F4);
        assert!(a.picker.is_none() && a.undo.is_empty());
    }
}

#[cfg(windows)]
#[test]
fn playlist_section_past_song_end_pauses_instead_of_wrapping_playback() {
    let mut p = Project::empty();
    p.arrangement[0][2] = Some(0);
    p.edit_section(1, Some("Verse"));
    p.edit_section(4, Some("Future"));
    let mut a = Studio::new(p, false);
    a.goto(View::Playlist);
    a.transport.running = true;
    a.seek(47);
    assert!(a.transport.running);
    a.seek(48);
    assert!(!a.transport.running);
    assert_eq!(a.step, 48);
    a.seek(0);
    a.transport.running = true;
    let ui = RollScreen::new([1050., 690.]);
    ui.key(&mut a, egui::Key::ArrowRight, Modifiers::ALT);
    assert_eq!(a.step, 16);
    assert!(a.transport.running);
    ui.key(&mut a, egui::Key::ArrowRight, Modifiers::ALT);
    assert_eq!(a.step, 64);
    assert_eq!(a.transport.start, 64);
    assert!(!a.transport.running);
    assert!(a.status.contains("Beyond the last clip"));
    assert!(a.undo.is_empty() && !a.dirty);
}

#[cfg(windows)]
#[test]
fn playlist_section_selection_repeats_rests_and_navigates_without_moving_clips() {
    use egui::Key;
    for size in [[1050., 690.], [1280., 820.]] {
        let ui = RollScreen::new(size);
        let mut p = Project::empty();
        p.arrangement[0][2] = Some(0);
        p.arrangement[31][3] = Some(0);
        p.patterns.push(Pattern {
            bars: 2,
            ..Pattern::default()
        });
        p.arrangement[2][0] = Some(1);
        p.arrangement[3][4] = Some(1);
        p.edit_section(1, Some("Verse"));
        p.edit_section(5, Some("Hook"));
        p.edit_section(12, Some("Outro"));
        let mut a = Studio::new(p.clone(), false);
        a.goto(View::Playlist);
        a.visible_bars = 4;
        a.seek(18);
        a.transport.song_loop = Some((1, 5));
        ui.send(&mut a, vec![], Modifiers::NONE);
        let pos = pos2(321. + (size[0] - 341.) * 0.4, 185.);
        ui.stroke(&mut a, pos, pos, PointerButton::Primary, Modifiers::COMMAND);
        assert_eq!(a.clips.selected.spans().len(), 2);
        assert!(a.status.contains("2 skipped"));
        assert_eq!(a.clips.selected.start(), 16);
        assert_eq!(a.clips.selected.length(), 64);
        assert_eq!(a.step, 18);
        assert_eq!(a.transport.song_loop, Some((1, 5)));
        ui.key(&mut a, Key::ArrowLeft, Modifiers::ALT);
        assert_eq!(a.step, 16);
        assert_eq!(a.transport.song_loop, None);
        ui.key(&mut a, Key::ArrowRight, Modifiers::ALT);
        assert_eq!(a.step, 80);
        assert_eq!(a.first_bar, 5);
        ui.key(&mut a, Key::ArrowRight, Modifiers::ALT);
        assert_eq!(a.step, 192);
        ui.key(&mut a, Key::ArrowRight, Modifiers::ALT);
        assert_eq!(a.step, 192);
        assert!(!a.dirty && a.undo.is_empty());
        assert_eq!(a.project, p);
        ui.key(&mut a, Key::B, Modifiers::COMMAND);
        assert_eq!(a.project.arrangement[0][6], Some(0));
        assert_eq!(a.project.arrangement[31][7], Some(0));
        assert_eq!(a.project.arrangement[2], p.arrangement[2]);
        assert_eq!(a.project.arrangement[3], p.arrangement[3]);
        assert_eq!(a.project.sections, p.sections);
        assert_eq!(a.clips.selected.start(), 80);
        assert_eq!(a.clips.selected.length(), 64);
        ui.key(&mut a, Key::B, Modifiers::COMMAND);
        assert_eq!(a.project.arrangement[0][10], Some(0));
        assert_eq!(a.project.arrangement[31][11], Some(0));
        assert_eq!(a.undo.len(), 2);
        a.travel(false);
        a.travel(false);
        assert_eq!(a.project, p);
        assert_eq!(a.clips.selected.spans().len(), 0);
    }
}

#[cfg(windows)]
#[test]
fn playlist_sections_support_edit_jump_loop_and_undo_at_both_sizes() {
    for size in [[1050., 690.], [1280., 820.]] {
        let ui = RollScreen::new(size);
        let tap = |a: &mut Studio, name| tap_label(a, &ui.ctx, size, name);
        let click = |a: &mut Studio, x, y, button, mods| {
            let at = pos2(x, y);
            ui.stroke(a, at, at, button, mods);
        };
        let mut p = Project::empty();
        p.arrangement[0][9] = Some(0);
        let mut a = Studio::new(p, false);
        a.goto(View::Playlist);
        a.seek(32);
        ui.key(&mut a, egui::Key::M, Modifiers::ALT);
        tap(&mut a, "Verse");
        ui.key(&mut a, egui::Key::Escape, Modifiers::NONE);
        assert!(a.project.sections.is_empty() && a.undo.is_empty() && !a.dirty);
        tap(&mut a, "Sections");
        tap(&mut a, "Verse");
        tap(&mut a, "Save section");
        assert_eq!(a.project.sections[0].bar, 2);
        assert_eq!(a.project.sections[0].name, "Verse");
        a.transport.song_loop = Some((2, 4));
        a.first_bar = 4;
        a.visible_bars = 4;
        let x = |bar: f32| 321. + bar * (size[0] - 341.) / 4.;
        click(
            &mut a,
            x(2.4),
            208.,
            PointerButton::Secondary,
            Modifiers::ALT,
        );
        assert!(a.picker.is_some());
        assert_eq!(a.transport.song_loop, Some((2, 4)));
        tap(&mut a, "Chorus");
        tap(&mut a, "Save section");
        assert_eq!(a.project.sections[1].bar, 6);
        assert_eq!(a.undo.len(), 2);
        click(
            &mut a,
            x(2.5),
            185.,
            PointerButton::Primary,
            Modifiers::SHIFT,
        );
        assert_eq!(a.step, 96);
        assert_eq!(a.transport.song_loop, Some((6, 10)));
        click(
            &mut a,
            x(0.5),
            185.,
            PointerButton::Primary,
            Modifiers::NONE,
        );
        assert_eq!(a.step, 32);
        assert_eq!(a.first_bar, 2);
        assert_eq!(a.transport.song_loop, None);
        click(
            &mut a,
            x(0.5),
            185.,
            PointerButton::Primary,
            Modifiers::SHIFT,
        );
        assert_eq!(a.transport.song_loop, Some((2, 6)));
        assert_eq!(a.undo.len(), 2);
        click(
            &mut a,
            x(0.5),
            185.,
            PointerButton::Secondary,
            Modifiers::NONE,
        );
        tap(&mut a, "Bridge");
        tap(&mut a, "Save section");
        assert_eq!(a.project.sections[0].name, "Bridge");
        ui.key(&mut a, egui::Key::M, Modifiers::ALT);
        tap(&mut a, "Remove section");
        assert_eq!(a.project.sections.len(), 1);
        a.travel(false);
        assert_eq!(a.project.sections[0].name, "Bridge");
        a.travel(false);
        assert_eq!(a.project.sections[0].name, "Verse");
        a.travel(true);
        assert_eq!(a.project.sections[0].name, "Bridge");
    }
}

#[cfg(windows)]
#[test]
fn playlist_sections_at_capacity_fit_and_do_not_loop_past_last_clip() {
    let size = [1050., 690.];
    let ui = RollScreen::new(size);
    let mut p = Project::empty();
    p.arrangement[0][1] = Some(0);
    for bar in 0..BARS {
        p.edit_section(bar, Some(&"W".repeat(SECTION_NAME_LIMIT)));
    }
    let mut a = Studio::new(p, false);
    a.goto(View::Playlist);
    a.visible_bars = 32;
    a.first_bar = 96;
    a.automation_open = true;
    a.transport.song_loop = Some((0, 1));
    let pos = pos2(1021., 185.);
    ui.stroke(&mut a, pos, pos, PointerButton::Primary, Modifiers::SHIFT);
    assert_eq!(a.step, 0);
    assert_eq!(a.transport.song_loop, Some((0, 1)));
    assert!(a.status.contains("Add clips"));
    ui.stroke(&mut a, pos, pos, PointerButton::Secondary, Modifiers::NONE);
    for _ in 0..3 {
        ui.send(&mut a, vec![], Modifiers::NONE);
    }
    let rect = ui
        .ctx
        .memory(|m| m.area_rect(egui::Id::new("Playlist sections")))
        .unwrap();
    assert!(
        Rect::from_min_size(Pos2::ZERO, size.into()).contains_rect(rect),
        "{rect:?}"
    );
    tap_label(&mut a, &ui.ctx, size, "Remove section");
    assert_eq!(a.project.sections.len(), 127);
    assert_eq!(a.project.sections.last().unwrap().bar, 126);
}

#[cfg(windows)]
#[test]
fn playlist_tap_tempo_uses_event_time_and_stays_in_the_draft_at_both_sizes() {
    for size in [[1050., 690.], [1280., 820.]] {
        let ui = RollScreen::new(size);
        let mut a = Studio::new(Project::empty(), false);
        a.goto(View::Playlist);
        a.seek(16);
        let tap = |a: &mut Studio, time: f64, hold| {
            // egui determines repetition from key state, so the repeat
            // must arrive before the first key-up.
            let events: &[(f64, bool, bool)] = if hold {
                &[(0., true, false), (0.25, true, true), (0.26, false, false)]
            } else {
                &[(0., true, false), (0.01, false, false)]
            };
            for &(offset, pressed, repeat) in events {
                let _ = ui.ctx.run(
                    RawInput {
                        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, size.into())),
                        time: Some(time + offset),
                        events: vec![Event::Key {
                            key: egui::Key::T,
                            physical_key: None,
                            pressed,
                            repeat,
                            modifiers: Modifiers::NONE,
                        }],
                        ..Default::default()
                    },
                    |ctx| a.tick(ctx),
                );
            }
        };
        ui.key(&mut a, egui::Key::T, Modifiers::ALT);
        tap(&mut a, 1., true);
        tap_label(&mut a, &ui.ctx, size, "Apply changes");
        assert!(a.picker.is_some() && a.undo.is_empty());
        tap(&mut a, 1.5, false);
        tap_label(&mut a, &ui.ctx, size, "+ Bar");
        tap(&mut a, 2., false);
        tap(&mut a, 2.75, false);
        tap_label(&mut a, &ui.ctx, size, "Reset taps");
        tap(&mut a, 3.25, false);
        assert!(a.project.tempos.is_empty() && !a.dirty && a.undo.is_empty());
        tap_label(&mut a, &ui.ctx, size, "Apply changes");
        assert_eq!(
            a.project.tempos,
            [Tempo { step: 16, bpm: 120 }, Tempo { step: 32, bpm: 80 }]
        );
        assert_eq!(a.undo.len(), 1);
        a.travel(false);
        assert!(a.project.tempos.is_empty());
        a.seek(0);
        ui.key(&mut a, egui::Key::T, Modifiers::ALT);
        tap_label(&mut a, &ui.ctx, size, "Tap tempo   T");
        tap(&mut a, 4., false);
        ui.key(&mut a, egui::Key::Escape, Modifiers::NONE);
        assert_eq!(a.project.tempo, 140);
        assert!(a.undo.is_empty() && a.device.is_none());
    }
}

#[cfg(windows)]
#[test]
fn playlist_conductor_preserves_loop_and_groups_edits_at_both_sizes() {
    use egui::Key;
    for size in [[1050., 690.], [1280., 820.]] {
        let ui = RollScreen::new(size);
        let tap = |a: &mut Studio, name| tap_label(a, &ui.ctx, size, name);
        let mut p = Project::empty();
        p.arrangement[0][7] = Some(0);
        let mut a = Studio::new(p.clone(), false);
        a.goto(View::Playlist);
        a.first_bar = 4;
        a.visible_bars = 4;
        a.transport.song_loop = Some((4, 8));
        a.seek(64);
        ui.send(&mut a, vec![], Modifiers::NONE);
        let pos = pos2(321. + 19.5 * (size[0] - 341.) / 64., 194.);
        ui.stroke(&mut a, pos, pos, PointerButton::Primary, Modifiers::ALT);
        assert!(a.picker.is_some() && a.drag.is_none());
        assert_eq!(a.step, 64);
        assert_eq!(a.transport.song_loop, Some((4, 8)));
        tap(&mut a, "+1 BPM");
        tap(&mut a, "6/8");
        tap(&mut a, "+ Bar");
        tap(&mut a, "−1 BPM");
        tap(&mut a, "Previous change");
        tap(&mut a, "Next change");
        tap(&mut a, "3/4");
        let r = ui
            .ctx
            .memory(|m| m.area_rect(egui::Id::new("Playlist tempo and time signature")))
            .unwrap();
        assert!(
            Rect::from_min_size(Pos2::ZERO, size.into()).contains_rect(r),
            "{r:?}"
        );
        assert_eq!(a.project, p);
        assert!(!a.dirty && a.undo.is_empty());
        tap(&mut a, "Apply changes");
        let mut expected = p.clone();
        expected.edit_tempo(83, Some(141));
        expected.edit_meter(83, Some((6, 8)));
        expected.edit_tempo(99, Some(140));
        expected.edit_meter(99, Some((3, 4)));
        assert_eq!(a.project.tempos, expected.tempos);
        assert_eq!(a.project.meters, expected.meters);
        assert_eq!(a.project, expected);
        assert!(a.dirty && a.picker.is_none() && a.undo.len() == 1);
        assert_eq!(a.transport.song_loop, Some((4, 8)));
        a.travel(false);
        assert_eq!(a.project, p);
        a.travel(true);
        assert_eq!(a.project, expected);
        a.seek(83);
        ui.key(&mut a, Key::T, Modifiers::ALT);
        tap(&mut a, "Remove tempo");
        tap(&mut a, "Remove meter");
        ui.key(&mut a, Key::Escape, Modifiers::NONE);
        assert!(a.picker.is_none() && a.undo.len() == 1);
        assert_eq!(a.project, expected);
        a.transport.song_loop = None;
        tap(&mut a, "141 BPM  ·  6/8  Alt+T");
        tap(&mut a, "Remove tempo");
        tap(&mut a, "Remove meter");
        tap(&mut a, "Apply changes");
        assert_eq!(a.project.tempos, expected.tempos[1..]);
        assert_eq!(a.project.meters, expected.meters[1..]);
        assert_eq!(a.undo.len(), 2);
    }
}

#[cfg(windows)]
#[test]
fn playlist_conductor_edits_base_and_cleans_up_imported_boundary() {
    let size = [1050., 690.];
    let ui = RollScreen::new(size);
    let tap = |a: &mut Studio, name| tap_label(a, &ui.ctx, size, name);
    let mut p = Project::empty();
    p.tempos.push(Tempo {
        step: SONG_STEPS,
        bpm: 200,
    });
    p.meters.push(Meter {
        step: SONG_STEPS,
        beats: 5,
        unit: 4,
    });
    p.validate().unwrap();
    let mut a = Studio::new(p.clone(), false);
    a.goto(View::Playlist);
    ui.key(&mut a, egui::Key::T, Modifiers::ALT);
    tap(&mut a, "Apply changes");
    assert!(a.picker.is_some() && a.undo.is_empty() && !a.dirty);
    tap(&mut a, "+1 BPM");
    tap(&mut a, "7/8");
    tap(&mut a, "Next change");
    tap(&mut a, "Remove tempo");
    tap(&mut a, "Remove meter");
    tap(&mut a, "Previous change");
    tap(&mut a, "16");
    tap(&mut a, "Add tempo");
    tap(&mut a, "Add meter");
    tap(&mut a, "Apply changes");
    assert_eq!(a.project.tempo, 141);
    assert_eq!(a.project.tempos, [Tempo { step: 15, bpm: 141 }]);
    assert_eq!(
        a.project.meters,
        [0, 15].map(|step| Meter {
            step,
            beats: 7,
            unit: 8
        })
    );
    assert_eq!(a.project.bars(), 0);
    a.project.validate().unwrap();
    a.travel(false);
    assert_eq!(a.project, p);
}

#[cfg(windows)]
#[test]
fn playlist_scrolls_edits_and_follows_moves_across_pages_at_both_sizes() {
    use egui::Key::*;
    for size in [[1050., 690.], [1280., 820.]] {
        let ui = RollScreen::new(size);
        let mut p = Project::empty();
        p.arrangement[7][0] = Some(0);
        let mut wav = Track::new(Sound::Sample);
        wav.sample = Some(Arc::new(Sample {
            rate: 48000,
            pcm: vec![1000; 12000],
            right: vec![],
        }));
        p.place_audio(wav, 3, 31, 4, 2).unwrap();
        let mut a = Studio::new(p.clone(), false);
        a.goto(View::Playlist);
        let key = |a: &mut Studio, k| ui.key(a, k, Modifiers::NONE);
        let click =
            |a: &mut Studio, pos| ui.stroke(a, pos, pos, PointerButton::Primary, Modifiers::NONE);
        let point = |row: usize, step: usize| {
            pos2(
                321. + (step as f32 + 0.4) * (size[0] - 341.) / 128.,
                212. + (row as f32 + 0.5) * (size[1] - 262.) / 8.,
            )
        };
        ui.send(&mut a, vec![], Modifiers::NONE);
        click(&mut a, point(7, 1));
        key(&mut a, ArrowDown);
        assert_eq!(a.project.clip_at(8, 0), Some((0, 0)));
        assert_eq!(a.first_lane, 1);
        a.travel(false);
        assert_eq!(a.project, p);
        key(&mut a, PageUp);
        assert_eq!(a.first_lane, 0);
        click(&mut a, pos2(308., 194.));
        assert_eq!(a.first_lane, 8);
        for _ in 0..3 {
            key(&mut a, PageDown);
        }
        assert_eq!(a.first_lane, 24);
        assert!(a.undo.is_empty());
        ui.send(
            &mut a,
            vec![Event::PointerMoved(point(7, 4))],
            Modifiers::NONE,
        );
        assert_eq!(a.audio_drop, Some((31, 4)));
        ui.stroke(
            &mut a,
            point(7, 4),
            point(6, 7),
            PointerButton::Primary,
            Modifiers::NONE,
        );
        assert_eq!(a.project.audio_at(30, 7), Some(0));
        a.travel(false);
        click(&mut a, point(7, 18));
        assert_eq!(a.project.clip_at(31, 1), Some((1, 0)));
        assert!(a.project.clip_at(7, 1).is_none());
        a.project.validate().unwrap();
        a.travel(false);
        assert_eq!(a.project, p);
        a.transport.song_loop = Some((0, 1));
        ui.send(
            &mut a,
            vec![
                Event::PointerMoved(pos2(255., 260.)),
                Event::MouseWheel {
                    unit: egui::MouseWheelUnit::Point,
                    delta: vec2(0., 32.),
                    modifiers: Modifiers::NONE,
                },
            ],
            Modifiers::NONE,
        );
        assert_eq!(a.first_lane, 23);
        assert_eq!(a.first_bar, 0);
        assert_eq!(a.transport.song_loop, Some((0, 1)));
        a.reset(Project::empty(), None);
        assert_eq!(a.first_lane, 0);
    }
}

#[cfg(windows)]
#[test]
fn playlist_block_selection_and_moves_at_both_sizes() {
    use egui::Key::*;
    let ctrl = Modifiers::COMMAND;
    let plain = Modifiers::NONE;
    for size in [[1050., 690.], [1280., 820.]] {
        let c = Context::default();
        let mut p = Project::empty();
        p.patterns[0].bars = 2;
        p.arrangement[0][0] = Some(0);
        let mut track = Track::new(Sound::Sample);
        track.sample = Some(Arc::new(Sample {
            rate: 48000,
            pcm: vec![12000; 12000],
            right: vec![],
        }));
        p.place_audio(track, 3, 1, 5, 2).unwrap();
        let mut a = Studio::new(p.clone(), false);
        a.goto(View::Playlist);
        let send = |a: &mut Studio, events, modifiers| {
            c.run(
                RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, size.into())),
                    events,
                    modifiers,
                    ..Default::default()
                },
                |ctx| a.tick(ctx),
            )
        };
        let key = |a: &mut Studio, key, modifiers| {
            for pressed in [true, false] {
                let _ = send(
                    a,
                    vec![Event::Key {
                        key,
                        physical_key: None,
                        pressed,
                        repeat: false,
                        modifiers,
                    }],
                    modifiers,
                );
            }
        };
        let point = |lane: usize, step: usize| {
            pos2(
                321. + (step as f32 + 0.4) * (size[0] - 341.) / 128.,
                212. + (lane as f32 + 0.5) * (size[1] - 262.) / 8.,
            )
        };
        let gesture = |a: &mut Studio, from, to, modifiers| {
            for (pos, pressed) in [(from, true), (to, false)] {
                let _ = send(
                    a,
                    vec![
                        Event::PointerMoved(pos),
                        Event::PointerButton {
                            pos,
                            button: PointerButton::Primary,
                            pressed,
                            modifiers,
                        },
                    ],
                    modifiers,
                );
            }
        };
        let _ = send(&mut a, vec![], plain);
        // Select backwards from an empty lane, with only the tail of the WAV in the box.
        gesture(&mut a, point(2, 20), point(0, 6), ctrl);
        assert_eq!(a.clips.selected.spans().len(), 2);
        assert!(!a.dirty && a.undo.is_empty());
        gesture(&mut a, point(1, 5), point(1, 5), ctrl);
        assert_eq!(a.clips.selected.spans().len(), 1);
        gesture(&mut a, point(1, 5), point(1, 5), ctrl);
        key(&mut a, B, ctrl);
        assert_eq!(a.project.clip_at(0, 3), Some((2, 0)));
        assert_eq!(a.project.audio_at(1, 37), Some(1));
        assert_eq!(a.project.audio_sources.len(), 1);
        let twice = a.project.clone();
        gesture(&mut a, point(0, 33), point(0, 17), plain);
        assert_eq!(a.project, twice);
        assert_eq!(a.undo.len(), 1);
        gesture(&mut a, point(1, 38), point(2, 54), plain);
        assert_eq!(a.project.clip_at(1, 3), Some((3, 0)));
        assert_eq!(a.project.audio_at(2, 53), Some(1));
        assert_eq!(a.undo.len(), 2);
        key(&mut a, ArrowDown, plain);
        assert_eq!(a.project.audio_at(3, 53), Some(1));
        key(&mut a, Z, ctrl);
        assert_eq!(a.clips.selected.spans().len(), 0);
        key(&mut a, Z, ctrl);
        assert_eq!(a.project, twice);
        key(&mut a, Z, ctrl);
        assert_eq!(a.project, p);
        key(&mut a, A, ctrl);
        let out = send(&mut a, vec![Event::Cut], ctrl);
        let token = out
            .platform_output
            .commands
            .into_iter()
            .find_map(|cmd| match cmd {
                egui::OutputCommand::CopyText(text) => Some(text),
                _ => None,
            })
            .unwrap();
        assert_eq!(a.project.bars(), 0);
        assert!(a.project.audio_sources.is_empty());
        let ruler = pos2(point(0, 64).x, 194.);
        gesture(&mut a, ruler, ruler, plain);
        let _ = send(&mut a, vec![Event::Paste(token.clone())], ctrl);
        assert_eq!(a.project.clip_at(0, 4), Some((4, 0)));
        assert_eq!(a.project.audio_at(1, 69), Some(0));
        assert_eq!(a.project.audio_sources, p.audio_sources);
        key(&mut a, Escape, plain);
        key(&mut a, Delete, plain);
        assert_eq!(a.undo.len(), 2);
        key(&mut a, A, ctrl);
        key(&mut a, Delete, plain);
        assert_eq!(a.project.bars(), 0);
        assert_eq!(a.undo.len(), 3);
        a.reset(Project::empty(), None);
        a.goto(View::Playlist);
        let _ = send(&mut a, vec![Event::Paste(token)], ctrl);
        assert!(!a.dirty && a.project.bars() == 0);
    }
}

#[cfg(windows)]
#[test]
fn clip_transform_workers_apply_cancel_and_undo_at_both_sizes() {
    for size in [[1050., 690.], [1280., 820.]] {
        let c = Context::default();
        let mut p = Project::empty();
        p.tempo = 240;
        let mut track = Track::new(Sound::Sample);
        track.sample = Some(
            Sample {
                rate: engine::RATE,
                pcm: (0..32000).map(|i| (i % 97) * 70).collect(),
                right: vec![],
            }
            .into(),
        );
        p.place_audio(track, 1, 0, 0, 11).unwrap();
        let clip = p.audio_clips[0];
        let mut a = Studio::new(p.clone(), false);
        a.goto(View::Playlist);
        let wait = |a: &mut Studio| {
            let start = std::time::Instant::now();
            while matches!(a.clip_process, ui::ClipProcess::Working { .. }) {
                frame(a, &c, vec![], size);
                assert!(start.elapsed() < Duration::from_secs(15));
                std::thread::sleep(Duration::from_millis(2));
            }
        };
        a.clip_edit = Some((0, clip));
        tap_label(&mut a, &c, size, "2 bars");
        assert_eq!(a.clip_edit.unwrap().1.steps, 32);
        tap_label(&mut a, &c, size, "Fit to length");
        wait(&mut a);
        assert!(matches!(a.clip_process, ui::ClipProcess::Error(_)));
        assert!(a.project == p && a.undo.is_empty());
        tap_label(&mut a, &c, size, "1 bar");
        tap_label(&mut a, &c, size, "Short fades");
        let bounds = c
            .memory(|m| m.area_rect(egui::Id::new("Playlist audio")))
            .unwrap();
        assert!(bounds.top() >= 0. && bounds.bottom() <= size[1] && bounds.right() <= size[0]);
        tap_label(&mut a, &c, size, "Fit to length");
        wait(&mut a);
        assert!(a.clip_edit.is_none());
        assert_eq!(a.undo.len(), 1);
        assert_eq!(a.project.audio_sources[0].sample.pcm.len(), 48000);
        assert_eq!(a.project.audio_clips[0].fade_in, 10);
        assert_eq!(a.project.audio_clips[0].steps, 16);
        a.travel(false);
        assert!(a.project == p);
        a.clip_edit = Some((0, clip));
        tap_label(&mut a, &c, size, "Reverse audio");
        wait(&mut a);
        assert!(a.project.audio_sources[0]
            .sample
            .pcm
            .iter()
            .eq(p.audio_sources[0].sample.pcm.iter().rev()));
        assert_eq!(a.undo.len(), 1);
        a.travel(false);
        a.clip_edit = Some((0, clip));
        a.process_clip(0, clip, engine::ClipTransform::Reverse);
        press(&mut a, &c, egui::Key::Escape, Modifiers::NONE);
        assert!(matches!(a.clip_process, ui::ClipProcess::Idle));
        assert!(a.clip_edit.is_none() && a.project == p && a.undo.is_empty());
        a.clip_edit = Some((0, clip));
        a.process_clip(0, clip, engine::ClipTransform::Reverse);
        a.project.master = 25;
        wait(&mut a);
        assert_eq!(a.project.master, 25);
        assert!(a.project.audio_sources == p.audio_sources);
        assert!(a.clip_edit.is_none() && a.undo.is_empty());
    }
}

#[test]
fn playlist_wav_drop_split_copy_edit_and_recover_at_both_sizes() {
    let path = std::env::temp_dir().join(format!("music-playlist-{}.wav", std::process::id()));
    let mut writer = hound::WavWriter::create(
        &path,
        hound::WavSpec {
            channels: 1,
            sample_rate: 48000,
            bits_per_sample: 16,
            sample_format: hound::SampleFormat::Int,
        },
    )
    .unwrap();
    for _ in 0..24000 {
        writer.write_sample(15000_i16).unwrap();
    }
    writer.finalize().unwrap();
    for size in [[1050., 690.], [1280., 820.]] {
        let mut p = Project::empty();
        p.tempo = 120;
        let mut a = Studio::new(p.clone(), false);
        a.goto(View::Playlist);
        let c = Context::default();
        frame(&mut a, &c, vec![], size);
        let point = |lane: usize, step: usize| {
            pos2(
                321. + (step as f32 + 0.4) * (size[0] - 341.) / 128.,
                212. + (lane as f32 + 0.5) * (size[1] - 262.) / 8.,
            )
        };
        let input = |a: &mut Studio, events, modifiers, dropped_files| {
            let _ = c.run(
                RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, size.into())),
                    events,
                    modifiers,
                    dropped_files,
                    ..Default::default()
                },
                |ctx| a.tick(ctx),
            );
        };
        let drop_at = |a: &mut Studio, pos| {
            input(
                a,
                vec![Event::PointerMoved(pos)],
                Modifiers::NONE,
                vec![egui::DroppedFile {
                    path: Some(path.clone()),
                    ..Default::default()
                }],
            )
        };
        let gesture = |a: &mut Studio, from, to, button, modifiers| {
            for (pos, pressed) in [(from, true), (to, false)] {
                input(
                    a,
                    vec![
                        Event::PointerMoved(pos),
                        Event::PointerButton {
                            pos,
                            button,
                            pressed,
                            modifiers,
                        },
                    ],
                    modifiers,
                    vec![],
                );
            }
        };
        drop_at(&mut a, point(0, 0));
        assert_eq!(a.project.audio_clips.len(), 1);
        assert_eq!(a.project.audio_clips[0].steps, 4);
        assert_eq!(a.project.tracks, p.tracks);
        drop_at(&mut a, point(0, 1));
        assert_eq!(a.undo.len(), 1);
        let left = PointerButton::Primary;
        gesture(&mut a, point(0, 2), point(0, 2), left, Modifiers::SHIFT);
        assert_eq!(a.project.audio_clips.len(), 2);
        gesture(&mut a, point(0, 2), point(2, 8), left, Modifiers::COMMAND);
        assert_eq!(a.project.audio_clips.len(), 3);
        assert_eq!(a.project.audio_sources.len(), 1);
        gesture(&mut a, point(2, 8), point(1, 16), left, Modifiers::NONE);
        assert_eq!(a.project.audio_at(1, 16), Some(2));
        for _ in 0..2 {
            gesture(&mut a, point(1, 16), point(1, 16), left, Modifiers::NONE);
        }
        assert!(a.clip_edit.is_some());
        tap_label(&mut a, &c, size, "Short fades");
        tap_label(&mut a, &c, size, "Apply clip");
        assert!(a.clip_edit.is_none());
        assert_eq!(a.project.audio_clips[2].fade_out, 10);
        assert_eq!(a.undo.len(), 5);
        let edited = a.project.clone();
        frame(&mut a, &c, vec![], size);
        gesture(
            &mut a,
            point(1, 16),
            point(1, 16),
            PointerButton::Secondary,
            Modifiers::NONE,
        );
        assert_eq!(a.project.audio_clips.len(), 2);
        a.travel(false);
        assert_eq!(a.project, edited);
        for _ in 0..5 {
            a.travel(false);
        }
        assert_eq!(a.project, p);
        for _ in 0..5 {
            a.travel(true);
        }
        assert_eq!(a.project, edited);
    }
    std::fs::remove_file(path).unwrap();
}

#[cfg(windows)]
#[test]
fn playlist_automation_edits_insert_mix_and_copies_selected_bars_at_both_sizes() {
    use ui::AutomationTarget::*;
    for size in [[1050., 690.], [1280., 820.]] {
        let ui = RollScreen::new(size);
        let mut p = Project::empty();
        p.tempo = 240;
        p.patterns[0].bars = 4;
        p.arrangement[0][0] = Some(0);
        p.patterns[0].notes.push(Note::new(0, 16, 60, 2));
        p.tracks[0].chain.push(EffectSlot::new(Processor::Drive));
        p.tracks[0].chain[0].mix = 35;
        p.tracks[0].external.push(ExternalInsert::new(MasterEffect {
            id: "CLAP/test".into(),
            name: "Test insert".into(),
            state: Arc::default(),
            parameters: Arc::default(),
            wet: 17,
            bypass: true,
        }));
        let mut a = Studio::new(p.clone(), false);
        a.goto(View::Playlist);
        let tap = |a: &mut Studio, name| tap_label(a, &ui.ctx, size, name);
        tap(&mut a, "Automation");
        a.transport.song_loop = Some((1, 2));
        tap(&mut a, "FX ›");
        assert_eq!(a.automation_target, Internal(0));
        tap(&mut a, "Rise");
        assert_eq!(a.undo.len(), 1);
        let lane = &a.project.tracks[0].chain[0].mix_lane;
        for (step, value) in [(15, 35.), (16, 0.), (22, 40.), (31, 100.), (32, 35.)] {
            assert_eq!(lane.at(step, 35), value);
        }
        tap(&mut a, "Rise");
        tap(&mut a, "Copy bars");
        assert_eq!(a.undo.len(), 1);
        tap(&mut a, "FX ›");
        assert_eq!(a.automation_target, External(0));
        a.transport.song_loop = Some((2, 4));
        tap(&mut a, "Paste bars");
        assert_eq!(a.undo.len(), 1);
        a.transport.song_loop = Some((2, 3));
        tap(&mut a, "Paste bars");
        assert_eq!(a.undo.len(), 2);
        let fx = &a.project.tracks[0].external[0];
        assert!(fx.effect.bypass);
        assert_eq!(fx.mix.at(38, 17), 40.);
        assert_eq!(fx.mix.at(48, 17), 17.);
        let point = |step: f32, amount: f32| {
            pos2(
                321. + step * (size[0] - 341.) / 128.,
                size[1] - 60. - 88. * amount,
            )
        };
        ui.stroke(
            &mut a,
            point(42., 0.75),
            point(38., 0.25),
            PointerButton::Primary,
            Modifiers::NONE,
        );
        assert_eq!(a.undo.len(), 3);
        assert_eq!(a.project.tracks[0].external[0].mix.at(40, 17), 50.);
        tap(&mut a, "Clear bars");
        assert_eq!(a.project.tracks[0].external[0].mix.at(40, 17), 17.);
        a.travel(false);
        assert_eq!(a.project.tracks[0].external[0].mix.at(40, 17), 50.);
        tap(&mut a, "Pan");
        tap(&mut a, "Paste bars");
        assert_eq!(a.undo.len(), 3);
        tap(&mut a, "Fall");
        assert_eq!(a.project.tracks[0].pan_lane.at(32, 0), 100.);
        assert_eq!(a.project.tracks[0].pan_lane.at(47, 0), -100.);
        tap(&mut a, "Volume");
        tap(&mut a, "Paste bars");
        assert_eq!(a.project.tracks[0].level_lane.at(38, 0), 40.);
        assert_eq!(a.undo.len(), 5);
        a.project.validate().unwrap();
        let file = std::env::temp_dir().join(format!("music-curves-{}.music", std::process::id()));
        a.project.save(&file).unwrap();
        let loaded = Project::load(&file).unwrap();
        assert_eq!(loaded, a.project);
        let wave = file.with_extension("wav");
        engine::export_song_range(&loaded, (1, 2), &wave, None, None).unwrap();
        let mut live = engine::Engine::new(engine::RATE, &loaded);
        let mut reader = hound::WavReader::open(&wave).unwrap();
        let mut samples = reader.samples::<i16>();
        let mut audible = false;
        for frame in 0..engine::RATE * 2 {
            let mix = live.frame(&loaded, Mode::Song, true);
            if frame >= engine::RATE {
                for value in mix {
                    let expected = (value * 32760.).round() as i16;
                    audible |= expected != 0;
                    assert_eq!(samples.next().unwrap().unwrap(), expected);
                }
            }
        }
        assert!(audible && samples.next().is_none());
        drop(reader);
        for path in [file, wave] {
            std::fs::remove_file(path).unwrap();
        }
        tap(&mut a, "‹ FX");
        assert_eq!(a.automation_target, External(0));
        a.project.tracks[0].external.clear();
        ui.send(&mut a, vec![], Modifiers::NONE);
        assert_eq!(a.automation_target, Volume);
        a.reset(p, None);
        assert!(a.automation_copy.is_none());
    }
}

#[cfg(windows)]
#[test]
fn playlist_automation_range_first_and_final_bars_stay_in_bounds() {
    let c = Context::default();
    let mut p = Project::empty();
    p.arrangement[0][BARS - 1] = Some(0);
    let mut a = Studio::new(p.clone(), false);
    a.goto(View::Playlist);
    a.automation_open = true;
    let tap = |a: &mut Studio, label| tap_label(a, &c, [1050., 690.], label);
    a.transport.song_loop = Some((0, BARS));
    tap(&mut a, "Paste bars");
    tap(&mut a, "Clear bars");
    assert!(a.undo.is_empty());
    tap(&mut a, "Fall");
    assert_eq!(a.project.tracks[0].level_lane.0.len(), 2);
    assert_eq!(a.project.tracks[0].level_lane.at(0, 80), 100.);
    assert_eq!(a.project.tracks[0].level_lane.at(SONG_STEPS - 1, 80), 0.);
    a.project.validate().unwrap();
    a.travel(false);
    assert_eq!(a.project, p);
}

#[test]
fn playlist_automation_is_shared_with_mixer_and_one_undo_per_stroke() {
    for size in [[1050., 690.], [1280., 820.]] {
        let mut a = Studio::new(Project::empty(), false);
        a.goto(View::Playlist);
        let c = Context::default();
        tap_label(&mut a, &c, size, "Automation");
        assert!(a.automation_open);
        a.first_bar = 3;
        let pos = |step: f32, amount: f32| {
            pos2(
                321. + step * (size[0] - 341.) / 128.,
                size[1] - 60. - 88. * amount,
            )
        };
        let stroke = |a: &mut Studio, from, to, button| {
            for (p, pressed) in [(from, Some(true)), (to, None), (to, Some(false))] {
                let mut events = vec![Event::PointerMoved(p)];
                if let Some(pressed) = pressed {
                    events.push(Event::PointerButton {
                        pos: p,
                        button,
                        pressed,
                        modifiers: Modifiers::NONE,
                    });
                }
                frame(a, &c, events, size);
            }
        };
        stroke(&mut a, pos(2., 0.), pos(18., 1.), PointerButton::Secondary);
        assert!(a.undo.is_empty());
        stroke(&mut a, pos(2., 0.), pos(18., 1.), PointerButton::Primary);
        assert_eq!(a.undo.len(), 1);
        let t = &a.project.tracks[0];
        assert_eq!(t.level_lane.0.len(), 17);
        assert_eq!(t.level_lane.at(50, 78), 0.);
        assert_eq!(t.level_lane.at(58, 78), 50.);
        assert_eq!(t.level_lane.at(66, 78), 100.);
        stroke(
            &mut a,
            pos(19., 0.5),
            pos(1., 0.5),
            PointerButton::Secondary,
        );
        assert!(a.project.tracks[0].level_lane.0.is_empty());
        assert_eq!(a.undo.len(), 2);
        a.travel(false);
        assert_eq!(a.project.tracks[0].level_lane.0.len(), 17);
        tap_label(&mut a, &c, size, "Pan");
        stroke(&mut a, pos(12., 1.), pos(4., 0.), PointerButton::Primary);
        let pan = &a.project.tracks[0].pan_lane;
        assert_eq!(pan.at(52, 0), -100.);
        assert_eq!(pan.at(56, 0), 0.);
        assert_eq!(pan.at(60, 0), 100.);
        a.project.validate().unwrap();
        let data = a.project.clone();
        a.goto(View::Mixer);
        let x = 224. + (size[0] - 244.) / 6.;
        let pos = pos2(x, 271.);
        for pressed in [true, false] {
            frame(
                &mut a,
                &c,
                vec![
                    Event::PointerMoved(pos),
                    Event::PointerButton {
                        pos,
                        button: PointerButton::Secondary,
                        pressed,
                        modifiers: Modifiers::NONE,
                    },
                ],
                size,
            );
        }
        assert_eq!(a.fx.as_ref().unwrap().draft, data);
        a.close_fx(false);
        a.travel(false);
        assert!(a.project.tracks[0].pan_lane.0.is_empty());
        a.travel(true);
        assert_eq!(a.project, data);
    }
}

#[cfg(windows)]
#[test]
fn mixer_chain_drop_preview_copy_and_paste_are_undoable_at_both_sizes() {
    let path = std::env::temp_dir().join(format!("copy-{}.chain", std::process::id()));
    let mut effects = vec![
        EffectSlot::new(Processor::AutoPan),
        EffectSlot::new(Processor::SoftClip),
    ];
    effects[0].mix_lane.edit(4, Some(77));
    effects[1].bypass = true;
    ChainPreset::from_slots(&effects)
        .unwrap()
        .save(&path)
        .unwrap();
    for size in [[1050., 690.], [1280., 820.]] {
        let c = Context::default();
        let mut p = Project::empty();
        p.tracks[0].chain.push(EffectSlot::new(Processor::Phaser));
        let mut a = Studio::new(p.clone(), false);
        a.select(4);
        let tap = |a: &mut Studio, name| tap_label(a, &c, size, name);
        let input = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, size.into())),
            events: vec![Event::PointerMoved(pos2(350., 185.))],
            dropped_files: vec![egui::DroppedFile {
                path: Some(path.clone()),
                ..Default::default()
            }],
            ..Default::default()
        };
        let _ = c.run(input, |ctx| a.tick(ctx));
        assert_eq!(a.track, 0);
        assert_eq!(a.playback_project(), &p);
        tap(&mut a, "Append effects");
        let mut draft = p.clone();
        draft.tracks[0].chain.extend_from_slice(&effects);
        assert_eq!(a.playback_project(), &draft);
        assert_eq!(a.project, p);
        tap(&mut a, "Copy chain");
        tap(&mut a, "Cancel   Esc");
        assert_eq!(a.project, p);
        assert!(a.undo.is_empty() && !a.dirty);
        a.select(1);
        a.add_effect(Processor::Drive);
        tap(&mut a, "Paste chain");
        tap(&mut a, "Back");
        assert_eq!(a.playback_project().tracks[1].chain.len(), 1);
        tap(&mut a, "Paste chain");
        tap(&mut a, "Replace chain");
        tap(&mut a, "Apply changes");
        let mut applied = p.clone();
        applied.tracks[1].chain = draft.tracks[0].chain.clone();
        assert_eq!(a.project, applied);
        assert_eq!(a.undo.len(), 1);
        a.travel(false);
        assert_eq!(a.project, p);
        a.review_chain(
            0,
            ChainPreset::from_slots(&vec![EffectSlot::new(Processor::Drive); MAX_EFFECTS]).unwrap(),
        );
        tap(&mut a, "Append effects");
        assert_eq!(a.playback_project(), &p);
        tap(&mut a, "Replace chain");
        tap(&mut a, "Apply changes");
        assert_eq!(a.project.tracks[0].chain.len(), MAX_EFFECTS);
        a.travel(false);
        assert_eq!(a.project, p);
    }
    std::fs::remove_file(path).unwrap();
}

#[test]
fn expanded_effects_are_available_in_quick_add_and_chain_at_both_sizes() {
    for size in [[1050., 690.], [1280., 820.]] {
        let c = Context::default();
        let p = Project::empty();
        let mut a = Studio::new(p.clone(), false);
        frame(&mut a, &c, vec![], size);
        press(&mut a, &c, egui::Key::F8, Modifiers::NONE);
        frame(&mut a, &c, vec![Event::Text("soft clipper".into())], size);
        press(&mut a, &c, egui::Key::Enter, Modifiers::NONE);
        let tap = |a: &mut Studio, name| tap_label(a, &c, size, name);
        tap(&mut a, "Auto pan");
        tap(&mut a, "Phaser");
        tap(&mut a, "Move up");
        tap(&mut a, "Apply changes");
        let chain = &a.project.tracks[0].chain;
        assert_eq!(
            chain.iter().map(|s| s.kind).collect::<Vec<_>>(),
            [Processor::SoftClip, Processor::Phaser, Processor::AutoPan]
        );
        assert_eq!(a.undo.len(), 1);
        a.travel(false);
        assert_eq!(a.project, p);
    }
}

#[test]
fn quick_add_chain_edit_automate_and_reorder_one_undo() {
    for size in [[1050., 690.], [1280., 820.]] {
        let c = Context::default();
        let p = Project::empty();
        let mut a = Studio::new(p.clone(), false);
        frame(&mut a, &c, vec![], size);
        press(&mut a, &c, egui::Key::F8, Modifiers::NONE);
        frame(&mut a, &c, vec![Event::Text("high-pass".into())], size);
        press(&mut a, &c, egui::Key::Enter, Modifiers::NONE);
        let tap = |a: &mut Studio, label| tap_label(a, &c, size, label);
        assert_eq!(
            a.fx.as_ref().unwrap().draft.tracks[0].chain[0].kind,
            Processor::HighPass
        );
        tap(&mut a, "Drive");
        tap(&mut a, "Bypass");
        tap(&mut a, "Automate mix");
        for _ in 0..4 {
            frame(&mut a, &c, vec![], size);
        }
        let pos = pos2(size[0] / 2., size[1] / 2.);
        for pressed in [true, false] {
            frame(
                &mut a,
                &c,
                vec![
                    Event::PointerMoved(pos),
                    Event::PointerButton {
                        pos,
                        button: PointerButton::Primary,
                        pressed,
                        modifiers: Modifiers::NONE,
                    },
                ],
                size,
            );
        }
        tap(&mut a, "Back to chain");
        tap(&mut a, "Move up");
        assert_eq!(a.project, p);
        tap(&mut a, "Apply changes");
        assert_eq!(a.undo.len(), 1);
        let chain = &a.project.tracks[0].chain;
        assert_eq!(chain.len(), 2);
        assert_eq!(chain[0].kind, Processor::Drive);
        assert!(chain[0].bypass);
        assert_eq!(chain[0].mix_lane.0.len(), 1);
        let full = a.project.clone();
        a.add_effect(Processor::Width);
        tap(&mut a, "Remove slot");
        tap(&mut a, "Remove slot");
        tap(&mut a, "Cancel   Esc");
        assert_eq!(a.project, full);
        a.travel(false);
        assert_eq!(a.project, p);
        a.travel(true);
        assert_eq!(a.project, full);
    }
}

#[test]
fn mixer_output_menu_avoids_cycles_and_keeps_edits_undoable() {
    for size in [[1050., 690.], [1280., 820.]] {
        let c = Context::default();
        let mut p = Project::empty();
        p.tracks[2].output = Some(0);
        let mut a = Studio::new(p.clone(), false);
        a.goto(View::Mixer);
        let tap = |a: &mut Studio, label| tap_label(a, &c, size, label);
        tap(&mut a, "FX 01");
        tap(&mut a, "Master");
        for _ in 0..3 {
            frame(&mut a, &c, vec![], size);
        }
        let out = frame(&mut a, &c, vec![], size);
        assert!(out.shapes.iter().all(
            |s| !matches!(&s.shape,egui::Shape::Text(t) if t.galley.text().starts_with("To 03"))
        ));
        let target = format!("To 02   {}", p.tracks[1].name);
        tap_label(&mut a, &c, size, &target);
        let rect = c
            .memory(|m| m.area_rect(egui::Id::new("Mixer insert")))
            .unwrap();
        assert!(rect.top() >= 0. && rect.bottom() <= size[1]);
        assert_eq!(a.project, p);
        tap(&mut a, "Apply changes");
        assert_eq!(a.project.tracks[0].output, Some(1));
        assert_eq!(a.undo.len(), 1);
        a.travel(false);
        assert_eq!(a.project, p);
    }
}

#[test]
fn piano_tools_scope_snap_strum_and_undo() {
    for size in [[1050., 690.], [1280., 820.]] {
        let mut p = Project::empty();
        p.patterns[0].notes = vec![
            Note::new(0, 1, 60, 6),
            Note::new(0, 1, 64, 6),
            Note::new(0, 1, 67, 6),
            Note::new(0, 9, 65, 3),
            Note::new(1, 2, 63, 2),
        ];
        let c = Context::default();
        let mut a = Studio::new(p.clone(), false);
        a.goto(View::Piano);
        a.roll.snap = 4;
        let tap = |a: &mut Studio, label| tap_label(a, &c, size, label);
        tap(&mut a, "Tools");
        tap(&mut a, "Strum up");
        let notes = &a.project.patterns[0].notes;
        assert_eq!(
            (notes[1].step, notes[1].len, notes[2].step, notes[2].len),
            (2, 5, 3, 4)
        );
        assert_eq!(notes[4], p.patterns[0].notes[4]);
        assert_eq!(a.undo.len(), 1);
        a.travel(false);
        assert_eq!(a.project, p);
        a.roll.selected.insert(1);
        press(&mut a, &c, egui::Key::Q, Modifiers::COMMAND);
        assert_eq!(a.project.patterns[0].notes[1].step, 0);
        assert_eq!(a.project.patterns[0].notes[0].step, 1);
        press(&mut a, &c, egui::Key::U, Modifiers::COMMAND);
        let notes = &a.project.patterns[0].notes;
        assert_eq!(notes.len(), 6);
        assert_eq!((notes[1].len, notes[5].step, notes[5].len), (4, 4, 2));
        assert_eq!(a.roll.selected.len(), 2);
        a.travel(false);
        a.travel(false);
        assert_eq!(a.project, p);
        press(&mut a, &c, egui::Key::L, Modifiers::COMMAND);
        assert_eq!(a.project.patterns[0].notes[0].len, 8);
        a.travel(false);
        tap(&mut a, "Tools");
        tap(&mut a, "Reverse time");
        assert_eq!(a.project.patterns[0].notes[3].step, 1);
        assert_eq!(a.project.patterns[0].notes[0].step, 6);
        a.travel(false);
        tap(&mut a, "Tools");
        tap(&mut a, "Flip pitch");
        assert_eq!(a.project.patterns[0].notes[0].key, 67);
        a.travel(false);
        tap(&mut a, "Tools");
        tap(&mut a, "Strum down");
        assert_eq!(a.project.patterns[0].notes[0].step, 3);
        a.project.validate().unwrap();
    }
}

#[test]
fn piano_tools_reject_collisions_short_strums_and_pattern_overflow() {
    use crate::edit::Tool;
    let mut p = Project::empty();
    p.patterns[0].notes = vec![
        Note::new(0, 0, 60, 5),
        Note::new(0, 1, 60, 1),
        Note::new(0, 0, 67, 1),
    ];
    let mut a = Studio::new(p.clone(), false);
    a.roll.snap = 4;
    a.note_tool(Tool::Quantize);
    a.note_tool(Tool::StrumUp);
    a.roll.snap = 1;
    a.note_tool(Tool::Chop);
    assert_eq!(a.project, p);
    assert!(a.undo.is_empty());
    a.project.patterns[0]
        .notes
        .resize(MAX_NOTES, Note::new(1, 0, 36, 1));
    a.roll.selected.insert(0);
    a.note_tool(Tool::Chop);
    assert!(a.undo.is_empty());
    assert_eq!(a.project.patterns[0].notes.len(), MAX_NOTES);
    a.project.patterns[0].notes = vec![Note::new(0, 127, 107, 1)];
    a.project.patterns[0].bars = 8;
    a.roll.snap = 4;
    a.note_tool(Tool::Quantize);
    assert_eq!(a.project.patterns[0].notes[0].step, 124);
    a.project.validate().unwrap();
}

#[cfg(windows)]
#[test]
fn piano_scales_and_ghosts_keep_edits_scoped_to_the_current_channel() {
    use edit::Tool;
    use harmony::{Scale, SCALES};
    for mode in 1..SCALES.len() {
        for root in 0..12 {
            let scale = Scale {
                root,
                mode,
                ..Scale::default()
            };
            for key in 12..=107 {
                let nearest = scale.nearest(key);
                assert!((12..=107).contains(&nearest) && scale.contains(nearest));
                if scale.contains(key) {
                    assert_eq!(key, nearest);
                }
            }
        }
    }
    let mut p = Project::empty();
    p.patterns[0].notes = vec![
        Note::new(0, 0, 61, 1),
        Note::new(0, 3, 68, 1),
        Note::new(1, 0, 61, 2),
    ];
    let mut a = Studio::new(p.clone(), false);
    a.goto(View::Piano);
    a.roll.guide.mode = 1;
    a.roll.selected.insert(0);
    a.note_tool(Tool::FitScale);
    assert_eq!(a.project.patterns[0].notes[0].key, 60);
    assert_eq!(a.project.patterns[0].notes[1..], p.patterns[0].notes[1..]);
    a.travel(false);
    assert_eq!(a.project, p);
    a.project.patterns[0].notes.push(Note::new(0, 0, 60, 1));
    let collision = a.project.clone();
    a.note_tool(Tool::FitScale);
    assert_eq!(a.project, collision);
    assert!(a.undo.is_empty());
    a.reset(Project::empty(), None);
    assert_eq!(a.roll.guide.mode, 0);
}

#[cfg(windows)]
struct RollScreen {
    ctx: Context,
    size: [f32; 2],
}

#[cfg(windows)]
impl RollScreen {
    fn new(size: [f32; 2]) -> Self {
        Self {
            ctx: Context::default(),
            size,
        }
    }

    fn send(&self, a: &mut Studio, events: Vec<Event>, modifiers: Modifiers) {
        let _ = self.ctx.run(
            RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, self.size.into())),
                events,
                modifiers,
                ..Default::default()
            },
            |ctx| a.tick(ctx),
        );
    }

    fn key(&self, a: &mut Studio, key: egui::Key, modifiers: Modifiers) {
        for pressed in [true, false] {
            self.send(
                a,
                vec![Event::Key {
                    key,
                    physical_key: None,
                    pressed,
                    repeat: false,
                    modifiers,
                }],
                modifiers,
            );
        }
    }

    fn point(&self, fraction: f32, row: f32) -> Pos2 {
        pos2(
            291. + fraction * (self.size[0] - 311.),
            208. + row * (self.size[1] - 318.) / 18.,
        )
    }

    fn wheel(&self, a: &mut Studio, fraction: f32, amount: f32, modifiers: Modifiers) {
        self.send(
            a,
            vec![
                Event::PointerMoved(self.point(fraction, 9.5)),
                Event::MouseWheel {
                    unit: egui::MouseWheelUnit::Point,
                    delta: vec2(0., amount),
                    modifiers,
                },
            ],
            modifiers,
        );
    }

    fn stroke(
        &self,
        a: &mut Studio,
        from: Pos2,
        to: Pos2,
        button: PointerButton,
        modifiers: Modifiers,
    ) {
        for (pos, pressed) in [(from, true), (to, false)] {
            if !pressed && from != to {
                self.send(a, vec![Event::PointerMoved(to)], modifiers);
            }
            self.send(
                a,
                vec![
                    Event::PointerMoved(pos),
                    Event::PointerButton {
                        pos,
                        button,
                        pressed,
                        modifiers,
                    },
                ],
                modifiers,
            );
        }
    }
}

#[cfg(windows)]
#[test]
fn piano_brush_paints_snapped_notes_and_erases_in_one_stroke() {
    let left = PointerButton::Primary;
    let right = PointerButton::Secondary;
    for size in [[1050., 690.], [1280., 820.]] {
        let ui = RollScreen::new(size);
        let mut p = Project::empty();
        p.patterns[0].bars = 2;
        p.patterns[0].notes = vec![Note::new(0, 20, 60, 4), Note::new(1, 16, 60, 8)];
        let mut a = Studio::new(p.clone(), false);
        a.goto(View::Piano);
        a.roll.snap = 2;
        a.top = 69;
        a.roll.guide.mode = 1;
        a.roll.guide.lock = true;
        ui.wheel(&mut a, 1., 12., Modifiers::COMMAND);
        assert_eq!(a.roll.window.bounds(32), (16, 32));
        let point =
            |col: u8, key: u8| ui.point((col as f32 - 16. + 0.4) / 16., (69 - key) as f32 + 0.5);
        ui.stroke(&mut a, point(31, 61), point(16, 61), left, Modifiers::SHIFT);
        let painted = a.project.clone();
        let notes = &painted.patterns[0].notes;
        assert_eq!(&notes[..2], &p.patterns[0].notes);
        assert_eq!(
            notes[2..].iter().map(|n| n.step).collect::<Vec<_>>(),
            [30, 28, 26, 24, 18, 16]
        );
        assert!(notes[2..].iter().all(|n| n.key == 60 && n.len == 2));
        assert_eq!(a.roll.selected.len(), 6);
        assert_eq!(a.undo.len(), 1);
        ui.stroke(&mut a, point(16, 61), point(31, 61), left, Modifiers::SHIFT);
        assert_eq!(a.undo.len(), 1);
        assert_eq!(a.project, painted);
        ui.stroke(&mut a, point(16, 60), point(31, 60), right, Modifiers::NONE);
        assert_eq!(a.project.patterns[0].notes, [p.patterns[0].notes[1]]);
        assert_eq!(a.undo.len(), 2);
        assert!(a.roll.selected.is_empty());
        a.travel(false);
        assert_eq!(a.project, painted);
        a.travel(false);
        assert_eq!(a.project, p);
        a.travel(true);
        assert_eq!(a.project, painted);
        a.project.validate().unwrap();
    }
}

#[cfg(windows)]
#[test]
fn piano_brush_velocity_and_slide_respect_chord_selection_and_reopen() {
    let left = PointerButton::Primary;
    let right = PointerButton::Secondary;
    let plain = Modifiers::NONE;
    for size in [[1050., 690.], [1280., 820.]] {
        let ui = RollScreen::new(size);
        let mut p = Project::empty();
        p.tempo = 240;
        p.patterns[0].notes = vec![Note::new(0, 4, 67, 1), Note::new(1, 8, 60, 1)];
        p.patterns[0]
            .notes
            .extend([0, 4, 8].map(|step| Note::new(0, step, 60, 1)));
        let mut a = Studio::new(p.clone(), false);
        a.goto(View::Piano);
        a.roll.selected.extend(2..5);
        ui.send(&mut a, vec![], plain);
        let point = |step: u8, level: f32| {
            pos2(
                ui.point((step as f32 + 0.5) / 16., 0.).x,
                size[1] - 103. + 60. * level,
            )
        };
        ui.stroke(&mut a, point(8, 0.25), point(0, 0.75), left, plain);
        let notes = &a.project.patterns[0].notes;
        assert_eq!(
            notes[2..].iter().map(|n| n.velocity).collect::<Vec<_>>(),
            [32, 63, 95]
        );
        assert_eq!(&notes[..2], &p.patterns[0].notes[..2]);
        assert_eq!(a.undo.len(), 1);
        let velocity = a.project.clone();
        ui.stroke(&mut a, point(0, 0.9), point(8, 0.9), right, plain);
        assert_eq!(a.project, p);
        a.travel(false);
        assert_eq!(a.project, velocity);
        a.roll.selected.extend(2..5);
        tap_label(&mut a, &ui.ctx, size, "Slide");
        ui.stroke(&mut a, point(0, 0.25), point(8, 0.75), left, plain);
        assert_eq!(a.undo.len(), 2);
        let notes = &a.project.patterns[0].notes;
        assert_eq!(
            notes[2..].iter().map(|n| n.slide).collect::<Vec<_>>(),
            [12, 0, -12]
        );
        assert_eq!(&notes[..2], &p.patterns[0].notes[..2]);
        let file = std::env::temp_dir().join(format!("music-brush-{}.music", std::process::id()));
        a.project.save(&file).unwrap();
        let saved = Project::load(&file).unwrap();
        assert_eq!(saved, a.project);
        let wave = file.with_extension("wav");
        engine::export(&saved, Mode::Pattern(0), &wave).unwrap();
        let mut playback = engine::Engine::new(engine::RATE, &saved);
        let mut wav = hound::WavReader::open(&wave).unwrap();
        let mut samples = wav.samples::<i16>();
        let mut audible = false;
        for _ in 0..engine::RATE {
            for value in playback.frame(&saved, Mode::Pattern(0), true) {
                let expected = (value * 32760.).round() as i16;
                audible |= expected != 0;
                assert_eq!(samples.next().unwrap().unwrap(), expected);
            }
        }
        assert!(audible && samples.next().is_none());
        drop(wav);
        for path in [file, wave] {
            std::fs::remove_file(path).unwrap();
        }
        ui.stroke(&mut a, point(8, 0.1), point(0, 0.1), right, plain);
        assert_eq!(a.project, velocity);
        ui.stroke(&mut a, point(8, 0.1), point(0, 0.1), right, plain);
        assert_eq!(a.undo.len(), 3);
    }
}

#[cfg(windows)]
#[test]
fn piano_window_anchors_zoom_navigates_and_edits_absolute_steps() {
    use egui::Key::*;
    let plain = Modifiers::NONE;
    let ctrl = Modifiers::COMMAND;
    let left = PointerButton::Primary;
    for size in [[1050., 690.], [1280., 820.]] {
        let ui = RollScreen::new(size);
        let mut p = Project::empty();
        p.patterns[0].bars = 8;
        p.patterns[0].notes.push(Note::new(0, 94, 60, 12));
        let mut a = Studio::new(p.clone(), false);
        a.goto(View::Piano);
        a.top = 69;
        ui.send(&mut a, vec![], plain);
        for expected in [(48, 112), (72, 104), (84, 100), (90, 98)] {
            ui.wheel(&mut a, 0.75, 12., ctrl);
            assert_eq!(a.roll.window.bounds(128), expected);
            assert_eq!(a.top, 69);
        }
        ui.wheel(&mut a, 0.5, -12., Modifiers::SHIFT);
        assert_eq!(a.roll.window.bounds(128), (92, 100));
        ui.key(&mut a, PageDown, plain);
        assert_eq!(a.roll.window.bounds(128), (100, 108));
        ui.key(&mut a, PageUp, plain);
        let handle = pos2(ui.point(0.75, 0.).x, 174.);
        let right = pos2(ui.point(1., 0.).x, 174.);
        ui.stroke(&mut a, handle, right, left, plain);
        assert_eq!(a.roll.window.bounds(128), (120, 128));
        let ruler = pos2(ui.point(0.92, 0.).x, 194.);
        ui.stroke(&mut a, ruler, ruler, left, plain);
        assert_eq!((a.roll.cursor, a.step), (127, 127));
        assert!(!a.dirty && a.undo.is_empty());
        let last = ui.point(0.92, 9.5);
        ui.stroke(&mut a, last, last, left, plain);
        assert_eq!(a.project.patterns[0].notes[1].step, 127);
        assert_eq!(a.project.patterns[0].notes[1].len, 1);
        a.travel(false);
        assert_eq!(a.project, p);
        ui.key(&mut a, A, ctrl);
        ui.key(&mut a, Z, Modifiers::ALT);
        let (first, end) = a.roll.window.bounds(128);
        assert!(first <= 94 && end >= 106 && end - first == 16);
        let mid = ui.point(0.5, 9.5);
        ui.stroke(&mut a, mid, mid, PointerButton::Secondary, ctrl);
        assert_eq!(a.roll.window.bounds(128), (0, 128));
        assert_eq!(a.project, p);
        assert_eq!(a.roll.selected.len(), 1);
        ui.wheel(&mut a, 0.5, 12., plain);
        assert_eq!(a.top, 72);
        a.project.validate().unwrap();
    }
}

#[cfg(windows)]
#[test]
fn piano_window_handles_non_power_of_two_lengths_and_snap_boundaries() {
    for bars in 1..=MAX_BARS {
        let steps = bars * STEPS;
        for snap in [1, 2, 4] {
            for anchor in [0., 0.31, 0.5, 0.99, 1.] {
                let mut w = edit::Roll::default().window;
                for closer in [
                    true, true, true, true, true, false, false, false, false, false,
                ] {
                    w.zoom(steps, snap, anchor, closer);
                    let (first, end) = w.bounds(steps);
                    assert_eq!(first % snap, 0);
                    assert!(end <= steps && end - first >= 8);
                }
                assert_eq!(w.bounds(steps), (0, steps));
            }
        }
    }
}

#[cfg(windows)]
#[test]
fn chord_stamp_drag_preview_inversion_and_undo_at_both_sizes() {
    let plain = Modifiers::NONE;
    let left = PointerButton::Primary;
    for size in [[1050., 690.], [1280., 820.]] {
        let ui = RollScreen::new(size);
        let mut p = Project::empty();
        p.patterns[0].bars = 2;
        p.patterns[0].notes.push(Note::new(1, 16, 63, 8));
        let mut a = Studio::new(p.clone(), false);
        a.goto(View::Piano);
        a.top = 73;
        a.roll.snap = 2;
        ui.send(&mut a, vec![], plain);
        ui.wheel(&mut a, 1., 16., Modifiers::COMMAND);
        let tap = |a: &mut Studio, name| tap_label(a, &ui.ctx, size, name);
        ui.key(&mut a, egui::Key::T, Modifiers::COMMAND);
        tap(&mut a, "Stamp   Alt+C");
        tap(&mut a, "Minor");
        tap(&mut a, "First");
        tap(&mut a, "Use stamp   Enter");
        assert!(a.roll.stamp.is_some() && a.picker.is_none());
        let origin = ui.point(6.5 / 16., 13.5);
        let end = ui.point(0.5 / 16., 14.5);
        ui.send(&mut a, vec![Event::PointerMoved(origin)], plain);
        assert_eq!(a.project, p);
        ui.stroke(&mut a, origin, end, left, plain);
        let notes = &a.project.patterns[0].notes;
        assert_eq!(notes[0], p.patterns[0].notes[0]);
        assert_eq!(
            notes[1..].iter().map(|n| n.key).collect::<Vec<_>>(),
            [63, 67, 72]
        );
        assert!(notes[1..]
            .iter()
            .all(|n| n.track == 0 && n.step == 16 && n.len == 8));
        assert_eq!(a.roll.selected.len(), 3);
        assert_eq!(a.undo.len(), 1);
        let stamped = a.project.clone();
        ui.stroke(&mut a, origin, origin, left, plain);
        assert!(a.status.contains("overlaps"));
        assert_eq!(a.project, stamped);
        assert_eq!(a.undo.len(), 1);
        ui.stroke(&mut a, origin, origin, PointerButton::Secondary, plain);
        assert!(a.roll.stamp.is_none());
        assert_eq!(a.project, stamped);
        ui.key(&mut a, egui::Key::A, Modifiers::ALT);
        ui.key(&mut a, egui::Key::Enter, plain);
        assert_eq!(a.project.patterns[0].notes.len(), 5);
        a.travel(false);
        assert_eq!(a.project, stamped);
        a.travel(false);
        assert_eq!(a.project, p);
        a.roll.guide.mode = 1;
        a.top = 73;
        ui.key(&mut a, egui::Key::C, Modifiers::ALT);
        tap(&mut a, "Scale seventh");
        ui.key(&mut a, egui::Key::Enter, plain);
        let pos = ui.point(15.5 / 16., 12.5);
        ui.stroke(&mut a, pos, pos, left, plain);
        let notes = &a.project.patterns[0].notes;
        assert_eq!(
            notes[1..].iter().map(|n| n.key).collect::<Vec<_>>(),
            [60, 64, 67, 71]
        );
        assert!(notes[1..].iter().all(|n| n.step == 30 && n.len == 2));
        ui.key(&mut a, egui::Key::Escape, plain);
        assert!(a.roll.stamp.is_none());
        a.project.validate().unwrap();
    }
}

#[cfg(windows)]
#[test]
fn chord_stamp_scale_degrees_boundaries_and_stroke_cancel() {
    for (mode, &(_, tones)) in harmony::SCALES.iter().enumerate() {
        for root in 0..12 {
            let guide = harmony::Scale {
                root,
                mode,
                ..Default::default()
            };
            for shape in 0..edit::CHORDS.len() + 2 {
                let mut stamp = harmony::Stamp {
                    shape,
                    inversion: 0,
                };
                for inversion in 0..stamp.size() {
                    stamp.inversion = inversion;
                    assert!(stamp.keys(107, guide).is_err());
                    let keys = stamp.keys(61, guide);
                    if shape >= edit::CHORDS.len() && tones.len() != 7 {
                        assert!(keys.is_err());
                        continue;
                    }
                    let keys = keys.unwrap();
                    assert_eq!(keys.len(), stamp.size());
                    assert!(keys.windows(2).all(|p| p[0] < p[1]));
                    if shape >= edit::CHORDS.len() {
                        assert!(keys.iter().all(|&key| guide.contains(key)));
                    }
                }
            }
        }
    }
    let ui = RollScreen::new([1050., 690.]);
    let mut a = Studio::new(Project::empty(), false);
    a.goto(View::Piano);
    a.roll.stamp = Some(Default::default());
    ui.send(&mut a, vec![], Modifiers::NONE);
    let pos = ui.point(0.25, 10.);
    for pressed in [true, false] {
        ui.send(
            &mut a,
            vec![
                Event::PointerMoved(pos),
                Event::PointerButton {
                    pos,
                    button: PointerButton::Primary,
                    pressed,
                    modifiers: Modifiers::NONE,
                },
            ],
            Modifiers::NONE,
        );
        if pressed {
            assert!(matches!(a.drag, Some(Drag::Stamp { .. })));
            ui.key(&mut a, egui::Key::Escape, Modifiers::NONE);
        }
    }
    assert!(a.undo.is_empty() && a.project.patterns[0].notes.is_empty());
}

#[cfg(windows)]
#[test]
fn piano_guides_and_arpeggio_preview_apply_and_cancel_at_both_sizes() {
    use egui::Key::*;
    for size in [[1050., 690.], [1280., 820.]] {
        let c = Context::default();
        let mut p = Project::empty();
        p.patterns[0].notes = vec![
            Note::new(0, 0, 60, 8),
            Note::new(0, 0, 64, 8),
            Note::new(0, 0, 67, 8),
            Note::new(1, 12, 62, 2),
        ];
        let mut a = Studio::new(p.clone(), false);
        a.goto(View::Piano);
        a.top = 69;
        let key = |a: &mut Studio, key, modifiers| {
            for pressed in [true, false] {
                frame(
                    a,
                    &c,
                    vec![Event::Key {
                        key,
                        physical_key: None,
                        pressed,
                        repeat: false,
                        modifiers,
                    }],
                    size,
                );
            }
        };
        let note = |a: &mut Studio, step: f32, pitch: u8, modifiers| {
            let pos = pos2(
                291. + (step + 0.4) * (size[0] - 311.) / 16.,
                208. + (f32::from(a.top - pitch) + 0.5) * (size[1] - 318.) / 18.,
            );
            for pressed in [true, false] {
                let _ = c.run(
                    RawInput {
                        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, size.into())),
                        modifiers,
                        events: vec![
                            Event::PointerMoved(pos),
                            Event::PointerButton {
                                pos,
                                button: PointerButton::Primary,
                                pressed,
                                modifiers,
                            },
                        ],
                        ..Default::default()
                    },
                    |ctx| a.tick(ctx),
                );
            }
        };
        let fits = |a: &mut Studio, name: &str| {
            for _ in 0..3 {
                frame(a, &c, vec![], size);
            }
            let r = c.memory(|m| m.area_rect(egui::Id::new(name))).unwrap();
            assert!(
                Rect::from_min_size(Pos2::ZERO, size.into()).contains_rect(r),
                "{name} {r:?}"
            );
        };
        tap_label(&mut a, &c, size, "Scale");
        fits(&mut a, "Scale and ghost notes");
        tap_label(&mut a, &c, size, "Major");
        tap_label(
            &mut a,
            &c,
            size,
            "Snap newly drawn notes to the nearest scale tone",
        );
        tap_label(&mut a, &c, size, "Apply guides   Enter");
        assert_eq!(a.project, p);
        assert!(a.roll.guide.lock && !a.dirty);
        note(&mut a, 10., 61, Modifiers::NONE);
        assert_eq!(a.project.patterns[0].notes.last().unwrap().key, 60);
        note(&mut a, 10., 61, Modifiers::NONE);
        assert_eq!(a.undo.len(), 1);
        a.travel(false);
        a.top = 69;
        key(&mut a, G, Modifiers::ALT);
        note(&mut a, 12., 62, Modifiers::ALT);
        assert_eq!(a.track, 0);
        key(&mut a, G, Modifiers::ALT);
        note(&mut a, 12., 62, Modifiers::ALT);
        assert_eq!(a.track, 1);
        a.select(0);
        assert_eq!(a.project, p);
        key(&mut a, A, Modifiers::ALT);
        fits(&mut a, "Arpeggiator");
        tap_label(&mut a, &c, size, "Down");
        key(&mut a, Escape, Modifiers::NONE);
        assert_eq!(a.project, p);
        assert!(a.undo.is_empty());
        tap_label(&mut a, &c, size, "Tools");
        fits(&mut a, "Piano Roll tools");
        tap_label(&mut a, &c, size, "Arpeggiate   Alt+A");
        tap_label(&mut a, &c, size, "Up-down");
        tap_label(&mut a, &c, size, "1/8");
        tap_label(&mut a, &c, size, "Apply arpeggio   Enter");
        assert_eq!(a.undo.len(), 1);
        let notes = &a.project.patterns[0].notes;
        assert_eq!(notes[0], p.patterns[0].notes[3]);
        assert_eq!(
            notes[1..]
                .iter()
                .map(|n| (n.step, n.key, n.len))
                .collect::<Vec<_>>(),
            [(0, 60, 2), (2, 64, 2), (4, 67, 2), (6, 64, 2)]
        );
        assert_eq!(a.roll.selected.len(), 4);
        a.project.validate().unwrap();
        a.travel(false);
        assert_eq!(a.project, p);
    }
}

#[cfg(windows)]
#[test]
fn arpeggio_rejects_pitch_overflow_ties_collisions_and_excess_notes() {
    use harmony::Arp;
    let mut p = Project::empty();
    p.patterns[0].notes = vec![
        Note::new(0, 0, 96, 6),
        Note::new(0, 0, 100, 6),
        Note::new(0, 1, 100, 1),
    ];
    let mut a = Studio::new(p.clone(), false);
    let mut arp = Arp::new(1);
    a.roll.selected.extend([0, 1]);
    assert!(matches!(arp.plan(&a),Err(message) if message.contains("overlap")));
    a.project.patterns[0].notes.pop();
    arp.octaves = 2;
    assert!(arp.plan(&a).is_err());
    arp.octaves = 1;
    a.project.patterns[0].notes[0].tie = Some(1);
    assert!(arp.plan(&a).is_err());
    a.project.patterns[0].notes[0].tie = None;
    a.project.patterns[0]
        .notes
        .resize(MAX_NOTES, Note::new(1, 0, 35, 1));
    assert!(arp.plan(&a).is_err());
    assert!(a.undo.is_empty() && !a.dirty);
}

#[test]
fn build_selected_chord_then_strum_and_reject_out_of_range_roots() {
    let mut p = Project::empty();
    p.patterns[0].notes = vec![
        Note {
            velocity: 81,
            ..Note::new(0, 0, 60, 8)
        },
        Note::new(0, 8, 105, 4),
    ];
    let mut a = Studio::new(p.clone(), false);
    a.goto(View::Piano);
    a.roll.selected.insert(1);
    a.note_tool(edit::Tool::Chord(&[4, 7]));
    assert_eq!(a.project, p);
    assert!(a.undo.is_empty());
    a.roll.selected.clear();
    a.roll.selected.insert(0);
    let c = Context::default();
    let tap = |a: &mut Studio, label| tap_label(a, &c, [1050., 690.], label);
    tap(&mut a, "Tools");
    tap(&mut a, "Min 7");
    assert_eq!(a.roll.selected.len(), 4);
    let notes = &a.project.patterns[0].notes;
    assert_eq!(
        notes.iter().map(|n| n.key).collect::<Vec<_>>(),
        [60, 105, 63, 67, 70]
    );
    assert!(notes[2..].iter().all(|n| n.velocity == 81 && n.len == 8));
    tap(&mut a, "Tools");
    tap(&mut a, "Strum up");
    assert_eq!(a.project.patterns[0].notes[4].step, 3);
    a.travel(false);
    a.travel(false);
    assert_eq!(a.project, p);
}

#[test]
fn midi_routes_record_distinct_tracks_and_adjust_on_removal() {
    let mut p = Project::empty();
    p.midi_routes[0] = Some(6);
    p.midi_routes[15] = Some(3);
    let mut app = Studio::new(p.clone(), false);
    app.select(2);
    let mut audio = engine::Engine::new(engine::RATE, &p);
    app.begin_take(engine::RATE);
    capture(
        &mut app,
        &mut audio,
        0,
        &[[0x90, 60, 101], [0x9f, 60, 82], [0x91, 65, 57]],
    );
    capture(&mut app, &mut audio, 2, &[[0x80, 60, 0], [0x91, 65, 0]]);
    app.finish_take();
    let notes = &app.project.patterns[0].notes;
    assert_eq!(notes.len(), 3);
    for (track, v) in [(6, 101), (3, 82), (2, 57)] {
        assert!(notes
            .iter()
            .any(|n| n.track == track && n.velocity == v && n.len == 2));
    }
    app.travel(false);
    assert_eq!(app.project, p);
    p.remove_track(3);
    assert_eq!(p.midi_routes[15], None);
    assert_eq!(p.midi_routes[0], Some(5));
    p.midi_routes[0] = Some(100);
    assert!(p.validate().is_err());
}

#[test]
fn disconnected_channel_slots_are_editable_and_undoable_in_f11() {
    for size in [[1050., 690.], [1536., 914.]] {
        let ctx = Context::default();
        let mut p = Project::empty();
        let fx = MasterEffect {
            id: "CLAP/test".into(),
            name: "Missing".into(),
            state: vec![31].into(),
            parameters: Arc::default(),
            wet: 60,
            bypass: false,
        };
        p.tracks[3].instrument = Some(fx.clone());
        p.tracks[3].external.push(ExternalInsert::new(fx));
        let mut a = Studio::new(p.clone(), false);
        a.select(3);
        press(&mut a, &ctx, egui::Key::F11, Modifiers::NONE);
        tap_label(&mut a, &ctx, size, "Instrument");
        tap_label(&mut a, &ctx, size, "Bypass");
        assert!(a.project.tracks[3].active_instrument().is_none());
        assert_eq!(a.undo.len(), 1);
        tap_label(&mut a, &ctx, size, "Channel effect");
        tap_label(&mut a, &ctx, size, "Remove");
        assert!(a.project.tracks[3].external.is_empty());
        assert_eq!(a.undo.len(), 2);
        tap_label(&mut a, &ctx, size, "Close");
        assert!(!a.plugins.open);
        a.travel(false);
        a.travel(false);
        assert_eq!(a.project, p);
        assert!(a
            .channel_hosts
            .paths(&p)
            .iter()
            .all(|s| s.instrument.is_none() && s.effects.iter().all(Option::is_none)));
    }
}

#[test]
fn sustain_is_per_input_and_recorded_as_lengths_with_retriggers() {
    let mut p = Project::empty();
    p.midi_routes[0] = Some(6);
    p.midi_routes[1] = Some(7);
    let mut app = Studio::new(p.clone(), false);
    let mut engine = engine::Engine::new(engine::RATE, &p);
    app.begin_take(engine::RATE);
    capture(
        &mut app,
        &mut engine,
        0,
        &[
            [0xb0, 64, 64],
            [0x90, 60, 106],
            [0x90, 64, 72],
            [0x91, 60, 52],
        ],
    );
    capture(
        &mut app,
        &mut engine,
        1,
        &[[0x80, 60, 0], [0x90, 64, 0], [0x81, 60, 32]],
    );
    capture(&mut app, &mut engine, 2, &[[0x90, 60, 82]]);
    capture(&mut app, &mut engine, 3, &[[0xb0, 64, 63]]);
    capture(
        &mut app,
        &mut engine,
        4,
        &[[0xb0, 123, 0], [0xb1, 64, 127], [0x91, 65, 56]],
    );
    capture(&mut app, &mut engine, 5, &[[0x91, 65, 0]]);
    capture(&mut app, &mut engine, 6, &[[0xb1, 121, 0], [0x91, 69, 45]]);
    capture(&mut app, &mut engine, 7, &[[0xb1, 120, 0]]);
    capture(&mut app, &mut engine, 9, &[]);
    app.finish_take();
    let notes = &app.project.patterns[0].notes;
    assert_eq!(notes.len(), 6);
    for (track, key, step, len, velocity) in [
        (7, 60, 0, 1, 52),
        (6, 60, 0, 2, 106),
        (6, 64, 0, 3, 72),
        (6, 60, 2, 2, 82),
        (7, 65, 4, 2, 56),
        (7, 69, 6, 1, 45),
    ] {
        assert!(
            notes.contains(&Note {
                velocity,
                ..Note::new(track, step, key, len)
            }),
            "{notes:?}"
        );
    }
    app.travel(false);
    assert_eq!(app.project, p);
}
#[test]
fn silence_notes_keeps_a_pedal_take_and_works_inside_the_device_dialog() {
    for size in [[1050., 690.], [1280., 820.]] {
        let ctx = Context::default();
        let p = Project::empty();
        let mut a = Studio::new(p.clone(), false);
        a.select(6);
        let mut e = engine::Engine::new(engine::RATE, &p);
        a.begin_take(engine::RATE);
        capture(&mut a, &mut e, 0, &[[0x90, 62, 100], [0xb0, 64, 127]]);
        capture(&mut a, &mut e, 1, &[[0x80, 62, 0]]);
        capture(&mut a, &mut e, 3, &[]);
        press(&mut a, &ctx, egui::Key::H, Modifiers::COMMAND);
        assert!(!a.transport.running && !a.live.recording());
        assert_eq!(a.project.patterns[0].notes, [Note::new(6, 0, 62, 3)]);
        a.live.dialog = true;
        a.transport.running = true;
        a.step = 5;
        a.live.input.lock().unwrap().receive(&[0x90, 64, 120]);
        tap_label(&mut a, &ctx, size, "Silence notes");
        assert!(!a.transport.running && a.step == 5);
        assert_eq!(a.undo.len(), 1);
        a.travel(false);
        assert_eq!(a.project, p);
    }
}

#[test]
fn midi_recording_subtracts_the_master_buffer_before_quantizing() {
    let mut p = Project::empty();
    p.tempo = 240;
    let mut a = Studio::new(p.clone(), false);
    let mut audio = engine::Engine::new(engine::RATE, &p);
    a.begin_take(engine::RATE);
    let delay = 3612;
    for (step, velocity) in [(1, 100), (3, 0)] {
        while audio.position() < engine::boundary(step, engine::RATE, &p) + delay {
            audio.frame(&p, a.transport.mode, true);
        }
        let mut input = a.live.input.lock().unwrap();
        input.receive(&[0x90, 60, velocity]);
        input.process(&mut audio, &p, a.transport, delay as usize);
        drop(input);
        a.read_input();
    }
    a.finish_take();
    assert_eq!(a.project.patterns[0].notes, [Note::new(0, 1, 60, 2)]);
}

#[test]
fn external_wet_editor_draw_cancel_remove_and_undo() {
    for size in [[1050., 690.], [1440., 900.]] {
        let ctx = Context::default();
        let mut p = Project::empty();
        p.tracks[0].external.push(ExternalInsert::new(MasterEffect {
            id: "CLAP/wet".into(),
            name: "Unavailable insert".into(),
            state: Default::default(),
            parameters: Default::default(),
            wet: 0,
            bypass: false,
        }));
        assert!(!p.uses_channels());
        let mut a = Studio::new(p.clone(), false);
        press(&mut a, &ctx, egui::Key::F11, Modifiers::NONE);
        let tap = |a: &mut Studio, label| tap_label(a, &ctx, size, label);
        tap(&mut a, "Channel effect");
        tap(&mut a, "Automate wet");
        for _ in 0..4 {
            frame(&mut a, &ctx, vec![], size);
        }
        let pos = pos2(size[0] / 2., size[1] / 2.);
        for pressed in [true, false] {
            frame(
                &mut a,
                &ctx,
                vec![
                    Event::PointerMoved(pos),
                    Event::PointerButton {
                        pos,
                        button: PointerButton::Primary,
                        pressed,
                        modifiers: Modifiers::NONE,
                    },
                ],
                size,
            );
        }
        assert_eq!(a.project, p);
        tap(&mut a, "Apply automation");
        assert_eq!(a.project.tracks[0].external[0].mix.0.len(), 1);
        assert!(a.project.uses_channels());
        assert_eq!(a.undo.len(), 1);
        let automated = a.project.clone();
        tap(&mut a, "Automate wet");
        tap(&mut a, "Clear lane");
        tap(&mut a, "Cancel");
        assert_eq!(a.project, automated);
        tap(&mut a, "Remove");
        assert!(a.project.tracks[0].external.is_empty());
        a.travel(false);
        assert_eq!(a.project, automated);
        a.travel(false);
        assert_eq!(a.project, p);
    }
}

#[test]
fn reorder_external_inserts_keeps_automation_and_removes_only_the_selected_slot() {
    for size in [[1050., 690.], [1440., 900.]] {
        let ctx = Context::default();
        let mut p = Project::empty();
        for n in 0..MAX_EXTERNAL {
            let mut item = ExternalInsert::new(MasterEffect {
                id: format!("CLAP/plugin-{n}"),
                name: format!("Processor number {}", n + 1),
                state: vec![n as u8].into(),
                parameters: Default::default(),
                wet: 45 + n as u8,
                bypass: false,
            });
            item.mix.edit(n, Some((n + 1) as i16));
            p.tracks[0].external.push(item);
        }
        let mut a = Studio::new(p.clone(), false);
        press(&mut a, &ctx, egui::Key::F11, Modifiers::NONE);
        let tap = |a: &mut Studio, label| tap_label(a, &ctx, size, label);
        tap(&mut a, "Channel effect");
        tap(&mut a, "Later");
        let mut reordered = p.clone();
        reordered.tracks[0].external.swap(0, 1);
        assert_eq!(a.project, reordered);
        assert_eq!(a.undo.len(), 1);
        tap(&mut a, "Bypass");
        assert!(a.project.tracks[0].external[1].effect.bypass);
        tap(&mut a, "Earlier");
        assert_eq!(
            a.project.tracks[0].external[0].mix,
            p.tracks[0].external[0].mix
        );
        tap(&mut a, "10");
        tap(&mut a, "Remove");
        assert_eq!(a.project.tracks[0].external.len(), 9);
        assert_eq!(a.project.tracks[0].external[8], p.tracks[0].external[8]);
        tap(&mut a, "+ Add");
        tap(&mut a, "Close");
        assert_eq!(a.undo.len(), 4);
        for _ in 0..4 {
            a.travel(false);
        }
        assert_eq!(a.project, p);
        a.travel(true);
        assert_eq!(a.project, reordered);
    }
}

#[test]
fn midi_split_panel_edits_are_single_steps_at_both_sizes() {
    for size in [[1050., 690.], [1536., 914.]] {
        let ctx = Context::default();
        let initial = Project::empty();
        let mut a = Studio::new(initial.clone(), false);
        a.select(6);
        a.live.dialog = true;
        a.live.route_channel = 15;
        tap_label(&mut a, &ctx, size, "Layer");
        let layer = MidiLayer {
            track: 7,
            split: None,
        };
        assert_eq!(a.project.midi_layers[15], Some(layer));
        tap_label(&mut a, &ctx, size, "Split");
        assert_eq!(a.project.midi_layers[15].unwrap().split, Some(60));
        tap_label(&mut a, &ctx, size, "Single");
        tap_label(&mut a, &ctx, size, "Close");
        assert!(!a.live.dialog);
        assert_eq!(a.project, initial);
        assert_eq!(a.undo.len(), 3);
        a.travel(false);
        assert_eq!(a.project.midi_targets(15, 59, 6), [Some(6), None]);
        assert_eq!(a.project.midi_targets(15, 60, 6), [Some(7), None]);
        a.travel(false);
        assert_eq!(a.project.midi_targets(15, 60, 6), [Some(6), Some(7)]);
        a.travel(false);
        assert_eq!(a.project, initial);
    }
}

#[test]
fn midi_layers_record_both_pedal_holds_and_split_the_next_input() {
    let mut p = Project::empty();
    p.midi_routes[0] = Some(6);
    p.midi_layers[0] = Some(MidiLayer {
        track: 7,
        split: None,
    });
    p.midi_routes[1] = Some(5);
    p.midi_layers[1] = Some(MidiLayer {
        track: 6,
        split: Some(60),
    });
    let mut app = Studio::new(p.clone(), false);
    let mut audio = engine::Engine::new(engine::RATE, &p);
    app.begin_take(engine::RATE);
    capture(
        &mut app,
        &mut audio,
        0,
        &[
            [0xb0, 64, 127],
            [0x90, 62, 103],
            [0x91, 59, 80],
            [0x91, 60, 81],
        ],
    );
    capture(
        &mut app,
        &mut audio,
        1,
        &[[0x80, 62, 0], [0x81, 59, 0], [0x81, 60, 0]],
    );
    for i in [5, 6, 7] {
        assert!(audio.meters[i] > 0.);
    }
    capture(&mut app, &mut audio, 4, &[[0xb0, 64, 0]]);
    app.finish_take();
    let notes = &app.project.patterns[0].notes;
    assert_eq!(notes.len(), 4);
    for (track, key, velocity, len) in [
        (6, 62, 103, 4),
        (7, 62, 103, 4),
        (5, 59, 80, 1),
        (6, 60, 81, 1),
    ] {
        assert!(notes.contains(&Note {
            velocity,
            ..Note::new(track, 0, key, len)
        }));
    }
    let file = std::env::temp_dir().join(format!("music-layers-{}.music", std::process::id()));
    app.project.save(&file).unwrap();
    let loaded = Project::load(&file).unwrap();
    assert_eq!(loaded, app.project);
    let wave = file.with_extension("wav");
    engine::export(&loaded, Mode::Pattern(0), &wave).unwrap();
    let mut playback = engine::Engine::new(engine::RATE, &loaded);
    let mut reader = hound::WavReader::open(&wave).unwrap();
    let mut pcm = reader.samples::<i16>();
    while let Some(left) = pcm.next() {
        let frame = [left.unwrap(), pcm.next().unwrap().unwrap()];
        assert_eq!(
            frame,
            playback
                .frame(&loaded, Mode::Pattern(0), true)
                .map(|x| (x * 32760.).round() as i16)
        );
    }
    drop(reader);
    std::fs::remove_file(file).unwrap();
    std::fs::remove_file(wave).unwrap();
    assert_eq!(app.undo.len(), 1);
    app.travel(false);
    assert_eq!(app.project, p);
}

#[test]
fn full_pattern_never_keeps_a_partial_layer_or_half_a_wrapped_pair() {
    let mut p = Project::empty();
    p.midi_layers[0] = Some(MidiLayer {
        track: 5,
        split: None,
    });
    p.patterns[0].notes = vec![Note::new(0, 4, 36, 1); MAX_NOTES - 3];
    let mut audio = engine::Engine::new(engine::RATE, &p);
    let mut app = Studio::new(p.clone(), false);
    app.select(6);
    app.begin_take(engine::RATE);
    capture(&mut app, &mut audio, 15, &[[0x90, 61, 110]]);
    capture(&mut app, &mut audio, 17, &[[0x80, 61, 0]]);
    assert!(!app.live.recording());
    assert_eq!(app.project, p);
    assert!(app.status.contains("full"));
    assert!(app.undo.is_empty());
}

#[test]
fn copying_plugins_appends_complete_independent_chains_and_protects_existing_instruments() {
    for size in [[1050., 690.], [1440., 900.]] {
        let ctx = Context::default();
        let mut p = Project::empty();
        let fx = MasterEffect {
            id: "CLAP/test".into(),
            name: "Original".into(),
            state: vec![93].into(),
            parameters: Default::default(),
            wet: 55,
            bypass: false,
        };
        p.tracks[0].instrument = Some(fx.clone());
        for n in 0..2 {
            let mut item = ExternalInsert::new(fx.clone());
            item.effect.wet += n;
            item.mix.edit(n as usize, Some(88));
            p.tracks[0].external.push(item);
        }
        let mut a = Studio::new(p.clone(), false);
        press(&mut a, &ctx, egui::Key::F11, Modifiers::NONE);
        let tap = |a: &mut Studio, name| tap_label(a, &ctx, size, name);
        tap(&mut a, "Instrument");
        tap(&mut a, "Copy instrument");
        tap(&mut a, "Paste instrument");
        assert!(a.undo.is_empty());
        a.select(1);
        tap(&mut a, "Paste instrument");
        assert_eq!(a.project.tracks[1].instrument, p.tracks[0].instrument);
        assert!(!Arc::ptr_eq(
            &fx.state,
            &a.project.tracks[1].instrument.as_ref().unwrap().state
        ));
        a.select(0);
        tap(&mut a, "Channel effect");
        tap(&mut a, "Copy chain");
        a.select(1);
        tap(&mut a, "Append (2)");
        assert_eq!(a.project.tracks[1].external, p.tracks[0].external);
        assert_eq!(a.undo.len(), 2);
        tap(&mut a, "Copy insert");
        tap(&mut a, "Append (1)");
        let copy = &a.project.tracks[1].external;
        assert_eq!(copy.len(), 3);
        assert_eq!(copy[0], copy[2]);
        assert!(!Arc::ptr_eq(&copy[0].effect.state, &copy[2].effect.state));
        assert!(a.channel_hosts.paths(&a.project)[1]
            .effects
            .iter()
            .all(Option::is_none));
        tap(&mut a, "Copy chain");
        tap(&mut a, "Append (3)");
        tap(&mut a, "Append (3)");
        tap(&mut a, "Append (3)");
        assert_eq!(a.project.tracks[1].external.len(), 9);
        tap(&mut a, "Close");
        assert_eq!(a.undo.len(), 5);
        for _ in 0..5 {
            a.travel(false);
        }
        assert_eq!(a.project, p);
    }
}

#[test]
fn missing_button_cycles_only_export_blockers_at_both_sizes() {
    for size in [[1050., 690.], [1440., 900.]] {
        let ctx = Context::default();
        let mut p = Project::empty();
        let fx = MasterEffect {
            id: "CLAP/test".into(),
            name: "Missing".into(),
            state: Arc::default(),
            parameters: Arc::default(),
            wet: 100,
            bypass: false,
        };
        p.tracks[3].instrument = Some(fx.clone());
        p.tracks[4].external.push(ExternalInsert::new(fx.clone()));
        p.tracks[4].external[0].effect.wet = 0;
        p.tracks[4].external.push(ExternalInsert::new(fx.clone()));
        p.tracks[4].external[1].effect.wet = 0;
        p.tracks[4].external[1].mix.edit(2, Some(99));
        p.master_fx = Some(fx);
        let mut a = Studio::new(p.clone(), false);
        press(&mut a, &ctx, egui::Key::F11, Modifiers::NONE);
        let tap = |a: &mut Studio, name| tap_label(a, &ctx, size, name);
        tap(&mut a, "Missing (3)");
        assert_eq!(a.track, 3);
        tap(&mut a, "Missing (3)");
        assert_eq!(a.track, 4);
        assert!(a.undo.is_empty());
        tap(&mut a, "Bypass");
        assert!(a.project.tracks[4].external[1].effect.bypass);
        tap(&mut a, "Missing (2)");
        tap(&mut a, "Bypass");
        assert!(a.project.master_fx.as_ref().unwrap().bypass);
        tap(&mut a, "Missing (1)");
        tap(&mut a, "Bypass");
        assert!(a.project.tracks[3].instrument.as_ref().unwrap().bypass);
        tap(&mut a, "Close");
        for _ in 0..3 {
            a.travel(false);
        }
        assert_eq!(a.project, p);
    }
}

#[test]
fn rack_review_cancel_selective_load_and_undo_fit_both_windows() {
    let path = std::env::temp_dir().join(format!("review-{}.rack", std::process::id()));
    let mut source = Track::new(Sound::Keys);
    let fx = MasterEffect {
        id: "CLAP/probe".into(),
        name: "External instrument".into(),
        state: vec![111].into(),
        parameters: Arc::default(),
        wet: 55,
        bypass: false,
    };
    source.instrument = Some(fx.clone());
    source.note_channel = 14;
    source.external = vec![ExternalInsert::new(fx.clone()); MAX_EXTERNAL];
    source.external[9].mix.edit(16, Some(90));
    source.save_rack(&path).unwrap();
    for size in [[1050., 690.], [1440., 900.]] {
        let ctx = Context::default();
        let mut p = Project::demo();
        p.tracks[0].external.push(ExternalInsert::new(fx.clone()));
        p.tracks[0].instrument = Some(fx.clone());
        let mut a = Studio::new(p.clone(), false);
        press(&mut a, &ctx, egui::Key::F11, Modifiers::NONE);
        let tap = |a: &mut Studio, name| tap_label(a, &ctx, size, name);
        tap(&mut a, "Channel effect");
        tap(&mut a, "Close");
        a.select(4);
        let input = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, size.into())),
            events: vec![Event::PointerMoved(pos2(350., 185.))],
            dropped_files: vec![egui::DroppedFile {
                path: Some(path.clone()),
                ..Default::default()
            }],
            ..Default::default()
        };
        let _ = ctx.run(input, |ctx| a.tick(ctx));
        assert!(a.plugins.open);
        assert_eq!(a.track, 0);
        tap(&mut a, "Cancel");
        assert_eq!(a.project, p);
        assert!(a.undo.is_empty());
        a.review_rack(&path);
        tap(&mut a, "Instrument and MIDI output");
        tap(&mut a, "Apply rack");
        let mut expected = p.clone();
        expected.tracks[0].external = source.external.clone();
        assert_eq!(a.project, expected);
        assert_eq!(a.undo.len(), 1);
        assert!(a.channel_hosts.paths(&a.project)[0]
            .effects
            .iter()
            .all(Option::is_none));
        a.review_rack(&path);
        tap(&mut a, "External effects and wet automation");
        tap(&mut a, "Apply rack");
        expected.tracks[0].note_channel = 14;
        assert_eq!(a.project, expected);
        assert_eq!(a.undo.len(), 2);
        tap(&mut a, "Close");
        a.travel(false);
        a.travel(false);
        assert_eq!(a.project, p);
    }
    std::fs::remove_file(path).unwrap();
}

#[test]
fn routed_typing_keys_hold_chords_record_splits_and_release_through_modal_windows() {
    for size in [[1050., 690.], [1440., 900.]] {
        let c = Context::default();
        let mut p = Project::empty();
        p.midi_routes[0] = Some(6);
        p.midi_layers[0] = Some(MidiLayer {
            track: 7,
            split: Some(60),
        });
        let mut app = Studio::new(p.clone(), false);
        let mut audio = engine::Engine::new(engine::RATE, &p);
        app.live.dialog = true;
        tap_label(&mut app, &c, size, "Route typing keys");
        tap_label(&mut app, &c, size, "Close");
        assert_eq!(app.live.typing_octave, Some(3));
        assert!(app.undo.is_empty());
        let key = |key, pressed| Event::Key {
            key,
            physical_key: None,
            pressed,
            repeat: false,
            modifiers: Modifiers::NONE,
        };
        use egui::Key::{Comma, X, Z};
        frame(&mut app, &c, vec![key(Z, true), key(Comma, true)], size);
        capture(&mut app, &mut audio, 0, &[]);
        for _ in 0..2000 {
            audio.frame(&p, engine::Mode::Pattern(0), false);
        }
        assert!(audio.meters[6] > 0. && audio.meters[7] > 0.);
        app.live.dialog = true;
        frame(&mut app, &c, vec![key(Z, false), key(Comma, false)], size);
        capture(&mut app, &mut audio, 0, &[]);
        for _ in 0..engine::RATE {
            audio.frame(&p, engine::Mode::Pattern(0), false);
        }
        audio.meters.fill(0.);
        for _ in 0..256 {
            audio.frame(&p, engine::Mode::Pattern(0), false);
        }
        assert!(audio.meters[6] < 1e-6 && audio.meters[7] < 1e-6);
        app.live.dialog = false;
        app.begin_take(engine::RATE);
        frame(
            &mut app,
            &c,
            vec![key(Z, true), key(X, true), key(Comma, true)],
            size,
        );
        capture(&mut app, &mut audio, 0, &[[0x90, 48, 67]]);
        capture(&mut app, &mut audio, 1, &[[0x80, 48, 0]]);
        frame(&mut app, &c, vec![key(Z, false), key(X, false)], size);
        capture(&mut app, &mut audio, 2, &[]);
        frame(&mut app, &c, vec![key(Comma, false)], size);
        capture(&mut app, &mut audio, 4, &[]);
        app.finish_take();
        let notes = &app.project.patterns[0].notes;
        assert_eq!(notes.len(), 4);
        for (track, pitch, velocity, len) in [
            (6, 48, 67, 1),
            (6, 48, 100, 2),
            (6, 50, 100, 2),
            (7, 60, 100, 4),
        ] {
            assert!(notes.contains(&Note {
                velocity,
                ..Note::new(track, 0, pitch, len)
            }));
        }
        app.travel(false);
        assert_eq!(app.project, p);
        app.reset(p, None);
        assert_eq!(app.live.typing_octave, None);
    }
}

#[cfg(windows)]
#[test]
fn windows_sample_browser_search_preview_add_replace_and_cancel_at_both_sizes() {
    use egui::Key::*;
    use std::fs;
    use std::time::Instant;
    let folder = std::env::temp_dir().join(format!("music-library-{}", std::process::id()));
    let sub = folder.join("Crate A");
    fs::create_dir_all(&sub).unwrap();
    let wav = sub.join("Ocean Hat.WAV");
    let mut writer = hound::WavWriter::create(
        &wav,
        hound::WavSpec {
            channels: 1,
            sample_rate: 44100,
            bits_per_sample: 16,
            sample_format: hound::SampleFormat::Int,
        },
    )
    .unwrap();
    for _ in 0..4000 {
        writer.write_sample(1500_i16).unwrap();
    }
    writer.finalize().unwrap();
    let invalid = folder.join("Broken.wav");
    fs::write(&invalid, b"not wave audio").unwrap();
    let ignored = folder.join("Broken.wav.txt");
    fs::write(&ignored, []).unwrap();

    for size in [[1050., 690.], [1280., 820.]] {
        let c = Context::default();
        let mut a = Studio::new(Project::empty(), false);
        a.project.tracks[0].pan = -28;
        a.project.patterns[0].notes.push(Note::new(0, 0, 36, 2));
        let p = a.project.clone();
        let key = |a: &mut Studio, key, modifiers| {
            for pressed in [true, false] {
                frame(
                    a,
                    &c,
                    vec![Event::Key {
                        key,
                        physical_key: None,
                        pressed,
                        repeat: false,
                        modifiers,
                    }],
                    size,
                );
            }
        };
        let settle = |a: &mut Studio| {
            let time = Instant::now();
            while a.samples.reading() {
                assert!(
                    time.elapsed() < Duration::from_secs(5),
                    "{}",
                    a.samples.status()
                );
                frame(a, &c, vec![], size);
                std::thread::sleep(Duration::from_millis(2));
            }
        };
        frame(&mut a, &c, vec![], size);
        key(&mut a, F8, Modifiers::SHIFT);
        a.samples.start(folder.clone());
        settle(&mut a);
        assert!(a.picker.is_some());
        assert_eq!(a.samples.count(), 2);
        key(&mut a, Enter, Modifiers::NONE);
        settle(&mut a);
        assert!(a.samples.status().contains("Cannot load WAV"));
        assert!(a.undo.is_empty() && !a.dirty && a.picker.is_some());
        frame(&mut a, &c, vec![Event::Text("CRATE hat".into())], size);
        assert_eq!(a.samples.count(), 1);
        key(&mut a, ArrowDown, Modifiers::NONE);
        settle(&mut a);
        assert_eq!(a.samples.current().unwrap().name, "Ocean Hat");
        assert!(a.undo.is_empty() && !a.dirty);
        key(&mut a, Escape, Modifiers::NONE);
        assert!(a.picker.is_none() && a.samples.current().is_none());
        assert_eq!(a.project, p);
        key(&mut a, F8, Modifiers::SHIFT);
        key(&mut a, Enter, Modifiers::SHIFT);
        settle(&mut a);
        assert!(a.picker.is_none());
        assert_eq!(a.project.tracks[0].pan, -28);
        assert_eq!(a.project.tracks[0].sound, Sound::Sample);
        assert_eq!(
            a.project.patterns[0].notes[0].key,
            a.project.tracks[0].root()
        );
        assert_eq!(a.undo.len(), 1);
        a.travel(false);
        assert_eq!(a.project, p);
        key(&mut a, F8, Modifiers::SHIFT);
        key(&mut a, Enter, Modifiers::NONE);
        settle(&mut a);
        assert_eq!(a.project.tracks.len(), p.tracks.len() + 1);
        assert_eq!(a.project.tracks[a.track].name, "Ocean Hat");
        assert_eq!(a.undo.len(), 1);
        a.travel(false);
        assert_eq!(a.project, p);
        a.project.tracks.resize(MAX_TRACKS, Track::new(Sound::Keys));
        key(&mut a, F8, Modifiers::SHIFT);
        key(&mut a, Enter, Modifiers::NONE);
        assert!(a.picker.is_some() && a.undo.is_empty());
        // A full rack still permits direct placement. A copy at the faster
        // tempo needs more steps but shares the embedded audio.
        a.project.tempos.push(Tempo { step: 16, bpm: 200 });
        let full = a.project.clone();
        key(&mut a, Enter, Modifiers::COMMAND);
        settle(&mut a);
        assert!(a.view == View::Playlist && a.picker.is_some());
        key(&mut a, Escape, Modifiers::NONE);
        assert!(a.picker.is_none() && a.undo.is_empty());
        assert_eq!(a.project, full);
        key(&mut a, F8, Modifiers::SHIFT);
        key(&mut a, Enter, Modifiers::COMMAND);
        settle(&mut a);
        let place = |a: &mut Studio, step: usize, modifiers| {
            let pos = pos2(321. + (step as f32 + 0.4) * (size[0] - 341.) / 128., 240.);
            for pressed in [true, false] {
                let input = RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, size.into())),
                    modifiers,
                    events: vec![
                        Event::PointerMoved(pos),
                        Event::PointerButton {
                            pos,
                            button: PointerButton::Primary,
                            pressed,
                            modifiers,
                        },
                    ],
                    ..Default::default()
                };
                let _ = c.run(input, |ctx| a.tick(ctx));
            }
        };
        place(&mut a, 0, Modifiers::SHIFT);
        assert_eq!(a.project.audio_clips[0].steps, 1);
        let first = a.project.clone();
        place(&mut a, 0, Modifiers::NONE);
        assert_eq!(a.project, first);
        assert!(a.picker.is_some() && a.undo.len() == 1);
        place(&mut a, 16, Modifiers::NONE);
        assert!(a.picker.is_none() && a.undo.len() == 2);
        assert_eq!(a.project.audio_sources.len(), 1);
        assert_eq!(
            a.project.audio_clips[1],
            AudioClip::new(0, a.track, 0, 16, 2)
        );
        assert_eq!(a.project.tracks, full.tracks);
        a.project.validate().unwrap();
        a.travel(false);
        assert_eq!(a.project, first);
        a.travel(false);
        assert_eq!(a.project, full);
    }
    for path in [wav, invalid, ignored] {
        fs::remove_file(path).unwrap();
    }
    fs::remove_dir(sub).unwrap();
    fs::remove_dir(folder).unwrap();
}

#[cfg(windows)]
#[test]
fn windows_project_history_and_save_version_keep_the_right_file_at_both_sizes() {
    use egui::Key::*;
    use std::fs;
    let folder = std::env::temp_dir().join(format!("music-versions-ui-{}", std::process::id()));
    fs::create_dir(&folder).unwrap();
    let first = folder.join("Song.music");
    let v2 = folder.join("Song - v002.music");
    let original = Project::demo();
    original.save(&first).unwrap();
    for size in [[1050., 690.], [1280., 820.]] {
        let mut a = Studio::new(Project::empty(), false);
        a.pending_drop = Some(first.clone());
        a.run(Action::Load);
        let ctx = Context::default();
        frame(&mut a, &ctx, vec![], size);
        let chord = |a: &mut Studio, key, modifiers| {
            let events = [true, false]
                .into_iter()
                .map(|pressed| Event::Key {
                    key,
                    physical_key: None,
                    pressed,
                    repeat: false,
                    modifiers: if pressed { modifiers } else { Modifiers::NONE },
                })
                .collect();
            frame(a, &ctx, events, size);
        };
        let open = Modifiers::COMMAND | Modifiers::SHIFT;
        a.before();
        a.project.tempo = 159;
        let edited = a.project.clone();
        chord(&mut a, S, Modifiers::COMMAND | Modifiers::ALT);
        assert!(!a.dirty && a.path.as_ref() == Some(&v2), "{}", a.status);
        assert_eq!(Project::load(&v2).unwrap(), edited);
        assert_eq!(Project::load(&first).unwrap(), original);
        a.before();
        a.project.tempo = 135;
        chord(&mut a, O, open);
        assert!(a.history_open());
        chord(&mut a, Z, Modifiers::COMMAND);
        assert_eq!(a.project.tempo, 135);
        chord(&mut a, ArrowDown, Modifiers::NONE);
        chord(&mut a, Enter, Modifiers::NONE);
        assert!(matches!(a.confirm, Some(Action::Load)));
        assert_eq!(a.pending_drop.as_ref(), Some(&first));
        assert!(a.dirty && !a.history_open());
        a.run(Action::Load);
        assert_eq!(a.project, original);
        assert!(a.undo.is_empty());
        chord(&mut a, O, open);
        frame(&mut a, &ctx, vec![Event::Text("v002".into())], size);
        chord(&mut a, Enter, Modifiers::SHIFT);
        assert!(a.dirty && a.path.is_none() && a.project == edited);
        fs::remove_file(&v2).unwrap();
        chord(&mut a, O, open);
        chord(&mut a, ArrowDown, Modifiers::NONE);
        chord(&mut a, Enter, Modifiers::NONE);
        assert!(matches!(a.confirm, Some(Action::Load)));
        a.run(Action::Load);
        assert!(a.status.contains("Open failed"));
        assert!(a.dirty && a.path.is_none() && a.project == edited);
        chord(&mut a, O, open);
        chord(&mut a, Escape, Modifiers::NONE);
        assert!(!a.history_open() && a.pending_drop.is_none());
    }
    fs::remove_file(first).unwrap();
    fs::remove_dir(folder).unwrap();
}

#[cfg(windows)]
#[test]
fn windows_deferred_recovery_rechecks_the_lock_and_preserves_a_dirty_editor() {
    use std::fs;
    let dir = std::env::temp_dir().join(format!("music-restore-{}", std::process::id()));
    let mut a = Studio::new(Project::empty(), false);
    a.recovery = Some(recovery::Recovery::new(&dir).unwrap());
    let file = dir.join("snapshot-test.music");
    let p = Project::demo();
    p.save(&file).unwrap();
    a.before();
    a.project.tempo = 111;
    let c = Context::default();
    let choose = |a: &mut Studio| {
        press(a, &c, egui::Key::O, Modifiers::COMMAND | Modifiers::SHIFT);
        press(a, &c, egui::Key::Enter, Modifiers::NONE);
        assert!(matches!(a.confirm, Some(Action::RestoreDraft)));
    };
    choose(&mut a);
    let mut second = recovery::Recovery::new(&dir).unwrap();
    assert_eq!(second.recover(file.clone()).unwrap(), p);
    a.run(Action::RestoreDraft);
    assert!(a.dirty && a.project.tempo == 111 && a.undo.len() == 1);
    assert!(a.status.contains("Cannot restore"));
    drop(second);
    fs::write(&file, b"broken snapshot").unwrap();
    choose(&mut a);
    a.run(Action::RestoreDraft);
    assert!(a.dirty && a.project.tempo == 111 && a.undo.len() == 1);
    p.save(&file).unwrap();
    choose(&mut a);
    a.run(Action::RestoreDraft);
    assert!(a.dirty && a.path.is_none() && a.project == p);
    assert!(a.undo.is_empty() && file.exists());
    a.clear_recovery();
    drop(a);
    assert_eq!(fs::read_dir(&dir).unwrap().count(), 0);
    fs::remove_dir(dir).unwrap();
}
