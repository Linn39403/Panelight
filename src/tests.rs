use super::*;

fn fixture(ctx: &Context) -> Reader {
    let mut reader = Reader::new();
    reader.ai = false;
    reader.sidebar_open = true;
    reader.settings.invert = false;
    reader.last_invert = false;
    let book = Book::open(std::path::Path::new("tests/fixtures/pages.cbr")).unwrap();
    reader.book = Some(previews::OpenBook::new(book, ctx.clone()));
    reader.load(ctx, 0, false);
    reader
}

#[test]
fn space_tap_advances_but_hold_repeat_and_blur_do_not() {
    let ctx = Context::default();
    let mut reader = fixture(&ctx);
    reader.current.panels = vec![[0, 0, 20, 20], [20, 0, 40, 20], [40, 0, 60, 20]];
    let mut frame = |time, pressed: Option<bool>, focused, expected| {
        let mut input = RawInput {
            time: Some(time),
            focused,
            ..Default::default()
        };
        if let Some(pressed) = pressed {
            input.events.push(Event::Key {
                key: Key::Space,
                physical_key: Some(Key::Space),
                pressed,
                repeat: false,
                modifiers: Modifiers::NONE,
            });
        }
        ctx.run_ui(input, |ui| reader.keys(ui.ctx()))
            .drop_without_applying_deltas();
        assert_eq!(reader.panel, expected);
        reader.peek_at
    };
    frame(0., Some(true), true, 0);
    frame(0.10, Some(false), true, 1);
    let deadline = frame(0.2, Some(true), true, 1);
    assert_eq!(frame(0.7, Some(true), true, 1), deadline);
    assert_eq!(frame(0.75, Some(false), true, 1), None);
    frame(1., Some(true), true, 1);
    assert_eq!(frame(1.05, None, false, 1), None);
    frame(1.1, Some(false), true, 1);
}

#[test]
fn bookmark_restores_direction_and_clamps_ready_or_pending_panels() {
    let ctx = Context::default();
    let mut reader = fixture(&ctx);
    let panels = vec![[0, 0, 20, 20], [20, 0, 40, 20]];
    reader.ahead.panels = panels.clone();
    let mark = Position {
        page: 1,
        panel: 4,
        rtl: true,
        guided: true,
        ai: None,
    };
    reader.visit_bookmark(&ctx, mark);
    assert_eq!((reader.page, reader.panel), (1, 1));
    assert_eq!(reader.current.panels[0], panels[1]);
    reader.visit_bookmark(&ctx, Position { page: 0, ..mark });
    assert_eq!(reader.panel, 4);
    reader.display(Page {
        panels,
        ..Default::default()
    });
    assert_eq!(reader.panel, 1);
    reader.visit_bookmark(
        &ctx,
        Position {
            page: 0,
            guided: false,
            rtl: false,
            panel: 0,
            ai: None,
        },
    );
    assert!(!reader.guided && !reader.rtl);
    assert_eq!(reader.current.panels[0], [0, 0, 20, 20]);
}

#[test]
fn home_leaves_the_reader_and_ignores_late_pages() {
    let ctx = Context::default();
    let mut reader = fixture(&ctx);
    reader.toggle_strip();
    reader.go_home();
    reader.receive();
    assert!(reader.book.is_none());
    assert!(reader.filmstrip.is_none());
    assert!(reader.current.texture.is_none() && reader.ahead.texture.is_none());
}

#[test]
fn preview_edge_scroll_waits_then_stops_on_exit_or_at_the_end() {
    let ctx = Context::default();
    let mut reader = fixture(&ctx);
    reader.toggle_strip();
    for (time, x, expected) in [
        (0.0, None, 0),
        (0.1, Some(990.), 0),
        (0.25, Some(500.), 0),
        (0.6, None, 0),
        (0.7, Some(990.), 0),
        (1.1, None, 1),
        (1.2, Some(10.), 1),
        (1.6, None, 0),
    ] {
        let mut input = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1000., 600.))),
            time: Some(time),
            focused: true,
            ..Default::default()
        };
        if let Some(x) = x {
            input.events.push(Event::PointerMoved(pos2(x, 490.)));
        }
        ctx.run_ui(input, |ui| reader.show_filmstrip(ui))
            .drop_without_applying_deltas();
        assert_eq!(reader.filmstrip, Some(expected), "at {time}");
        assert_eq!(reader.page, 0);
    }
    assert!(reader.edge_scroll.is_none());
}

#[test]
fn preview_is_separate_from_the_reading_position() {
    let ctx = Context::default();
    let mut reader = fixture(&ctx);
    reader.rtl = true;
    reader.panel = 2;
    reader.toggle_strip();
    for (key, expected) in [
        (Key::ArrowRight, 0),
        (Key::ArrowLeft, 1),
        (Key::PageUp, 0),
        (Key::PageDown, 1),
    ] {
        let mut input = RawInput::default();
        input.events.push(Event::Key {
            key,
            physical_key: Some(key),
            pressed: true,
            repeat: false,
            modifiers: Modifiers::NONE,
        });
        ctx.run_ui(input, |ui| reader.keys(ui.ctx()))
            .drop_without_applying_deltas();
        assert_eq!(reader.filmstrip, Some(expected));
    }
    reader.toggle_strip();
    assert_eq!((reader.page, reader.panel), (0, 2));
    reader.toggle_strip();
    reader.commit_preview(&ctx, 0);
    assert_eq!(reader.panel, 2);
    reader.toggle_strip();
    reader.commit_preview(&ctx, 1);
    assert_eq!((reader.page, reader.panel), (1, 0));
    assert_eq!(reader.filmstrip, None);
}

