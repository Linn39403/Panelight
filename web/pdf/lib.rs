//! Loaded only for local PDFs. Use the same renderer as the desktop reader.
use hayro::{
    PixmapSettings, RenderCache, hayro_syntax::Pdf, vello_cpu::color::palette::css::WHITE,
};
use wasm_bindgen::prelude::*;

#[wasm_bindgen]
pub struct Document(Pdf);

#[wasm_bindgen]
impl Document {
    #[wasm_bindgen(constructor)]
    pub fn new(bytes: Vec<u8>) -> Result<Document, String> {
        let doc = Pdf::new(bytes).map_err(|e| e.to_string())?;
        if doc.pages().is_empty() {
            return Err("No pages in this PDF".into());
        }
        Ok(Self(doc))
    }

    pub fn pages(&self) -> usize {
        self.0.pages().len()
    }

    pub fn page(&self, index: usize, limit: u32) -> Result<Vec<u8>, String> {
        let page = self.0.pages().get(index).ok_or("Page out of range")?;
        let (w, h) = page.render_dimensions();
        let scale = limit.min(2048) as f32 / w.max(h);
        if !(scale.is_finite() && w * scale >= 1.0 && h * scale >= 1.0) {
            return Err("Invalid PDF page dimensions".into());
        }
        let settings = PixmapSettings {
            x_scale: scale,
            y_scale: scale,
            bg_color: WHITE,
        };
        let pixmap = hayro::render(
            page,
            &RenderCache::new(),
            &Default::default(),
            &Default::default(),
            &settings,
        );
        let mut pixels = Vec::with_capacity(4 + pixmap.data().len() * 4);
        pixels.extend(pixmap.width().to_le_bytes());
        pixels.extend(pixmap.height().to_le_bytes());
        for src in pixmap.data() {
            pixels.extend([src.r, src.g, src.b, 255]);
        }
        Ok(pixels)
    }
}
