//! Rust entry points used only in the local file worker.
// Shared Rust tests use desktop assets. web/check.mjs tests the generated Wasm.
#![cfg(not(test))]

#[path = "../../src/archive.rs"]
mod archive;
#[path = "../../src/detect.rs"]
mod detect;

use std::io::{self, BufReader, Read, Seek, SeekFrom};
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
}

impl Read for LocalFile {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let len = self.size.saturating_sub(self.pos).min(buf.len() as u64) as usize;
        if len == 0 {
            return Ok(0);
        }
        let n = read_local(self.pos as f64, &mut buf[..len])
            .map_err(|_| io::Error::other("Could not read this file"))?;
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
pub struct Comic(archive::Archive<BufReader<LocalFile>>);

#[wasm_bindgen]
impl Comic {
    #[wasm_bindgen(constructor)]
    pub fn open(size: f64, extension: &str) -> Result<Comic, String> {
        let source = LocalFile {
            size: size as u64,
            pos: 0,
        };
        archive::Archive::open(BufReader::with_capacity(65536, source), extension).map(Comic)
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
    let image = image::RgbImage::from_fn(width, height, |x, y| {
        let p = ((y * width + x) * 4) as usize;
        image::Rgb([rgba[p], rgba[p + 1], rgba[p + 2]])
    });
    Ok(detect::detect(&image, false)?.into_flattened())
}
