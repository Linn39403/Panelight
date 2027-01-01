# Panelight

[![Code quality](https://github.com/Linn39403/Panelight/actions/workflows/quality.yml/badge.svg?branch=main)](https://github.com/Linn39403/Panelight/actions/workflows/quality.yml)
[![CI/CD](https://github.com/Linn39403/Panelight/actions/workflows/build.yml/badge.svg?branch=main)](https://github.com/Linn39403/Panelight/actions/workflows/build.yml)
[![License MIT](https://img.shields.io/badge/license-MIT-blue.svg)](LICENSE)

A lightweight Rust comic reader that detects panels and guides you through them one at a time. Reading works offline.

**[Read Last Train to Orbit in Panelight Lite](https://linn39403.github.io/Panelight/)** · Try our seven-page comic or open your own. Your files stay on your device.

![Panelight Lite showing the first panel of Last Train to Orbit and five panel thumbnails](docs/screenshots/reader.png)

## What makes Panelight different

- **Hybrid Offline Panel Detection (Lite & AI)**: Instant CPU gutter detection (**Lite**) or local RF-DETR (**AI**) that merges panels sharing speech balloons and snaps matching crops to crisp Lite frame borders; switch live per comic (remembered automatically).
- **Guided, Spread & Scroll Reading + Comfort**: Step panel-by-panel (`Space`/arrows/wheel, hold `Space` to peek), or switch to full-page **Spread** (`S`, `Shift+S` cover offset, auto-solo landscape) and continuous **Vertical Scroll** (`V`) in LTR or RTL. Includes Focus mode (`F`), **Night Ink** invert (`I`), dim/warmth tint, custom backgrounds, and a circular **Magnifier** (`Z`) with on-demand `4096 px` detail.
- **Built-in Panel Editor & Exports**: Press `E` to drag-resize edges/corners, add/delete panels, split/merge/reorder, with full undo/redo (`Ctrl/Cmd+Z`). Share portable `.panelight.json` edits across Desktop & Web, or **Export panels as CBZ** for e-readers.
- **All Formats, Home Shelf & Offline Web PWA**: CBZ, CBR, CB7, CBT, EPUB (`<spine>` & RTL), PDF, images, and folders; `ComicInfo.xml` titles/RTL; filterable Home shelf (up to 36 recent covers with progress & completion badges), bookmarks (`B`), page previews (`T`), next volume (`N`); zero-upload offline PWA in the browser.

## Screenshots

| Full-page peek | Circular magnifier | Panel editor |
| :---: | :---: | :---: |
| ![Full-page peek highlighting the active panel](docs/screenshots/peek.png) | ![Circular magnifier over a comic panel](docs/screenshots/magnifier.png) | ![Panel editor with panel bounds and controls](docs/screenshots/editor.png) |

## Download & Run

Grab packages from [Latest Releases](https://github.com/Linn39403/Panelight/releases/latest) or [CI/CD Builds](https://github.com/Linn39403/Panelight/actions/workflows/build.yml):

- **Linux (x64)**: Extract the `.tar.gz`, run `./panelight`, and optionally `./desktop.sh install` for **Open With** integration.
- **macOS (Apple Silicon)**: Extract the `.tar.gz` and open **Panelight Lite.app** or **Panelight AI.app** (includes **Open With** file associations; ad-hoc signed—first launch may require Right-click → Open or System Settings → Privacy & Security).
- **Windows (x64)**: Extract the `.zip` and run `panelight.exe` (keep `assets/` beside it).
- **Browser (PWA)**: Open [linn39403.github.io/Panelight](https://linn39403.github.io/Panelight/) — works offline after first visit; files never leave your device.

### Build from source

With Rust 1.95 or newer, build **Lite** for lower memory use:

```sh
cargo run --locked --release
```

For **AI** detection, download the [Apache 2.0 model](assets/model/NOTICE) once:

```sh
./scripts/fetch-model.sh
cargo run --locked --release --features ai
```

[Latest Releases](https://github.com/Linn39403/Panelight/releases/latest) · [CI/CD Builds](https://github.com/Linn39403/Panelight/actions/workflows/build.yml) · [Guide](docs/GUIDE.md) · [RAM measurements](docs/PERFORMANCE.md) · [MIT license](LICENSE)
