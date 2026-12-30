//! Panel detection on the local CPU. Rectangles are [left, top, right, bottom)
//! in original page pixels.
use image::GrayImage;
#[cfg(feature = "ai")]
use image::imageops;
#[cfg(not(target_arch = "wasm32"))]
use image::{Pixel, RgbImage};
#[cfg(feature = "ai")]
use ort::{session::Session, value::TensorRef};
#[cfg(feature = "ai")]
use std::{error::Error, path::Path, sync::Mutex};

pub type Rect = [u32; 4];

#[cfg(not(target_arch = "wasm32"))]
pub fn detect(image: &RgbImage, _use_model: bool) -> Result<Vec<Rect>, String> {
    let size = image.dimensions();
    #[cfg(feature = "ai")]
    if _use_model {
        let model = crate::asset("model/panels.onnx");
        if model.is_file() {
            let boxes = infer(image, &model).map_err(|e| format!("Panel detection failed: {e}"))?;
            match boxes.len() {
                0 => (),
                1 => return Ok(boxes), // Confident full page, no gutters to check.
                _ => return Ok(finish(&preview(image), size, boxes)),
            }
        }
    }
    Ok(detect_gray(&preview(image), size))
}

pub fn detect_gray(gray: &GrayImage, size: (u32, u32)) -> Vec<Rect> {
    finish(gray, size, gutters(gray, size))
}

fn finish(gray: &GrayImage, size: (u32, u32), mut boxes: Vec<Rect>) -> Vec<Rect> {
    if boxes.len() < 2 {
        return vec![[0, 0, size.0, size.1]];
    }
    crossing_dialogue(gray, size, &mut boxes);
    order(&mut boxes, false);
    boxes
}

fn scale(v: u32, from: u32, to: u32) -> u32 {
    (v * to + from / 2) / from
}

// A balloon can hide a horizontal gutter between neighboring columns.
// Look for aligned gaps at the frame edges, where the text rarely reaches.
fn crossing_dialogue(image: &GrayImage, (width, height): (u32, u32), boxes: &mut Vec<Rect>) {
    let h = image.height();
    let margin = h / 40;
    if margin < 3 {
        return;
    }
    // Inspect the preview, but only map changed edges back to source pixels.
    let frame = |[l, t, r, b]: Rect| {
        [
            scale(l, width, image.width()),
            scale(t, height, h),
            scale(r, width, image.width()),
            scale(b, height, h),
        ]
    };
    let bright = |x, y| image.get_pixel(x, y)[0] >= 245;
    // Repairs only move horizontal seams, so these side strips never change.
    let columns: Vec<_> = boxes.iter().copied().map(frame).collect();
    let mut start = 0;
    for end in 0..h {
        if columns.iter().all(|&[l, _, r, _]| {
            let strip = ((r - l) / 32).max(1);
            l < r && (l..l + strip).chain(r - strip..r).all(|x| bright(x, end))
        }) {
            continue;
        }
        let top = start;
        start = end + 1;
        // A gap spanning 1/40 of the source can round up by one preview row.
        if !(3.max(h / 160)..=h.div_ceil(40)).contains(&(end - top)) || end + h / 6 > h {
            continue;
        }

        // Only consider a shared break with lettering between white margins.
        let above = |&[_, t, _, b]: &Rect| t + h / 6 < top && b + margin >= top;
        if boxes.iter().copied().map(frame).filter(above).count() < 2 {
            continue;
        }
        for i in 0..boxes.len() {
            let rect @ [l, _, r, b] = frame(boxes[i]);
            if !above(&rect) {
                continue;
            }
            let mut ink = 0;
            let mut paper = 0;
            for y in top..end {
                for x in l..r {
                    let value = image.get_pixel(x, y)[0];
                    ink += u32::from(value < 160);
                    paper += u32::from(value >= 231);
                }
            }
            let area = (end - top) * (r - l);
            if ink * 50 < area || paper * 2 < area {
                continue;
            }
            let balloon = |y| {
                (l..r)
                    .filter(|&x| bright(x, y))
                    .nth(((r - l) / 12) as usize)
                    .is_some()
            };
            if !balloon(end + h / 80) {
                continue;
            }
            let Some(y) = (top - h / 12..top).rev().find(|&y| !balloon(y)) else {
                continue;
            };
            if top - y < h / 60 {
                continue;
            }
            // Move both crops together, or recover a missed lower panel.
            let cut = scale(y - h / 200, h, height);
            if let Some(j) = boxes.iter().copied().map(frame).position(|[x, y, u, v]| {
                x.abs_diff(l) < margin
                    && u.abs_diff(r) < margin
                    && y.abs_diff(end) < h / 12
                    && v > end + margin
            }) {
                boxes[j][1] = cut;
            } else if b > end + h / 6 {
                let [left, _, right, bottom] = boxes[i];
                boxes.push([left, cut, right, bottom]);
            } else {
                continue;
            }
            boxes[i][3] = cut;
        }
    }
}

