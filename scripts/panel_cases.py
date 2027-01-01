"""Version 1 geometric stress fixtures. No source books are downloaded."""
import hashlib
import json
import struct
import zlib


def png(path, rows):
    def chunk(kind, data):
        return (struct.pack(">I", len(data)) + kind + data
                + struct.pack(">I", zlib.crc32(kind + data)))

    header = struct.pack(">IIBBBBB", len(rows[0]), len(rows), 8, 0, 0, 0, 0)
    raw = b"".join(b"\0" + row for row in rows)
    path.write_bytes(b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", header)
                     + chunk(b"IDAT", zlib.compress(raw, 1)) + chunk(b"IEND", b""))


def scene(kind, n, path):
    w, h = (900, 500) if kind == "spread" else (600, 900)
    bg = 0 if kind == "dark" else 255
    rows = [bytearray([bg]) * w for _ in range(h)]

    def fill(rect, color):
        l, t, r, b = rect
        assert 0 <= l < r <= w and 0 <= t < b <= h
        line = bytes([color]) * (r - l)
        for y in range(t, b):
            rows[y][l:r] = line

    panels, dialogue = [], []
    gap = 6 + 2 * (n % 10)
    margin = 12 + 4 * (n // 10)
    direction = "rtl" if kind == "manga" else "ltr"
    if kind in ("title", "splash"):
        panels.append([0, 0, w, h])
        if kind == "title":
            for y in [110, 145, 760]:
                fill([60, y, 540, y + 14], 55)
            fill([260, 180, 340, 265], 80)
            for x in range(60, 540, 80):
                for y in [290, 380]:
                    fill([x, y, x + 70 - gap, y + 12], 65)
                fill([x, 290, x + margin, 392], 65)
        fill([margin, 445 if kind == "title" else margin, w - margin, 700], 160 + n)
    else:
        grid = {"western": [1, 2, 3], "manga": [2, 1, 2], "european": [3] * 4,
                "borderless": [2, 2], "overlap": [2, 1], "dark": [3, 2],
                "spread": [2], "crossing": [1, 4, 1, 4]}[kind]
        rh = (h - 2 * margin + gap) // len(grid)
        for row, cols in enumerate(grid):
            top = margin + row * rh
            bottom = top + rh - gap
            step = (w - 2 * margin + gap) // cols
            for col in range(cols):
                c = cols - 1 - col if direction == "rtl" else col
                l = margin + c * step
                r = l + step - gap
                if kind == "overlap" and row == 0 and col == 1:
                    l -= gap + 22
                    top += 20
                box = [l, top, r, bottom]
                panels.append(box)
                fill(box, 30 + (n + col * 13) % 70)
                if kind != "borderless":
                    fill([l + 4, top + 4, r - 4, bottom - 4], 130 + (n * 7 + row) % 85)
                fill([l + 12, top + 20, r - 12, top + 32], 60)
                if kind == "crossing" and row == 3 and col == 0:
                    fill([l, bottom - 55, r, bottom], 255)
                    text = [l + 10, bottom - 52, r - 10, bottom - 2]
                    for y in range(text[1], text[3], 10):
                        for x in range(text[0], text[2] - 4, 8):
                            fill([x, y, x + 4, y + 7], 0)
                    dialogue.append([len(panels) - 1, text])
                elif kind == "crossing" and row == 2:
                    # White balloon extends above the frame into the gutter.
                    fill([185, top - gap + 1, 405, top + 45], 255)
                    box[1] = top - 3  # The reference crop includes all lettering.
                    text = [205, top - 3, 385, top + 25]
                    for x in range(205, 385, 8):
                        fill([x, top - 3, x + 4, top + 25], 0)
                    dialogue.append([len(panels) - 1, text])
    png(path, rows)
    return dict(category=kind, size=[w, h], direction=direction, panels=panels,
                dialogue=dialogue, pixels=hashlib.sha256(b"".join(rows)).hexdigest())


def generate(root, variants=50):
    sample = "assets/sample/Last Train to Orbit.cbz"
    from pathlib import Path
    pages = [dict(category="sample", size=[1024, 1536], direction="ltr",
                  panels=[[1, 3, 1023, 435], [3, 446, 591, 980], [600, 446, 1023, 980],
                          [3, 992, 390, 1532], [400, 992, 1023, 1533]], dialogue=[],
                  archive=hashlib.sha256(Path(sample).read_bytes()).hexdigest())]
    for kind in ("western", "manga", "european", "borderless", "overlap",
                 "title", "splash", "dark", "spread", "crossing"):
        for n in range(variants):
            pages.append(scene(kind, n, root / f"{len(pages)}.png"))
    data = json.dumps(dict(version=1, pages=pages), sort_keys=True)
    (root / "annotations.json").write_text(data, encoding="utf8")
    (root / "cases.txt").write_text("".join(p["direction"] + "\n" for p in pages))
    png(root / "detail.png", [bytes([y % 230]) * 2400 for y in range(4096)])
    return pages, hashlib.sha256(data.encode()).hexdigest()
