#![cfg(any(windows, target_os = "linux"))]
use music_project::{host::*, model::*};
use std::path::{Path, PathBuf};
fn app() -> &'static Path {
    static PATH: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();
    PATH.get_or_init(|| {
        std::env::var_os("MUSIC_TEST_EXE")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from(env!("CARGO_BIN_EXE_music-project")))
    })
}
fn fixture(name: &str) -> PathBuf {
    std::env::var_os("MUSIC_TEST_FIXTURES")
        .map(PathBuf::from)
        .unwrap_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("target/host-fixtures"))
        .join(name)
}
fn run(name: &str, fx: Option<MasterEffect>) -> Session {
    Session::spawn(app(), &fixture(name), 48000, fx).unwrap()
}

#[test]
#[ignore = "Use scripts/test-host.ps1 or scripts/test-linux.sh"]
fn external_stereo_processors_and_clap_state() {
    let mut block = [[0.; 2]; BLOCK];
    block[0] = [0.75, -0.25];
    let mut vst = run("gain.vst3", None);
    assert_eq!(vst.process(&block, false).unwrap(), block);
    let mut clap = run("probe.clap", None);
    assert_eq!(clap.info.latency, 2);
    assert_eq!(&*clap.info.effect.state, &[50]);
    let output = clap.process(&block, false).unwrap();
    assert_eq!(output[2], [0.375, -0.125]);
    let mut effect = clap.info.effect.clone();
    effect.state = vec![25].into();
    let mut restored = run("probe.clap", Some(effect.clone()));
    assert_eq!(
        restored.process(&block, false).unwrap()[2],
        [0.1875, -0.0625]
    );
    assert!(Session::spawn(app(), &fixture("gain.vst3"), 48000, Some(effect)).is_err());
}
#[test]
#[ignore = "Use scripts/test-host.ps1 or scripts/test-linux.sh"]
fn crash_and_timeout_leave_daw_alive_and_recovery_works() {
    let block = [[0.25; 2]; BLOCK];
    for module in ["exit.clap", "stall.clap"] {
        let start = std::time::Instant::now();
        let mut plugin = run(module, None);
        assert!(plugin.process(&block, false).is_err());
        assert!(start.elapsed().as_secs() < 15);
        let mut recovered = run("probe.clap", Some(plugin.info.effect.clone()));
        assert_eq!(recovered.process(&block, false).unwrap()[2], [0.125; 2]);
    }
}

#[test]
#[ignore = "Use scripts/test-host.ps1 or scripts/test-linux.sh"]
fn bounce_preserves_timing_and_a_crash_never_replaces_the_destination() {
    use music_project::engine::{self, Engine, Mode, RATE};
    let mut project = Project::empty();
    project.tempo = 240;
    project.patterns[0].notes.push(Note::new(0, 0, 36, 1));
    let mut config = run("probe.clap", None).info.effect.clone();
    config.wet = 50;
    config.state = vec![25].into();
    project.master_fx = Some(config.clone());
    let file = fixture("insert.music");
    project.save(&file).unwrap();
    let project = Project::load(&file).unwrap();
    let path = fixture("processed.wav");
    let mode = Mode::Pattern(0);
    let load = |name| Some(run(name, project.master_fx.clone()));
    engine::export_with_effect(&project, mode, &path, load("probe.clap")).unwrap();
    let mut rendered = hound::WavReader::open(&path).unwrap();
    assert_eq!(rendered.duration(), RATE);
    let mut e = Engine::new(RATE, &project);
    let mut values = rendered.samples::<i16>();
    for _ in 0..RATE {
        for x in e.frame(&project, mode, true) {
            let want = (x * 0.625 * 32760.).round() as i16;
            assert!(values.next().unwrap().unwrap().abs_diff(want) <= 1);
        }
    }
    drop(rendered);
    let reference = std::fs::read(&path).unwrap();
    let folder = engine::export_stems_with_effect(
        &project,
        mode,
        path.parent().unwrap(),
        load("probe.clap"),
        |_| true,
    )
    .unwrap();
    assert_eq!(std::fs::read(folder.join("00 Mix.wav")).unwrap(), reference);
    for file in ["00 Mix.wav", "01 Deep Kick.wav", "FX Echo.wav"] {
        std::fs::remove_file(folder.join(file)).unwrap();
    }
    std::fs::remove_dir(folder).unwrap();
    assert!(engine::export_with_effect(&project, mode, &path, load("exit.clap")).is_err());
    assert_eq!(reference, std::fs::read(&path).unwrap());
    assert!(engine::export(&project, mode, &path).is_err());
    assert_eq!(reference, std::fs::read(&path).unwrap());
    let mut vst = project.clone();
    let host = run("gain.vst3", None);
    vst.master_fx = Some(host.info.effect.clone());
    engine::export_with_effect(&vst, mode, &path, Some(host)).unwrap();
    let dry = fixture("dry.wav");
    vst.master_fx = None;
    engine::export(&vst, mode, &dry).unwrap();
    assert_eq!(std::fs::read(&path).unwrap(), std::fs::read(&dry).unwrap());
    for name in [file, path, dry] {
        std::fs::remove_file(name).unwrap();
    }
}
#[test]
#[ignore = "Use scripts/test-host.ps1 or scripts/test-linux.sh"]
fn live_bridge_aligns_wet_and_dry_resets_and_falls_back_on_failure() {
    use std::{thread, time::Duration};
    let (mut bridge, meter) = Live::new(run("probe.clap", None), 512);
    for _ in 0..2 {
        bridge.reset();
        for i in 0..meter.latency + 128 {
            if i % BLOCK == 0 {
                thread::sleep(Duration::from_millis(12));
            }
            let sample = if i == 0 { [0.75, -0.5] } else { [0.; 2] };
            let value = bridge.process(sample, 50);
            if i == meter.latency {
                assert_eq!(value, [0.5625, -0.375]);
            } else {
                assert_eq!(value, [0.; 2]);
            }
        }
        assert!(!meter.failed());
    }
    let (mut dead, status) = Live::new(run("exit.clap", None), 512);
    for _ in 0..BLOCK {
        dead.process([0.25; 2], 100);
    }
    for _ in 0..100 {
        if status.failed() {
            break;
        }
        thread::sleep(Duration::from_millis(20));
    }
    assert!(status.failed());
    for _ in 0..status.latency {
        dead.process([0.25; 2], 100);
    }
    assert_eq!(dead.process([0.; 2], 100), [0.25; 2]);
}

