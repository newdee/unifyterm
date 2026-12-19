use super::*;

/// A view of 800 × 480 pixels, cells of 10 × 20, its cursor at (`line`, `column`).
fn view(cursor: Option<(usize, usize)>) -> View {
    View {
        bounds: [0.0, 0.0, 800.0, 480.0],
        origin: [8.0, 8.0],
        cell: [10.0, 20.0],
        cursor: cursor.map(|(line, column)| (line, column, 1)),
        keyboard: true,
        window_active: true,
    }
}

fn all_on() -> Effects {
    Effects {
        background: Background::None,
        cursor_glide: true,
        cursor_trail: true,
        cursor_vfx: Vfx::Ripple,
        cursor_glow: true,
        cursor_blink: Blink::Fade,
        command_flash: true,
        typing_sparks: true,
    }
}

fn seeded() -> Motion {
    Motion::with_rng(fastrand::Rng::with_seed(7))
}

/// Steps `motion` every 16 ms from `start` for `seconds`; the last scene.
fn run(motion: &mut Motion, start: Instant, seconds: f32, view: &View, effects: Effects) -> (Scene, Instant) {
    let theme = Theme::default();
    let mut now = start;
    let mut scene = motion.step(now, view, effects, &theme);
    let frames = whole(seconds / 0.016);
    for _ in 0..frames {
        now += Duration::from_millis(16);
        scene = motion.step(now, view, effects, &theme);
    }
    (scene, now)
}

fn toasts(scene: &Scene) -> Vec<String> {
    scene
        .over
        .iter()
        .filter_map(|shape| match shape {
            Shape::Toast { text, .. } => Some(text.clone()),
            _ => None,
        })
        .collect()
}

fn rings(scene: &Scene) -> usize {
    scene.over.iter().filter(|shape| matches!(shape, Shape::Rect { border: Some(_), .. })).count()
}

#[test]
fn with_no_effect_nothing_is_drawn_and_no_frame_is_asked_for() {
    let mut motion = seeded();
    let start = Instant::now();
    motion.typed(start);
    motion.finished(Some(0), Some(1200), start);
    let (scene, _) = run(&mut motion, start, 0.5, &view(Some((3, 4))), Effects::NONE);
    assert_eq!(scene, Scene::default(), "the cursor as the screen has it, and nothing else");
}

#[test]
fn the_cursor_glides_to_its_new_cell_and_then_is_still() {
    let mut motion = seeded();
    let start = Instant::now();
    let effects = Effects { cursor_blink: Blink::Off, cursor_vfx: Vfx::None, ..all_on() };
    let (scene, now) = run(&mut motion, start, 0.1, &view(Some((0, 0))), effects);
    assert_eq!(scene.cursor, Some(Placed { at: [8.0, 8.0], alpha: 1.0, landed: true }), "where it starts: no glide");
    assert_eq!(scene.pace, Pace::Still);

    let moved = view(Some((0, 20)));
    let (scene, now) = run(&mut motion, now, 0.032, &moved, effects);
    let placed = scene.cursor.expect("shown");
    assert!(placed.at[0] > 8.0 && placed.at[0] < 208.0, "on the way: {placed:?}");
    assert!(!placed.landed);
    assert_eq!(scene.pace, Pace::Every, "every frame while it moves");
    assert!(matches!(scene.under_cursor.first(), Some(Shape::Polygon { .. })), "the trail behind it");

    let (scene, _) = run(&mut motion, now, 1.0, &moved, effects);
    assert_eq!(scene.cursor, Some(Placed { at: [208.0, 8.0], alpha: 1.0, landed: true }), "there: exactly its cell");
    assert!(scene.under_cursor.iter().all(|shape| matches!(shape, Shape::Glow { .. })), "no trail once there");
    assert_eq!(scene.pace, Pace::Still);
}

#[test]
fn without_glide_the_cursor_is_at_once_where_it_goes() {
    let mut motion = seeded();
    let effects = Effects { cursor_glide: false, cursor_trail: false, cursor_blink: Blink::Off, ..all_on() };
    let (_, now) = run(&mut motion, Instant::now(), 0.0, &view(Some((0, 0))), effects);
    let (scene, _) = run(&mut motion, now, 0.0, &view(Some((5, 1))), effects);
    assert_eq!(scene.cursor.map(|placed| (placed.at, placed.landed)), Some(([18.0, 108.0], true)));
}

