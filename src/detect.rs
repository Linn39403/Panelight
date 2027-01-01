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
            #[cfg(test)]
            crate::validation::record_inference(boxes.is_empty());
            match boxes.len() {
                0 => (),
                1 => return Ok(boxes), // Confident full page, no gutters to check.
                _ => return Ok(finish_model(&preview(image), size, boxes)),
            }
        }
    }
    Ok(detect_gray(&preview(image), size))
}

pub fn detect_gray(gray: &GrayImage, size: (u32, u32)) -> Vec<Rect> {
    finish(gray, size, gutters(gray, size))
}

fn finish(gray: &GrayImage, size: (u32, u32), mut boxes: Vec<Rect>) -> Vec<Rect> {
    if boxes.len() < 2 || fragmented_layout(gray, size, &boxes) {
        return vec![[0, 0, size.0, size.1]];
    }
    crossing_dialogue(gray, size, &mut boxes);
    recover_dialogue(gray, size, &mut boxes);
    merge_floating_dialogue(gray, size, &mut boxes);
    order(&mut boxes, false);
    boxes
}

fn is_floating_dialogue(gray: &GrayImage, (w, h): (u32, u32), [l, t, r, b]: Rect) -> bool {
    let (tw, th) = gray.dimensions();
    let left = scale(l, w, tw).min(tw);
    let right = scale(r, w, tw).min(tw);
    let top = scale(t, h, th).min(th);
    let bottom = scale(b, h, th).min(th);
    let bw = right.saturating_sub(left);
    let bh = bottom.saturating_sub(top);
    if bw < 12 || bh < 8 {
        return false;
    }
    let ink = |x, y| gray.get_pixel(x, y)[0] < 231;
    let row_ink = |y| (left..right).filter(|&x| ink(x, y)).count() as u32;
    let col_ink = |x| (top..bottom).filter(|&y| ink(x, y)).count() as u32;
    // Framed blocks have solid horizontal borders or both vertical borders.
    if row_ink(top) * 10 >= bw * 8 || row_ink(bottom - 1) * 10 >= bw * 8 {
        return false;
    }
    if col_ink(left) * 4 >= bh * 3 && col_ink(right - 1) * 4 >= bh * 3 {
        return false;
    }
    let mut total = 0u64;
    let mut transitions = 0u32;
    let mut prev_ink = None;
    for y in top..bottom {
        let count = row_ink(y);
        total += u64::from(count);
        let has_ink = count * 20 >= bw;
        if let Some(prev) = prev_ink
            && prev != has_ink
        {
            transitions += 1;
        }
        prev_ink = Some(has_ink);
    }
    let area = u64::from(bw) * u64::from(bh);
    total * 100 >= area * 3 && total * 100 <= area * 42 && transitions >= 2
}

fn merge_floating_dialogue(gray: &GrayImage, size: (u32, u32), boxes: &mut Vec<Rect>) {
    let (_, h) = size;
    let max_gap = h / 35;
    loop {
        let mut merged = false;
        'search: for i in 0..boxes.len() {
            for j in 0..boxes.len() {
                if i == j {
                    continue;
                }
                let [l_i, t_i, r_i, b_i] = boxes[i];
                let [l_j, t_j, r_j, b_j] = boxes[j];
                if t_j < b_i || t_j - b_i > max_gap {
                    continue;
                }
                let min_l = l_i.min(l_j);
                let max_r = r_i.max(r_j);
                let col_w = max_r - min_l;
                let overlap = r_i.min(r_j).saturating_sub(l_i.max(l_j));
                let narrow = (r_i - l_i).min(r_j - l_j);
                let aligned = (l_i.abs_diff(l_j) <= col_w / 4 && r_i.abs_diff(r_j) <= col_w / 4)
                    || (narrow > 0 && overlap * 10 >= narrow * 7);
                if !aligned {
                    continue;
                }
                // Never swallow another panel sitting between the stacked pair.
                let between = boxes.iter().enumerate().any(|(k, &[x, y, u, v])| {
                    k != i && k != j && x < max_r && min_l < u && y < t_j && v > b_i
                });
                if between {
                    continue;
                }
                let combined_h = b_j - t_i;
                let has_neighbor = boxes.iter().enumerate().any(|(k, &[nl, nt, nr, nb])| {
                    k != i
                        && k != j
                        && (nr <= min_l || nl >= max_r)
                        && nt.abs_diff(t_i).max(nb.abs_diff(b_j)) <= combined_h / 8
                });
                if !has_neighbor {
                    continue;
                }
                if !is_floating_dialogue(gray, size, boxes[i])
                    && !is_floating_dialogue(gray, size, boxes[j])
                {
                    continue;
                }
                boxes[i] = [min_l, t_i, max_r, b_j];
                boxes.remove(j);
                merged = true;
                break 'search;
            }
        }
        if !merged {
            break;
        }
    }
}

