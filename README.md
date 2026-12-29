# Panelight

A lightweight Rust comic reader that detects panels and guides you through them one at a time. Reading works offline.

![Panelight Lite showing the first panel of Last Train to Orbit and five panel thumbnails](reader.png)

## Reading

- Open CBZ, CBR, CB7, CBT, PDF, images or folders.
- Move with the arrow keys or mouse wheel in either reading direction. Hold **Space** to see the full page.
- Press **T** for page previews, **F** for focus mode or **B** to bookmark.
- Click a recent cover to resume at your last panel. The next page loads in the background.
- Zoom in for sharper detail. Panelight loads it on demand and releases it when you turn the page.

## Run on Linux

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

[Guide](GUIDE.md) · [RAM measurements](PERFORMANCE.md) · [MIT license](LICENSE)
