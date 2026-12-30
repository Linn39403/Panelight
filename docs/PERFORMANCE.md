# Linux trial measurements

## Unreleased reader changes

We compared local release builds immediately before and after the decoding and detection changes. These are medians in MiB using the same six-page CBZ and Home procedure described below. See [the individual runs](RAM.csv) under `before-reader` and `after-reader`.

| Edition | Runs per build | Earlier settled | Updated settled | Earlier peak | Updated peak |
| --- | ---: | ---: | ---: | ---: | ---: |
| Lite | 3 | 148.3 | 148.1 | 210.1 | 209.7 |
| AI | 7 | 367.6 | 372.3 | 425.5 | 410.3 |

AI retains a 3.80 MiB input buffer between calls. Peak memory varied across launches, and the ranges overlapped. These readings cover normal reading with one page ahead. When browsing previews, simultaneous page and thumbnail decodes can briefly hold two full-resolution images.

In a separate test, a worker started making a thumbnail from a 3,000 × 4,500 RGBA PNG. Ten milliseconds later, a second worker requested a 720 × 1,080 PNG from the same stored CBZ. Median time from the second request to decoded RGB fell from **61.8 ms to 2.7 ms** across seven trials per build. This excludes panel detection, texture upload and drawing.

For web Lite, the WebAssembly module's linear memory after the first detector call fell from **9.31 MiB to 6.25 MiB**. We used Node 22 with a synthetic 1,024 × 1,024 RGBA page and a white gutter. Both builds returned the same panel bounds. This measures the module's memory separately from the browser and its image buffers.

## v0.4.0 reading memory

We compared the local builds before the 0.3.2 and 0.4.0 changes with the final 0.4.0 executables. Both editions stayed within 1 MiB of their earlier median on this workload.

| Edition | Runs per build | Earlier settled | 0.4.0 settled | Earlier peak | 0.4.0 peak |
| --- | ---: | ---: | ---: | ---: | ---: |
| Lite | 3 | 148.5 | 148.8 | 210.2 | 210.4 |
| AI | 7 | 370.7 | 370.0 | 428.8 | 428.3 |

All measurements are medians in MiB using the Home launch procedure below. We repeated the AI test more often because its results varied between launches. See [all trials](RAM.csv). These numbers cover reading the first panel with the second page prepared. They exclude opening the editor and scanning for another volume.

The Linux executables grew by 105,824 bytes for Lite and 94,416 bytes for AI. The changes added no dependencies. The editor uses the current texture, and the next-volume scan keeps one candidate filename.

## v0.3.1 adaptive resolution

Opening the same six-page comic from Home used **39% less settled RAM in Lite and 42% less in AI** than the default settings in v0.3.0. Values are medians of three launches in MiB, measured as described below. The first panel fit without loading extra detail. Zooming or enlarging a small panel can temporarily use more memory.

| Launch | Edition | v0.3.0 settled | v0.3.1 settled | v0.3.0 peak | v0.3.1 peak |
| --- | --- | ---: | ---: | ---: | ---: |
| Home | Lite | 240.1 | 146.6 | 280.3 | 208.1 |
| Home | AI | 625.8 | 366.1 | 625.8 | 422.8 |
| CLI | Lite | 240.1 | 185.6 | 280.1 | 197.4 |
| CLI | AI | 609.6 | 372.5 | 609.6 | 419.3 |

## Earlier v0.3.0 RAM comparison

For the same comic opened from Home, **Low memory reduced settled RAM by 39% in Lite and 44% in AI** compared with v0.2. Normal mode stayed within 1% of v0.2 on this test.

All values are MiB of resident memory for the Panelight process. Each entry is the median of three fresh launches. The percentage compares v0.3 Low memory with v0.2 for that launch route and edition.

| Launch | Edition | Reading | v0.2 | v0.3 normal | v0.3 low | Change |
| --- | --- | --- | ---: | ---: | ---: | ---: |
| Home | Lite | Settled | 240.7 | 240.1 | 146.3 | -39.2% |
| Home | Lite | Peak | 281.1 | 280.3 | 207.9 | -26.0% |
| Home | AI | Settled | 621.0 | 625.8 | 347.3 | -44.1% |
| Home | AI | Peak | 621.0 | 625.8 | 412.3 | -33.6% |
| CLI | Lite | Settled | 186.7 | 240.1 | 185.0 | -0.9% |
| CLI | Lite | Peak | 198.4 | 280.1 | 196.9 | -0.8% |
| CLI | AI | Settled | 563.9 | 609.6 | 372.1 | -34.0% |
| CLI | AI | Peak | 563.9 | 609.6 | 417.0 | -26.1% |