#[test]
fn extra_detail_tracks_the_view_without_changing_panels_or_lookahead() {
    let ctx = Context::default();
    let frame = |reader: &mut Reader| {
        let input = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(800., 600.))),
            max_texture_side: Some(4096),
            ..Default::default()
        };
        ctx.run_ui(input, |ui| reader.canvas(ui))
            .drop_without_applying_deltas();
    };
    let settle = |reader: &mut Reader| {
        let deadline = std::time::Instant::now() + Duration::from_secs(30);
        while reader.book.as_ref().unwrap().loading {
            reader.receive();
            assert!(std::time::Instant::now() < deadline);
            std::thread::sleep(Duration::from_millis(1));
        }
    };
    let mut reader = Reader::new();
    reader.ai = false;
    frame(&mut reader);
    let path = std::env::temp_dir().join(format!("panelight-zoom-{}.bmp", std::process::id()));
    image::RgbImage::new(2560, 320).save(&path).unwrap();
    let book = Book::Images(vec![path.clone(), path.clone()]);
    reader.book = Some(previews::OpenBook::new(book, ctx.clone()));
    reader.load(&ctx, 0, false);
    settle(&mut reader);
    reader.guided = false;
    frame(&mut reader);
    assert_eq!(reader.current.texture.as_ref().unwrap().size(), [2048, 256]);
    assert!(!reader.book.as_ref().unwrap().loading);
    reader.zoom = 0.1;
    reader.pan = vec2(80., 50.);
    frame(&mut reader);
    assert_eq!((reader.zoom, reader.pan), (0.25, Vec2::ZERO));
    reader.fit();
    assert_eq!(reader.zoom, 1.);
    let ahead = reader.ahead.texture.as_ref().unwrap().id();
    let panels = reader.current.panels.clone();
    reader.zoom = 4.;
    frame(&mut reader);
    settle(&mut reader);
    assert_eq!(reader.current.detail.as_ref().unwrap().size(), [2560, 320]);
    assert_eq!(reader.current.panels, panels);
    assert_eq!(reader.ahead.texture.as_ref().unwrap().id(), ahead);
    reader.fit();
    frame(&mut reader);
    assert!(reader.current.detail.is_none());
    reader.load(&ctx, 1, false);
    reader.current.panels = vec![[0, 0, 200, 200]];
    reader.select(0);
    frame(&mut reader);
    settle(&mut reader);
    assert!(reader.current.detail.is_some());
    reader.load(&ctx, 0, false);
    settle(&mut reader);
    assert!(reader.ahead.detail.is_none());
    std::fs::remove_file(path).unwrap();
}

#[test]
fn zoom_keys_follow_toolbar_steps_and_limits() {
    let ctx = Context::default();
    let mut reader = fixture(&ctx);
    for (start, key, modifiers, expected) in [
        (1., Key::Plus, Modifiers::SHIFT, 1.25),
        (1., Key::Equals, Modifiers::NONE, 1.25),
        (1., Key::Minus, Modifiers::NONE, 0.8),
        (7., Key::Plus, Modifiers::NONE, MAX_ZOOM),
        (0.3, Key::Minus, Modifiers::NONE, MIN_ZOOM),
        (1., Key::Minus, Modifiers::COMMAND, 1.),
    ] {
        reader.zoom = start;
        let mut input = RawInput::default();
        input.events.push(Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers,
        });
        ctx.run_ui(input, |ui| reader.keys(ui.ctx()))
            .drop_without_applying_deltas();
        assert_eq!(reader.zoom, expected);
    }
}

#[test]
fn typing_zoom_does_not_trigger_reader_shortcuts() {
    let ctx = Context::default();
    let mut reader = fixture(&ctx);
    reader.zoom = 1.5;
    reader.zoom_edit = Some(String::new());
    ctx.memory_mut(|m| m.request_focus(Id::new("zoom-percent")));
    for (key, text, expected) in [
        (Key::Plus, "", 1.5),
        (Key::Minus, "", 1.5),
        (Key::Num0, "80%", 1.5),
        (Key::Enter, "", 0.8),
        (Key::Escape, "", 0.8),
    ] {
        if key == Key::Escape {
            reader.zoom_edit = Some("200".into());
        }
        let mut input = RawInput::default();
        input.events.push(Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::NONE,
        });
        if !text.is_empty() {
            input.events.push(Event::Text(text.into()));
        }
        ctx.run_ui(input, |ui| {
            reader.keys(ui.ctx());
            reader.zoom_control(ui);
        })
        .drop_without_applying_deltas();
        assert_eq!(reader.zoom, expected);
        assert!(reader.guided);
    }
    assert!(reader.zoom_edit.is_none());
}