#[test]
fn a_jump_leaves_a_mark_and_a_step_does_not() {
    let effects = Effects { cursor_blink: Blink::Off, ..all_on() };
    let mut motion = seeded();
    let (_, now) = run(&mut motion, Instant::now(), 0.0, &view(Some((0, 0))), effects);
    let (scene, now) = run(&mut motion, now, 0.016, &view(Some((5, 40))), effects);
    assert_eq!(rings(&scene), 0, "no key: a program writing, not a jump of the user's");
    motion.pressed(now);
    let (scene, now) = run(&mut motion, now, 0.016, &view(Some((5, 41))), effects);
    assert_eq!(rings(&scene), 0, "one column: typing, not a jump");
    let (scene, now) = run(&mut motion, now, 0.016, &view(Some((5, 44))), effects);
    assert_eq!(rings(&scene), 2, "three columns: the ripple's two rings");
    let (scene, now) = run(&mut motion, now, 0.016, &view(Some((2, 4))), effects);
    assert_eq!(rings(&scene), 2, "another jump this soon: no second mark");
    let (scene, now) = run(&mut motion, now, 1.0, &view(Some((2, 4))), effects);
    assert_eq!(rings(&scene), 0, "the mark is gone");
    let (scene, _) = run(&mut motion, now, 0.016, &view(Some((9, 4))), effects);
    assert_eq!(rings(&scene), 0, "a second after the key: the program's, not the key's");

    for kind in [Vfx::Sonicboom, Vfx::Pixiedust, Vfx::Railgun, Vfx::Torpedo, Vfx::Wireframe] {
        let effects = Effects { cursor_vfx: kind, ..effects };
        let mut motion = seeded();
        let (_, now) = run(&mut motion, Instant::now(), 0.0, &view(Some((0, 0))), effects);
        motion.pressed(now);
        let (scene, _) = run(&mut motion, now, 0.016, &view(Some((9, 30))), effects);
        assert!(!scene.over.is_empty(), "{kind:?} draws something");
        assert_eq!(scene.pace, Pace::Every, "{kind:?}");
    }
}

#[test]
fn the_cursor_fades_while_it_waits_and_stays_shown_after_a_key_and_after_long() {
    let effects = Effects { cursor_glide: false, cursor_trail: false, cursor_vfx: Vfx::None, ..all_on() };
    let theme = Theme::default();
    let shown = view(Some((1, 1)));
    let mut motion = seeded();
    let start = Instant::now();
    let alpha = |motion: &mut Motion, at: f32| {
        let scene = motion.step(start + Duration::from_secs_f32(at), &shown, effects, &theme);
        (scene.cursor.expect("shown").alpha, scene.pace)
    };
    assert_eq!(alpha(&mut motion, 0.0), (1.0, Pace::Still), "nothing typed yet: shown, still");
    motion.pressed(start);
    assert_eq!(alpha(&mut motion, 0.3).0, 1.0, "right after a key");
    let (faint, pace) = alpha(&mut motion, BLINK_HOLD + BLINK_PERIOD / 2.0);
    assert!((faint - BLINK_LOW).abs() < 1e-3, "half a blink: faintest, {faint}");
    assert_eq!(pace, Pace::Soon, "a slow blink: a frame now and then");
    assert_eq!(alpha(&mut motion, BLINK_IDLE + 1.0), (1.0, Pace::Still), "long after the last key: shown, still");

    let away = View { keyboard: false, ..shown };
    motion.pressed(start);
    let scene = motion.step(start + Duration::from_secs_f32(1.15), &away, effects, &theme);
    assert_eq!(scene.cursor.expect("shown").alpha, 1.0, "without the keys: no blink");
    assert!(scene.under_cursor.is_empty(), "and no light");
}