#[cfg(feature = "ai")]
fn rect_area([l, t, r, b]: Rect) -> u64 {
    u64::from(r.saturating_sub(l)) * u64::from(b.saturating_sub(t))
}

#[cfg(feature = "ai")]
fn overlap_area([l1, t1, r1, b1]: Rect, [l2, t2, r2, b2]: Rect) -> u64 {
    u64::from(r1.min(r2).saturating_sub(l1.max(l2)))
        * u64::from(b1.min(b2).saturating_sub(t1.max(t2)))
}

// Whitespace can isolate letters, logos and decorations. Require several
// independent clues before discarding a layout. Work on the bounded preview
// for both model and gutter proposals, without changing source coordinates.
fn fragmented_layout(gray: &GrayImage, (w, h): (u32, u32), boxes: &[Rect]) -> bool {
    let page = u64::from(w) * u64::from(h);
    let mut small = 0;
    let mut covered = 0;
    for &[l, t, r, b] in boxes {
        let area = u64::from(r - l) * u64::from(b - t);
        covered += area;
        if covered > page / 2 {
            return false;
        }
        if area <= page / 25 {
            small += 1;
        }
    }
    if small * 2 <= boxes.len() {
        return false;
    }

    // Use the same paper thresholds as the two gutter passes.
    let pixels = gray.as_raw();
    let dark = pixels.iter().filter(|&&v| v <= 24).count() > pixels.len() / 2;
    let ink = |v: u8| if dark { v > 24 } else { v < 231 };
    let total = pixels.iter().filter(|&&v| ink(v)).count();
    if total == 0 || total > pixels.len() / 5 {
        return false;
    }

    let mut inside = 0;
    let mut frames = 0;
    let mut top = gray.height();
    let mut bottom = 0;
    let marked = |x, y| ink(gray.get_pixel(x, y)[0]);
    for &[l, t, r, b] in boxes {
        let left = scale(l, w, gray.width());
        let right = scale(r, w, gray.width());
        let first = scale(t, h, gray.height());
        let end = scale(b, h, gray.height());
        if left >= right || first >= end {
            return false;
        }
        // Repeated frames support a real strip. One solid logo can look framed.
        let horizontal = |y| (left..right).filter(|&x| marked(x, y)).count() as u32;
        let vertical = |x| (first..end).filter(|&y| marked(x, y)).count() as u32;
        if horizontal(first).min(horizontal(end - 1)) * 5 >= (right - left) * 4
            && vertical(left).min(vertical(right - 1)) * 5 >= (end - first) * 4
        {
            frames += 1;
            if frames >= 2 {
                return false;
            }
        }
        top = top.min(first);
        bottom = bottom.max(end);
        inside += (first..end).map(horizontal).sum::<u32>() as usize;
    }

    // Either substantial content would be lost, or the only content is a
    // single narrow band of small, unframed marks.
    inside * 5 <= total * 4
        || (boxes.len() >= 3 && small == boxes.len() && bottom - top <= gray.height() / 4)
}

fn scale(v: u32, from: u32, to: u32) -> u32 {
    (v * to + from / 2) / from
}