#[test]
fn navigation_preserves_zoom_and_recenters_the_art() {
    let ctx = Context::default();
    let mut reader = fixture(&ctx);
    reader.current.panels = vec![[0, 0, 20, 20], [20, 0, 40, 20]];
    for zoom in [0.8, 2.] {
        reader.zoom = zoom;
        reader.pan = vec2(10., 20.);
        reader.select(1);
        assert_eq!((reader.zoom, reader.pan), (zoom, Vec2::ZERO));
        reader.pan = vec2(-10., 20.);
        reader.step(&ctx, true, true);
        assert_eq!(
            (reader.page, reader.zoom, reader.pan),
            (1, zoom, Vec2::ZERO)
        );
        reader.step(&ctx, false, true);
        assert_eq!((reader.page, reader.zoom), (0, zoom));
    }
    reader.fit();
    assert_eq!(reader.zoom, 1.);
}

#[test]
fn prepared_page_is_promoted_without_another_request() {
    let ctx = Context::default();
    let mut reader = fixture(&ctx);
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(3);
    while !reader.ahead.ready() {
        reader.receive();
        assert!(std::time::Instant::now() < deadline, "lookahead timed out");
        std::thread::sleep(std::time::Duration::from_millis(1));
    }
    assert_eq!(reader.page, 0);
    let id = reader.ahead.texture.as_ref().unwrap().id();
    let panels = reader.ahead.panels.clone();
    assert!(!panels.is_empty());
    reader.zoom = 0.8;
    reader.step(&ctx, true, false);
    assert_eq!(reader.page, 1);
    assert_eq!(reader.zoom, 0.8);
    assert_eq!(reader.current.texture.as_ref().unwrap().id(), id);
    assert_eq!(reader.current.panels, panels);
    assert!(!reader.book.as_ref().unwrap().loading);
    assert!(reader.ahead.texture.is_none());
}

#[cfg(target_os = "macos")]
#[test]
fn mac_wheel_handles_fractional_lines_and_short_precise_scrolls() {
    let ctx = Context::default();
    let mut reader = Reader::new();
    reader.current.panels = vec![[0, 0, 40, 40], [40, 0, 80, 40], [80, 0, 120, 40]];
    ctx.run_ui(RawInput::default(), |_| {})
        .drop_without_applying_deltas();
    use MouseWheelUnit::{Line, Point};
    for (time, unit, amount, modifiers, expected) in [
        (1.00, Line, -0.1, Modifiers::NONE, 1),
        (1.02, Line, 0.1, Modifiers::NONE, 0),
        (2.00, Point, -6., Modifiers::NONE, 0),
        (2.02, Point, -6., Modifiers::NONE, 1),
        (2.04, Point, -12., Modifiers::NONE, 1),
        (2.06, Point, -48., Modifiers::NONE, 2),
        (3.00, Point, 60., Modifiers::CTRL, 2),
        (3.01, Point, 12., Modifiers::NONE, 1),
    ] {
        let mut input = RawInput {
            time: Some(time),
            ..Default::default()
        };
        input.events.push(Event::PointerMoved(pos2(100., 100.)));
        input.events.push(Event::MouseWheel {
            unit,
            delta: vec2(0., amount),
            phase: TouchPhase::Move,
            modifiers,
        });
        ctx.run_ui(input, |ui| reader.wheel(ui))
            .drop_without_applying_deltas();
        assert_eq!(reader.panel, expected);
    }
}

#[test]
fn wheel_moves_one_panel_and_respects_zoom_and_direction() {
    let ctx = Context::default();
    let mut reader = Reader::new();
    reader.current.panels = vec![[0, 0, 40, 40], [40, 0, 80, 40], [80, 0, 120, 40]];
    ctx.run_ui(RawInput::default(), |_| {})
        .drop_without_applying_deltas();
    for (rtl, lines, modifiers, expected) in [
        (false, -1., Modifiers::NONE, 1),
        (false, 1., Modifiers::CTRL, 1),
        (false, 1., Modifiers::NONE, 0),
        (true, 1., Modifiers::NONE, 1),
        (true, -1., Modifiers::NONE, 0),
    ] {
        reader.rtl = rtl;
        let mut input = RawInput::default();
        input.events.push(Event::PointerMoved(pos2(100., 100.)));
        input.events.push(Event::MouseWheel {
            unit: MouseWheelUnit::Line,
            delta: vec2(0., lines),
            phase: TouchPhase::Move,
            modifiers,
        });
        ctx.run_ui(input, |ui| reader.wheel(ui))
            .drop_without_applying_deltas();
        assert_eq!(reader.panel, expected);
    }
}

