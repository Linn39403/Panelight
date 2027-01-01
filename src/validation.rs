//! Release-only measurements driven by scripts/bench.py. Keep model loading,
//! decoding, page ordering and cached navigation on the reader's real paths.
use super::*;
use std::{env, hint::black_box, time::Instant};

#[cfg(feature = "ai")]
thread_local! {
    static INFERENCE: std::cell::Cell<Option<bool>> = const { std::cell::Cell::new(None) };
}

#[cfg(feature = "ai")]
pub fn record_inference(fallback: bool) {
    INFERENCE.set(Some(fallback));
}

fn predict(image: &image::RgbImage, rtl: bool) -> (Vec<detect::Rect>, bool) {
    let mut boxes = detect::detect(image, cfg!(feature = "ai")).unwrap();
    detect::order(&mut boxes, rtl);
    #[cfg(feature = "ai")]
    let fallback = INFERENCE.take().expect("AI skipped model inference");
    #[cfg(not(feature = "ai"))]
    let fallback = false;
    (boxes, fallback)
}

fn measure<T>(name: &str, mut run: impl FnMut() -> T) {
    black_box(run());
    for _ in 0..20 {
        let start = Instant::now();
        let value = black_box(run());
        let elapsed = start.elapsed().as_nanos();
        drop(value);
        println!("METRIC {name} {elapsed}");
    }
}

#[test]
#[ignore = "run via scripts/bench.py in release mode"]
fn probe() {
    let root = PathBuf::from(env::var_os("PANELIGHT_CASES").unwrap());
    let sample = asset(SAMPLE);
    let cover = Book::open(&sample)
        .unwrap()
        .reader()
        .page_limited(0, 2048)
        .unwrap()
        .0;
    let start = Instant::now();
    let (boxes, _) = predict(&cover, false);
    println!("METRIC first_detection {}", start.elapsed().as_nanos());
    if env::var_os("PANELIGHT_FIRST_ONLY").is_some() {
        return;
    }

    measure("sample_decode", || {
        Book::open(&sample)
            .unwrap()
            .reader()
            .page_limited(0, 2048)
            .unwrap()
    });
    measure("sample_detection", || predict(&cover, false));
    let ctx = Context::default();
    let mut reader = Reader::new();
    reader.current.panels = boxes;
    assert!(reader.current.panels.len() >= 2);
    measure("cached_step", || {
        let next = reader.panel == 0;
        reader.step(&ctx, next, false);
        reader.panel
    });
    assert_eq!(reader.panel, 1);
    let detail = Book::open(&root.join("detail.png")).unwrap();
    for limit in [1024, 2048, 4096] {
        measure(&format!("decode_{limit}"), || {
            detail.reader().page_limited(0, limit).unwrap()
        });
    }

    let cases = std::fs::read_to_string(root.join("cases.txt")).unwrap();
    for (i, direction) in cases.lines().enumerate() {
        let image = if i == 0 {
            cover.clone()
        } else {
            image::open(root.join(format!("{i}.png")))
                .unwrap()
                .to_rgb8()
        };
        let start = Instant::now();
        let (panels, fallback) = predict(&image, direction == "rtl");
        let ns = start.elapsed().as_nanos();
        let (w, h) = image.dimensions();
        println!("PAGE {i} {w} {h} {ns} {fallback} {panels:?}");
    }
}

#[test]
fn unicode_folder_sorts_pages_and_opens_single_image() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("漫画 မြန်မာ");
    std::fs::create_dir(&path).unwrap();
    for n in [10, 2] {
        let file = path.join(format!("頁 {n}.png"));
        image::RgbImage::from_pixel(32, 32, image::Rgb([n, 0, 0]))
            .save(&file)
            .unwrap();
        assert_eq!(Book::open(&file).unwrap().len(), 1);
    }
    let book = Book::open(&path).unwrap();
    assert_eq!(book.len(), 2);
    let image = book.reader().page_limited(0, 128).unwrap().0;
    assert_eq!(image.get_pixel(0, 0)[0], 2);
}
