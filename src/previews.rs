use crate::{book::Book, detect};
use eframe::egui::{ColorImage, Context, TextureHandle, TextureOptions};
use std::{
    collections::HashMap,
    ops::Range,
    sync::{Arc, mpsc},
};

#[derive(Clone, Copy, PartialEq)]
pub enum Resolution {
    Base,
    Detail,
}

#[derive(Default)]
pub struct Page {
    pub texture: Option<TextureHandle>,
    pub can_sharpen: bool,
    pub detail: Option<TextureHandle>,
    pub panels: Vec<detect::Rect>,
    pub automatic: Option<Vec<detect::Rect>>,
    pub error: Option<String>,
}

impl Page {
    pub fn ready(&self) -> bool {
        self.error.is_some() || !self.panels.is_empty()
    }
}

pub(crate) fn texture(ctx: &Context, image: &image::RgbImage) -> TextureHandle {
    let size = [image.width() as usize, image.height() as usize];
    ctx.load_texture(
        "comic",
        ColorImage::from_rgb(size, image),
        TextureOptions::LINEAR,
    )
}

const MAX_PANEL_CACHE: usize = 512;

/// Each book owns its channels. Closing a book disconnects its workers and drops stale results.
pub struct OpenBook {
    pub len: usize,
    load: mpsc::Sender<(usize, Resolution, bool, bool)>,
    pub pages: mpsc::Receiver<(usize, Resolution, Page)>,
    pub loading: bool,
    requests: mpsc::Sender<usize>,
    results: mpsc::Receiver<(usize, Option<TextureHandle>)>,
    busy: bool,
    ranges: [Range<usize>; 2],
    cache: HashMap<usize, Option<TextureHandle>>,
}

impl OpenBook {
    pub fn new(book: Book, ctx: Context) -> Self {
        let len = book.len();
        let source = Arc::new(book);
        let (load, tasks) = mpsc::channel();
        let (publish, pages) = mpsc::channel();
        let worker = source.clone();
        let display = ctx.clone();
        let detail_limit = ctx.input(|i| i.max_texture_side.min(4096) as u32);
        let base_limit = detail_limit.min(2048);
        std::thread::spawn(move || {
            let mut reader = worker.reader();
            let mut panel_cache: HashMap<(usize, bool), Vec<detect::Rect>> = HashMap::new();
            for (index, resolution, ai, invert) in tasks {
                let limit = match resolution {
                    Resolution::Base => base_limit,
                    Resolution::Detail => detail_limit,
                };
                let decoded = reader.page_limited(index, limit);
                let mut page = Page::default();
                match decoded {
                    Ok((mut image, _)) if resolution == Resolution::Detail => {
                        if invert {
                            for b in image.as_mut() {
                                *b = 255 - *b;
                            }
                        }
                        page.detail = Some(texture(&display, &image));
                    }
                    Ok((mut image, source_edge)) => {
                        page.can_sharpen = source_edge.min(detail_limit) > base_limit;
                        if let Some(cached) = panel_cache.get(&(index, ai)) {
                            page.panels = cached.clone();
                        } else {
                            if !invert {
                                // Full-page reading can start before inference finishes.
                                let handle = texture(&display, &image);
                                let early = Page {
                                    texture: Some(handle.clone()),
                                    ..Page::default()
                                };
                                if publish.send((index, resolution, early)).is_err() {
                                    break;
                                }
                                display.request_repaint();
                                page.texture = Some(handle);
                            }
                            match detect::detect(&image, ai) {
                                Ok(panels) => {
                                    if panel_cache.len() >= MAX_PANEL_CACHE
                                        && let Some(&evict) = panel_cache.keys().next()
                                    {
                                        panel_cache.remove(&evict);
                                    }
                                    panel_cache.insert((index, ai), panels.clone());
                                    page.panels = panels;
                                }
                                Err(error) => {
                                    page.error = Some(error);
                                    page.panels = vec![[0, 0, image.width(), image.height()]];
                                }
                            }
                        }
                        if page.texture.is_none() {
                            if invert {
                                for b in image.as_mut() {
                                    *b = 255 - *b;
                                }
                            }
                            page.texture = Some(texture(&display, &image));
                        }
                    }
                    Err(e) => page.error = Some(format!("Cannot read page {}. {e}", index + 1)),
                }
                if publish.send((index, resolution, page)).is_err() {
                    break;
                }
                display.request_repaint();
            }
        });

        let (requests, jobs) = mpsc::channel();
        let (done, results) = mpsc::channel();
        std::thread::spawn(move || {
            let mut reader = source.reader();
            for page in jobs {
                let thumbnail = reader.thumbnail(page);
                let handle = thumbnail.ok().map(|image| texture(&ctx, &image));
                if done.send((page, handle)).is_err() {
                    break;
                }
                ctx.request_repaint();
            }
        });
        Self {
            len,
            load,
            pages,
            loading: false,
            requests,
            results,
            busy: false,
            ranges: [0..0, 0..0],
            cache: HashMap::new(),
        }
    }

    pub fn request(&mut self, index: usize, resolution: Resolution, ai: bool, invert: bool) {
        if !self.loading && index < self.len {
            self.loading = self.load.send((index, resolution, ai, invert)).is_ok();
        }
    }

    pub fn visible(
        &mut self,
        rows: Range<usize>,
        focus: Option<usize>,
    ) -> &HashMap<usize, Option<TextureHandle>> {
        if let Ok((index, texture)) = self.results.try_recv() {
            self.cache.insert(index, texture);
            self.busy = false;
        }
        // The sidebar and filmstrip can show different parts of the same book.
        self.ranges[usize::from(focus.is_some())] =
            rows.start.saturating_sub(4)..rows.end.saturating_add(4);
        self.cache
            .retain(|index, _| self.ranges.iter().any(|range| range.contains(index)));
        if !self.busy
            && let Some(next) = rows
                .filter(|i| !self.cache.contains_key(i))
                .min_by_key(|i| i.abs_diff(focus.unwrap_or(0)))
        {
            self.busy = self.requests.send(next).is_ok();
        }
        &self.cache
    }

    pub fn clear_visible(&mut self, slot: usize) {
        if !self.ranges[slot].is_empty() {
            self.ranges[slot] = 0..0;
            self.cache
                .retain(|index, _| self.ranges.iter().any(|range| range.contains(index)));
        }
    }
}