**Why launch method matters.** Home means clicking a cover in Recently opened. CLI means passing the same archive directly to the executable. In v0.2, opening a file before the first UI frame used egui’s 2,048 px initial texture limit. That made direct launches use less memory than Home. In v0.3 normal mode, both routes allow up to 4,096 px on this machine. Direct launches can consequently use more RAM than v0.2. The former Low memory option capped both routes at 2,048 px.

### How we measured

- The test machine ran Ubuntu 24.04 x86-64 on an Intel Core Ultra 7 165U. Each release binary ran in a fresh Xvfb display at 1,280 × 900 with Mesa llvmpipe software rendering. The app used a 1,160 × 800 window and isolated configuration and reading history.
- The test CBZ contained six distinct 2,700 × 4,050 RGB bitmap pages with two colored panels per page. We kept Guided mode on the first panel, sidebar visible, with the next page prepared. We verified the displayed pixels and checked model access for each edition.
- We sampled Linux `/proc/<pid>/status` after at least six seconds and at least two seconds of near-idle CPU usage. Settled is `VmRSS`. Peak is `VmHWM` through that point, including startup. The figures include resident shared libraries and exclude the separate display server. See [individual measurements](RAM.csv).
- These are single-machine measurements for a large synthetic comic. Smaller pages may save less. Source image decoding, PDF file contents, graphics drivers and briefly holding two books while switching can affect peak use. A mode switch in a running process may release memory more slowly than a fresh launch.

In v0.3.0, Low memory retained next-page preparation. The AI edition disabled the ONNX CPU memory arena, memory pattern caching and weight prepacking in this mode. These runtime settings are now standard for AI. Reducing cached work can increase processing time. No new runtime dependencies were added.

## v0.2 reading controls

The stripped Linux executables grew by 35,648 bytes for Lite and 36,256 bytes for AI compared with the preceding hover-scroll build on this machine. This measures file size only. The update adds no dependencies, models or worker threads. Peek draws the existing page texture. Bookmarks use small local records and the list renders only visible rows.

## Initial detector trial

This trial used the original single-page PNG, now page one of the seven-page demo. Intel Core Ultra 7 165U, Ubuntu 24.04 x86-64, 1024 × 1536 RGB sample. Timings exclude file decoding, rendering and UI work. Each run is a separate release test process pinned to logical CPU 0 with `taskset -c 0`. The AI edition normally permits up to two inference threads. Memory is the resident set of the complete app seven seconds after starting in Xvfb with software rendering, pinned to logical CPU 4. Graphics drivers and shared libraries affect these figures.

| Measure | Lite | AI |
| --- | ---: | ---: |
| Compressed package, decimal MB | 11.95 | 130.70 |
| First detection | 3.1 ms | 1411.7 ms |
| Mean of 20 subsequent detections | 3.1 ms | 1243.0 ms |
| App RSS after opening sample | 120 MiB | 409 MiB |
| Panels found on sample (5 expected) | 5 | 5 |
| Panels found with a test bubble crossing one divider (5 expected) | 4 | 5 |

These are single-machine measurements. Repeat with representative books on lower-end hardware before setting system requirements. Both editions wait for input while idle. The displayed panel changes without another detector call on the same page.

See [the guide](GUIDE.md#source-builds) for the commands. The extra test bubble exists only in the detector test.

## Prepared page turns

The reader now prepares one page in advance. On the same Linux machine, five separate launches per AI build gave these results for turning from page 1 to page 2 in guided mode.

| AI build | Median | Range |
| --- | ---: | ---: |
| Detect on page turn | 531.7 ms | 481.5–804.8 ms |
| Prepare the next page while reading | 4.5 ms | 4.1–4.6 ms |

The test used an 18-page synthetic CBZ with distinct 1000 × 1500 images. After CPU activity settled, the harness measured the interval from an XTest Right key to the first XDamage update showing the expected canvas color in Xvfb. The interval excludes preparation time and physical display latency. A reader who moves faster than detection will still see a delay. Keeping a second texture ready can increase memory use compared with the original single-page trial above.
