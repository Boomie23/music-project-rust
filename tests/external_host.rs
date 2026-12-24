//! Explicit Windows-only tests. Build the upstream example modules locally
//! before running these tests. No third-party implementation ships here.
#![cfg(windows)]
use music_project::{host::*, model::*};
use std::path::Path;
use std::sync::atomic::AtomicBool;
use std::time::{Duration, Instant};
use windows_sys::Win32::UI::WindowsAndMessaging::*;

// Meters toggles its color parameter on a left press. Address the test
// helper's hidden child directly without moving the system pointer.
fn toggle_meter_color(pid: u32) -> bool {
    use std::ptr::{null, null_mut};
    let title: Vec<u16> = "Music Project  /  Close to apply changes\0"
        .encode_utf16()
        .collect();
    let start = Instant::now();
    let mut created = None;
    while start.elapsed() < Duration::from_secs(5) {
        let mut parent = null_mut();
        unsafe {
            loop {
                parent = FindWindowExW(null_mut(), parent, null(), title.as_ptr());
                if parent.is_null() {
                    break;
                }
                let mut owner = 0;
                GetWindowThreadProcessId(parent, &mut owner);
                if owner != pid || IsWindowVisible(parent) != 0 {
                    continue;
                }
                let view = FindWindowExW(parent, null_mut(), null(), null());
                if view.is_null() {
                    continue;
                }
                if created.get_or_insert_with(Instant::now).elapsed() < Duration::from_millis(100) {
                    continue;
                }
                GetWindowThreadProcessId(view, &mut owner);
                if owner != pid {
                    continue;
                }
                let pos = 10 | (10 << 16);
                let mut class = [0; 128];
                let n = GetClassNameW(view, class.as_mut_ptr(), 128);
                eprintln!(
                    "Clicking {:?} after {:?}",
                    String::from_utf16_lossy(&class[..n as usize]),
                    start.elapsed()
                );
                PostMessageW(view, WM_MOUSEMOVE, 0, pos);
                return PostMessageW(view, WM_LBUTTONDOWN, 1, pos) != 0
                    && PostMessageW(view, WM_LBUTTONUP, 0, pos) != 0;
            }
        }
        std::thread::sleep(Duration::from_millis(8));
    }
    false
}

fn open(name: &str, effect: Option<MasterEffect>) -> Result<Session, String> {
    let module = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("target/dpf-build/bin")
        .join(name);
    assert!(module.exists(), "Build the DPF fixtures first");
    Session::spawn(
        Path::new(env!("CARGO_BIN_EXE_music-project")),
        &module,
        48000,
        effect,
    )
}

fn meters(name: &str) {
    let mut session = open(name, None).unwrap();
    println!(
        "{}: {} frames latency, {} bytes state",
        session.info.effect.name,
        session.info.latency,
        session.info.effect.state.len()
    );
    let mut block = [[0.; 2]; BLOCK];
    block[0] = [0.125, -0.75];
    assert_eq!(session.process(&block, false).unwrap(), block);
    let original = session.info.effect.state.clone();
    let pid = session.process_id();
    let click = std::thread::spawn(move || toggle_meter_color(pid));
    let preset = session.edit(true, &AtomicBool::new(false)).unwrap();
    assert!(
        click.join().unwrap(),
        "No hidden editor for the test helper"
    );
    assert!(!preset.state.is_empty());
    assert_ne!(
        original, preset.state,
        "The color edit did not reach the processor"
    );
    let mut restored = open(name, Some(preset.clone())).unwrap();
    assert_eq!(restored.info.effect.state, preset.state);
    assert_eq!(restored.process(&block, true).unwrap(), block);
    let again = restored.edit(true, &AtomicBool::new(false)).unwrap();
    assert_eq!(again.state, preset.state);
}
#[test]
#[ignore = "Build the DPF examples locally first"]
fn dpf_meters_clap() {
    meters("d_meters.clap");
}
#[test]
#[ignore = "Build the DPF examples locally first"]
fn dpf_meters_vst3() {
    meters("d_meters.vst3");
}

#[test]
#[ignore = "Build the DPF examples locally first"]
fn mono_bus_rejected_without_downmixing() {
    for name in ["d_latency.clap", "d_latency.vst3"] {
        let Err(message) = open(name, None) else {
            panic!("Unexpected mono support for {name}");
        };
        assert!(message.contains("stereo"), "{name} returned {message}");
    }
}

#[test]
#[ignore = "Build the DPF examples locally first"]
fn generic_controls_reach_both_native_processors() {
    for name in ["d_meters.vst3", "d_meters.clap"] {
        let plugin = open(name, None).unwrap();
        let mut fx = plugin.info.effect.clone();
        let controls = plugin.controls().unwrap();
        let color = controls
            .iter()
            .find(|c| c.name.eq_ignore_ascii_case("color"))
            .unwrap();
        assert_eq!(color.steps, 1);
        assert!(controls.iter().all(|c| !c.name.starts_with("out-")));
        assert_eq!(color.snap(0.9), 1.);
        fx.parameters = vec![EffectValue {
            id: color.id,
            normalized: 1.,
        }]
        .into();
        let mut active = open(name, Some(fx.clone())).unwrap();
        active.process(&[[0.; 2]; BLOCK], true).unwrap();
        let preset = active.edit(true, &AtomicBool::new(false)).unwrap();
        assert_ne!(fx.state, preset.state, "{name} lost the control override");
        assert!(preset.parameters.is_empty());
        let again = open(name, Some(preset)).unwrap().controls().unwrap();
        assert_eq!(again.iter().find(|p| p.id == color.id).unwrap().value, 1.);
    }
}
