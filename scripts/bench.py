"""Release measurements, detector scoring and comparable-run reports."""
import hashlib
import json
import math
import os
import platform
import statistics
import subprocess
import sys
import tempfile
from collections import Counter, defaultdict
from pathlib import Path

from panel_cases import generate

OUT = Path("target/validation")


def area(box):
    l, t, r, b = box
    return max(0, r - l) * max(0, b - t)


def intersection(a, b):
    return area([max(a[0], b[0]), max(a[1], b[1]), min(a[2], b[2]), min(a[3], b[3])])


def score(page, predictions):
    truth = page["panels"]
    candidates = []
    for i, a in enumerate(truth):
        for j, b in enumerate(predictions):
            overlap = intersection(a, b)
            iou = overlap / (area(a) + area(b) - overlap)
            if iou >= .5:
                candidates.append((-iou, i, j))
    matched, used = {}, set()
    for _, i, j in sorted(candidates):
        if i not in matched and j not in used:
            matched[i] = j
            used.add(j)
    exact = len(truth) == len(predictions)
    complete = exact and len(matched) == len(truth)
    clipped = sum(i not in matched or intersection(box, predictions[matched[i]]) < area(box)
                  for i, box in page["dialogue"])
    return Counter(pages=1, expected=len(truth), predicted=len(predictions),
                   matched=len(matched), exact=int(exact), complete=int(complete),
                   ordered=int(complete and all(i == j for i, j in matched.items())),
                   dialogue=len(page["dialogue"]), clipped=clipped)


def distribution(samples):
    ordered = sorted(samples)
    median = statistics.median(ordered)
    p95 = ordered[math.ceil(.95 * len(ordered)) - 1]
    return dict(n=len(ordered), median=median, p95=p95, noisy=p95 > 1.5 * median)


def metadata(edition):
    cpu = platform.processor()
    if sys.platform == "linux":
        cpu = next((s.split(":", 1)[1].strip() for s in Path("/proc/cpuinfo").read_text()
                    .splitlines() if s.startswith("model name")), cpu)
    elif sys.platform == "darwin":
        cpu = subprocess.check_output(["sysctl", "-n", "machdep.cpu.brand_string"], text=True).strip()
    host = dict(os=platform.platform(), arch=platform.machine(), cpu=cpu, cores=os.cpu_count(),
                rust=subprocess.check_output(["rustc", "-V"], text=True).strip(),
                rustflags=os.getenv("RUSTFLAGS", ""), profile="release")
    sha = subprocess.check_output(["git", "rev-parse", "HEAD"], text=True).strip()
    return dict(version=1, host=host, edition=edition, commit=sha)


def publish(name, report, lines):
    OUT.mkdir(parents=True, exist_ok=True)
    (OUT / (name + ".json")).write_text(json.dumps(report, indent=2), encoding="utf8")
    body = "\n".join([f"### {report['edition']} {name}", report["commit"],
                      json.dumps(report["host"]), "", *lines, ""])
    print(body)
    if "GITHUB_STEP_SUMMARY" in os.environ:
        with open(os.environ["GITHUB_STEP_SUMMARY"], "a", encoding="utf8") as file:
            print(body, file=file)


def probe(root, pages, edition):
    cmd = ["cargo", "test", "--locked", "--release", "--bin", "panelight"]
    if edition == "AI":
        cmd += ["--features", "ai"]
    cmd += ["validation::probe", "--", "--ignored", "--exact", "--nocapture"]
    metrics = defaultdict(list)
    results = []
    env = dict(os.environ, PANELIGHT_CASES=str(root), XDG_CONFIG_HOME=str(root / "config"),
               XDG_STATE_HOME=str(root / "state"))
    for run in range(5):
        env.pop("PANELIGHT_FIRST_ONLY", None)
        if run < 4:
            env["PANELIGHT_FIRST_ONLY"] = "1"
        output = subprocess.check_output(cmd, env=env, text=True, timeout=1200)
        for line in output.splitlines():
            # Single-threaded libtest can prefix the first record on the same line.
            line = line.removeprefix("test validation::probe ... ")
            if line.startswith("METRIC "):
                _, name, ns = line.split()
                metrics[name].append(int(ns) / 1e6)
            if line.startswith("PAGE "):
                _, i, w, h, ns, fallback, boxes = line.split(maxsplit=6)
                if int(i) != len(results) or [int(w), int(h)] != pages[int(i)]["size"]:
                    raise ValueError(f"Unexpected case {i} or dimensions {w} x {h}")
                results.append(dict(ms=int(ns) / 1e6, fallback=json.loads(fallback),
                                    panels=json.loads(boxes)))
    expected = {"sample_decode", "sample_detection", "cached_step",
                "decode_1024", "decode_2048", "decode_4096"}
    if (len(results) != len(pages) or len(metrics["first_detection"]) != 5
            or any(len(metrics[name]) != 20 for name in expected)):
        raise ValueError("Incomplete probe output")
    metrics["corpus"] = [r["ms"] for r in results]
    return results, {k: distribution(v) for k, v in metrics.items()}


