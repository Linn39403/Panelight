# Panelight 0.5.2 guide

A Linux-first offline comic reader written in Rust. Both editions include *Last Train to Orbit*, an original seven-page comic with 33 panels.

To check your edition and version, open the top-right **…** menu and look at the bottom. The desktop app also shows the version next to the edition on Home.

- **Lite** scans a small grayscale version of each page for light or dark gaps between panels. Start here on older laptops. Lite ignores some thin dark lines that would otherwise split a full-page illustration into a main panel and a narrow, offset fragment.
- **AI** runs RF-DETR locally on up to two CPU threads. It can handle some interrupted borders. A single prediction with at least 90% confidence covering at least 90% of both page dimensions keeps the whole page visible. Missing weights, no detections or a weaker single prediction trigger Lite detection. The model is trained on manga and can make mistakes on color comics or unusual layouts. When the model is available, click the **AI**/**LITE** badge in the toolbar (or use the top-right **…** menu) to switch between AI and Lite detection while reading. The AI edition remembers your choice per comic.

## Try it

[Try Panelight Lite in your browser](https://linn39403.github.io/Panelight/). Choose **Open file** or drop a comic archive, PDF or image onto the reader. Choose **Folder** for a folder of page images. Select several volumes together to open the next one with N in filename order. Your files stay on your device.

Use the Lite controls below, or press **?** for browser shortcuts. On a phone, tap a panel in Full page view to start Guided reading and swipe to turn. The web reader matches desktop with the **Guided | Page** toggle order and a single top-right **…** menu popover that keeps the page visible (no dimming backdrop) while adjusting background or reading comfort. Some browsers reserve shortcuts.

For offline use, first load the demo online and allow its service worker to install. Reload while connected before disconnecting. The reader caches the app, sample and Lite archive reader. Open a PDF online first to cache the separate PDF module. A first visit without a connection cannot install the reader. Browser storage limits, private browsing and eviction can remove offline assets. If site storage is blocked or full, changes may last only in the current tab. Export important panel corrections before closing it.

**Home** shows recent covers in this tab and **Read sample** returns to *Last Train to Orbit*. After a reload, select the same file again. The browser saves your page, panel, reading direction, bookmarks and panel edits locally when site storage is available. Clearing site data removes these saves. Full-page view supports **Spread** (`S`), **Cover** offset (`Shift+S`), and vertical **Scroll** (`V`). Open the **…** menu to toggle **Night Ink** (`I`) or export/import panel edits as desktop-compatible JSON (`.panelight.json`).

## Desktop app

Extract the entire archive. On Linux, run `./panelight` from the extracted folder. On Windows, open `panelight.exe`. Keep the assets directory beside the executable on both platforms. Linux is the primary desktop. The experimental Windows build is unsigned.

On Apple Silicon, open **Panelight Lite.app** or **Panelight AI.app**. Both experimental Mac apps include their assets and register **Open With** viewer associations for comic archives (CBZ, CBR, CB7, CBT), EPUB, PDF, archives (ZIP, RAR, 7z, TAR), and images (PNG, JPEG, JFIF, WebP, GIF, BMP). An ad hoc signature protects bundle integrity but does not verify the publisher. macOS may block downloads without Apple notarization. See [Apple’s guidance on opening downloaded apps](https://support.apple.com/en-us/102445) or [build from source](#source-builds).

[Guided reading](screenshots/reader.png) · [Panel editor](screenshots/editor.png) · [Full-page peek](screenshots/peek.png) · [Magnifier](screenshots/magnifier.png)

On Linux, run `./desktop.sh install` from an extracted package to add that edition to **Open With** for the current user. This uses GNU `env` and leaves your chosen default apps in place. Keep the package folder or rerun the command after moving it. Use `./desktop.sh uninstall` to remove the launcher.

Use **Open file**, **Folder**, drag and drop, or `./panelight /path/to/book.cbz`. Supported formats include CBZ/ZIP (stored or Deflate), CBR/RAR, CB7/7z (LZMA, LZMA2 or Deflate), CBT/tar, image-based EPUB, PDF, PNG, JPEG, BMP, WebP and GIF (first frame). Panelight reads EPUB images in OPF `<spine>` reading order when present, falling back to filename order. A folder opens its direct image files in natural order.

Run `./panelight` without a filename to see Home. Choose **Read sample** on the welcome screen or beside **Recently opened**. Use the filter box to search recent comics by title or filename. Each available cover shows the current page as a percentage of the book, marking completed multi-page books with **100% ✓**. Reaching the last page shows 100%, even if there are panels left on it. Click a cover to resume.

## Opening large comics

Keep reading while another comic opens. **Cancel** or **Escape** leaves the current book in place. Choosing a different comic replaces the pending choice. The reader finishes any active file read or detection before starting a queued request, so a slow drive can still delay the next book. Failed opens leave the previous book or Home available.

## Adaptive resolution

Both editions prepare the current and next pages at up to 2,048 pixels on the long edge. When a panel or a zoomed page needs more pixels than the base image can provide, Panelight loads a sharper copy in the background. It keeps the same panel boundaries and reading position.

Detail can take a moment to appear while the next page is being prepared. The limit is 4,096 pixels for images and 3,200 for PDFs, subject to the device texture limit. With the lens off, returning to a fitted full page releases the extra texture. Turning the page always releases it. See the [Linux RAM measurements](PERFORMANCE.md).

## Controls

Use the back arrow to return Home and the button beside it to show or hide the sidebar. The single **…** button at top right opens **Menu & settings** (on both Home and the reader), including file and folder selection, panel editor, bookmarks, AI/Lite toggle, import/export, reading background, reading comfort (Dim, Warmth, and Night Ink invert), keyboard shortcuts, and the edition/version. Press **?** for the shortcut list. Use Cmd instead of Ctrl for Home, Open file and Folder on macOS.

| Action | Control |
| --- | --- |
| Return to recently opened comics | Back arrow in the toolbar or Ctrl+H |
| Remove an entry | Hover over the cover and click the ×. The comic and reading position stay intact. |
| Move through panels or pages | Right for next, Left for previous. Right-to-left mode reverses the arrows. Tap Space to advance in either mode. |
| Peek at the whole page | Hold Space for 220 ms. In Guided view a gold outline marks the current panel. Release to return to the same zoom and pan. |
| Read without toolbars or sidebar | Click Focus or press F. Press F, Escape or right-click the comic to return. F11 controls fullscreen independently. |
| Bookmark a panel or page | Press B or click the ribbon below the sidebar tabs. Repeat to remove. Use Guided for a panel or Full page for the entire page. |
| Visit a bookmark | Click Bookmarks or press Ctrl+B. Choose an entry to jump, or click Remove to delete it. Escape closes the list. |
| Use the wheel over the comic | Up acts like Left, down acts like Right. Over the sidebar, the wheel scrolls the list. |
| Browse a horizontal preview | Click Preview or press T. Hover near either end of the thumbnail row to scroll, faster toward the edge. Move back to the middle to stop. You can also use the wheel, arrow keys or slider. Click a thumbnail or press Enter to jump. Escape cancels. |
| Show the page sidebar | Tab shows or hides the sidebar. Choose Pages or press P, then click a numbered thumbnail. Press P again to return to Panels. |
| Jump to a page | Click the page counter or press Ctrl+G. Enter a page number and press Enter or click Go. Escape cancels. |
| Return after a jump | Press Backspace or click Back to reading. Panelight restores one previous view, including zoom and pan, after a page jump, thumbnail selection or bookmark visit. Ordinary page turns leave it available. |
| Correct individual panels | Press E or click Edit panels. Use Merge with next to fix a mistaken split. |
| Find the next volume | On the last panel or final full page of an archive or PDF, press N or click Next volume. Check the suggested filename. Press Enter to open or Escape to cancel. |
| Switch guided and full-page views | G, or double-click a panel |
| Toggle two-page spread | S or click Spread in full-page view. Uses the prepared next page and respects reading direction. Press Shift+S or click Cover to show the first page alone and shift spread pairing. |
| Toggle vertical scrolling | V or click Scroll in full-page view. |
| Return to full page | Escape |
| Skip to the next or previous page | Page Down or Page Up |
| Change reading order | Click the direction at top right. Next volume inherits it for unread books. |
| Set an exact zoom | Click the percentage between − and +. Enter a whole number from 25 to 800, such as `80` or `125%`. Press Enter to apply or Escape to cancel. |
| Zoom, pan, reset zoom | Press `+` or `=` to zoom in and `-` to zoom out. The number pad works too. Ctrl+wheel or pinch zooms toward the pointer. Drag or use arrow keys to pan when zoomed in. Press 2 for Fit width (aligns to the top). Press 0, 1 or click Fit to return to 100%. |
| Circular magnifier | Press Z, middle-click the comic or click Lens. Press Escape to close the lens first, including in Focus mode. |
| Resize the lens | Use the wheel over the comic or press `[` and `]`. The arrow keys still navigate. |
| Adjust magnification | Shift + wheel changes magnification from 1.25× to 6×. Press `/` to restore the original size and 2× magnification. |
| Open a file or folder | Ctrl+O or Ctrl+Shift+O |
| Set the reading background | Open the top-right **…** menu to select Black, Ink, Dark gray, Sepia, White, or a custom color. |
| Night Ink (invert) | Press I, or toggle **Night Ink** under Comfort in the **…** menu. |
| Switch AI / Lite detection | Click the AI/LITE badge or use the **…** menu (AI edition only, when model weights are present). |
| Toggle fullscreen | F11 |

Reopen the same comic to resume its page, panel, view mode, reading direction, and last AI/Lite detector choice (in the AI edition). Both editions share local progress in `$XDG_STATE_HOME/panelight/positions` (normally `~/.local/state/panelight/positions`). Each file or folder gets a small record keyed by its full path. Moving or renaming it starts a new record. If the detectors find different panels, the reader uses the saved panel number up to the last available panel.

Bookmarks are shared between Lite and AI. They store page and panel numbers, reading direction and view mode in `$XDG_STATE_HOME/panelight/bookmarks`. Each comic has a 64 KiB limit for this list. Removing a comic from Recently opened leaves its bookmarks intact. Peek reuses the existing page texture and leaves reading progress unchanged.

The two editions share the full local paths of the last 36 comics in `$XDG_STATE_HOME/panelight/recent` (normally `~/.local/state/panelight/recent`). The home screen loads visible first-page covers one at a time in the background. Covers stay in memory only while the screen is open.

The **…** menu changes the background around the comic and reading comfort (Dim, Warmth, and Night Ink invert). Both editions share the saved settings in `$XDG_CONFIG_HOME/panelight` (normally `~/.config/panelight`), including background, tint, and desktop window size and sidebar state across launches.

On Windows, new installs use `%LOCALAPPDATA%\panelight` for reading history and `%APPDATA%\panelight` for settings. If an older home folder exists and the corresponding AppData folder does not, Panelight keeps using the old location. Absolute XDG paths take precedence.

Panel changes are instant, with no animated pan or zoom. If a crop misses dialogue, press Escape and zoom manually. A single detected region leaves the full page visible. Images are limited to 48 megapixels and 16,384 pixels per side, with a 64 MiB limit per uncompressed archive entry. Duplicate ZIP or 7z paths can collapse to a single page. Use single-volume, unencrypted archives. Some older solid RAR archives and newer RAR compression methods are unsupported. Solid 7z archives may take longer to seek. Raster images still decode at source resolution. Panelight reads PDFs into memory and limits each PDF to 256 MiB. During a switch, the old and incoming comic can briefly use memory at the same time.

## Correcting panels

Select a panel on the page and drag its corners or edges to resize it. Choose a horizontal or vertical split and click where the cut should fall. Use **Add panel** and drag on the page to draw a new rectangle, or **Delete panel** (Delete/Backspace) to remove the selected panel when more than one exists. **Earlier** and **Later** change the reading order. **Merge with next** draws one rectangle around the selected panel and its successor. Use **Undo** (Ctrl/Cmd+Z) and **Redo** (Ctrl/Cmd+Shift+Z or Ctrl/Cmd+Y) to step through draft changes. Click repeatedly where panels overlap to select each one.

**Save** applies your changes. **Cancel** or Escape discards the draft. To remove a correction, choose **Reset to automatic** and save. Manual order takes priority over automatic reading direction. Both editions share the corrections locally. The original comic stays untouched.

Panelight saves edited rectangles in `layouts` under the same state folder as bookmarks, with a 64 KiB limit per comic. Custom rectangles scale proportionally across resolutions with matching aspect ratios. On the web, use **Export edits** and **Import edits** in **Settings** to move edits as desktop-compatible `.panelight.json` files.

## Exporting panels

On desktop, open **… → Export & import → Export panels…** to export cropped panels for e-readers or archiving. Choose **All**, **Current**, or **Custom** page ranges (such as `1-20, 42`), an output format (**CBZ**, **CBT**, or a **Folder** of images), and an image encoding (**JPEG 85%**, **JPEG 90%**, **JPEG 95%**, or lossless **PNG**). Use **Cancel** on the progress toast to stop an export. Panelight checks the completed archive before replacing an existing file. Confirm replacement only for an archive you want to overwrite. Choose a different name from the source comic. Folder exports keep images already written and stop at a name collision.

For shared or synchronized folders, use a new archive name. Panelight rechecks the approved file before replacing it, but another program can still change it between that check and the rename. A new name avoids overwriting a file that appears during export.

## Next volume

Panelight checks the current folder only when asked. It looks for the next archive or PDF by natural filename order, so volume 10 follows volume 9. File symlinks count under their link names. It skips images, folders, hidden names and broken links. A folder with multiple series can suggest a different series. Opening a suggested comic uses its saved progress.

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

### macOS packaging

On Apple Silicon, package each edition immediately after building it. Both builds write to the same executable path.

```sh
cargo build --locked --release
./scripts/package.sh Lite
./scripts/fetch-model.sh
cargo build --locked --release --features ai
./scripts/package.sh AI
```

The script signs the complete app and verifies it again after extraction before moving the archive into `dist/`. It uses ad hoc signing by default. For a notarized local build, install a Developer ID Application certificate with its private key and save a profile with `xcrun notarytool store-credentials`. Set `MACOS_SIGNING_IDENTITY` to the certificate’s full name and `MACOS_NOTARY_PROFILE` to the profile name before packaging. This submits the app to Apple and staples the ticket to it.

To enable notarization for both editions on GitHub, configure the following under **Settings → Secrets and variables → Actions**.

| Type | Name | Value |
| --- | --- | --- |
| Secret | `MACOS_CERTIFICATE_BASE64` | Base64-encoded, password-protected Developer ID Application .p12 including the private key |
| Secret | `MACOS_CERTIFICATE_PASSWORD` | Password for the .p12 |
| Secret | `APPLE_ID` | Apple Account email for notarization |
| Secret | `APPLE_TEAM_ID` | Developer team ID |
| Secret | `APPLE_APP_PASSWORD` | App-specific password for notarization |
| Variable | `MACOS_SIGNING_IDENTITY` | Full Developer ID Application certificate name |

Set the variable last. It enables the credentials step only for `v*` tag pushes on the hosted Mac runners. With it set, a missing credential or failed notarization stops the release. Branch and pull request builds keep using ad hoc signing.

### Browser demo

On x86-64 Linux, install Node.js 22.12 or later. The build script downloads a pinned wasm-bindgen binary and checks its SHA-256 digest. It extracts the same WebP pages used by desktop, generates small thumbnails and computes both reading orders.

```sh
rustup target add wasm32-unknown-unknown
./scripts/build-web.sh
node web/check.mjs
```

Serve `dist/web` over HTTP to test locally. The sample skips the WebAssembly download. Opening a local comic starts a worker that prepares the current page and the next and caches detected panel boxes per book (up to 512 entries), while skipping alpha scans for JPEGs and decoding images asynchronously. The service worker uses network-first HTML updates with offline fallback and cache-first versioned assets. The browser limits images to 64 MiB, 48 megapixels and 16,384 pixels per side, with up to 2,048 pixels on the long edge for display. The separate PDF renderer loads only for PDFs and accepts files up to 256 MiB.

## Architecture

![Panelight architecture](architecture.svg)

An opening worker indexes the file or folder, reads progress and bookmarks, and waits for the first readable view. Its result replaces the current reader only if it still matches the latest selection. The worker exits after the handoff.

A worker decodes the current page and publishes its texture before running panel detection, so full-page mode can display it straight away. It caches detected panel boxes per page and detector mode in memory for the current book (up to 512 entries), so revisiting a page or toggling between AI and Lite can skip re-running detection. Once detection finishes, the worker prepares the next page in the same way. Turning forward reuses its texture and panel rectangles. A jump takes priority once the active job completes. The reader keeps at most two full page slots and accepts updates only for the current book and those two page numbers. Fast scrolling, jumping beyond the prepared page, or going backwards may still require waiting for detection.

The sidebar and horizontal preview share a separate worker. It loads one thumbnail at a time on demand, prioritizes the center of the strip and skips panel detection. Each view retains its last visible range and up to four nearby thumbnails on each side.

Both detectors return rectangles in page coordinates. Reading order is determined in Rust by grouping rows, then columns, reversing the columns for manga. It can be ambiguous on overlapping artwork.

## Credits

Panel detection in the AI edition uses [Manga Panel Detector by forkger](https://huggingface.co/forkger/manga-panel-rfdetr), trained on [Manga109-s](https://huggingface.co/datasets/hal-utokyo/Manga109-s). Keep the model LICENSE and NOTICE with the weights. Training images are not included. The sample [Last Train to Orbit](../assets/sample/Last%20Train%20to%20Orbit.cbz) was created with the built-in image generation tool using [these page prompts](../assets/sample/ART_PROMPTS.md).
