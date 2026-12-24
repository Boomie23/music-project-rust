use music_project::plugins::{discover, scan};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;

fn sandbox(name: &str) -> PathBuf {
    let path = std::env::temp_dir().join(format!("music scan {} {name}", std::process::id()));
    fs::create_dir(&path).unwrap();
    path
}

// Inert header fixture. No implementation or executable instructions.
fn header(entry: &[u8]) -> Vec<u8> {
    let mut b = vec![0u8; 1024];
    b[..2].copy_from_slice(b"MZ");
    b[60] = 128;
    b[128..132].copy_from_slice(b"PE\0\0");
    b[132..134].copy_from_slice(&0x8664u16.to_le_bytes());
    b[134] = 1;
    b[148] = 240;
    b[151] = 0x20;
    b[152..154].copy_from_slice(&0x20bu16.to_le_bytes());
    b[152 + 108] = 1;
    b[152 + 112..152 + 116].copy_from_slice(&0x1000u32.to_le_bytes());
    let section = 152 + 240;
    for (offset, value) in [(12, 0x1000u32), (16, 512), (20, 512)] {
        b[section + offset..section + offset + 4].copy_from_slice(&value.to_le_bytes());
    }
    b[512 + 24] = 1;
    b[512 + 32..512 + 36].copy_from_slice(&0x1040u32.to_le_bytes());
    b[576..580].copy_from_slice(&0x1050u32.to_le_bytes());
    b[592..592 + entry.len()].copy_from_slice(entry);
    b
}

#[test]
fn separate_scanner_lists_bundles_and_rejects_mismatches() {
    let dir = sandbox("bundles");
    let bundle = dir.join("Test.vst3");
    let folder = bundle.join("Contents").join("x86_64-win");
    fs::create_dir_all(&folder).unwrap();
    let module = folder.join("Test.vst3");
    fs::write(&module, header(b"GetPluginFactory")).unwrap();
    let clap = dir.join("Header.CLAP");
    fs::write(&clap, header(b"clap_entry")).unwrap();
    let wrong = dir.join("Wrong.clap");
    fs::write(&wrong, header(b"GetPluginFactory")).unwrap();
    let invalid = dir.join("Bad.vst3");
    fs::write(&invalid, [0u8; 2]).unwrap();
    let exe = Path::new(env!("CARGO_BIN_EXE_music-project"));
    let paths = [dir.clone(), bundle.clone()];
    let catalog = scan(exe, &paths, &AtomicBool::new(false)).unwrap();
    assert_eq!(catalog.entries.len(), 4);
    assert_eq!(
        catalog.entries.iter().filter(|e| e.issue.is_none()).count(),
        2
    );
    assert!(catalog
        .entries
        .iter()
        .any(|e| e.issue.as_deref() == Some("Missing clap_entry")));
    assert!(scan(exe, &paths, &AtomicBool::new(true)).is_err());
    for path in [module, clap, wrong, invalid] {
        fs::remove_file(path).unwrap();
    }
    for path in [folder, bundle.join("Contents"), bundle, dir] {
        fs::remove_dir(path).unwrap();
    }
}

#[test]
fn damaged_or_incompatible_exports_do_not_terminate_the_scan() {
    let dir = sandbox("invalid");
    let module = dir.join("Invalid.clap");
    for offset in [60, 132, 152 + 112, 512 + 24, 512 + 32, 576] {
        let mut bytes = header(b"clap_entry");
        bytes[offset..offset + 4].fill(0xff);
        fs::write(&module, bytes).unwrap();
        let data = discover(vec![dir.clone()]);
        assert!(data.entries[0].issue.is_some());
    }
    fs::remove_file(module).unwrap();
    fs::remove_dir(dir).unwrap();
}