def run_bench(edition):
    report = metadata(edition)
    if edition == "AI":
        model = hashlib.sha256(Path("assets/model/panels.onnx").read_bytes()).hexdigest()
        if "sha=" + model not in Path("scripts/fetch-model.sh").read_text().splitlines():
            raise ValueError("Run scripts/fetch-model.sh to install the pinned model")
        report["model"] = model
    with tempfile.TemporaryDirectory() as tmp:
        pages, digest = generate(Path(tmp))
        results, timings = probe(Path(tmp), pages, edition)
    scores = defaultdict(Counter)
    for page, result in zip(pages, results):
        counts = score(page, result["panels"])
        counts["fallback"] = int(result["fallback"])
        counts["total_ms"] = result["ms"]
        for key in (page["category"], "all"):
            scores[key].update(counts)
    lines = [f"Dataset {digest}, model {report.get('model', 'none')}", "",
             "|Layout|Pages|Precision|Recall|Exact|Order / complete|Clipped / total|Fallbacks|ms/page|",
             "|---|---|---|---|---|---|---|---|---|"]
    for key, s in scores.items():
        s["precision"] = s["matched"] / max(1, s["predicted"])
        s["recall"] = s["matched"] / s["expected"]
        lines.append(f"|{key}|{s['pages']}|{s['precision']:.4f}|{s['recall']:.4f}|{s['exact']}|"
                     f"{s['ordered']}/{s['complete']}|{s['clipped']}/{s['dialogue']}|"
                     f"{s['fallback']}|{s['total_ms']/s['pages']:.2f}|")
    lines += ["", "|Operation (ms)|N|Median|p95|Noise|", "|---|---|---|---|---|"]
    for key, s in timings.items():
        lines.append(f"|{key}|{s['n']}|{s['median']:.6f}|{s['p95']:.6f}|"
                     f"{'high' if s['noisy'] else ''}|")
    report.update(dataset=digest, scores=scores, timings=timings, predictions=results,
                  annotations=pages)
    publish("benchmark", report, lines)


def compare(a, b):
    for key in ("version", "dataset"):
        if a.get(key) != b.get(key):
            raise ValueError(f"Incompatible {key}")
    lines = []
    for name, prev in a.get("scores", {}).items():
        now = b["scores"][name]
        lines.append(name + " " + " ".join(f"{key} {now[key]-prev[key]:+.4f}"
                     for key in ("precision", "recall", "exact", "ordered", "complete", "clipped")))
    if a["host"] != b["host"] or a["edition"] != b["edition"]:
        return lines + ["Timing comparison skipped for different environments or editions"]
    for key, prev in a["timings"].items():
        now = b["timings"][key]
        label = "noisy" if prev["noisy"] or now["noisy"] else "stable"
        lines.append(f"{key} {label} median {now['median']-prev['median']:+.6f} "
                     f"p95 {now['p95']-prev['p95']:+.6f}")
    return lines


if __name__ == "__main__":
    if len(sys.argv) == 4 and sys.argv[1] == "compare":
        print(*compare(*(json.loads(Path(p).read_text(encoding="utf8")) for p in sys.argv[2:])),
              sep="\n")
    elif sys.argv[1:] in (["Lite"], ["AI"]):
        run_bench(sys.argv[1])
    else:
        sys.exit("bench.py Lite | AI | compare OLD.json NEW.json")