// The model can find two frames even when lettering bridges their gutter.
// Join them before navigation, thumbnails and export consume the rectangles.
#[cfg(feature = "ai")]
fn finish_model(gray: &GrayImage, size: (u32, u32), boxes: Vec<Rect>) -> Vec<Rect> {
    let mut panels = finish(gray, size, boxes);
    let (w, h) = size;
    let (tw, th) = gray.dimensions();
    panels.dedup_by(|right, left| {
        let [l, t, a, b] = *left;
        let [z, y, r, v] = *right;
        if l >= z
            || a >= r
            || a > z + (a - l).min(r - z) / 8
            || t.abs_diff(y).max(b.abs_diff(v)) > (b - t).min(v - y) / 10
        {
            return false;
        }
        let row = [
            scale(l, w, tw),
            scale(t.max(y), h, th),
            scale(r, w, tw),
            scale(b.min(v), h, th),
        ];
        if !shared_balloon(gray, row, scale(a, w, tw), scale(z, w, tw)) {
            return false;
        }
        *left = [l, t.min(y), r, b.max(v)];
        true
    });
    // Snap model boxes that match a Lite panel to its pixel-exact boundaries
    // so RF-DETR never shaves off text lines or frame borders, leaving AI-only
    // panels (where Lite didn't find a matching frame) untouched. Also recover
    // any Lite panel that the model missed completely (e.g. borderless dialogue).
    let lite = finish(gray, size, gutters(gray, size));
    if lite.len() > 1 {
        for panel in &mut panels {
            let [l, t, r, b] = *panel;
            let tolerance = (r - l).min(b - t) / 15;
            if let Some(&bounds) = lite.iter().find(|bounds| {
                bounds
                    .iter()
                    .zip(*panel)
                    .all(|(&u, v)| u.abs_diff(v) <= tolerance)
            }) {
                *panel = bounds;
            }
        }
        let mut recovered = false;
        for &candidate in &lite {
            let area = rect_area(candidate);
            if area == 0 {
                continue;
            }
            let mut max_overlap = 0u64;
            let mut total_overlap = 0u64;
            for &existing in &panels {
                let ov = overlap_area(candidate, existing);
                max_overlap = max_overlap.max(ov);
                total_overlap += ov;
            }
            if max_overlap * 100 < area * 15 && total_overlap * 100 < area * 20 {
                panels.push(candidate);
                recovered = true;
            }
        }
        if recovered {
            order(&mut panels, false);
        }
    }
    panels
}

// Look for repeated lines of ink across a narrow seam, separated by
// white space that continues well into both frames inside a balloon.
#[cfg(feature = "ai")]
fn shared_balloon(gray: &GrayImage, [l, t, r, b]: Rect, sa: u32, sz: u32) -> bool {
    let (lo, hi) = if sa.saturating_add(2) <= sz {
        (sa, sz)
    } else {
        let mid = sa.midpoint(sz);
        let lo = mid.saturating_sub(1).max(l.saturating_add(1));
        let hi = lo.saturating_add(3).min(r.saturating_sub(1));
        (lo, hi)
    };
    let side = lo.saturating_sub(l).min(r.saturating_sub(hi));
    let gap = hi.saturating_sub(lo);
    if side < 24 || b.saturating_sub(t) < 32 || gap < 2 || gap > side / 4 {
        return false;
    }
    let pad = (side / 28).clamp(3, 8);
    let reach = (side / 12).clamp(6, 20);
    let left_pad = lo.saturating_sub(pad).max(l);
    let right_pad = (hi + pad).min(r);
    let left_reach = lo.saturating_sub(reach).max(l);
    let right_reach = (hi + reach).min(r);
    let reach_span = right_reach - left_reach;
    let mut lines = 0;
    let mut print = 0;
    let mut last = t;
    for y in t..b {
        if y - last > 3 {
            print = 0;
        }
        let ink = |x| gray.get_pixel(x, y)[0] < 160;
        let paper = |x| gray.get_pixel(x, y)[0] >= 210;
        if (lo..hi).any(ink) {
            let count = (left_reach..right_reach).filter(|&x| ink(x)).count() as u32;
            if count * 10 >= reach_span
                && count * 3 < reach_span * 2
                && (left_reach..lo).any(ink)
                && (hi..right_reach).any(ink)
            {
                print += 1;
                last = y;
            }
            continue;
        }
        if print < 2 || !(left_pad..right_pad).all(paper) {
            continue;
        }
        // Require artwork on both sides. A blank page margin isn't a balloon.
        let Some(x) = (l..left_pad).rev().find(|&x| !paper(x)) else {
            continue;
        };
        let Some(u) = (right_pad..r).find(|&x| !paper(x)) else {
            continue;
        };
        if (lo - x) * 4 > (lo - l) * 3 || (u - hi) * 4 > (r - hi) * 3 {
            continue;
        }
        lines += 1;
        if lines == 2 {
            return true;
        }
        print = 0;
    }
    false
}