#[test]
fn arrow_keys_follow_reading_direction() {
    let ctx = Context::default();
    let mut reader = fixture(&ctx);
    reader.current.panels = vec![[0, 0, 50, 50], [55, 0, 100, 50]];
    for (rtl, key, expected) in [
        (false, Key::ArrowRight, 1),
        (false, Key::ArrowLeft, 0),
        (true, Key::ArrowLeft, 1),
        (true, Key::ArrowRight, 0),
    ] {
        reader.rtl = rtl;
        let mut input = RawInput::default();
        input.events.push(Event::Key {
            key,
            physical_key: Some(key),
            pressed: true,
            repeat: false,
            modifiers: Modifiers::NONE,
        });
        ctx.run_ui(input, |ui| reader.keys(ui.ctx()))
            .drop_without_applying_deltas();
        assert_eq!(reader.panel, expected);
    }
}

#[test]
fn manual_order_survives_direction_changes_and_redisplay() {
    let ctx = Context::default();
    let mut reader = Reader::new();
    let custom = vec![[10, 0, 20, 10], [0, 0, 10, 10], [0, 10, 20, 20]];
    reader.layouts.insert(
        0,
        progress::Layout {
            size: [20, 20],
            panels: custom.clone(),
        },
    );
    reader.display(Page {
        texture: Some(previews::texture(&ctx, &image::RgbImage::new(20, 20))),
        panels: vec![[0, 0, 10, 20], [10, 0, 20, 20]],
        ..Default::default()
    });
    assert_eq!(reader.current.panels, custom);
    reader.rtl = true;
    reader.order_automatic();
    assert_eq!(reader.current.panels, custom);
    assert_eq!(
        reader.current.automatic.as_ref().unwrap()[0],
        [10, 0, 20, 20]
    );
    let page = std::mem::take(&mut reader.current);
    reader.display(page);
    assert_eq!(reader.current.panels, custom);
}

#[test]
fn return_restores_one_view_after_preview_or_bookmark() {
    let ctx = Context::default();
    let mut reader = fixture(&ctx);
    let page = || Page {
        texture: Some(previews::texture(&ctx, &image::RgbImage::new(40, 20))),
        panels: vec![[0, 0, 20, 20], [20, 0, 40, 20]],
        ..Default::default()
    };
    reader.display(page());
    reader.select(1);
    reader.zoom = 2.;
    reader.pan = vec2(5., -10.);
    let start = reader.position().unwrap();
    reader.commit_preview(&ctx, 1);
    reader.fit();
    reader.return_to_view(&ctx);
    reader.display(page());
    assert_eq!(reader.position(), Some(start));
    assert_eq!((reader.zoom, reader.pan), (2., vec2(5., -10.)));
    assert!(reader.before_jump.is_none());
    reader.visit_bookmark(
        &ctx,
        Position {
            panel: 0,
            rtl: true,
            guided: false,
            ..start
        },
    );
    reader.step(&ctx, true, true);
    reader.return_to_view(&ctx);
    reader.display(page());
    assert_eq!(reader.position(), Some(start));
}

#[test]
fn panel_boundaries() {
    let ctx = Context::default();
    let mut reader = Reader::new();
    reader.panel = usize::MAX;
    reader.display(Page {
        panels: vec![[0, 0, 50, 50], [55, 0, 100, 50]],
        ..Default::default()
    });
    assert!(reader.error.is_none());
    assert_eq!(reader.panel, 1);
    reader.step(&ctx, true, false);
    assert_eq!(reader.panel, 1);
    reader.step(&ctx, false, false);
    assert_eq!(reader.panel, 0);
}

#[test]
fn pointer_zoom_preserves_the_target_and_respects_limits() {
    let ctx = Context::default();
    let mut reader = Reader::new();
    reader.current.texture = Some(previews::texture(&ctx, &image::RgbImage::new(200, 100)));
    reader.current.panels = vec![[100, 0, 200, 100]];
    let screen = Rect::from_min_size(Pos2::ZERO, vec2(600., 600.));
    let offset = vec2(60., -40.);
    let frame = |reader: &mut Reader, event| {
        let input = RawInput {
            screen_rect: Some(screen),
            events: vec![Event::PointerMoved(screen.center() + offset), event],
            ..Default::default()
        };
        ctx.run_ui(input, |ui| reader.canvas(ui))
            .drop_without_applying_deltas();
    };
    frame(&mut reader, Event::Zoom(1.));
    for (factor, zoom) in [(2., 2.), (10., MAX_ZOOM), (0.5, 4.)] {
        frame(&mut reader, Event::Zoom(factor));
        assert_eq!(reader.zoom, zoom);
        assert_eq!((offset - reader.pan) / zoom, offset);
    }
    frame(&mut reader, Event::Zoom(0.01));
    assert_eq!((reader.zoom, reader.pan), (MIN_ZOOM, Vec2::ZERO));
    reader.fit();
    frame(
        &mut reader,
        Event::MouseWheel {
            unit: MouseWheelUnit::Line,
            delta: vec2(0., 1.),
            phase: TouchPhase::Move,
            modifiers: Modifiers::CTRL,
        },
    );
    assert!(reader.zoom > 1.);
    assert!(((offset - reader.pan) / reader.zoom - offset).length() < 0.001);
}

