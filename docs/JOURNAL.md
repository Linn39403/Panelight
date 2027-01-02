# Panelight development journal

## Unreleased

- Offline web navigation can use the cached index when the reader URL has a query string or lacks an exact cache match.

- CBZ and CBT exports now preserve existing archives on cancellation or failure. Panelight refuses to replace the open comic and asks before replacing other archives.

## 0.5.2

- Fixed tall borderless dialogue splitting in Lite (merging unframed multi-line dialogue blocks back into their panel when flanked by a full-height neighbor) and added uncovered Lite panel recovery with re-ordered reading sequence in AI.
- Added a desktop **Export panels…** options dialog (**… → Export & import**) supporting All / Current / Custom page ranges (e.g. `1-20, 42`), **CBZ**, **CBT**, or **Folder** output, **JPEG 85%/90%/95%** or lossless **PNG** encoding, and a cancellable progress toast with automatic partial-archive cleanup.
- Matched the web reader to desktop with the `Guided | Page` toggle order and the single top-right `…` live menu popover (transparent backdrop); added network-first HTML updates in `sw.js`, per-book worker panel-box caching, a JPEG alpha-scan fast path, and async image decoding.
- Redesigned the desktop and web Settings UI with full-width shortcut rows, uniform color swatch chips, a Night Ink pill switch, and a fixed-height Comfort Reset control; fixed circular magnifier clipping near panel/page edges with a 48 px edge hover margin.
- AI panel detection now snaps matching panel crops to Lite's pixel-exact paper/frame boundaries so edge dialogue and borders stay intact while preserving AI-only detections.
- Added per-comic AI/Lite detector memory, Night Ink (invert) mode (`I`) on desktop and web, remembered desktop window size and sidebar state, Home search/filter with a completed (`100% ✓`) badge and up to 36 recent comics, and web Full-page parity for Spread (`S`), Cover offset (`Shift+S`), and vertical Scroll (`V`).
- Fixed AI shared-balloon merging to also handle touching or slightly overlapping model boxes and narrow speech balloons flanked by adjacent balloon outlines.
- Combined the desktop Settings gear into the single top-right `…` (**Menu & settings**) button on both Home and the reader, holding file/reader actions, reading background, reading comfort (Dim/Warmth), Shortcuts (`?`), and the edition/version (the web reader keeps its single gear button).
- Added panel editor drag-resize handles, Add/Delete panel, and Undo/Redo (Ctrl/Cmd+Z, Shift+Z/Y) on desktop and web; desktop Spread cover offset (Shift+S / Cover), live AI/Lite detector toggle in the AI edition, and a per-book panel-box session cache; macOS Open With document associations in `Info.plist`; and web JSON edit export/import with proportional resolution scaling.
- Fixed CBZ panel export and edit import to scale saved custom panel layouts across resolutions (including pages above 2048 px and PDFs), hardened JSON edit import, and added `.jfif`/`.apng` desktop support.
- Improved EPUB reading order using the OPF `<spine>` and `page-progression-direction="rtl"`, decoded XML entities in `ComicInfo.xml` across ZIP/RAR/7z/TAR, and used `ComicInfo.xml` titles on desktop Home.
- Fixed desktop spread stepping around landscape pages, RTL spread double-click targeting, continuous vertical scroll wheel/page handoff, RTL footer scrubber and drag history, modal input gating (`?`), settings startup rewrite, and hidden thumbnail cache eviction.
- Fixed web reader Settings bookmark label on compact layouts, Fit Width pointer/touch panning and horizontal arrow panning, transparent image compositing on dark themes, offline PWA worker/Wasm precaching, and RTL preview/scrubber controls.
- In Guided view, AI combines side-by-side panels into one rectangle when it detects multiple lines of dialogue crossing the gutter. The shared balloon appears once. Thumbnails and exports use the same crop. Lite's panel detection is unchanged.
- Added regression tests for shared dialogue in both reading directions. A ten-panel test page gives nine reading steps, while ordinary gutters and isolated marks keep panels separate.
- Desktop Home shows the version beside the edition. Desktop and web Settings show both. The web reader uses the same version for its offline cache.
- Recover closely spaced dialogue clipped at the top or bottom of a panel when the neighboring frame shows where the row ends.
- Keep sparse pages together when detection isolates lettering or ornaments. Preserve small framed panels on light and dark backgrounds.
- Respond to fractional mouse wheel notches and shorter precise scrolls over the comic on macOS.

## 0.5.1

- Fixed a macOS crash when interacting with the file picker. Open, Folder, and the import and export commands now use asynchronous dialogs attached to the reader window.
- Fixed incomplete macOS signatures in Lite and AI. Packaging now signs the entire app and verifies it again after extracting the release archive. Tagged releases can also use Developer ID and Apple notarization.

## 0.5.0

