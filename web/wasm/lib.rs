//! Rust entry points used only in the local file worker.
// Shared Rust tests use desktop assets. web/check.mjs tests the generated Wasm.
#![cfg(not(test))]

#[allow(dead_code)]
#[path = "../../src/archive.rs"]
mod archive;
// Native workspace checks also compile the desktop RGB entry point.
#[cfg_attr(not(target_arch = "wasm32"), expect(dead_code))]
#[path = "../../src/detect.rs"]
mod detect;

use image::{GrayImage, Pixel, Rgba};
use std::io::{self, Read, Seek, SeekFrom};
use std::ops::Range;
use wasm_bindgen::prelude::*;

#[wasm_bindgen]
extern "C" {
    #[wasm_bindgen(catch, js_name = readLocal)]
    fn read_local(offset: f64, bytes: &mut [u8]) -> Result<usize, JsValue>;
}

// Slice the selected file on demand. Keep 64-bit offsets even on wasm32.
struct LocalFile {
    size: u64,
    pos: u64,
    window: Range<u64>,
    buffer: Vec<u8>,
}

impl Read for LocalFile {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if self.pos >= self.size || buf.is_empty() {
            return Ok(0);
        }
        // ZIP seeks to every directory entry. Keep the buffer across nearby seeks.
        if !self.window.contains(&self.pos) {
            self.window = 0..0;
            let len = (self.size - self.pos).min(self.buffer.len() as u64) as usize;
            let read = read_local(self.pos as f64, &mut self.buffer[..len])
                .map_err(|_| io::Error::other("Could not read this file"))?;
            self.window = self.pos..self.pos + read as u64;
        }
        let start = (self.pos - self.window.start) as usize;
        let n = buf.len().min((self.window.end - self.pos) as usize);
        buf[..n].copy_from_slice(&self.buffer[start..start + n]);
        self.pos += n as u64;
        Ok(n)
    }
}

impl Seek for LocalFile {
    fn seek(&mut self, from: SeekFrom) -> io::Result<u64> {
        self.pos = match from {
            SeekFrom::Start(n) => Some(n),
            SeekFrom::End(n) => self.size.checked_add_signed(n),
            SeekFrom::Current(n) => self.pos.checked_add_signed(n),
        }
        .ok_or(io::ErrorKind::InvalidInput)?;
        Ok(self.pos)
    }
}

#[wasm_bindgen]
pub struct Comic(archive::Archive<LocalFile>);

#[wasm_bindgen]
impl Comic {
    #[wasm_bindgen(constructor)]
    pub fn open(size: f64, extension: &str) -> Result<Comic, String> {
        let source = LocalFile {
            size: size as u64,
            pos: 0,
            window: 0..0,
            buffer: vec![0; 64 * 1024],
        };
        archive::Archive::open(source, extension).map(Comic)
    }

    pub fn pages(&self) -> usize {
        self.0.len()
    }

    pub fn page(&mut self, index: usize) -> Result<Vec<u8>, String> {
        self.0.page(index)
    }
}

#[wasm_bindgen]
pub fn panels(width: u32, height: u32, rgba: &[u8]) -> Result<Vec<u32>, String> {
    if width == 0
        || height == 0
        || width.max(height) > 1024
        || rgba.len() != (width * height * 4) as usize
    {
        return Err("Invalid preview size".into());
    }
    let pixels = rgba.as_chunks::<4>().0;
    let gray = GrayImage::from_fn(width, height, |x, y| {
        Rgba(pixels[(y * width + x) as usize]).to_luma()
    });
    Ok(detect::detect_gray(&gray, gray.dimensions()).into_flattened())
}

#[wasm_bindgen(js_name = rtlPanels)]
pub fn rtl_panels(bounds: Vec<u32>) -> Vec<u32> {
    let mut boxes = bounds.as_chunks::<4>().0.to_vec();
    detect::order(&mut boxes, true);
    boxes.into_flattened()
}