#[test]
fn fit_width_aligns_top_and_resets_with_0_or_1() {
    let ctx = Context::default();
    let mut reader = fixture(&ctx);
    reader.guided = false;
    reader.current.texture = Some(previews::texture(&ctx, &image::RgbImage::new(200, 800)));
    let screen = Rect::from_min_size(Pos2::ZERO, vec2(400., 300.));
    let frame = |reader: &mut Reader, key: Option<Key>| {
        let mut input = RawInput {
            screen_rect: Some(screen),
            ..Default::default()
        };
        if let Some(key) = key {
            input.events.push(Event::Key {
                key,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: Modifiers::NONE,
            });
        }
        ctx.run_ui(input, |ui| {
            reader.keys(ui.ctx());
            reader.canvas(ui);
        })
        .drop_without_applying_deltas();
    };
    frame(&mut reader, Some(Key::Num2));
    assert!(reader.fit_width);
    assert!(reader.last_max_pan.y > 0.);
    assert_eq!(reader.pan.y, reader.last_max_pan.y);
    frame(&mut reader, Some(Key::Num1));
    assert!(!reader.fit_width);
    assert_eq!(reader.pan, Vec2::ZERO);
    frame(&mut reader, Some(Key::Num2));
    assert!(reader.fit_width);
    frame(&mut reader, Some(Key::Num0));
    assert!(!reader.fit_width);
}

#[test]
fn arrow_keys_pan_when_zoomed_before_stepping() {
    let ctx = Context::default();
    let mut reader = fixture(&ctx);
    reader.guided = false;
    reader.current.texture = Some(previews::texture(&ctx, &image::RgbImage::new(400, 400)));
    reader.zoom = 3.;
    let screen = Rect::from_min_size(Pos2::ZERO, vec2(400., 400.));
    let press = |reader: &mut Reader, key: Option<Key>| {
        let mut input = RawInput {
            screen_rect: Some(screen),
            ..Default::default()
        };
        if let Some(key) = key {
            input.events.push(Event::Key {
                key,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: Modifiers::NONE,
            });
        }
        ctx.run_ui(input, |ui| {
            reader.keys(ui.ctx());
            reader.canvas(ui);
        })
        .drop_without_applying_deltas();
    };
    press(&mut reader, None);
    press(&mut reader, Some(Key::ArrowDown));
    assert!(reader.pan.y < 0.);
    press(&mut reader, Some(Key::ArrowUp));
    assert_eq!(reader.pan.y, 0.);
    press(&mut reader, Some(Key::ArrowRight));
    assert_eq!(reader.page, 0);
    assert!(reader.pan.x < 0.);
    // Pan past the edge, then one more Right turns the page.
    for _ in 0..8 {
        if reader.page > 0 {
            break;
        }
        press(&mut reader, Some(Key::ArrowRight));
    }
    assert_eq!(reader.page, 1);
}

#[test]
fn spread_mode_toggles_in_full_page_and_steps_by_two() {
    let ctx = Context::default();
    let mut reader = fixture(&ctx);
    let press_s = |reader: &mut Reader| {
        let mut input = RawInput::default();
        input.events.push(Event::Key {
            key: Key::S,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::NONE,
        });
        ctx.run_ui(input, |ui| reader.keys(ui.ctx()))
            .drop_without_applying_deltas();
    };
    // Ignored in Guided mode.
    press_s(&mut reader);
    assert!(!reader.spread);
    // Works in Full page mode.
    reader.guided = false;
    press_s(&mut reader);
    assert!(reader.spread);
    reader.current.texture = Some(previews::texture(&ctx, &image::RgbImage::new(200, 300)));
    reader.ahead.texture = Some(previews::texture(&ctx, &image::RgbImage::new(200, 300)));
    let screen = Rect::from_min_size(Pos2::ZERO, vec2(800., 600.));
    ctx.run_ui(
        RawInput {
            screen_rect: Some(screen),
            ..Default::default()
        },
        |ui| reader.canvas(ui),
    )
    .drop_without_applying_deltas();
    // Fixture has 2 pages, so stepping forward from a full spread stays on page 0.
    reader.step(&ctx, true, true);
    assert_eq!(reader.page, 0);
    press_s(&mut reader);
    assert!(!reader.spread);
}

#[test]
fn zoomed_pan_allows_pulling_boundary_text_inward() {
    let ctx = Context::default();
    let mut reader = Reader::new();
    reader.guided = false;
    reader.current.texture = Some(previews::texture(&ctx, &image::RgbImage::new(200, 200)));
    let screen = Rect::from_min_size(Pos2::ZERO, vec2(400., 400.));
    let frame = |reader: &mut Reader| {
        ctx.run_ui(
            RawInput {
                screen_rect: Some(screen),
                ..Default::default()
            },
            |ui| reader.canvas(ui),
        )
        .drop_without_applying_deltas();
    };
    // At 100% the page fits tightly with no drift margin.
    frame(&mut reader);
    assert_eq!(reader.last_max_pan, Vec2::ZERO);
    // When zoomed in, max_pan includes extra breathing room past the strict edge overflow.
    reader.zoom = 2.;
    frame(&mut reader);
    let inner = screen.shrink(24.).size();
    let strict_overflow = (inner * 2. - inner) * 0.5;
    assert!(reader.last_max_pan.x > strict_overflow.x);
    assert!(reader.last_max_pan.y > strict_overflow.y);
}