- Back, Sidebar, More actions and Bookmarks now use drawn icons so they remain visible when the font lacks those symbols.
- Desktop opens image-based EPUB files and reads title and manga direction from ComicInfo.xml in ZIP archives. More actions can export panels as a JPEG CBZ and import or export panel edits.
- Added vertical scrolling in full-page view, brightness and warmth controls, and a macOS app bundle.
- Lite keeps tall speech balloons with their artwork in short rows when narrow spaces between lines look like panel gutters.
- **Read sample** opens all seven pages of *Last Train to Orbit* in Lite, AI and the web reader. On desktop, the button stays available beside **Recently opened**. The web demo includes page previews and caches the story for offline reading.
- Added Fit width (`2`, aligned to the top) with `0`/`1` to reset, arrow-key panning when zoomed in, a subtle reading progress bar in Focus mode, two-page spread mode (`S` in full-page view), RTL inheritance when opening the Next volume, and an ImageNet normalization lookup table for AI detection.
- Desktop Lite and AI now accept `+`, `=` and `-` for zoom, matching the web reader. The keyboard and toolbar use the same zoom steps and limits.
- Page turns and thumbnails can decode in parallel. ZIP and tar readers reserve up to 4 MiB for each entry before reading it. Transparent pages are composited onto white in place before resizing.
- Lite and AI check for overlapping dialogue on a grayscale preview. Web Lite skips the intermediate RGB copy, and AI reuses its model input buffer.
- Desktop PDFs have the same 256 MiB file limit as web PDFs. The desktop page worker reuses PDF rendering resources for consecutive renders of the same page.
- Next volume follows file symlinks. Concurrent saves use distinct temporary files. New Windows installs use AppData for settings and reading history.
- Press **?** to see shortcuts. The web Home dialog now accepts the file and folder shortcuts.
- The web reader now uses Lite’s toolbar, panel and page sidebar, preview strip, zoom controls, circular lens, focus mode and panel editor. It supports right-to-left reading, bookmarks, resume and recent covers in the current tab.
- The browser opens image folders, multiple volumes and PDFs locally. The PDF renderer downloads only when needed. The worker prepares one page ahead and generates thumbnails on demand.
- Lite and AI check for dialogue across aligned rows. When a speech balloon covers the gap, guided reading can keep it whole with the panel below.
- Lite keeps longer speech balloons with their artwork when a narrow gap between lines looks like a panel break. It also checks for horizontal frames to preserve short panels.

## 0.4.0

- The browser demo opens local comic archives and images with **Open comic** or drag and drop. Lite runs on the device and loads only when a reader opens a file. The bundled sample still uses panel coordinates computed at build time.
- Lite keeps short, sparse lines of dialogue with the artwork when a narrow white gap would otherwise cut them off.
- Edit panels with E. Split, merge or change reading order, then save locally or restore automatic detection.
- Removed the W shortcut and Keep page whole button. Earlier whole-page overrides are ignored. Existing panel edits still apply.
- See page progress on recent covers. The existing cover worker calculates the percentage.
- Press N at the end of an archive or PDF to check the folder for the next volume. Confirm the filename before opening.
- Linux packages include a per-user Open With installer. Run `./desktop.sh install` or `./desktop.sh uninstall` from the extracted folder.

## 0.3.2

- Added a per-page override for mistaken splits, later removed in 0.4.0.
- Zoom toward the pointer with Ctrl+wheel or a pinch.
- Press Backspace to return to the view before the last jump, including the panel, reading direction, zoom and pan.

- Click the zoom percentage to type an exact value in Guided or Full page view.
- Zoom out to 25% of the fitted page or panel. Fit still returns to 100%.
- Keep the same zoom when changing pages, stepping through panels or jumping to bookmarks. Opening a comic starts at 100%.

## 0.3.1

- Reduced false splits in full-page illustrations. AI respects strong single-page predictions and Lite checks for narrow offset fragments along dark lines.
- Added a circular pointer magnifier for Guided, Full page and Focus views. Toggle it with Z, middle-click or Lens. It reuses the displayed texture and keeps the reading position.
- CI now cross-compiles Apple Silicon packages on Intel Macs when running automatically. Native Apple Silicon tests are available from Run workflow.
- Replaced the Low memory checkbox with automatic resolution in Lite and AI. Pages start at up to 2,048 pixels. Guided reading and zoom can request sharper artwork without repeating panel detection.
- The existing page worker handles detail after preparing the next page. Turning the page frees the extra texture.

## 0.3.0

- Comics open in the background. Readers can cancel a pending open and keep reading the current book.
- Both editions share the Low memory preference. See the [Linux RAM comparison](PERFORMANCE.md) for the costs and savings.
- Added build and test jobs for Linux x64, Windows x64 and Apple Silicon macOS. Linux is the primary desktop. The other two need hands-on desktop testing.

## 0.2

- Added hold-to-peek, focus mode and bookmarks shared across editions.

## First Linux builds

- Introduced Lite gutter detection and optional local AI detection, guided and full-page reading, recent covers, page previews and automatic resume.