// A balloon can replace the frame edge and leave several lines outside a
// detected box. Use a neighboring panel in the same row as a limit, and
// extend only through closely spaced print on light paper.
fn recover_dialogue(gray: &GrayImage, (w, h): (u32, u32), boxes: &mut [Rect]) {
    let height = gray.height();
    let gap = (height / 200).max(2);
    let row = |v| scale(v, h, height);
    for i in 0..boxes.len() {
        let [l, t, r, b] = boxes[i];
        let left = scale(l, w, gray.width());
        let right = scale(r, w, gray.width());
        if right - left < 12 {
            continue;
        }
        for edge in [1, 3] {
            let below = edge == 3;
            let start = row(boxes[i][edge]);
            let Some(limit) = boxes
                .iter()
                .filter(|&&[x, y, u, v]| {
                    (u <= l || x >= r) && y.abs_diff(t) + v.abs_diff(b) <= h / 10
                })
                .map(|p| p[edge])
                .filter(|&v| if below { v > b } else { v < t })
                .max_by_key(|&v| row(v).abs_diff(start))
            else {
                continue;
            };
            let distance = row(limit).abs_diff(start);
            if distance <= gap || distance > height / 12 {
                continue;
            }
            // Never grow into another panel stacked in the same column.
            let (from, to) = if below { (b, limit) } else { (limit, t) };
            let overlaps = |&[x, y, u, v]: &Rect| x < r && l < u && y < to && v > from;
            if boxes.iter().any(overlaps) {
                continue;
            }
            let mut last = 0;
            for offset in 1..=distance {
                let y = if below {
                    start + offset - 1
                } else {
                    start - offset
                };
                let ink = (left..right)
                    .filter(|&x| gray.get_pixel(x, y)[0] < 200)
                    .count() as u32;
                if ink * 4 > (right - left) * 3 || offset - last > gap {
                    break;
                }
                if ink * 20 >= right - left {
                    last = offset;
                }
            }
            if last > gap && distance - last <= gap {
                boxes[i][edge] = limit;
            }
        }
    }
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
    fn title_letters_and_emblem_stay_with_the_page() {
        let mut gray = GrayImage::from_pixel(600, 800, image::Luma([250]));
        let mut block = |l, t, r, b| {
            for y in t..b {
                for x in l..r {
                    gray.put_pixel(x, y, image::Luma([70]));
                }
            }
        };
        // Short lines of print, an emblem and a row of large glyphs.
        block(60, 80, 540, 96);
        block(260, 150, 340, 225);
        for x in (60..540).step_by(80) {
            block(x, 250, x + 12, 340);
            block(x, 250, x + 60, 262);
            block(x, 328, x + 60, 340);
        }
        block(100, 710, 500, 730);
        let size = (1200, 1600);
        assert!(gutters(&gray, size).len() > 1);
        assert_eq!(detect_gray(&gray, size), [[0, 0, 1200, 1600]]);

        // A single illustration below the lettering on the cover.
        for y in 410..630 {
            for x in 60..540 {
                if (x + y) % 8 == 0 {
                    gray.put_pixel(x, y, image::Luma([70]));
                }
            }
        }
        assert!(gutters(&gray, size).len() > 1);
        assert_eq!(detect_gray(&gray, size), [[0, 0, 1200, 1600]]);
    }

    #[test]
    fn small_panels_accounting_for_the_art_stay_separate() {
        let gray = GrayImage::from_fn(600, 800, |x, y| {
            let inside = (300..400).contains(&y) && (50..150).contains(&(x % 300));
            image::Luma([if inside { 50 } else { 255 }])
        });
        let expected = [[50, 300, 150, 400], [350, 300, 450, 400]];
        assert_eq!(detect_gray(&gray, gray.dimensions()), expected);
    }

    #[test]
    fn isolated_marks_and_framed_strips_on_light_and_dark_paper() {
        for bg in [0, 255] {
            for framed in [false, true] {
                let page = GrayImage::from_fn(600, 800, |x, y| {
                    let x = x % 200;
                    let mark = (50..150).contains(&x)
                        && (300..400).contains(&y)
                        && (x < 60 || !(310..390).contains(&y) || (framed && x >= 140));
                    image::Luma([if mark { 255 - bg } else { bg }])
                });
                let size = page.dimensions();
                let boxes = gutters(&page, size);
                assert_eq!(boxes.len(), 3);
                if framed {
                    assert_eq!(detect_gray(&page, size), boxes);
                } else {
                    assert_eq!(detect_gray(&page, size), [[0, 0, 600, 800]]);
                }
            }
        }
    }

    #[test]
    fn clipped_dialogue_follows_the_row_without_absorbing_other_panels() {
        let page = GrayImage::from_fn(660, 1000, |x, y| {
            let print = (30..150).contains(&x) && (880..940).contains(&y);
            let ink = print && y % 10 < 7 && x % 8 < 4;
            image::Luma([if ink { 20 } else { 255 }])
        });
        let mut panels = vec![[20, 40, 640, 260]];
        for top in [280, 720] {
            for left in [20, 180, 340, 500] {
                panels.push([left, top, left + 140, top + 220]);
            }
            if top == 280 {
                panels.push([20, 500, 640, 700]);
            }
        }
        let mut clipped = panels.clone();
        clipped[6][3] = 890;
        assert_eq!(finish(&page, page.dimensions(), clipped.clone()), panels);

        // A blank margin or a separate inset must stop the extension.
        let blank = GrayImage::from_pixel(660, 1000, image::Luma([255]));
        assert_eq!(finish(&blank, blank.dimensions(), clipped.clone()), clipped);
        clipped.push([20, 900, 160, 940]);
        let original = clipped.clone();
        recover_dialogue(&page, page.dimensions(), &mut clipped);
        assert_eq!(clipped, original);
    }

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

    fn seven_panel_tall_dialogue_page(framed_text: bool, dense_art: bool) -> RgbImage {
        let solid = [
            [20, 20, 340, 280],
            [360, 20, 680, 280],
            [20, 300, 340, 580],
            [360, 300, 680, 580],
            [20, 600, 220, 960],
            [480, 600, 680, 960],
            // Artwork below the tall borderless dialogue in the bottom-center panel.
            [240, 800, 460, 960],
        ];
        RgbImage::from_fn(700, 1000, |x, y| {
            let in_text = (240..460).contains(&x) && (600..787).contains(&y);
            let ink = if in_text {
                if dense_art {
                    true
                } else if framed_text {
                    x == 240 || x == 459 || y == 600 || y == 786
                } else {
                    (y - 600) % 10 < 7 && (x + y) % 5 < 2
                }
            } else {
                solid
                    .iter()
                    .any(|&[l, t, r, b]| (l..r).contains(&x) && (t..b).contains(&y))
            };
            Rgb([if ink { 20 } else { 255 }; 3])
        })
    }

    #[test]
    fn tall_borderless_dialogue_merges_with_artwork_in_flanked_column() {
        let page = seven_panel_tall_dialogue_page(false, false);
        assert_eq!(gutters(&preview(&page), page.dimensions()).len(), 8);
        let panels = detect(&page, false).unwrap();
        assert_eq!(panels.len(), 7, "{panels:?}");
        assert!(panels.contains(&[240, 600, 460, 960]), "{panels:?}");

        // Framed or dense-art blocks in the same slot must remain separate.
        for (framed, dense) in [(true, false), (false, true)] {
            let separate = seven_panel_tall_dialogue_page(framed, dense);
            assert_eq!(detect(&separate, false).unwrap().len(), 8);
        }
    }

    #[cfg(feature = "ai")]
    #[test]
    fn finish_model_recovers_missed_borderless_dialogue_panel() {
        let page = seven_panel_tall_dialogue_page(false, false);
        let gray = preview(&page);
        let size = page.dimensions();
        let lite = detect_gray(&gray, size);
        assert_eq!(lite.len(), 7);
        let missing = [240, 600, 460, 960];
        let six: Vec<_> = lite.iter().copied().filter(|&p| p != missing).collect();
        assert_eq!(six.len(), 6, "lite={lite:?}");
        let recovered = finish_model(&gray, size, six);
        assert_eq!(recovered.len(), 7);
        assert_eq!(recovered, lite);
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

    #[cfg(feature = "ai")]
    #[test]
    fn shared_dialogue_merges_only_the_joined_pair() {
        let mut frames = vec![];
        for top in [50, 520] {
            for left in [20, 180, 340, 500] {
                frames.push([left, top, left + 140, top + 220]);
            }
            frames.push([20, top + 240, 640, top + 450]);
        }
        let page = GrayImage::from_fn(660, 1000, |x, y| {
            let ink = if (275..400).contains(&x) && (50..116).contains(&y) {
                y % 10 < 6 && (x + y) % 6 < 2
            } else {
                frames
                    .iter()
                    .any(|&[l, t, r, b]| (l..r).contains(&x) && (t..b).contains(&y))
            };
            image::Luma([if ink { 20 } else { 255 }])
        });
        let size = (1320, 2000);
        let mut model: Vec<_> = frames.iter().map(|frame| frame.map(|v| v * 2)).collect();
        let mut expected = model.clone();
        expected[1] = [360, 100, 960, 540];
        expected.remove(2);
        assert_eq!(detect_gray(&page, size), expected);
        // The model clipped the left edge and overshot the bottom slightly.
        model[1][0] += 6;
        model[2][3] += 4;
        let mut panels = finish_model(&page, size, model);
        assert_eq!(panels, expected);
        order(&mut panels, true);
        assert_eq!(panels[..3], [expected[2], expected[1], expected[0]]);
        order(&mut panels, false);
        assert_eq!(panels, expected);
    }

    #[cfg(feature = "ai")]
    #[test]
    fn touching_and_overlapping_boxes_merge_across_narrow_flanked_balloon() {
        let frames = [[20, 40, 200, 360], [220, 40, 440, 360], [460, 40, 640, 360]];
        let page = GrayImage::from_fn(660, 400, |x, y| {
            // Narrow black-outlined speech balloon bridging the gutter between panels 0 and 1.
            let bridge = (192..228).contains(&x) && (110..190).contains(&y);
            // Adjacent balloon whose right outline sits inside the old wide `wing`.
            let flank = (150..186).contains(&x) && (100..200).contains(&y);
            let ink = if bridge {
                let border = x == 192 || x == 227 || y == 110 || y == 189;
                let text = (197..223).contains(&x)
                    && (120..176).contains(&y)
                    && (y - 120) % 12 < 6
                    && (x + y) % 5 < 2;
                border || text
            } else if flank {
                x == 150 || x == 185 || y == 100 || y == 199
            } else {
                frames
                    .iter()
                    .any(|&[l, t, r, b]| (l..r).contains(&x) && (t..b).contains(&y))
            };
            image::Luma([if ink { 20 } else { 255 }])
        });
        let size = (1320, 800);
        let expected = detect_gray(&page, size);
        assert_eq!(expected, [[40, 80, 880, 720], [920, 80, 1280, 720]]);

        // Test both touching (a == z) and slightly overlapping (a > z) AI predictions.
        for (a, z) in [(420, 420), (432, 408)] {
            let model = vec![[40, 80, a, 720], [z, 80, 880, 720], [920, 80, 1280, 720]];
            assert_eq!(finish_model(&page, size, model), expected);
        }
    }

    #[cfg(feature = "ai")]
    #[test]
    fn ordinary_gutters_and_single_marks_keep_separate_frames() {
        for mark in 0..3 {
            let page = GrayImage::from_fn(320, 240, |x, y| {
                let ink = if (100..220).contains(&x) && y < 60 {
                    y < 6 && (mark == 1 || (mark == 2 && (x + y) % 6 < 2))
                } else {
                    !(150..170).contains(&x)
                };
                image::Luma([if ink { 20 } else { 255 }])
            });
            let frames = vec![[0, 0, 150, 240], [170, 0, 320, 240]];
            assert_eq!(
                finish_model(&page, page.dimensions(), frames.clone()),
                frames
            );
        }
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
    fn model_boxes_snap_to_lite_without_dropping_ai_only_panels() {
        // Two left panels are joined by a solid bar so Lite sees them as one,
        // while the right panel is cleanly separated by a white gutter.
        let page = GrayImage::from_fn(660, 400, |x, y| {
            let left = (20..200).contains(&x) && (40..360).contains(&y);
            let mid = (220..440).contains(&x) && (40..360).contains(&y);
            let bar = (195..225).contains(&x) && (170..190).contains(&y);
            let right = (460..640).contains(&x) && (40..360).contains(&y);
            image::Luma([if left || mid || bar || right { 20 } else { 255 }])
        });
        let size = (660, 400);
        let lite = detect_gray(&page, size);
        assert_eq!(lite, [[20, 40, 440, 360], [460, 40, 640, 360]]);

        let ai_only_left = [24, 44, 198, 356];
        let ai_only_mid = [222, 42, 438, 358];
        let clipped_right = [466, 48, 634, 350];
        let snapped = finish_model(&page, size, vec![ai_only_left, ai_only_mid, clipped_right]);
        assert_eq!(snapped, [ai_only_left, ai_only_mid, [460, 40, 640, 360]]);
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
            assert_eq!(detect(&image, true).unwrap(), expected);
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