#[cfg(feature = "ai")]
fn infer(image: &RgbImage, model: &Path) -> Result<Vec<Rect>, Box<dyn Error>> {
    const PLANE: usize = 576 * 576;
    type Cache = (Session, Vec<f32>, [[f32; 256]; 3]);
    static SESSION: Mutex<Option<Cache>> = Mutex::new(None);
    let mut cache = SESSION.lock().map_err(|_| "Model unavailable")?;
    let (session, data, lut) = match cache.as_mut() {
        Some(session) => session,
        None => cache.insert((
            Session::builder()?
                .with_intra_threads(
                    std::thread::available_parallelism().map_or(1, |n| n.get().min(2)),
                )?
                .with_execution_providers([ort::ep::CPU::default()
                    .with_arena_allocator(false)
                    .build()])?
                .with_memory_pattern(false)?
                .with_prepacking(false)?
                .commit_from_file(model)?,
            vec![0.; 3 * PLANE],
            [(0.485, 0.229), (0.456, 0.224), (0.406, 0.225)]
                .map(|(mean, std)| std::array::from_fn(|v| (v as f32 / 255.0 - mean) / std)),
        )),
    };

    // forkger/manga-panel-rfdetr expects stretched RGB in ImageNet-normalized CHW order.
    let rgb = imageops::resize(image, 576, 576, imageops::Triangle);
    for (i, p) in rgb.pixels().enumerate() {
        data[i] = lut[0][usize::from(p[0])];
        data[i + PLANE] = lut[1][usize::from(p[1])];
        data[i + 2 * PLANE] = lut[2][usize::from(p[2])];
    }
    let input = TensorRef::from_array_view(([1, 3, 576, 576], data.as_slice()))?;
    let outputs = session.run(ort::inputs![input])?;
    let (_, dets) = outputs
        .get("dets")
        .ok_or("Missing boxes")?
        .try_extract_tensor::<f32>()?;
    let (_, labels) = outputs
        .get("labels")
        .ok_or("Missing labels")?
        .try_extract_tensor::<f32>()?;
    Ok(model_panels(image, dets, labels))
}

#[cfg(feature = "ai")]
fn model_panels(image: &RgbImage, dets: &[f32], labels: &[f32]) -> Vec<Rect> {
    let x = |v: f32| (v.clamp(0.0, 1.0) * image.width() as f32).round() as u32;
    let y = |v: f32| (v.clamp(0.0, 1.0) * image.height() as f32).round() as u32;
    let mut panels = Vec::new();
    let mut single_logit = 0.;
    for (&[cx, cy, w, h], scores) in dets.as_chunks::<4>().0.iter().zip(labels.chunks_exact(5)) {
        // Class 1 is panel. Compare the logit directly to 40% confidence.
        if scores[1] < (0.4_f32 / 0.6).ln() || w < 0.03 || h < 0.03 {
            continue;
        }
        let (l, t, r, b) = (
            x(cx - w / 2.),
            y(cy - h / 2.),
            x(cx + w / 2.),
            y(cy + h / 2.),
        );
        if l < r && t < b {
            single_logit = scores[1];
            panels.push([l, t, r, b]);
        }
    }
    // A confident full-page prediction beats incidental gutters in the artwork.
    // Keep all page edges, and let gutters handle partial or uncertain hits.
    if let [[l, t, r, b]] = panels[..] {
        let (w, h) = image.dimensions();
        if single_logit >= (0.9_f32 / 0.1).ln() && (r - l) * 10 >= w * 9 && (b - t) * 10 >= h * 9 {
            panels[0] = [0, 0, w, h];
        } else {
            panels.clear();
        }
    }
    panels
}

