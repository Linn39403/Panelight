# Panelight

[![Code quality](https://github.com/Linn39403/Panelight/actions/workflows/quality.yml/badge.svg?branch=main)](https://github.com/Linn39403/Panelight/actions/workflows/quality.yml)
[![CI/CD](https://github.com/Linn39403/Panelight/actions/workflows/build.yml/badge.svg?branch=main)](https://github.com/Linn39403/Panelight/actions/workflows/build.yml)
[![License MIT](https://img.shields.io/badge/license-MIT-blue.svg)](LICENSE)

A lightweight Rust comic reader that detects panels and guides you through them one at a time. Reading works offline.

**[Read Last Train to Orbit in Panelight Lite](https://linn39403.github.io/Panelight/)** · Try our seven-page comic or open your own. Your files stay on your device.

![Panelight Lite showing the first panel of Last Train to Orbit and five panel thumbnails](docs/screenshots/reader.png)

## Reading

- Open CBZ, CBR, CB7, CBT, image-based EPUB, PDF, images or folders.
- Move with the arrow keys or mouse wheel in either reading direction. Hold **Space** to see the full page.
- Press **T** for page previews, **F** for focus mode or **B** to bookmark.
- Press **Backspace** to return after a jump. Ctrl+wheel zooms toward the pointer.
- Press **E** to split, merge or reorder panels. Corrections stay on your device.
- See progress on recent covers and click to resume. Press **N** at the end to find the next volume.
- Press **Z** for a circular magnifier that follows your pointer. Sharper detail loads on demand.

## Run on Linux

Extract a Linux package and run `./panelight`. For **Open With** in the file manager, run `./desktop.sh install` in that folder.

With Rust 1.95 or newer, start **Lite** for lower memory use.

```sh
cargo run --locked --release
```

For **AI** detection, download the [Apache 2.0 model](assets/model/NOTICE) once.

```sh
./scripts/fetch-model.sh
cargo run --locked --release --features ai
```

[Builds](https://github.com/Linn39403/Panelight/actions/workflows/build.yml) include Linux x64 and experimental Windows x64 and macOS Apple Silicon packages.

[Guide](docs/GUIDE.md) · [RAM measurements](docs/PERFORMANCE.md) · [MIT license](LICENSE)
