//! Panel detection on the local CPU. Rectangles are [left, top, right, bottom)
//! in original page pixels.
#[cfg(feature = "ai")]
use image::imageops;
use image::{GrayImage, Pixel, RgbImage};
#[cfg(feature = "ai")]
use ort::{session::Session, value::Tensor};
#[cfg(feature = "ai")]
use std::{error::Error, path::Path, sync::Mutex};

pub type Rect = [u32; 4];

pub fn detect(image: &RgbImage, _use_model: bool) -> Result<Vec<Rect>, String> {
    #[cfg(feature = "ai")]
    if _use_model {
        let model = crate::asset("model/panels.onnx");
        if model.is_file() {
            let boxes = infer(image, &model).map_err(|e| format!("Panel detection failed: {e}"))?;
            if !boxes.is_empty() {
                return Ok(finish(image, boxes));
            }
        }
    }
    Ok(finish(image, gutters(image)))
}

fn finish(image: &RgbImage, mut boxes: Vec<Rect>) -> Vec<Rect> {
    if boxes.len() < 2 {
        return vec![[0, 0, image.width(), image.height()]];
    }
    crossing_dialogue(image, &mut boxes);
    order(&mut boxes, false);
    boxes
}

// A balloon can hide a horizontal gutter between neighboring columns.
// Look for aligned gaps at the frame edges, where the text rarely reaches.
fn crossing_dialogue(image: &RgbImage, boxes: &mut Vec<Rect>) {
    let h = image.height();
    let margin = h / 40;
    if margin < 3 {
        return;
    }
    let bright = |x, y| image.get_pixel(x, y).to_luma()[0] >= 245;
    let mut start = 0;
    for end in 0..h {
        if boxes.iter().all(|&[l, _, r, _]| {
            let strip = ((r - l) / 32).max(1);
            (l..l + strip).chain(r - strip..r).all(|x| bright(x, end))
        }) {
            continue;
        }
        let top = start;
        start = end + 1;
        if !(3.max(h / 160)..=margin).contains(&(end - top)) || end + h / 6 > h {
            continue;
        }

        // Only consider a shared break with lettering between white margins.
        let above = |&[_, t, _, b]: &Rect| t + h / 6 < top && b + margin >= top;
        if boxes.iter().filter(|r| above(r)).count() < 2 {
            continue;
        }
        for i in 0..boxes.len() {
            let [l, _, r, b] = boxes[i];
            if !above(&boxes[i]) {
                continue;
            }
            let mut ink = 0;
            let mut paper = 0;
            for y in top..end {
                for x in l..r {
                    let value = image.get_pixel(x, y).to_luma()[0];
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
            let cut = y - h / 200;
            if let Some(j) = boxes.iter().position(|&[x, y, u, v]| {
                x.abs_diff(l) < margin
                    && u.abs_diff(r) < margin
                    && y.abs_diff(end) < h / 12
                    && v > end + margin
            }) {
                boxes[j][1] = cut;
            } else if b > end + h / 6 {
                boxes.push([l, cut, r, b]);
            } else {
                continue;
            }
            boxes[i][3] = cut;
        }
    }
}

#[cfg(feature = "ai")]
fn infer(image: &RgbImage, model: &Path) -> Result<Vec<Rect>, Box<dyn Error>> {
    static SESSION: Mutex<Option<Session>> = Mutex::new(None);
    let mut cache = SESSION.lock().map_err(|_| "Model unavailable")?;
    let session = match cache.as_mut() {
        Some(session) => session,
        None => cache.insert(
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
        ),
    };

    // forkger/manga-panel-rfdetr expects stretched RGB in ImageNet-normalized CHW order.
    let rgb = imageops::resize(image, 576, 576, imageops::Triangle);
    let mut data = Vec::with_capacity(3 * 576 * 576);
    for (channel, (mean, std)) in [(0.485, 0.229), (0.456, 0.224), (0.406, 0.225)]
        .into_iter()
        .enumerate()
    {
        data.extend(
            rgb.pixels()
                .map(|p| (p[channel] as f32 / 255.0 - mean) / std),
        );
    }
    let input = Tensor::from_array(([1, 3, 576, 576], data))?;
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

fn gutters(image: &RgbImage) -> Vec<Rect> {
    let (w, h) = image.dimensions();
    let scale = (1024. / w.max(h) as f32).min(1.);
    let size = |v: u32| ((v as f32 * scale).round() as u32).max(1);
    let (tw, th) = (size(w), size(h));
    // Sample luminance directly so Lite needs just one small grayscale buffer.
    let gray = GrayImage::from_fn(tw, th, |x, y| {
        image
            .get_pixel((x * w + w / 2) / tw, (y * h + h / 2) / th)
            .to_luma()
    });
    let mut boxes = vec![];
    for dark in [false, true] {
        boxes.clear();
        cut(&gray, dark, [0, 0, tw, th], &mut boxes);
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
            *v = (*v as f32 * full as f32 / small as f32).round() as u32;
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
                // A long balloon can exceed the minimum panel height. Only
                // extend that far when it occupies a small part of this column.
                if h > min * 2 || (h >= min && h * 4 > rect[3] - rect[1]) {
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
                ink * 5 <= w * h * 3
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
    fn speech_across_a_row_keeps_the_whole_balloon_with_the_lower_panel() {
        // Lettering and balloon outlines interrupt both gutters.
        let page = RgbImage::from_fn(460, 640, |x, y| {
            let x = x % 230;
            let frame =
                (10..210).contains(&x) && (10..630).contains(&y) && !(380..394).contains(&y);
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
            [10, 394, 210, 630],
            [240, 394, 440, 630],
        ];
        assert_eq!(finish(&page, frames.clone()), boxes);
        let mut rtl = boxes.clone();
        order(&mut rtl, true);
        assert_eq!(rtl, [boxes[1], boxes[0], boxes[3], boxes[2]]);

        // A clean gutter should keep the original frame edges.
        let mut clean = page;
        for y in 380..394 {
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

    fn sample() -> RgbImage {
        image::open(crate::asset("sample/Last Train to Orbit.png"))
            .unwrap()
            .to_rgb8()
    }

    #[test]
    fn sample_page() {
        let image = sample();
        let expected = gutters(&image);
        assert_eq!(expected.len(), 5);
        #[cfg(feature = "ai")]
        if crate::asset("model/panels.onnx").is_file() {
            let model = crate::asset("model/panels.onnx");
            let mut panels = infer(&image, &model).unwrap();
            order(&mut panels, false);
            assert_eq!(panels.len(), 5);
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
        let mut image = sample();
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
        let image = sample();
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