/// Prefer row breaks, then columns, keeping vertically stacked panels together.
pub fn order(boxes: &mut [Rect], rtl: bool) {
    if boxes.len() < 2 {
        return;
    }
    for axis in [1, 0] {
        // A slight inset absorbs skew and overlapping frame edges.
        let inset = |r: &Rect| (r[axis + 2] - r[axis]) / 12;
        boxes.sort_by_key(|r| r[axis] + inset(r));
        let mut end = 0;
        for (i, rect) in boxes.iter().enumerate() {
            if i > 0 && rect[axis] + inset(rect) >= end {
                let (first, rest) = boxes.split_at_mut(i);
                order(first, rtl);
                order(rest, rtl);
                if axis == 0 && rtl {
                    boxes.rotate_left(i);
                }
                return;
            }
            end = end.max(rect[axis + 2] - inset(rect));
        }
    }
    boxes.sort_by_key(|r| (r[1], if rtl { u32::MAX - r[2] } else { r[0] }));
}

#[cfg(not(target_arch = "wasm32"))]
fn preview(image: &RgbImage) -> GrayImage {
    let (w, h) = image.dimensions();
    let scale = (1024. / w.max(h) as f32).min(1.);
    let size = |v: u32| ((v as f32 * scale).round() as u32).max(1);
    let (tw, th) = (size(w), size(h));
    // Sample luminance directly so Lite needs just one small grayscale buffer.
    GrayImage::from_fn(tw, th, |x, y| {
        image
            .get_pixel((x * w + w / 2) / tw, (y * h + h / 2) / th)
            .to_luma()
    })
}

fn gutters(gray: &GrayImage, (w, h): (u32, u32)) -> Vec<Rect> {
    let (tw, th) = gray.dimensions();
    let mut boxes = vec![];
    for dark in [false, true] {
        boxes.clear();
        cut(gray, dark, [0, 0, tw, th], &mut boxes);
        // A thin black stroke can isolate a short sliver of a splash page.
        // Keep aligned columns, wide gutters, and layouts with more panels.
        if dark
            && let [left, right] = boxes.as_slice()
            && left[2] <= right[0]
            && left[1] < right[3]
            && right[1] < left[3]
            && (right[0] - left[2]) * 50 < tw
            && (left[2] - left[0]).min(right[2] - right[0]) * 3 < tw
            && left[1].abs_diff(right[1]).max(left[3].abs_diff(right[3])) * 10 > th
        {
            boxes.clear();
        }
        if boxes.len() > 1 {
            break;
        }
    }
    for rect in &mut boxes {
        for (i, v) in rect.iter_mut().enumerate() {
            let (full, small) = if i % 2 == 0 { (w, tw) } else { (h, th) };
            *v = scale(*v, small, full);
        }
    }
    boxes
}