#[test]
fn typing_throws_sparks_that_fall_and_go() {
    let effects = Effects { cursor_blink: Blink::Off, ..all_on() };
    let mut motion = seeded();
    let (_, now) = run(&mut motion, Instant::now(), 0.0, &view(Some((10, 10))), effects);
    motion.typed(now);
    let (scene, now) = run(&mut motion, now, 0.016, &view(Some((10, 10))), effects);
    assert_eq!(scene.over.len(), SPARKS, "{SPARKS} for a key");
    assert_eq!(scene.pace, Pace::Every);
    for _ in 0..50 {
        motion.typed(now);
    }
    let (scene, now) = run(&mut motion, now, 0.0, &view(Some((10, 10))), effects);
    assert_eq!(scene.over.len(), SPARKS + SPARKS * MOST_DUE, "a paste makes no more than {MOST_DUE} keys' worth");
    let (scene, _) = run(&mut motion, now, 1.0, &view(Some((10, 10))), effects);
    assert!(scene.over.is_empty(), "gone within their life");

    let mut quiet = seeded();
    let off = Effects { typing_sparks: false, ..effects };
    let (_, now) = run(&mut quiet, Instant::now(), 0.0, &view(Some((10, 10))), off);
    quiet.typed(now);
    let (scene, _) = run(&mut quiet, now, 0.016, &view(Some((10, 10))), off);
    assert!(scene.over.is_empty(), "off: none");
}

#[test]
fn a_command_s_end_lights_the_edge_and_says_how_it_went() {
    let theme = Theme::default();
    let effects = Effects { cursor_blink: Blink::Off, ..all_on() };
    let mut motion = seeded();
    let start = Instant::now();
    motion.finished(Some(0), Some(1234), start);
    let scene = motion.step(start + Duration::from_millis(100), &view(None), effects, &theme);
    assert_eq!(toasts(&scene), ["✓ exit 0 · 1.2s"]);
    let green = theme.ansi[2];
    let edges = scene
        .over
        .iter()
        .filter(|shape| matches!(shape, Shape::Rect { fill: Fill::Toward { to, .. }, .. } if to.rgb == green));
    assert_eq!(edges.count(), 4, "four edges, in green");
    assert_eq!(scene.pace, Pace::Every);
    let scene = motion.step(start + Duration::from_millis(1500), &view(None), effects, &theme);
    assert_eq!((scene.over.len(), scene.pace), (1, Pace::Soon), "the edge is dark again; the note stays a while");
    let scene = motion.step(start + Duration::from_millis(2100), &view(None), effects, &theme);
    assert_eq!(scene, Scene::default(), "all gone");

    motion.finished(Some(2), None, start);
    let off = Effects { command_flash: false, ..effects };
    assert!(motion.step(start, &view(None), off, &theme).over.is_empty(), "off: no light, no note");
}

#[test]
fn the_note_says_the_exit_and_the_time() {
    assert_eq!(note(Some(0), Some(300)), "✓ exit 0 · 0.3s");
    assert_eq!(note(Some(127), Some(12_400)), "✗ exit 127 · 12.4s");
    assert_eq!(note(None, Some(125_000)), "done · 2m 05s");
    assert_eq!(note(Some(1), Some(3_725_000)), "✗ exit 1 · 1h 02m");
    assert_eq!(note(Some(0), None), "✓ exit 0");
    assert_eq!(note(Some(0), Some(-5)), "✓ exit 0", "a time that cannot be: left out");
    assert_eq!(Outcome::of(None).color(&Theme::default()), Theme::default().cursor);
}

#[test]
fn the_pictures_behind_move_with_time_alone_and_stay_inside() {
    let theme = Theme::default();
    let bounds = [10.0, 20.0, 800.0, 480.0];
    for kind in [Background::Aurora, Background::Space, Background::Ember] {
        let now = background(kind, bounds, 3.0, &theme);
        assert_eq!(now, background(kind, bounds, 3.0, &theme), "{kind:?}: the same time, the same picture");
        assert_ne!(now, background(kind, bounds, 3.5, &theme), "{kind:?}: it moves");
        for shape in &now {
            let xs: Vec<f32> = match shape {
                Shape::Polygon { points, .. } => points.iter().map(|point| point[0]).collect(),
                Shape::Rect { at, .. } => vec![at[0]],
                _ => continue,
            };
            assert!(xs.iter().all(|x| (10.0 - 25.0..=810.0 + 25.0).contains(x)), "{kind:?}: {xs:?}");
        }
    }
    assert_eq!(background(Background::Aurora, bounds, 0.0, &theme).len(), 3, "three bands");
    let stars = background(Background::Space, bounds, 0.0, &theme);
    assert_eq!(stars.len(), 2 + 800 * 480 / 2600, "two clouds and the stars");
    assert_eq!(background(Background::Ember, bounds, 0.0, &theme).len(), 1 + EMBERS);
    assert!(background(Background::None, bounds, 0.0, &theme).is_empty(), "none: nothing behind");
    assert!(background(Background::Space, [0.0, 0.0, 0.0, 0.0], 1.0, &theme).len() <= 2, "no room: no stars");
}

