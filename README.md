# Panelight

[![Code quality](https://github.com/Linn39403/Panelight/actions/workflows/quality.yml/badge.svg?branch=main)](https://github.com/Linn39403/Panelight/actions/workflows/quality.yml)
[![CI/CD](https://github.com/Linn39403/Panelight/actions/workflows/build.yml/badge.svg?branch=main)](https://github.com/Linn39403/Panelight/actions/workflows/build.yml)
[![License MIT](https://img.shields.io/badge/license-MIT-blue.svg)](LICENSE)

A lightweight Rust comic reader that detects panels and guides you through them one at a time. Reading works offline.

**[Read Last Train to Orbit in Panelight Lite](https://linn39403.github.io/Panelight/)** · Try our seven-page comic or open your own. Your files stay on your device.

![Panelight Lite showing the first panel of Last Train to Orbit and five panel thumbnails](docs/screenshots/reader.png)

## What makes Panelight different

- **Two offline panel detectors**: Fast CPU gutter detection (**Lite**) or local RF-DETR (**AI**) that protects shared speech balloons and snaps to crisp panel borders. Switch live per comic—Panelight remembers your choice.
- **Guided, Spread, or Scroll**: Step panel-by-panel (`Space` / arrows / wheel, hold `Space` to peek), or switch to full-page **Spread** (`S`, `Shift+S` cover offset) and continuous **Scroll** (`V`) in LTR or RTL.
- **Built-in panel editor & e-reader export**: Press **E** to resize, add, delete, split, merge, or reorder panels with undo/redo. Share `.panelight.json` edits between desktop and web, or export cropped panels as a CBZ for e-readers.
- **Reading comfort & adaptive detail**: **Night Ink** invert (`I`), dim/warmth tint, custom backgrounds, and a circular magnifier (`Z`) that loads sharper detail on demand while keeping RAM bounded.
- **All your formats, completely offline**: CBZ, CBR, CB7, CBT, EPUB (`<spine>` & RTL), PDF, images, and folders—with `ComicInfo.xml` metadata, filterable recent covers, bookmarks (`B`), page previews (`T`), and next volume (`N`).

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
