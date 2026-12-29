# Panelight 0.3 guide

A Linux-first offline comic reader written in Rust. The two editions share the same controls and original five-panel sample.

- **Lite** scans a small grayscale version of each page for light or dark gaps between panels. Start here on older laptops.
- **AI** runs RF-DETR locally on up to two CPU threads. It can handle some interrupted borders. It tries Lite detection if the model is missing or returns fewer than two panels. The model is trained on manga and can make mistakes on color comics or unusual layouts.

## Try it

Extract the entire archive and keep the assets directory beside the executable. On Linux and macOS, run `./panelight` from the extracted folder. On Windows, open `panelight.exe`. Linux is the primary desktop. The Windows x64 and Apple Silicon macOS packages are experimental and unsigned. For a source checkout, see [Source builds](#source-builds).

[Guided reading](reader.png) · [Full-page peek](peek.png) · [Low memory setting](low-memory.png)

Use **Open file**, **Folder**, drag and drop, or `./panelight /path/to/book.cbz`. Supported formats include CBZ/ZIP (stored or Deflate), CBR/RAR, CB7/7z (LZMA, LZMA2 or Deflate), CBT/tar, PDF, PNG, JPEG, BMP, WebP and GIF (first frame). A folder opens its direct image files in natural order. All four comic formats open directly without extracting files to disk.

Run `./panelight` without a filename to see **Recently opened**. Click a cover to resume. On first launch you can open your own comic or try the bundled sample. Existing recent comics and reading positions carry over from earlier builds.

## Opening large comics

Keep reading while another comic opens. **Cancel** or **Escape** leaves the current book in place. Choosing a different comic replaces the pending choice. The reader finishes any active file read or detection before starting a queued request, so a slow drive can still delay the next book. Failed opens leave the previous book or Home available.

For a laptop with limited RAM, open the **gear** and select **Low memory**. This setting is off by default. Changing it reloads the current page and prepares the next one without reopening the archive. Both editions share the preference in `$XDG_CONFIG_HOME/panelight/low-memory` (normally `~/.config/panelight/low-memory`).

| Setting | Image long edge | PDF long edge | Next page |
| --- | ---: | ---: | --- |
| Normal | Up to 4,096 px | Up to 3,200 px | Prepared |
| Low memory | Up to 2,048 px | Up to 2,048 px | Prepared |

At high zoom, small text can look softer with Low memory enabled. Panel boundaries may also differ slightly after resizing. The AI edition keeps the same model but reduces memory reserved by its runtime. Switching the setting rebuilds the AI session on the next detection and can take a moment. See [RAM measurements](PERFORMANCE.md) for the comparison.

## Controls

| Action | Control |
| --- | --- |
| Return to recently opened comics | Home in the toolbar or Ctrl+H |
| Remove an entry | Hover over the cover and click the ×. The comic and reading position stay intact. |
| Move through panels or pages | Right for next, Left for previous. Right-to-left mode reverses the arrows. Tap Space to advance in either mode. |
| Peek at the whole page | Hold Space for 220 ms. In Guided view a gold outline marks the current panel. Release to return to the same zoom and pan. |
| Read without toolbars or sidebar | Click Focus or press F. Press F, Escape or right-click the comic to return. F11 controls fullscreen independently. |
| Bookmark a panel or page | Press B or click the ribbon below the sidebar tabs. Repeat to remove. Use Guided for a panel or Full page for the entire page. |
| Visit a bookmark | Click Bookmarks or press Ctrl+B. Choose an entry to jump, or click Remove to delete it. Escape closes the list. |
| Use the wheel over the comic | Up acts like Left, down acts like Right. Over the sidebar, the wheel scrolls the list. |
| Browse a horizontal preview | Click Preview or press T. Hover near either end of the thumbnail row to scroll, faster toward the edge. Move back to the middle to stop. You can also use the wheel, arrow keys or slider. Click a thumbnail or press Enter to jump. Escape cancels. |
| Show the page sidebar | Choose Pages or press P, then click a numbered thumbnail. Press P again to return to Panels. |
| Jump to a page | Click the page counter or press Ctrl+G. Enter a page number and press Enter or click Go. Escape cancels. |
| Switch guided and full-page views | G, or double-click a panel |
| Return to full page | Escape |
| Skip to the next or previous page | Page Down or Page Up |
| Change reading order | Click the direction at top right |
| Zoom, pan, reset zoom | Ctrl+wheel, drag, 0 or Fit |
| Open a file or folder | Ctrl+O or Ctrl+Shift+O |
| Set the reading background | Use the top-right gear to select Black, Ink, Dark gray, Sepia, White, or a custom color. |
| Toggle fullscreen | F11 |

Reopen the same comic to resume its page, panel, view mode and reading direction. Both editions share local progress in `$XDG_STATE_HOME/panelight/positions` (normally `~/.local/state/panelight/positions`). Each file or folder gets a small record keyed by its full path. Moving or renaming it starts a new record. If the detectors find different panels, the reader uses the saved panel number up to the last available panel.

Bookmarks are shared between Lite and AI. They store page and panel numbers, reading direction and view mode in `$XDG_STATE_HOME/panelight/bookmarks`. Each comic has a 64 KiB limit for this list. Removing a comic from Recently opened leaves its bookmarks intact. Peek reuses the existing page texture and leaves reading progress unchanged.

The two editions share the full local paths of the last 12 comics in `$XDG_STATE_HOME/panelight/recent` (normally `~/.local/state/panelight/recent`). The home screen loads visible first-page covers one at a time in the background. Covers stay in memory only while the screen is open.

The gear changes the background around the comic. Both editions share the saved color in `$XDG_CONFIG_HOME/panelight/background` (normally `~/.config/panelight/background`).

Panel changes are instant, with no animated pan or zoom. If a crop misses dialogue, press Escape and zoom manually. A single detected region leaves the full page visible. Images are limited to 48 megapixels and 16,384 pixels per side, with a 64 MiB limit per uncompressed archive entry. Duplicate ZIP or 7z paths can collapse to a single page. Use single-volume, unencrypted archives. Some older solid RAR archives and newer RAR compression methods are unsupported. Solid 7z archives may take longer to seek. Low memory limits the size of displayed pages. Raster images still decode at source resolution and PDF file bytes remain in memory. During a switch, the old and incoming comic can briefly use memory at the same time.

## Source builds

Use Rust 1.95 or later from the project root. Lite does not compile ONNX Runtime. The AI build downloads ONNX Runtime during compilation. The model fetch script verifies a pinned SHA-256 digest. Neither edition needs network access while reading.

```sh
cargo run --locked --release
./scripts/fetch-model.sh
cargo run --locked --release --features ai
```

Run unit tests and a detector benchmark with the sample already decoded. The benchmark prints the first call and the average of 20 warm calls.

```sh
cargo test --release
cargo test --release --features ai
cargo test --release detection_timing -- --ignored --nocapture
cargo test --release --features ai detection_timing -- --ignored --nocapture
```

## Architecture

![Panelight architecture](architecture.svg)

An opening worker indexes the file or folder, reads progress and bookmarks, and waits for the first readable view. Its result replaces the current reader only if it still matches the latest selection. The worker exits after the handoff.

A worker decodes the current page and publishes its texture before running panel detection, so full-page mode can display it straight away. Once detection finishes, the worker prepares the next page in the same way. Turning forward reuses its texture and panel rectangles. A jump takes priority once the active job completes. The reader keeps at most two full page slots and accepts updates only for the current book and those two page numbers. Fast scrolling, jumping beyond the prepared page, or going backwards may still require waiting for detection.

The sidebar and horizontal preview share a separate worker. It loads one thumbnail at a time on demand, prioritizes the center of the strip and skips panel detection. Each view retains its last visible range and up to four nearby thumbnails on each side.

Both detectors return rectangles in page coordinates. Reading order is determined in Rust by grouping rows, then columns, reversing the columns for manga. It can be ambiguous on overlapping artwork.

## Credits

Panel detection in the AI edition uses [Manga Panel Detector by forkger](https://huggingface.co/forkger/manga-panel-rfdetr), trained on [Manga109-s](https://huggingface.co/datasets/hal-utokyo/Manga109-s). Keep the model LICENSE and NOTICE with the weights. Training images are not included. The sample [Last Train to Orbit](assets/sample/Last%20Train%20to%20Orbit.png) was created with the built-in image generation tool using [this prompt](SAMPLE_PROMPT.txt).
