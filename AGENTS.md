# Music Project development

## Direction

Build a native Rust DAW for Windows. Use FL Studio as a workflow reference for fast pattern entry, Piano Roll editing, Playlist arrangement and mixing. Write original code and use original or appropriately licensed assets. Keep the repository private. Do not bundle third-party plug-ins, proprietary code or factory content.

Read ROADMAP.md and the relevant code before starting. Continue from the existing implementation. Prioritize a complete path from editing to playback, save, reopen and export. Make routine implementation decisions independently. Preserve unrelated work and commit tested milestones. Update the roadmap and README when behavior, shortcuts, limitations or verification status change.

## Invariants

- Keep project data and validation in src/model.rs. Validate files before use, preserve earlier project versions on import and test migrations. Keep saves atomic and samples portable.
- Keep transport and DSP in src/engine.rs. Use the same sample clock and signal path for playback and offline renders. Keep allocations, disk access, blocking synchronization and logging out of the audio callback in src/device.rs. Prepare state on the UI thread or a worker.
- Keep editor state and commands separate from serialized music. Give each destructive gesture one undo step. Keep selections valid across undo, project changes and track removal. Check editing at 1050 × 690 as well as desktop sizes.
- Use src/checks.rs for headless egui interactions and tests/production.rs for end-to-end rendering and file behavior. Add regression tests for boundary cases and failure paths. Prefer existing dependencies and review licenses before adding more.

## Checks

Run `cargo fmt --check` and `cargo test --locked` after significant changes. Use `cargo test --release --locked` and `cargo build --release --locked` for release candidates. Render with `cargo run --release --locked -- --render-demo After-Hours.wav` and check channel count, duration and signal. Confirm the Windows build through the existing workflow or a Windows toolchain. Keep binaries, test media and personal projects out of Git.

Report which checks ran, including any failures. A cross-build, headless editor test or offline bounce does not establish physical latency, driver behavior or native dialog usability. Leave hardware and distribution gates open until verified.
