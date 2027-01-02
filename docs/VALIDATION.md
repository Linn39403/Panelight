# Release validation

Run from the repository root with Python 3.10+, the Rust toolchain in build.yml
and the normal desktop build prerequisites. Use a clean checkout. The dev PR
and manual CI/CD run with native_mac selected exercise Linux x64, Windows x64
and macOS arm64. Check each job's Build and test step before interpreting the
package summary. Download validation-OS-edition artifacts within 90 days.
Keep a copy with release records. No private books or reading history required.

## Reproduce

```sh
python3 scripts/test_bench.py
cargo build --locked --release
./scripts/package.sh Lite
python3 scripts/bench.py Lite
cp target/validation/benchmark.json target/lite.json
./scripts/fetch-model.sh
cargo build --locked --release --features ai
./scripts/package.sh AI
python3 scripts/bench.py AI
python3 scripts/bench.py compare target/lite.json target/validation/benchmark.json
```

For package tests, use a desktop session (or prefix the Python command with
xvfb-run -a on Linux). Use Git Bash and python on Windows. Substitute the exact
archive name for your OS and edition. Only run trusted packages.

```sh
gh release download v0.5.2 -R Linn39403/Panelight -D target/previous -p SHA256SUMS -p Panelight-Lite-Linux-x64.tar.gz
python3 scripts/check_package.py Lite target/previous
```

Save package.json before testing the other edition. Each invocation extracts
the current archive and the checksum-verified previous release. The reader
opens a Unicode copy of the sample outside the checkout. Its first successful
position write requires a loaded texture and valid panel. AI must record AI
enabled. Lite must run without a model. After launching v0.5.2, the harness
seeds a preference and a two-panel correction in that profile and selects
index four. The new reader must clamp it to index one and preserve both files.
This tests portable archive upgrades and profile compatibility. Linux CI runs the applications in an isolated network namespace with Xvfb and
libxkbcommon-x11-0. Windows CI adds pinned Mesa software OpenGL drivers only
to its disposable copies. Distributed archives remain unchanged. GUI editing,
OS installation prompts and visual appearance require separate checks.

## Coverage and manual release record

| Requirement | Automated evidence in each edition |
| --- | --- |
| CBZ, images, Unicode and natural order | package launch, folder_and_archive, unicode_folder_sorts_pages_and_opens_single_image |
| CBR, CB7, CBT, PDF, image EPUB and RTL | comic_archives_and_aliases, render_pdf, epub_follows_spine_order_and_rtl_metadata, comic_info_extracts_title_and_manga_direction |
| Guided, full page, spread, scroll | panel_boundaries, spread_mode_toggles_in_full_page_and_steps_by_two, scroll_mode_pans_on_wheel_and_advances_past_seam |
| Bookmarks, saved edits and restart | bookmark_restores_direction_and_clamps_ready_or_pending_panels, custom_layouts_preserve_order_and_reject_invalid_bounds, package upgrade |
| Undo/redo, detector change, export | editor tests, open_book_panel_cache_and_ai_toggle_re_request_cleanly, export_panels_cbz_writes_cropped_panel_pages |
| Wheel, zoom and shortcuts | mac_wheel_handles_fractional_lines_and_short_precise_scrolls, wheel_moves_one_panel_and_respects_zoom_and_direction, arrow_keys_follow_reading_direction |

Record one row per case per package. Copy host, commit, archive and SHA-256
from package.json. Start manual rows at SKIP with the reason (e.g. no device).
Use PASS only after observing the expected behavior. For FAIL create or link
an issue with steps, expected and observed behavior, and a redistributable
reproducer. Record the failing CI job even if a rerun passes.

| OS / CPU / GPU / devices | Commit / package / hash | Case | PASS / FAIL / SKIP | Evidence or reason / issue |
| --- | --- | --- | --- | --- |
| Hosted runner | See package.json | Manual checks below | SKIP | No hands-on session |

1. Extract into a clean account. Disconnect networking before opening the
   reader. Open the sample in both editions, check Guided crops, toggle AI
   off and back on in AI, and confirm Lite works alone. Check OS prompts.
2. Open each format above by picker and file association where supported.
   Confirm Unicode, page 2 before 10 and right-to-left direction from metadata.
3. Scroll with a physical wheel and trackpad over the page and sidebar.
   Check arrows and Space, then Page, Spread and Scroll across a boundary.
   Toggle fullscreen, move across two displays with different DPI and verify
   pointer alignment, legibility and return to the previous window size.
4. In v0.5.2 bookmark a panel, change tint and edit a layout. Undo and redo,
   restart with the new archive and verify the same position, appearance,
   bookmark and crops. Export to a new CBZ and reopen to check order and text.

## Detector corpus v1

scripts/panel_cases.py generates 50 variants of ten geometric layouts plus
the first bundled sample page. These are synthetic stress tests and one
illustrated reference, not a population estimate of comic accuracy.
annotations.json has version 1 and a pages array. Index zero identifies the
sample by archive SHA-256. Other indices identify N.png by SHA-256 of
row-major grayscale bytes. Each page has category, size [width,height],
direction (ltr or rtl), panels in reading order and dialogue entries
[zero-based owner index, box]. All boxes are pixel [left,top,right,bottom)
with exclusive right and bottom. Reference crops include dialogue even when it crosses the drawn frame.
Keep additional licensed annotations and pages outside Git. Change the
version when changing semantics. Compare only identical dataset hashes.