#[test]
fn panel_edits_json_round_trips_and_rejects_invalid_bounds() {
    let mut layouts = progress::Layouts::new();
    layouts.insert(
        0,
        progress::Layout {
            size: [100, 200],
            panels: vec![[0, 0, 100, 100], [0, 100, 100, 200]],
        },
    );
    layouts.insert(
        3,
        progress::Layout {
            size: [80, 60],
            panels: vec![[10, 10, 70, 50]],
        },
    );
    let json = progress::export_layouts_json(&layouts);
    let parsed = progress::import_layouts_json(&json).unwrap();
    assert_eq!(parsed, layouts);
    assert!(
        progress::import_layouts_json(r#"{"pages":{"0":{"size":[10,10],"panels":[[0,0,20,10]]}}}"#)
            .is_err()
    );
}

#[test]
fn sidebar_help_and_scroll_mode_toggles() {
    let ctx = Context::default();
    let mut reader = fixture(&ctx);
    let press = |reader: &mut Reader, key: Key| {
        let mut input = RawInput::default();
        input.events.push(Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::NONE,
        });
        ctx.run_ui(input, |ui| reader.keys(ui.ctx()))
            .drop_without_applying_deltas();
    };
    assert!(reader.sidebar_open);
    press(&mut reader, Key::Tab);
    assert!(!reader.sidebar_open);
    press(&mut reader, Key::Tab);
    assert!(reader.sidebar_open);
    press(&mut reader, Key::Questionmark);
    assert!(reader.help_open);
    press(&mut reader, Key::Escape);
    assert!(!reader.help_open);
    reader.guided = false;
    press(&mut reader, Key::V);
    assert!(reader.scroll_mode);
    assert!(reader.fit_width);
    press(&mut reader, Key::S);
    assert!(reader.spread && !reader.scroll_mode);
}

#[test]
fn export_panels_cbz_writes_cropped_panel_pages() {
    let book = Book::open(std::path::Path::new("tests/fixtures/pages.cbr")).unwrap();
    let (w, h) = book.reader().page_limited(0, 4096).unwrap().0.dimensions();
    let mut layouts = progress::Layouts::new();
    layouts.insert(
        0,
        progress::Layout {
            size: [w as usize, h as usize],
            panels: vec![[0, 0, w / 2, h], [w / 2, 0, w, h]],
        },
    );
    let out = std::env::temp_dir().join(format!("panelight-export-{}.cbz", std::process::id()));
    let count = export::panels_to_cbz(&book, &layouts, false, false, &out, None).unwrap();
    assert_eq!(count, 3);
    let exported = Book::open(&out).unwrap();
    assert_eq!(exported.len(), 3);
    std::fs::remove_file(out).unwrap();
}