#[test]
fn the_picture_behind_waits_while_the_window_is_away() {
    let effects = Effects { background: Background::Aurora, ..Effects::NONE };
    let theme = Theme::default();
    let mut motion = seeded();
    let start = Instant::now();
    let away = View { window_active: false, ..view(None) };
    let first = motion.step(start, &away, effects, &theme);
    let later = motion.step(start + Duration::from_millis(80), &away, effects, &theme);
    assert_eq!(first.behind, later.behind, "away: the picture stays");
    assert_eq!(later.pace, Pace::Still, "and no frame is asked for");
    let back = motion.step(start + Duration::from_millis(160), &view(None), effects, &theme);
    assert_ne!(back.behind, later.behind, "in front again: it moves");
    assert_eq!(back.pace, Pace::Soon, "a frame now and then");
}

#[test]
fn colors_mix() {
    assert_eq!(mix(Rgb(0, 0, 0), Rgb(255, 255, 255), 0.5), Rgb(128, 128, 128));
    assert_eq!(mix(Rgb(10, 20, 30), Rgb(200, 100, 0), 0.0), Rgb(10, 20, 30));
    assert_eq!(mix(Rgb(10, 20, 30), Rgb(200, 100, 0), 2.0), Rgb(200, 100, 0), "a share past 1 is 1");
}

/// Every number of every shape, to see that none is NaN or infinite.
fn numbers(scene: &Scene) -> Vec<f32> {
    let mut all = Vec::new();
    for shape in scene.behind.iter().chain(&scene.under_cursor).chain(&scene.over) {
        match shape {
            Shape::Rect { at, size, radius, .. } => all.extend([at[0], at[1], size[0], size[1], *radius]),
            Shape::Polygon { points, .. } => all.extend(points.iter().flatten()),
            Shape::Glow { at, size, blur, .. } => all.extend([at[0], at[1], size[0], size[1], *blur]),
            Shape::Toast { corner, tint, .. } => all.extend([corner[0], corner[1], tint.alpha]),
        }
    }
    all.extend(scene.cursor.iter().flat_map(|placed| [placed.at[0], placed.at[1], placed.alpha]));
    all
}

#[test]
fn no_room_a_far_cursor_and_a_long_or_backward_wait_break_nothing() {
    let theme = Theme::default();
    let everything = Effects { background: Background::Space, cursor_vfx: Vfx::Torpedo, ..all_on() };
    let start = Instant::now();
    let views = [
        View { bounds: [0.0; 4], origin: [0.0; 2], cell: [0.0; 2], ..view(Some((0, 0))) },
        View { cursor: Some((usize::MAX, usize::MAX, usize::MAX)), ..view(None) },
        View { bounds: [0.0, 0.0, 1.0, 1.0], ..view(Some((0, 0))) },
        view(Some((0, 0))),
    ];
    for kind in [Background::Aurora, Background::Space, Background::Ember] {
        let effects = Effects { background: kind, ..everything };
        let mut motion = seeded();
        // From an hour after the start back to the start: later, much later, and earlier than the last frame.
        for (step, at) in [3600.0, 0.0, 7200.0, 7200.016].into_iter().enumerate() {
            let shown = &views[step % views.len()];
            motion.pressed(start);
            motion.typed(start);
            motion.finished(Some(i32::MIN), Some(i64::MAX), start);
            let scene = motion.step(start + Duration::from_secs_f32(at), shown, effects, &theme);
            assert!(numbers(&scene).iter().all(|number| number.is_finite()), "{kind:?} at {at}: {scene:?}");
        }
    }
    let seconds = i64::MAX / 1000;
    let said = format!("✗ exit {} · {}h {:02}m", i32::MIN, seconds / 3600, seconds % 3600 / 60);
    assert_eq!(note(Some(i32::MIN), Some(i64::MAX)), said, "the longest time said");
}