#[test]
#[ignore = "Use scripts/test-host.ps1 or scripts/test-linux.sh"]
fn native_parent_opens_an_embedded_clap_editor_and_recalls_edited_gain() {
    let cancel = std::sync::atomic::AtomicBool::new(false);
    let preset = run("probe.clap", None).edit(true, &cancel).unwrap();
    assert_eq!(&*preset.state, &[75]);
    let mut session = run("probe.clap", Some(preset));
    assert_eq!(
        session.process(&[[1., -1.]; BLOCK], false).unwrap()[2],
        [0.75, -0.75]
    );
    assert!(run("gain.vst3", None).edit(true, &cancel).is_err());
}

#[test]
#[ignore = "Use scripts/test-host.ps1 or scripts/test-linux.sh"]
fn diagnostic_stdout_is_separate_from_host_audio() {
    let mut fx = run("noisy.clap", None);
    let mut block = [[0.; 2]; BLOCK];
    block[0] = [0.25, -0.75];
    for _ in 0..8 {
        let result = fx.process(&block, false).unwrap();
        assert_eq!(result[2], [0.125, -0.375]);
        assert_eq!(result[3..], block[3..]);
    }
}

#[test]
#[ignore = "Use scripts/test-host.ps1 or scripts/test-linux.sh"]
fn helper_ends_when_the_daw_exits_without_cleanup() {
    use std::io::{BufRead, BufReader, Read, Write};
    #[cfg(windows)]
    use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
    use std::process::{Command, Stdio};
    #[cfg(windows)]
    use windows_sys::Win32::{Foundation::WAIT_OBJECT_0, System::Threading::*};

    const ROLE: &str = "MUSIC_PROJECT_TEST_OWNER";
    if std::env::var_os(ROLE).is_some() {
        // This fixture blocks for ten seconds in its destructor on EOF.
        let session = run("hold.clap", None);
        println!("host-pid={}", session.process_id());
        std::io::stdout().flush().unwrap();
        let _ = std::io::stdin().read(&mut [0]);
        std::process::exit(0);
    }
    let mut owner = Command::new(std::env::current_exe().unwrap())
        .args([
            "--exact",
            "helper_ends_when_the_daw_exits_without_cleanup",
            "--ignored",
            "--nocapture",
        ])
        .env(ROLE, "1")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let pid = BufReader::new(owner.stdout.take().unwrap())
        .lines()
        .map_while(Result::ok)
        .find_map(|line| line.split_once("host-pid=")?.1.parse::<u32>().ok())
        .expect("helper started");
    #[cfg(windows)]
    let handle = unsafe {
        let raw = OpenProcess(PROCESS_SYNCHRONIZE, 0, pid);
        assert!(!raw.is_null());
        OwnedHandle::from_raw_handle(raw)
    };
    drop(owner.stdin.take());
    assert!(owner.wait().unwrap().success());
    #[cfg(windows)]
    assert_eq!(
        unsafe { WaitForSingleObject(handle.as_raw_handle(), 2500) },
        WAIT_OBJECT_0,
        "orphan helper"
    );
    #[cfg(target_os = "linux")]
    {
        let started = std::time::Instant::now();
        while let Ok(stat) = std::fs::read_to_string(format!("/proc/{pid}/stat")) {
            if stat
                .rsplit_once(") ")
                .is_some_and(|(_, fields)| fields.starts_with("Z "))
            {
                break;
            }
            assert!(
                started.elapsed() < std::time::Duration::from_millis(2500),
                "orphan helper"
            );
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
    }
}

#[test]
#[ignore = "Use scripts/test-host.ps1 or scripts/test-linux.sh"]
fn editorless_vst3_gain_is_editable_portable_and_rendered() {
    use music_project::engine::{self, Engine, Mode, RATE};
    let plugin = run("gain.vst3", None);
    let mut fx = plugin.info.effect.clone();
    assert!(fx.state.is_empty());
    let controls = plugin.controls().unwrap();
    assert_eq!(controls.len(), 1);
    let gain = &controls[0];
    assert_eq!(gain.name, "Gain");
    assert_eq!(gain.value, 1.);
    fx.parameters = vec![EffectValue {
        id: gain.id,
        normalized: 0.25,
    }]
    .into();
    let mut p = Project::empty();
    p.tempo = 240;
    p.patterns[0].notes.push(Note::new(0, 0, 36, 1));
    p.master_fx = Some(fx.clone());
    let path = fixture("vst-gain.music");
    p.save(&path).unwrap();
    let p = Project::load(&path).unwrap();
    assert_eq!(p.master_fx, Some(fx.clone()));
    let load = || run("gain.vst3", p.master_fx.clone());
    assert_eq!(load().controls().unwrap()[0].value, 0.25);
    let mut restored = load();
    for reset in [false, false, true, false] {
        assert_eq!(
            restored.process(&[[0.8, -0.5]; BLOCK], reset).unwrap(),
            [[0.2, -0.125]; BLOCK]
        );
    }
    let file = fixture("gain-reference.wav");
    let mode = Mode::Pattern(0);
    assert!(engine::export_with_effect(&p, mode, &file, Some(run("gain.vst3", None))).is_err());
    engine::export_with_effect(&p, mode, &file, Some(load())).unwrap();
    let mut reader = hound::WavReader::open(file).unwrap();
    let mut pcm = reader.samples::<i16>();
    let mut synth = Engine::new(RATE, &p);
    for _ in 0..RATE {
        for sample in synth.frame(&p, mode, true) {
            let want = (sample * 0.25 * 32760.).round() as i16;
            assert!(pcm.next().unwrap().unwrap().abs_diff(want) <= 1);
        }
    }
    fx.parameters = vec![EffectValue {
        id: 1234,
        normalized: 0.1,
    }]
    .into();
    assert!(Session::spawn(app(), &fixture("gain.vst3"), 48000, Some(fx)).is_err());
}

#[test]
#[ignore = "Use scripts/test-host.ps1 or scripts/test-linux.sh"]
fn note_offsets_velocity_channel_release_and_reset() {
    for name in ["notes.vst3", "notes.clap", "midi.clap"] {
        let mut s = Session::instrument(app(), &fixture(name), 48000, None).unwrap();
        let on = NoteEvent {
            offset: 17,
            channel: 12,
            key: 60,
            velocity: 87,
        };
        let off = NoteEvent {
            offset: 237,
            velocity: 0,
            ..on
        };
        let silent = [[0.; 2]; BLOCK];
        assert!(s.process_notes(&silent, false, &[off, on]).is_err());
        assert!(s
            .process_notes(&silent, false, &[NoteEvent { channel: 16, ..on }])
            .is_err());
        let block = s.process_notes(&silent, false, &[on, off]).unwrap();
        for (i, pair) in block.into_iter().enumerate() {
            assert_eq!(
                pair,
                if (17..237).contains(&i) {
                    [87. / 127., 0.75]
                } else {
                    [0.; 2]
                },
                "{name} at {i}"
            );
        }
        s.process_notes(&silent, false, &[on]).unwrap();
        assert_eq!(s.process(&silent, false).unwrap()[0], [87. / 127., 0.75]);
        assert_eq!(s.process(&silent, true).unwrap(), silent);
        assert!(Session::spawn(app(), &fixture(name), 48000, None).is_err());
    }
    for name in ["gain.vst3", "probe.clap"] {
        assert!(Session::instrument(app(), &fixture(name), 48000, None).is_err());
    }
}

fn channel_project(module: &str) -> (Project, Vec<Paths>) {
    let mut p = Project::empty();
    p.tempo = 240;
    let mut paths = vec![Paths::default(); p.tracks.len()];
    let instrument = fixture(module);
    p.tracks[0].instrument = Some(
        Session::instrument(app(), &instrument, 48000, None)
            .unwrap()
            .info
            .effect
            .clone(),
    );
    p.tracks[0].note_channel = 8;
    let mut fx = run("probe.clap", None).info.effect.clone();
    fx.state = vec![25].into();
    fx.wet = 50;
    p.tracks[0].external.push(ExternalInsert::new(fx));
    paths[0] = Paths {
        instrument: Some(instrument),
        effects: vec![Some(fixture("probe.clap"))],
    };
    p.arrangement[0][0] = Some(0);
    p.patterns[0].notes.push(Note {
        velocity: 127,
        ..Note::new(0, 1, 60, 2)
    });
    (p, paths)
}

#[cfg(windows)]
#[test]
#[ignore = "Use scripts/test-host.ps1"]
fn playlist_loop_wav_trims_after_channel_and_master_compensation() {
    use music_project::engine::{self, Mode, RATE};
    let (mut p, paths) = channel_project("notes.vst3");
    p.master_fx = Some(run("probe.clap", None).info.effect.clone());
    p.tempos.push(Tempo { step: 13, bpm: 217 });
    p.arrangement[0][1] = Some(0);
    p.arrangement[0][2] = Some(0);
    let master = || Some(run("probe.clap", p.master_fx.clone()));
    let hosts = || Some(Channels::open(app(), &p, &paths, RATE).unwrap());
    let file = fixture("loop-compensation.wav");
    let pcm = || {
        hound::WavReader::open(&file)
            .unwrap()
            .into_samples::<i16>()
            .map(Result::unwrap)
            .collect::<Vec<_>>()
    };
    engine::export_with_channels(&p, Mode::Song, &file, master(), hosts()).unwrap();
    let full = pcm();
    engine::export_song_range(&p, (1, 2), &file, master(), hosts()).unwrap();
    let selected = pcm();
    let at = |step| engine::song_boundary(step, RATE, &p) as usize * 2;
    assert!(selected.iter().any(|&v| v != 0));
    assert!(selected == full[at(16)..at(32)]);
    let captured =
        engine::resample_mix(&p, Mode::Song, Some((1, 2)), master(), hosts(), |_| true).unwrap();
    assert!(captured.pcm.iter().eq(selected.iter().step_by(2)));
    assert!(captured.right.iter().eq(selected.iter().skip(1).step_by(2)));
    assert!(engine::resample_mix(&p, Mode::Song, Some((1, 2)), None, hosts(), |_| true).is_err());
    assert!(engine::export_song_range(&p, (1, 2), &file, None, hosts()).is_err());
    assert!(pcm() == selected);
    assert!(engine::export_song_range(&p, (1, 2), &file, master(), None).is_err());
    assert!(pcm() == selected);
    std::fs::remove_file(file).unwrap();
}

#[test]
#[cfg(windows)]
#[ignore = "Use scripts/test-host.ps1"]
fn timed_rolls_on_last_lane_reach_vst3_and_clap_at_exact_frames() {
    use music_project::engine::{self, Mode, RATE};
    for module in ["notes.vst3", "notes.clap"] {
        let (mut p, paths) = channel_project(module);
        p.arrangement.swap(0, LANES - 1);
        let note = &mut p.patterns[0].notes[0];
        note.hits = 3;
        note.delay_ticks = 2;
        let file = fixture("timed-host.wav");
        let hosts = Channels::open(app(), &p, &paths, RATE).unwrap();
        engine::export_with_channels(&p, Mode::Song, &file, None, Some(hosts)).unwrap();
        // The probe holds its velocity and channel on L/R. With 3000 frames
        // per step the first hit starts 250 frames late. A wrong off/on
        // order at either retrigger would silence the rest of the gate.
        let mut reference = Project::empty();
        reference.tempo = p.tempo;
        let mut wav = Track::new(Sound::Sample);
        let held = |level| {
            let mut pcm = vec![level; 6000];
            pcm[..250].fill(0);
            pcm
        };
        wav.sample = Some(
            Sample {
                rate: RATE,
                pcm: held(20480),
                right: held(10240),
            }
            .into(),
        );
        reference.place_audio(wav, 0, 0, 1, 2).unwrap();
        let expected = fixture("timed-reference.wav");
        engine::export(&reference, Mode::Song, &expected).unwrap();
        let data = std::fs::read(&file).unwrap();
        let other = std::fs::read(&expected).unwrap();
        assert!(
            data == other,
            "{module} first mismatch at {:?}",
            data.iter().zip(other).position(|(a, b)| *a != b)
        );
    }
}

#[test]
#[ignore = "Use scripts/test-host.ps1 or scripts/test-linux.sh"]
fn channel_instrument_to_group_automation_stems_and_safe_reopen() {
    use music_project::engine::{self, Mode, RATE};
    for module in ["notes.vst3", "notes.clap"] {
        let (mut p, paths) = channel_project(module);
        p.tracks[0].output = Some(1);
        p.tracks[1].name = "Bus".into();
        p.tracks[1].chain.push(EffectSlot::new(Processor::Drive));
        p.tracks[1].chain[0].mix_lane.edit(3, Some(12));
        p.tracks[0].level_lane.edit(2, Some(48));
        p.tracks[0].pan_lane.edit(3, Some(60));
        p.patterns[0].notes.push(Note::new(2, 2, 60, 2));
        p.tracks[2].output = Some(1);
        p.master_fx = Some(run("probe.clap", None).info.effect.clone());
        let project = fixture("channel.music");
        p.save(&project).unwrap();
        assert!(!std::fs::read_to_string(&project)
            .unwrap()
            .contains("host-fixtures"));
        let loaded = Project::load(&project).unwrap();
        assert_eq!(loaded, p);
        let master = || Some(run("probe.clap", p.master_fx.clone()));
        let hosts = || Some(Channels::open(app(), &loaded, &paths, RATE).unwrap());
        let file = fixture("channel.wav");
        engine::export_with_channels(&loaded, Mode::Song, &file, master(), hosts()).unwrap();
        let data = std::fs::read(&file).unwrap();
        // Equivalent stereo test pulse: velocity 127 and channel 8, 50% wet at gain 0.25.
        let mut reference = loaded.clone();
        reference.tracks[0].instrument = None;
        reference.tracks[0].external.clear();
        reference.patterns[0].notes.remove(0);
        let mut wav = Track::new(Sound::Sample);
        wav.sample = Some(
            Sample {
                rate: RATE,
                pcm: vec![20480; 6000],
                right: vec![10240; 6000],
            }
            .into(),
        );
        reference.place_audio(wav, 0, 1, 1, 2).unwrap();
        let expected = fixture("channel-reference.wav");
        engine::export_with_effect(&reference, Mode::Song, &expected, master()).unwrap();
        let compare = |path: &Path| {
            let other = std::fs::read(path).unwrap();
            assert!(
                data == other,
                "{module}, first difference at {:?}",
                data.iter().zip(other).position(|(a, b)| *a != b)
            );
        };
        compare(&expected);
        let folder = engine::export_stems_with_channels(
            &loaded,
            Mode::Song,
            file.parent().unwrap(),
            master(),
            hosts(),
            |_| true,
        )
        .unwrap();
        compare(&folder.join("00 Mix.wav"));
        let stem = folder.join("02 Bus.wav");
        let mut reader = hound::WavReader::open(&stem).unwrap();
        assert_eq!(
            reader.samples::<f32>().position(|v| v.unwrap() != 0.),
            Some(6000)
        );
        drop(reader);
        for name in ["00 Mix.wav", "02 Bus.wav", "FX Echo.wav"] {
            std::fs::remove_file(folder.join(name)).unwrap();
        }
        std::fs::remove_dir(folder).unwrap();
        assert!(Channels::open(app(), &loaded, &[], RATE).is_err());
        assert!(engine::export_with_effect(&loaded, Mode::Song, &file, master()).is_err());
        compare(&file);
        let mut broken = paths;
        broken[0].effects[0] = Some(fixture("exit.clap"));
        let channels = Channels::open(app(), &loaded, &broken, RATE).unwrap();
        assert!(
            engine::export_with_channels(&loaded, Mode::Song, &file, master(), Some(channels))
                .is_err()
        );
        compare(&file);
        for path in [file, expected, project] {
            std::fs::remove_file(path).unwrap();
        }
    }
}

#[test]
#[ignore = "Use scripts/test-host.ps1 or scripts/test-linux.sh"]
fn channel_live_monitor_tracks_note_off_reset_and_latency() {
    use music_project::engine::{Engine, LiveChannels, Mode, RATE};
    let (p, paths) = channel_project("midi.clap");
    let (bank, monitors) =
        LiveChannels::prepare(Channels::open(app(), &p, &paths, RATE).unwrap(), 512);
    let latency = bank.latency;
    let m = monitors[0].as_ref().unwrap();
    let mut e = Engine::new(RATE, &p);
    e.replace_channels(Some(bank));
    e.reset(&p, 0);
    for pass in 0..2 {
        e.monitor(&p, 0, 3, 61, 127);
        for i in 0..latency + BLOCK * 3 {
            if pass == 0 && i == BLOCK + 91 {
                e.monitor(&p, 4, 3, 61, 0);
            }
            let sample = e.frame(&p, Mode::Song, false);
            if i < latency {
                assert_eq!(sample, [0.; 2]);
            }
            if pass == 0 && i > latency + BLOCK + 125 {
                assert!(
                    sample.iter().all(|v| v.abs() < 1e-12),
                    "filter tail {sample:?}"
                );
            }
            if i == latency || pass == 1 && i == latency + BLOCK + 125 {
                assert!(sample[0] > 0.1 && sample[1] > 0.04);
            }
            if (i + 1) % BLOCK == 0 {
                let start = std::time::Instant::now();
                while m.completed() < (pass * (latency / BLOCK + 3) + ((i + 1) / BLOCK)) {
                    assert!(!m.failed() && start.elapsed().as_secs() < 3);
                    std::thread::sleep(std::time::Duration::from_millis(1));
                }
            }
        }
        e.reset(&p, 0);
    }
    for _ in 0..latency + BLOCK {
        assert_eq!(e.frame(&p, Mode::Song, false), [0.; 2]);
    }
    assert!(!m.failed());
}

#[test]
#[ignore = "Use scripts/test-host.ps1 or scripts/test-linux.sh"]
fn channel_crash_keeps_the_instrument_and_remaining_inserts_live_until_retry() {
    use music_project::engine::{Engine, LiveChannels, Mode, RATE};
    use std::time::{Duration, Instant};
    let (mut p, mut paths) = channel_project("notes.clap");
    p.tracks[1].instrument = Some(
        Session::instrument(app(), &fixture("notes.vst3"), RATE, None)
            .unwrap()
            .info
            .effect
            .clone(),
    );
    paths[1].instrument = Some(fixture("notes.vst3"));
    let mut next = p.tracks[0].external[0].clone();
    next.effect.wet = 100;
    next.effect.state = vec![50].into();
    p.tracks[0].external.push(next);
    paths[0].effects.push(Some(fixture("probe.clap")));
    let mut e = Engine::new(RATE, &p);
    for crash in [true, false] {
        paths[0].effects[0] = Some(fixture(if crash { "exit.clap" } else { "probe.clap" }));
        let (channels, issues) = Channels::available(app(), &p, &paths, RATE);
        assert!(issues.is_empty());
        assert!(
            !channels.matches(&p, RATE),
            "partial playback bank must never be accepted for export"
        );
        let (bank, m) = LiveChannels::prepare(channels, 512);
        let latency = bank.latency;
        e.replace_channels(Some(bank));
        e.reset(&p, 0);
        for i in 0..2 {
            e.monitor(&p, i, i as u8, 62, 100);
        }
        let mut active = false;
        for block in 0..(latency / BLOCK + 3) {
            for _ in 0..BLOCK {
                active |= e.frame(&p, Mode::Song, false)[0] > 0.01;
            }
            let start = Instant::now();
            while m
                .iter()
                .flatten()
                .any(|monitor| !monitor.failed() && monitor.completed() <= block)
            {
                assert!(start.elapsed() < Duration::from_secs(3));
                std::thread::sleep(Duration::from_millis(1));
            }
        }
        assert!(active);
        let channel = m[0].as_ref().unwrap();
        assert!(!channel.failed());
        assert_eq!(
            channel.next_issue().map(|issue| issue.stage),
            crash.then_some(Stage::Insert(0))
        );
        assert!(
            channel.next_issue().is_none(),
            "a failed stage should only report once"
        );
        assert!(!m[1].as_ref().unwrap().failed());
        // Both channels play velocity 100. The failed slot passes dry
        // and the surviving insert halves it. A retry restores 62.5% gain.
        let expected = if crash { 0.5 } else { 0.3125 };
        assert!(e.meters[1] > 0.);
        assert!((e.meters[0] / e.meters[1] - expected).abs() < 0.0001);
    }
    // A module mismatch while opening the first slot also leaves the
    // instrument and the later slot connected for monitoring only.
    paths[0].effects[0] = Some(fixture("gain.vst3"));
    let (channels, issues) = Channels::available(app(), &p, &paths, RATE);
    assert_eq!(issues.len(), 1);
    assert_eq!((issues[0].0, issues[0].1.stage), (0, Stage::Insert(0)));
    let (bank, m) = LiveChannels::prepare(channels, 512);
    assert!(m[0].is_some());
    assert_eq!(bank.latency, 2048 + 2);
    assert!(Channels::open(app(), &p, &paths, RATE).is_err());
}

#[test]
#[ignore = "Use scripts/test-host.ps1 or scripts/test-linux.sh"]
fn external_wet_follows_the_song_clock_before_and_after_latency_compensation() {
    use music_project::engine::{self, Engine, LiveChannels, Mode, RATE};
    use std::time::{Duration, Instant};
    let (mut p, mut paths) = channel_project("notes.clap");
    p.tracks[0].external[0].effect.wet = 0;
    p.tracks[0].external[0].mix.edit(1, Some(0));
    p.tracks[0].external[0].mix.edit(2, Some(100));
    p.tracks[0].external[0].mix.edit(3, Some(100));
    // Two independently moving curves, separated by an unbound bypassed slot.
    let mut skipped = p.tracks[0].external[0].clone();
    skipped.effect.bypass = true;
    p.tracks[0].external.push(skipped);
    let mut third = p.tracks[0].external[0].clone();
    third.effect.state = vec![50].into();
    third.mix.edit(2, Some(12));
    third.mix.edit(3, Some(70));
    p.tracks[0].external.push(third);
    paths[0].effects.extend([None, Some(fixture("probe.clap"))]);
    let path = fixture("wet.music");
    let file = fixture("wet.wav");
    p.save(&path).unwrap();
    let loaded = Project::load(&path).unwrap();
    assert_eq!(loaded, p);
    let load = || Channels::open(app(), &loaded, &paths, RATE).unwrap();
    engine::export_with_channels(&loaded, Mode::Song, &file, None, Some(load())).unwrap();
    let mut wav = hound::WavReader::open(&file).unwrap();
    let samples = wav.samples::<i16>().collect::<Result<Vec<_>, _>>().unwrap();
    assert!(samples[3200 * 2] > samples[4500 * 2] && samples[4500 * 2] > samples[6000 * 2]);
    assert!(samples[3200 * 2] > 3 * samples[6250 * 2]);
    let (bank, m) = LiveChannels::prepare(load(), 512);
    let latency = bank.latency;
    assert_eq!(latency, 2048 + 4);
    let monitor = m[0].as_ref().unwrap();
    let mut e = Engine::new(RATE, &loaded);
    e.replace_channels(Some(bank));
    for frame in 0..latency + 10000 {
        let out = e.frame(&loaded, Mode::Song, true);
        if frame >= latency {
            for ch in 0..2 {
                assert_eq!(
                    (out[ch] * 32760.).round() as i16,
                    samples[2 * (frame - latency) + ch],
                    "frame {frame}"
                );
            }
        }
        if (frame + 1) % BLOCK == 0 {
            let start = Instant::now();
            while monitor.completed() < (frame + 1) / BLOCK {
                assert!(!monitor.failed() && start.elapsed() < Duration::from_secs(3));
                std::thread::sleep(Duration::from_millis(1));
            }
        }
    }
    drop(wav);
    engine::export_with_channels(&loaded, Mode::Pattern(0), &file, None, Some(load())).unwrap();
    let mut pat = hound::WavReader::open(&file).unwrap();
    let pcm = pat.samples::<i16>().collect::<Result<Vec<_>, _>>().unwrap();
    assert_eq!(
        pcm[3200 * 2],
        pcm[6250 * 2],
        "PAT uses the manual wet setting"
    );
    assert!(pcm[3200 * 2] > samples[3200 * 2]);
    drop(pat);
    for f in [path, file] {
        std::fs::remove_file(f).unwrap();
    }
}

#[test]
#[ignore = "Use scripts/test-host.ps1 or scripts/test-linux.sh"]
fn external_chain_order_reopen_and_nested_bus_stems_match_reference_samples() {
    use music_project::engine::{self, Mode, RATE};
    let (mut p, mut paths) = channel_project("notes.vst3");
    let vst = run("gain.vst3", None);
    let mut gain = vst.info.effect.clone();
    gain.parameters = vec![EffectValue {
        id: vst.controls().unwrap()[0].id,
        normalized: 0.5,
    }]
    .into();
    let mut half = p.tracks[0].external[0].clone();
    half.effect.wet = 100;
    half.effect.state = vec![50].into();
    let mut clip = half.clone();
    clip.effect.state = vec![255].into();
    let mut skipped = half.clone();
    skipped.effect.bypass = true;
    p.tracks[0].external = vec![half, skipped, clip, ExternalInsert::new(gain)];
    paths[0].effects = vec![
        Some(fixture("probe.clap")),
        None,
        Some(fixture("probe.clap")),
        Some(fixture("gain.vst3")),
    ];
    p.tracks[0].output = Some(2);
    p.tracks[2].output = Some(1);
    p.tracks[2].chain.push(EffectSlot::new(Processor::Drive));
    p.tracks[1].name = "Nested".into();
    p.tracks[1].pan_lane.edit(4, Some(46));
    p.patterns[0].notes.push(Note::new(1, 2, 47, 1));
    let project = fixture("ordered.music");
    let file = fixture("ordered.wav");
    let expected = fixture("ordered-reference.wav");
    let mut previous = None;
    for reverse in [false, true] {
        if reverse {
            p.tracks[0].external.swap(0, 2);
        }
        let preset = fixture("ordered.rack");
        p.tracks[0].save_rack(&preset).unwrap();
        let rack = RackPreset::load(&preset).unwrap();
        assert!(!std::fs::read_to_string(&preset)
            .unwrap()
            .contains("host-fixtures"));
        std::fs::remove_file(preset).unwrap();
        let mut destination = p.clone();
        destination.tracks[0].instrument = None;
        destination.tracks[0].external.clear();
        destination.tracks[0].note_channel = 0;
        let restored = destination.with_rack(0, &rack, true, true).unwrap();
        assert_eq!(restored, p);
        assert!(Channels::open(app(), &restored, &[], RATE).is_err());
        restored.save(&project).unwrap();
        let loaded = Project::load(&project).unwrap();
        assert_eq!(loaded, p);
        let load = || Some(Channels::open(app(), &loaded, &paths, RATE).unwrap());
        engine::export_with_channels(&loaded, Mode::Song, &file, None, load()).unwrap();
        let data = std::fs::read(&file).unwrap();
        if let Some(first) = previous.take() {
            assert!(data != first, "nonlinear insert order was ignored");
        }
        let mut reference = loaded.clone();
        reference.tracks[0].external.clear();
        reference.tracks[0].instrument = None;
        reference.patterns[0].notes.remove(0);
        let mut pulse = Track::new(Sound::Sample);
        // Input (1, 0.5). Half before the clipper gives 0.25 on both sides.
        // Clipping first gives 0.125 after the half gain. VST3 halves both.
        pulse.sample = Some(
            Sample {
                rate: RATE,
                pcm: vec![if reverse { 2048 } else { 4096 }; 6000],
                right: vec![],
            }
            .into(),
        );
        reference.place_audio(pulse, 0, 1, 1, 2).unwrap();
        engine::export(&reference, Mode::Song, &expected).unwrap();
        assert!(
            data == std::fs::read(&expected).unwrap(),
            "unexpected compensated mix, reverse={reverse}"
        );
        let folder = engine::export_stems_with_channels(
            &loaded,
            Mode::Song,
            file.parent().unwrap(),
            None,
            load(),
            |_| true,
        )
        .unwrap();
        assert!(data == std::fs::read(folder.join("00 Mix.wav")).unwrap());
        let mut reader = hound::WavReader::open(folder.join("02 Nested.wav")).unwrap();
        assert_eq!(
            reader.samples::<f32>().position(|v| v.unwrap() != 0.),
            Some(6000)
        );
        drop(reader);
        for name in ["00 Mix.wav", "02 Nested.wav", "FX Echo.wav"] {
            std::fs::remove_file(folder.join(name)).unwrap();
        }
        std::fs::remove_dir(folder).unwrap();
        previous = Some(data);
    }
    paths[0].effects[2] = None;
    let Err(error) = Channels::open(app(), &p, &paths, RATE) else {
        panic!("missing slot accepted");
    };
    assert!(error.contains("insert 3"), "{error}");
    for f in [project, file, expected] {
        std::fs::remove_file(f).unwrap();
    }
}

#[test]
#[ignore = "Use scripts/test-host.ps1 or scripts/test-linux.sh"]
fn layered_and_split_input_play_clap_and_vst3_and_release_both_on_note_off() {
    use music_project::engine::{Engine, LiveChannels, Mode, RATE};
    use std::time::{Duration, Instant};
    let (mut p, mut paths) = channel_project("notes.clap");
    paths[1].instrument = Some(fixture("notes.vst3"));
    p.tracks[1].instrument = Some(
        Session::instrument(app(), paths[1].instrument.as_ref().unwrap(), RATE, None)
            .unwrap()
            .info
            .effect
            .clone(),
    );
    p.midi_routes[14] = Some(0);
    p.midi_layers[14] = Some(MidiLayer {
        track: 1,
        split: None,
    });
    p.midi_routes[15] = Some(0);
    p.midi_layers[15] = Some(MidiLayer {
        track: 1,
        split: Some(60),
    });
    p.validate().unwrap();
    let (bank, monitors) =
        LiveChannels::prepare(Channels::open(app(), &p, &paths, RATE).unwrap(), 512);
    let latency = bank.latency;
    let mut e = Engine::new(RATE, &p);
    e.replace_channels(Some(bank));
    let mut count = 0;
    for (channel, key, expected) in [
        (14, 60, [true, true]),
        (15, 59, [true, false]),
        (15, 60, [false, true]),
    ] {
        e.reset(&p, 0);
        e.monitor(&p, 6, channel, key, 100);
        for block in 0..latency / BLOCK + 4 {
            if block == 2 {
                e.monitor(&p, 7, channel, key, 0);
            }
            for sample in 0..BLOCK {
                let frame = e.frame(&p, Mode::Song, false);
                if block * BLOCK + sample >= latency + BLOCK * 3 {
                    assert!(frame.iter().all(|x| x.abs() < 1e-10), "release {frame:?}");
                }
            }
            let start = Instant::now();
            count += 1;
            while monitors.iter().flatten().any(|m| m.completed() < count) {
                assert!(start.elapsed() < Duration::from_secs(3));
                std::thread::sleep(Duration::from_millis(1));
            }
        }
        assert_eq!([e.meters[0] > 0.01, e.meters[1] > 0.01], expected);
        assert!(monitors
            .iter()
            .flatten()
            .all(|m| !m.failed() && m.next_issue().is_none()));
    }
}
