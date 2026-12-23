use super::*;
use egui::{pos2, vec2, Context, Event, Modifiers, PointerButton, Pos2, RawInput, Rect};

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
