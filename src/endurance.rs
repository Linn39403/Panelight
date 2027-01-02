//! Driven by scripts/endurance.py with generated books and a disposable profile.
use super::*;
use std::{env, thread, time::Instant};

fn settle(reader: &mut Reader, ctx: &Context, width: usize) {
    let start = Instant::now();
    loop {
        reader.poll_open(ctx);
        reader.receive();
        assert!(reader.error.is_none(), "{:?}", reader.error);
        if reader.opening.target.is_none() && reader.current.ready() {
            break;
        }
        assert!(start.elapsed() < Duration::from_secs(60));
        thread::sleep(Duration::from_millis(10));
    }
    // The two books have distinct page dimensions, including on rapid switches.
    let texture = reader.current.texture.as_ref().unwrap();
    assert_eq!(texture.size(), [width, 480]);
    let size = vec2(800. + width as f32, 700.);
    let input = RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, size)),
        ..Default::default()
    };
    ctx.run_ui(input, |ui| reader.canvas(ui))
        .drop_without_applying_deltas();
    reader.remember();
    assert!(reader.error.is_none(), "{:?}", reader.error);
}

#[test]
#[ignore = "four-hour reader session with isolated state"]
fn session() {
    println!(); // Terminate any partial libtest banner before reporting events.
    let root = PathBuf::from(env::var_os("PANELIGHT_STRESS").unwrap());
    let state = PathBuf::from(env::var_os("XDG_STATE_HOME").unwrap());
    assert_eq!(state, root.join("state"));
    let ctx = Context::default();
    let mut reader = Reader::new();
    assert_eq!(reader.ai_available, cfg!(feature = "ai"));
    let books = [root.join("a.cbz"), root.join("b.cbz")];
    let correction = progress::Layout {
        size: [360, 480],
        panels: vec![[180, 0, 360, 480], [0, 0, 180, 480]],
    };
    if env::var_os("PANELIGHT_RESTART").is_some() {
        assert_eq!(progress::recent().unwrap()[0], books[1]);
        reader.open(&ctx, books[1].clone());
        settle(&mut reader, &ctx, 360);
        assert_eq!((reader.page, reader.panel), (0, 1));
        assert_eq!(reader.current.panels, correction.panels);
        println!("RESTORED");
        return;
    }
    let seconds: u64 = env::var("PANELIGHT_SECONDS").unwrap().parse().unwrap();
    let start = Instant::now();
    let mut actions = 0;
    for round in 0..120 {
        let index = round % 2;
        let width = 320 + index * 40;
        reader.open(&ctx, books[index].clone());
        settle(&mut reader, &ctx, width);
        assert_eq!(reader.book.as_ref().unwrap().len, 1024);
        reader.open(&ctx, books[1 - index].clone());
        reader.poll_open(&ctx);
        reader.opening.cancel();
        if reader.ai_available {
            reader.toggle_ai(&ctx);
        }
        for burst in 0..30 {
            for _ in 0..3 {
                actions += 1;
                reader.load(&ctx, (actions * 137) % 1024, false);
            }
            settle(&mut reader, &ctx, width);
            assert_eq!(reader.current_path.as_ref(), Some(&books[index]));
            let target = Duration::from_secs_f64(seconds as f64 * actions as f64 / 10800.);
            thread::sleep(target.saturating_sub(start.elapsed()));
            if burst % 5 == 0 {
                let busy = reader.book.as_ref().unwrap().loading;
                println!("PAGE {actions} {busy}");
            }
        }
        reader.go_home();
        ctx.run_ui(RawInput::default(), |ui| reader.show_home(ui))
            .drop_without_applying_deltas();
        println!("HOME {round} {actions}");
        // Stay at Home until the supervisor has sampled this round.
        let mut ack = String::new();
        std::io::stdin().read_line(&mut ack).unwrap();
        assert_eq!(ack.trim(), "sampled");
    }
    assert!(start.elapsed() >= Duration::from_secs(seconds));
    reader.open(&ctx, books[1].clone());
    settle(&mut reader, &ctx, 360);
    let progress = reader.progress.as_ref().unwrap();
    reader.layouts = progress.set_layout(0, Some(correction)).unwrap();
    reader.load(&ctx, 0, false);
    settle(&mut reader, &ctx, 360);
    reader.select(1);
    reader.remember();
    assert!(reader.error.is_none());
    println!("CHECKPOINT {actions}");
    thread::sleep(Duration::from_secs(60));
    panic!("supervisor did not interrupt the process");
}