#[test]
fn export_panels_cbz_scales_base_edits_for_high_res_pages() {
    let dir = std::env::temp_dir().join(format!("panelight-hires-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let img_path = dir.join("page.png");
    image::RgbImage::new(2400, 3000).save(&img_path).unwrap();
    let book = Book::open(&img_path).unwrap();
    // Layouts are saved at base resolution (long edge capped at 2048).
    let mut layouts = progress::Layouts::new();
    layouts.insert(
        0,
        progress::Layout {
            size: [1638, 2048],
            panels: vec![[0, 0, 1638, 1024], [0, 1024, 1638, 2048]],
        },
    );
    let out = dir.join("panels.cbz");
    let count = export::panels_to_cbz(&book, &layouts, false, false, &out, None).unwrap();
    assert_eq!(count, 2);
    let exported = Book::open(&out).unwrap();
    assert_eq!(exported.len(), 2);
    assert_eq!(
        exported
            .reader()
            .page_limited(0, 4096)
            .unwrap()
            .0
            .dimensions(),
        (2400, 1500)
    );
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn spread_mode_steps_by_one_on_landscape_pages() {
    let ctx = Context::default();
    let mut reader = fixture(&ctx);
    reader.guided = false;
    reader.spread = true;
    // Current page is landscape: only 1 page is shown, so Next must advance by 1, not 2.
    reader.current.texture = Some(previews::texture(&ctx, &image::RgbImage::new(400, 200)));
    reader.ahead.texture = Some(previews::texture(&ctx, &image::RgbImage::new(200, 300)));
    reader.step(&ctx, true, false);
    assert_eq!(reader.page, 1);
}

#[test]
fn scroll_mode_pans_on_wheel_and_advances_past_seam() {
    let ctx = Context::default();
    let mut reader = fixture(&ctx);
    reader.guided = false;
    reader.scroll_mode = true;
    reader.fit_width = true;
    reader.align_top = true;
    reader.current.texture = Some(previews::texture(&ctx, &image::RgbImage::new(200, 400)));
    reader.ahead.texture = Some(previews::texture(&ctx, &image::RgbImage::new(200, 400)));
    let screen = Rect::from_min_size(Pos2::ZERO, vec2(400., 300.));
    let run = |reader: &mut Reader, wheel: Option<f32>| {
        let mut input = RawInput {
            screen_rect: Some(screen),
            ..Default::default()
        };
        if let Some(dy) = wheel {
            input.events.push(Event::PointerMoved(pos2(200., 150.)));
            input.events.push(Event::MouseWheel {
                unit: MouseWheelUnit::Point,
                delta: vec2(0., dy),
                phase: TouchPhase::Move,
                modifiers: Modifiers::NONE,
            });
        }
        ctx.run_ui(input, |ui| reader.canvas(ui))
            .drop_without_applying_deltas();
    };
    run(&mut reader, None);
    let top_pan = reader.pan.y;
    assert_eq!(reader.page, 0);
    // Small wheel scrolls pan without jumping pages.
    run(&mut reader, Some(-100.));
    assert_eq!(reader.page, 0);
    assert!(reader.pan.y < top_pan);
    // Scrolling past the entire first page hands off to page 1.
    for _ in 0..10 {
        if reader.page == 1 {
            break;
        }
        run(&mut reader, Some(-200.));
    }
    assert_eq!(reader.page, 1);
}

#[test]
fn help_modal_blocks_wheel_and_home_clears_path() {
    let ctx = Context::default();
    let mut reader = fixture(&ctx);
    reader.current_path = Some("sample.cbz".into());
    reader.title = "Sample".into();
    reader.current.panels = vec![[0, 0, 40, 40], [40, 0, 80, 40]];
    reader.help_open = true;
    let mut input = RawInput::default();
    input.events.push(Event::PointerMoved(pos2(100., 100.)));
    input.events.push(Event::MouseWheel {
        unit: MouseWheelUnit::Line,
        delta: vec2(0., -1.),
        phase: TouchPhase::Move,
        modifiers: Modifiers::NONE,
    });
    ctx.run_ui(input, |ui| reader.wheel(ui))
        .drop_without_applying_deltas();
    assert_eq!(reader.panel, 0);
    reader.go_home();
    assert!(reader.current_path.is_none());
    assert!(reader.title.is_empty());
}

#[test]
fn spread_offset_displays_cover_solo_and_steps_between_cover_and_first_spread() {
    let ctx = Context::default();
    let mut reader = fixture(&ctx);
    reader.guided = false;
    reader.spread = true;
    reader.current.texture = Some(previews::texture(&ctx, &image::RgbImage::new(200, 300)));
    reader.ahead.texture = Some(previews::texture(&ctx, &image::RgbImage::new(200, 300)));
    assert!(!reader.spread_offset);
    assert!(reader.showing_spread());

    let press_shift_s = |reader: &mut Reader| {
        let mut input = RawInput::default();
        input.events.push(Event::Key {
            key: Key::S,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::SHIFT,
        });
        ctx.run_ui(input, |ui| reader.keys(ui.ctx()))
            .drop_without_applying_deltas();
        let mut release = RawInput::default();
        release.events.push(Event::Key {
            key: Key::S,
            physical_key: None,
            pressed: false,
            repeat: false,
            modifiers: Modifiers::NONE,
        });
        ctx.run_ui(release, |ui| reader.keys(ui.ctx()))
            .drop_without_applying_deltas();
    };
    press_shift_s(&mut reader);
    assert!(reader.spread);
    assert!(reader.spread_offset);
    assert_eq!(reader.page, 0);
    assert!(!reader.showing_spread());

    reader.step(&ctx, true, false);
    assert_eq!(reader.page, 1);

    reader.step(&ctx, false, false);
    assert_eq!(reader.page, 0);
    assert!(!reader.showing_spread());

    press_shift_s(&mut reader);
    assert!(reader.spread);
    assert!(!reader.spread_offset);
}

#[test]
fn open_book_panel_cache_and_ai_toggle_re_request_cleanly() {
    let ctx = Context::default();
    let mut reader = fixture(&ctx);
    let settle = |reader: &mut Reader| {
        let deadline = std::time::Instant::now() + Duration::from_secs(30);
        while reader.book.as_ref().unwrap().loading
            || !reader.current.ready()
            || (reader.page + 1 < reader.book.as_ref().unwrap().len && !reader.ahead.ready())
        {
            reader.receive();
            assert!(std::time::Instant::now() < deadline, "page load timed out");
            std::thread::sleep(Duration::from_millis(1));
        }
    };

    reader.ai_available = false;
    reader.ai = false;
    settle(&mut reader);
    let page0_panels = reader.current.panels.clone();
    assert!(!page0_panels.is_empty());

    // Revisiting page 0 after page 1 returns the same cached panels cleanly.
    reader.load(&ctx, 1, false);
    settle(&mut reader);
    assert_eq!(reader.page, 1);
    reader.load(&ctx, 0, false);
    settle(&mut reader);
    assert_eq!(reader.page, 0);
    assert_eq!(reader.current.panels, page0_panels);

    // toggle_ai is a no-op when ai_available is false.
    reader.toggle_ai(&ctx);
    assert!(!reader.ai);
    assert_eq!(reader.current.panels, page0_panels);

    // When ai_available is true, toggle_ai flips self.ai, clears ahead/panels, and re-requests.
    reader.ai_available = true;
    reader.toggle_ai(&ctx);
    assert!(reader.ai);
    assert!(reader.current.panels.is_empty());
    assert!(reader.current.automatic.is_none());
    assert!(reader.current.error.is_none());
    assert!(reader.ahead.texture.is_none() && reader.ahead.panels.is_empty());
    assert!(reader.book.as_ref().unwrap().loading);
    settle(&mut reader);
    assert!(!reader.current.panels.is_empty());

    // Toggling back to Lite re-requests and restores the cached Lite panels for page 0.
    reader.toggle_ai(&ctx);
    assert!(!reader.ai);
    assert!(reader.current.panels.is_empty());
    assert!(reader.ahead.texture.is_none() && reader.ahead.panels.is_empty());
    assert!(reader.book.as_ref().unwrap().loading);
    settle(&mut reader);
    assert_eq!(reader.current.panels, page0_panels);
}

#[test]
fn night_ink_key_toggles_invert_and_preserves_uninverted_panel_detection() {
    let ctx = Context::default();
    let mut reader = Reader::new();
    reader.ai = false;
    reader.settings.invert = false;
    reader.last_invert = false;

    // Two distinct dark panels on light paper so Lite detects 2 panels on uninverted pixels.
    let mut img = image::RgbImage::from_pixel(240, 200, image::Rgb([240, 240, 240]));
    for y in 20..180 {
        for x in 20..100 {
            img.put_pixel(x, y, image::Rgb([20, 20, 20]));
        }
        for x in 140..220 {
            img.put_pixel(x, y, image::Rgb([20, 20, 20]));
        }
    }
    let path = std::env::temp_dir().join(format!("panelight-invert-{}.bmp", std::process::id()));
    img.save(&path).unwrap();

    let book = Book::Images(vec![path.clone()]);
    reader.book = Some(previews::OpenBook::new(book, ctx.clone()));
    reader.load(&ctx, 0, false);

    let settle = |reader: &mut Reader| {
        let deadline = std::time::Instant::now() + Duration::from_secs(5);
        while reader.book.as_ref().unwrap().loading || !reader.current.ready() {
            reader.receive();
            assert!(std::time::Instant::now() < deadline, "page load timed out");
            std::thread::sleep(Duration::from_millis(1));
        }
    };
    let mut uploaded = std::collections::HashMap::<TextureId, [u8; 3]>::new();
    let collect = |uploaded: &mut std::collections::HashMap<TextureId, [u8; 3]>,
                   out: egui::FullOutput| {
        for (tex_id, deltas) in &out.textures_delta.set {
            for delta in deltas {
                let ImageData::Color(color) = &delta.image;
                let px = color.pixels[0];
                uploaded.insert(*tex_id, [px.r(), px.g(), px.b()]);
            }
        }
        out.drop_without_applying_deltas();
    };

    settle(&mut reader);
    let panels_normal = reader.current.panels.clone();
    assert_eq!(panels_normal.len(), 2);
    let normal_id = reader.current.texture.as_ref().unwrap().id();
    collect(&mut uploaded, ctx.run_ui(RawInput::default(), |_| {}));
    assert_eq!(uploaded.get(&normal_id).copied(), Some([240, 240, 240]));

    // Press Key::I to enable Night Ink (invert).
    let mut input = RawInput::default();
    input.events.push(Event::Key {
        key: Key::I,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: Modifiers::NONE,
    });
    collect(&mut uploaded, ctx.run_ui(input, |ui| reader.keys(ui.ctx())));
    assert!(reader.settings.invert);
    assert!(reader.last_invert);
    assert!(reader.current.texture.is_none());
    assert!(reader.current.panels.is_empty());
    assert!(reader.book.as_ref().unwrap().loading);

    settle(&mut reader);
    assert_eq!(reader.current.panels, panels_normal);
    let inverted_id = reader.current.texture.as_ref().unwrap().id();
    collect(&mut uploaded, ctx.run_ui(RawInput::default(), |_| {}));
    assert_eq!(uploaded.get(&inverted_id).copied(), Some([15, 15, 15]));

    std::fs::remove_file(path).unwrap();
}

#[test]
fn per_comic_ai_position_tracks_availability_and_ignores_ai_in_same_place() {
    let ctx = Context::default();
    let mut reader = fixture(&ctx);
    reader.current.texture = Some(previews::texture(&ctx, &image::RgbImage::new(20, 20)));
    reader.current.panels = vec![[0, 0, 20, 20]];
    reader.ai_available = false;
    reader.ai = false;
    let p_none = reader.position().unwrap();
    assert_eq!(p_none.ai, None);

    reader.ai_available = true;
    reader.ai = false;
    let p_lite = reader.position().unwrap();
    assert_eq!(p_lite.ai, Some(false));

    reader.ai = true;
    let p_ai = reader.position().unwrap();
    assert_eq!(p_ai.ai, Some(true));

    assert!(p_none.same_place(p_lite));
    assert!(p_lite.same_place(p_ai));
    assert_ne!(p_lite, p_ai);
}