fn cut(image: &GrayImage, dark: bool, mut rect: Rect, boxes: &mut Vec<Rect>) {
    for axis in [1, 0] {
        let min = ([image.width(), image.height()][axis] / 20).max(3);
        let gap = (image.width().min(image.height()) / 320).max(1);
        let mut spans: Vec<(u32, u32)> = Vec::new();
        for i in rect[axis]..rect[axis + 2] {
            let mut ink = (rect[1 - axis]..rect[3 - axis]).filter(|&j| {
                let (x, y) = if axis == 0 { (i, j) } else { (j, i) };
                let gray = image.get_pixel(x, y)[0];
                if dark { gray > 24 } else { gray < 231 }
            });
            if ink.nth(1).is_none() {
                continue;
            }
            match spans.last_mut() {
                Some((_, end)) if i < *end + gap => *end = i + 1,
                _ => spans.push((i, i + 1)),
            }
        }
        // White space between lines of dialogue can look like a gutter at a
        // panel edge. Attach short, sparse runs before filtering by size.
        if !dark && axis == 1 {
            let text_like = |&(top, bottom): &(u32, u32)| {
                let (w, h) = (rect[2] - rect[0], bottom - top);
                // Accumulated dialogue can fill much of a short panel. Require
                // sparser ink past a quarter of the column to protect short art.
                let height = rect[3] - rect[1];
                let long = h >= min && h * 4 > height;
                if h > min * 2 || (long && h * 2 > height) {
                    return false;
                }
                let mut ink = 0;
                for y in top..bottom {
                    let row = (rect[0]..rect[2])
                        .filter(|&x| image.get_pixel(x, y)[0] < 231)
                        .count() as u32;
                    // A near-solid horizontal line suggests a panel frame.
                    if row * 10 >= w * 9 {
                        return false;
                    }
                    ink += row;
                }
                if long {
                    ink * 2 <= w * h
                } else {
                    ink * 5 <= w * h * 3
                }
            };
            spans.dedup_by(|next, prev| {
                let join = next.0 - prev.1 <= gap * 2 && (text_like(prev) || text_like(next));
                if join {
                    prev.1 = next.1;
                }
                join
            });
        }
        spans.retain(|(a, b)| b - a >= min);
        if let &[(a, b)] = spans.as_slice() {
            rect[axis] = a;
            rect[axis + 2] = b;
        } else {
            for (a, b) in spans {
                rect[axis] = a;
                rect[axis + 2] = b;
                cut(image, dark, rect, boxes);
            }
            return;
        }
    }
    if (rect[2] - rect[0]) * (rect[3] - rect[1]) >= image.width() * image.height() / 100 {
        boxes.push(rect);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::Rgb;

    #[test]
    fn order_stacks() {
        let left = [5, 10, 90, 60];
        let top = [100, 5, 200, 30];
        let lower = [95, 28, 196, 65];
        let bottom = [8, 63, 196, 128];
        let mut boxes = [bottom, lower, top, left];
        order(&mut boxes, false);
        assert_eq!(boxes, [left, top, lower, bottom]);
        order(&mut boxes, true);
        assert_eq!(boxes, [top, lower, left, bottom]);
    }

    #[test]
    fn white_and_black_gutters() {
        let expected = [
            [10, 10, 590, 300],
            [10, 320, 200, 790],
            [220, 320, 590, 790],
        ];
        for bg in [255, 0] {
            let mut img = RgbImage::from_pixel(600, 800, Rgb([bg; 3]));
            assert_eq!(detect(&img, false).unwrap(), [[0, 0, 600, 800]]);
            for [x, y, r, b] in expected {
                for i in x..r {
                    for j in y..b {
                        img.put_pixel(i, j, Rgb([255 - bg; 3]));
                    }
                }
            }
            assert_eq!(detect(&img, false).unwrap(), expected);
        }
    }

    #[test]
    fn dialogue_stays_with_the_panel_across_narrow_line_spacing() {
        // Short and long dialogue should stay attached, while a real two-pixel
        // gutter in the adjacent column must survive even with a hollow frame.
        for (lines, stroke, hollow) in [(4, 4, false), (5, 4, true), (9, 5, false)] {
            let page = RgbImage::from_fn(640, 960, |x, y| {
                let text = (30..280).contains(&x)
                    && (30..30 + lines * 10).contains(&y)
                    && y % 10 < 9
                    && x % 8 < stroke;
                let left = (10..300).contains(&x) && (31 + lines * 10..930).contains(&y);
                let right = (330..620).contains(&x)
                    && (30..930).contains(&y)
                    && !(90..92).contains(&y)
                    && !(hollow && (332..618).contains(&x) && (32..88).contains(&y));
                Rgb([if text || left || right { 0 } else { 255 }; 3])
            });
            for image in [&page, &image::imageops::flip_vertical(&page)] {
                let panels = detect(image, false).unwrap();
                assert_eq!(panels.len(), 3);
                assert!(panels.contains(&[10, 30, 300, 930]));
                assert!(panels.iter().any(|p| p[0] == 330 && p[3] - p[1] == 60));
            }
        }
    }

    #[test]
    fn tall_dialogue_in_a_short_row_stays_with_its_art() {
        // Seven lines fill nearly a third of the left panel. The same two-pixel
        // gap on the right separates a denser, borderless panel from the next.
        let page = RgbImage::from_fn(700, 960, |x, y| {
            let text = (25..155).contains(&x) && (10..80).contains(&y) && y % 10 < 8 && x % 2 == 0;
            let panel = (10..170).contains(&x) && (80..240).contains(&y)
                || (190..350).contains(&x) && (90..240).contains(&y);
            let inset = (225..315).contains(&x) && (10..88).contains(&y);
            let ink = text || panel || inset || y >= 260;
            Rgb([if ink { 0 } else { 255 }; 3])
        });
        let panels = detect(&page, false).unwrap();
        assert_eq!(panels.len(), 4, "{panels:?}");
        assert!(panels.contains(&[10, 10, 170, 240]), "{panels:?}");
        assert!(panels.contains(&[225, 10, 315, 88]));
        assert!(panels.contains(&[190, 90, 350, 240]));
    }

    #[test]
    fn speech_across_a_row_keeps_the_whole_balloon_with_the_lower_panel() {
        // The widest supported gap (1/40 of the page) rounds up to 26 rows
        // in the 1024px preview. Lettering and outlines interrupt both gutters.
        let page = RgbImage::from_fn(460, 640, |x, y| {
            let x = x % 230;
            let frame =
                (10..210).contains(&x) && (10..630).contains(&y) && !(380..396).contains(&y);
            let bubble = (40..180).contains(&x) && (350..425).contains(&y);
            let text = (65..155).contains(&x) && (360..410).contains(&y) && x % 8 < 3 && y % 9 < 6;
            let dark = if bubble {
                text || x == 40 || x == 179
            } else {
                frame
            };
            Rgb([if dark { 20 } else { 255 }; 3])
        });
        let boxes = detect(&page, false).unwrap();
        assert_eq!(boxes.len(), 4);
        for i in 0..2 {
            assert_eq!(boxes[i][0], 10 + i as u32 * 230);
            assert!(boxes[i][3] <= 350 && boxes[i][3] >= 340);
            assert_eq!(boxes[i + 2][1], boxes[i][3]);
            assert_eq!(boxes[i + 2][3], 630);
        }
        // The AI path may have already found the four original frames.
        let frames = vec![
            [10, 10, 210, 380],
            [240, 10, 440, 380],
            [10, 396, 210, 630],
            [240, 396, 440, 630],
        ];
        assert_eq!(
            finish(&preview(&page), page.dimensions(), frames.clone()),
            boxes
        );
        let mut rtl = boxes.clone();
        order(&mut rtl, true);
        assert_eq!(rtl, [boxes[1], boxes[0], boxes[3], boxes[2]]);

        // On large pages, repair the seam but preserve off-grid AI edges.
        let large = image::imageops::resize(&page, 1380, 1920, image::imageops::Nearest);
        let gray = preview(&large);
        assert_eq!(gray.height(), 1024);
        let lite = detect(&large, false).unwrap();
        assert_eq!(lite.len(), 4);
        let cut = lite[0][3];
        assert!((1020..=1050).contains(&cut));
        assert_eq!(lite[2][1], cut);
        let mut ai = frames
            .iter()
            .map(|r| r.map(|v| v * 3 + 1))
            .collect::<Vec<_>>();
        let repaired = finish(&gray, large.dimensions(), ai.clone());
        for i in 0..2 {
            ai[i][3] = cut;
            ai[i + 2][1] = cut;
        }
        assert_eq!(repaired, ai);
        // A clipped model hit narrower than a preview pixel must stay in bounds.
        let size = (gray.width() * 3, gray.height() * 3);
        let clipped = vec![[0, 0, 1, size.1], [size.0 - 1, 0, size.0, size.1]];
        assert_eq!(finish(&gray, size, clipped.clone()), clipped);

        // A clean gutter should keep the original frame edges.
        let mut clean = page;
        for y in 380..396 {
            for x in 0..clean.width() {
                clean.put_pixel(x, y, Rgb([255; 3]));
            }
        }
        assert_eq!(detect(&clean, false).unwrap(), frames);
    }

    #[test]
    fn dark_stroke_inside_a_splash_page() {
        let page = |gap, top| {
            RgbImage::from_fn(600, 800, |x, y| {
                let art = x < 450 || (x >= 450 + gap && y >= top);
                Rgb([if art { 160 } else { 0 }; 3])
            })
        };
        let splash = page(4, 160);
        for image in [splash.clone(), image::imageops::flip_horizontal(&splash)] {
            assert_eq!(detect(&image, false).unwrap(), [[0, 0, 600, 800]]);
        }
        for (gap, top) in [(4, 0), (20, 160)] {
            assert_eq!(
                detect(&page(gap, top), false).unwrap(),
                [[0, 0, 450, 800], [450 + gap, top, 600, 800]]
            );
        }
    }

    #[cfg(feature = "ai")]
    #[test]
    fn single_model_hit_requires_confidence_and_page_coverage() {
        let page = RgbImage::new(600, 800);
        let hit = |width, height, logit| {
            model_panels(&page, &[0.5, 0.5, width, height], &[0., logit, 0., 0., 0.])
        };
        assert_eq!(hit(0.98, 0.97, 5.), [[0, 0, 600, 800]]);
        assert!(hit(0.98, 0.97, 1.).is_empty());
        assert!(hit(0.5, 0.97, 5.).is_empty());
        assert!(hit(0.98, 0.5, 5.).is_empty());
    }

    fn sample() -> crate::Book {
        crate::Book::open(&crate::asset(crate::SAMPLE)).unwrap()
    }

    #[test]
    fn sample_panel_counts() {
        let book = sample();
        let counts = [5, 4, 4, 5, 5, 5, 5];
        assert_eq!(book.len(), counts.len());
        let mut reader = book.reader();
        for (i, count) in counts.into_iter().enumerate() {
            let (page, _) = reader.page_limited(i, 2048).unwrap();
            assert_eq!(detect(&page, false).unwrap().len(), count, "page {}", i + 1);
        }
    }

    fn sample_cover() -> RgbImage {
        sample().reader().page_limited(0, 2048).unwrap().0
    }

    #[test]
    fn sample_page() {
        let image = sample_cover();
        let expected = detect(&image, false).unwrap();
        assert_eq!(
            expected,
            [
                [1, 3, 1023, 435],
                [3, 446, 591, 980],
                [600, 446, 1023, 980],
                [3, 992, 390, 1532],
                [400, 992, 1023, 1533],
            ]
        );
        #[cfg(feature = "ai")]
        if crate::asset("model/panels.onnx").is_file() {
            let model = crate::asset("model/panels.onnx");
            let mut panels = infer(&image, &model).unwrap();
            order(&mut panels, false);
            assert_eq!(panels.len(), 5);
            assert_eq!(detect(&image, true).unwrap(), panels);
            for (actual, target) in panels.iter().flatten().zip(expected.iter().flatten()) {
                assert!(actual.abs_diff(*target) < 30);
            }
        }
    }

    #[cfg(feature = "ai")]
    #[test]
    fn bubble_crossing_middle_gutter() {
        if !crate::asset("model/panels.onnx").is_file() {
            eprintln!("Comparison skipped, missing RF-DETR model");
            return;
        }
        let mut image = sample_cover();
        // Black-outlined white bubble joining the two middle panels.
        for dy in -55i32..=55 {
            for dx in -55i32..=55 {
                let radius_sq = dx * dx + dy * dy;
                if radius_sq <= 55 * 55 {
                    let color = if radius_sq < 50 * 50 { 255 } else { 0 };
                    image.put_pixel((596 + dx) as u32, (730 + dy) as u32, Rgb([color; 3]));
                }
            }
        }
        let conventional = detect(&image, false).unwrap().len();
        let ai = infer(&image, &crate::asset("model/panels.onnx"))
            .unwrap()
            .len();
        println!("Bubble across gutter: actual 5, gutter detector {conventional}, RF-DETR {ai}");
        assert_eq!(conventional, 4);
        assert_eq!(ai, 5);
    }

    #[test]
    #[ignore = "run in release mode to measure detection"]
    fn detection_timing() {
        use std::time::Instant;
        let image = sample_cover();
        let ai = cfg!(feature = "ai") && crate::asset("model/panels.onnx").is_file();
        let start = Instant::now();
        let panels = detect(&image, ai).unwrap();
        let first = start.elapsed().as_secs_f64() * 1000.;
        let start = Instant::now();
        for _ in 0..20 {
            assert_eq!(detect(&image, ai).unwrap(), panels);
        }
        let mean = start.elapsed().as_secs_f64() * 1000. / 20.;
        println!(
            "AI {ai}, {} panels, first {first:.1} ms, mean of 20 warm runs {mean:.1} ms",
            panels.len()
        );
    }
}
