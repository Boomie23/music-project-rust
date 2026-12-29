use super::OutputReport;

#[test]
fn reported_buffer_distinguishes_auto_adjustments_and_reset() {
    let mut report = OutputReport {
        rate: 48000,
        channels: 2,
        requested: Some(64),
        ..Default::default()
    };
    assert!(!report.adjusted());
    assert!(report.summary().contains("waiting for audio"));
    report.delivered = 480;
    report.callbacks = 100;
    report.late = 2;
    report.underruns = 1;
    report.load = 275;
    report.peak = 1200;
    report.peak_work_us = 12000;
    report.longest = (21340, 3510);
    assert!(report.adjusted());
    let text = report.copy_text();
    for expected in [
        crate::BUILD,
        "64 → 480 frames (10.00 ms)",
        "27.5%",
        "120.0%",
        "Over budget 2 / 100",
        "Estimated underruns 1",
        "Peak work 12.00 ms",
        "Longest interval 21.34 ms",
        "Prior work 3.51 ms",
    ] {
        assert!(text.contains(expected), "{text}");
    }
    report.requested = Some(480);
    assert!(!report.adjusted());
    report.requested = None;
    assert!(!report.adjusted());
    assert!(report.summary().contains("Auto → 480"));
    report.callbacks = 0;
    report.late = 0;
    assert!(!report.copy_text().contains("120.0%"));
    assert!(!report.copy_text().contains("21.34 ms"));
}
