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
