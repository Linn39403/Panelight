use crate::{book::Book, detect};
use eframe::egui::{ColorImage, Context, TextureHandle, TextureOptions};
use std::{
    collections::HashMap,
    ops::Range,
    sync::{Arc, Mutex, mpsc},
};

#[derive(Default)]
pub struct Page {
    pub texture: Option<TextureHandle>,
    pub panels: Vec<detect::Rect>,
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

/// Each book owns its channels. Closing a book disconnects its workers and drops stale results.
pub struct OpenBook {
    pub len: usize,
    load: mpsc::Sender<(usize, bool)>,
    pub pages: mpsc::Receiver<(usize, bool, Page)>,
    pub loading: bool,
    requests: mpsc::Sender<usize>,
    results: mpsc::Receiver<(usize, Option<TextureHandle>)>,
    busy: bool,
    ranges: [Range<usize>; 2],
    cache: HashMap<usize, Option<TextureHandle>>,
}

impl OpenBook {
    pub fn new(book: Book, ctx: Context, ai: bool) -> Self {
        let len = book.len();
        let source = Arc::new(Mutex::new(book));
        let (load, tasks) = mpsc::channel();
        let (publish, pages) = mpsc::channel();
        let worker = source.clone();
        let display = ctx.clone();
        let device_limit = ctx.input(|i| i.max_texture_side as u32);
        std::thread::spawn(move || {
            for (index, low_memory) in tasks {
                let limit = device_limit.min(if low_memory { 2048 } else { 4096 });
                let decoded = worker.lock().unwrap().page_limited(index, limit);
                let mut page = Page::default();
                match decoded {
                    Ok(image) => {
                        // Full-page reading can start before inference finishes.
                        let handle = texture(&display, &image);
                        let early = Page {
                            texture: Some(handle.clone()),
                            ..Page::default()
                        };
                        if publish.send((index, low_memory, early)).is_err() {
                            break;
                        }
                        display.request_repaint();
                        page.texture = Some(handle);
                        page.panels =
                            detect::detect(&image, ai, low_memory).unwrap_or_else(|error| {
                                page.error = Some(error);
                                vec![[0, 0, image.width(), image.height()]]
                            });
                    }
                    Err(e) => page.error = Some(format!("Cannot read page {}. {e}", index + 1)),
                }
                if publish.send((index, low_memory, page)).is_err() {
                    break;
                }
                display.request_repaint();
            }
        });

        let (requests, jobs) = mpsc::channel();
        let (done, results) = mpsc::channel();
        std::thread::spawn(move || {
            for page in jobs {
                let thumbnail = source.lock().unwrap().thumbnail(page);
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

    pub fn request(&mut self, index: usize, low_memory: bool) {
        if !self.loading && index < self.len {
            self.loading = self.load.send((index, low_memory)).is_ok();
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
}