Greedily match the highest IoU >= 0.5 first, breaking ties by annotation then
prediction index, using each box once. Precision and recall pool counts.
Exact counts ignore placement. Order is correct only for a fully matched
page in sequence. Report its denominator separately. A missing owner or
any dialogue outside its predicted crop counts as clipped. AI must run the
pinned ONNX model on every page. Empty predictions trigger the reader's
geometric fallback and are counted explicitly. JSON includes raw predictions.

## Performance protocol

Linux release jobs measure five new processes with fresh profiles to first
saved position (10 ms polling, OS file caches uncontrolled, no display latency
claim). After three seconds settling, sample CPU over two seconds as percent
of one core and read process peak RSS in MiB. Other platforms do one launch
for compatibility. First detection includes model initialization and ordering
in five separate test processes. Remaining operations use one discarded
warm-up then 20 iterations. Decode reopens the sample or reads a fixed
2400 by 4096 image at 1024, 2048 and 4096 limits for refinement cost.
Cached step measures reader state changes without rendering. Corpus times
are one detection per page. All timings are milliseconds.

Compare two benchmark.json or two package.json files with the compare command.
Deltas are new minus old. Timing comparisons require the same edition and
host metadata. Use the same build flags and runner class. p95 uses nearest
rank. Repeat noisy measurements (p95 above 1.5 times median) on a quiet host.
Investigate cached p95 above 16 ms or sustained median increases above 20%
on three matched runs. Inspect any new lost dialogue or sample order error
and drops above one percentage point in precision or recall. These are
advisory until repeated runs establish variability.

## Endurance (#10)

Use the Reader endurance workflow on dev, or run the following from a clean
Linux checkout with Rust and Python 3.10+. The workflow can run on PR open
or synchronization when the endurance harness changes and the PR description
contains the HTML comment `<!-- run-endurance -->`. Remove that marker after
launch to avoid repeating four hours on unrelated pushes. Manual dispatch
runs both editions.

```sh
python3 scripts/endurance.py Lite
mkdir -p target/validation/Lite
cp target/validation/samples.jsonl target/validation/endurance.json target/validation/Lite/
./scripts/fetch-model.sh
python3 scripts/endurance.py AI
```

Each session uses the release test binary and real Reader, background workers
and egui canvas with synthetic viewport sizes. It alternates two generated
1,024-page CBZs over 120 rounds. A burst issues three rapid navigation
requests then waits for the last page. Every round cancels an open, checks
texture dimensions against the expected book, changes detector when available
and returns Home. The supervisor suspends and continues the process, then
kills it after a saved edit and verifies the position and ordered crops on
restart. This does not test OS sleep, GPU memory or battery use.

Inspect samples.jsonl and endurance.json in the workflow artifacts. PAGE
events include the load-in-progress flag. There is no queue-length API.
Compare ten-round Home medians after warm-up, check for continuing RSS or
handle growth and calculate CPU use from changes in cumulative CPU seconds
divided by elapsed seconds. The watchdog fails on stalled progress. The
regular opening and archive tests cover missing files, cancelled exports
and simulated permission and storage failures after a partial write.

## Packaged GUI (#12)

The native matrix restricts input to GitHub-hosted runners, a temporary
profile and the bundled sample. It checks saved state and compares pixels
from the central reading area on forward navigation, zoom and restart. A
separate session starts with RTL progress. Windows uses 120-unit notches
and quarter notches, macOS uses line and pixel events and X11 uses wheel
buttons. See gui.json for skipped input capabilities. See the job log and
sample-failure.png when the focused reader can be captured on failure.
Do not run desktop input automation on a personal session.

## Browser compatibility (#11)

Use Browser compatibility in Actions. The workflow builds the actual static
site, serves it on loopback and tests an upgrade from a marked older copy.
It disconnects the origin during offline checks. The sample CBZ is copied
with a unique name, and the test watches browser requests for external URLs,
request bodies and the filename. Desktop exports two panels, the browser
reverses them and Rust checks their order at the browser's detection size.

| Target | Test environment | Required follow-up |
| --- | --- | --- |
| Chrome, Firefox, Edge | Linux desktop, versions printed in job log | Repeat on target OS for platform-specific behavior |
| macOS Safari | Linux WebKit engine proxy | Run actual Safari on a Mac |
| iOS Safari | WebKit touch viewport | Run on iPhone including install and storage eviction |
| Android Chrome | Chrome touch viewport | Run on Android including local file picker |

For each target record version, device, available storage, memory and
orientation. Mark unrun devices SKIP. Load the demo, wait for installation,
reload offline and choose the same local sample again. Verify previews,
keyboard and touch navigation, portrait and landscape, RTL, Spread, Scroll,
Night Ink and a bookmark. Save an edit and reopen after a restart and after
a deployment. Verify a tab-only warning under blocked or full storage.
Check the network log for filenames and payloads. Report PASS or FAIL per
tested target and link failures to the job or issue. Emulation uses 390×844
and 844×390 CSS pixels and does not validate device memory limits.
