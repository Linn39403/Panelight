"""Linux supervisor for the ignored Reader endurance test. Run from repository root."""
import json
import os
from pathlib import Path
import selectors
import signal
import statistics
import subprocess
import sys
import tempfile
import time
import zipfile

from bench import OUT, metadata, publish
from panel_cases import png


def sample(pid):
    root = Path(f"/proc/{pid}")
    fields = (root / "stat").read_text().rsplit(")", 1)[1].split()
    return dict(rss_mib=int(fields[21]) * os.sysconf("SC_PAGE_SIZE") / 1048576,
                cpu_seconds=(int(fields[11]) + int(fields[12])) / os.sysconf("SC_CLK_TCK"),
                handles=len(list((root / "fd").iterdir())))


def events(process, watch, timeout=100):
    pending = bytearray()
    deadline = time.monotonic() + timeout
    while True:
        remaining = deadline - time.monotonic()
        if remaining <= 0 or not watch.select(timeout=remaining):
            raise TimeoutError(f"No reader progress in {timeout} seconds")
        chunk = os.read(process.stdout.fileno(), 65536)
        if not chunk:
            raise RuntimeError("Reader stopped before checkpoint")
        pending.extend(chunk)
        while b"\n" in pending:
            raw, _, pending = pending.partition(b"\n")
            line = raw.decode().strip()
            if line.startswith(("PAGE ", "HOME ", "CHECKPOINT ")):
                yield line
                deadline = time.monotonic() + timeout


def session(cmd, env, seconds):
    homes = []
    suspended = False
    start = time.monotonic()
    with (OUT / "samples.jsonl").open("w") as log, selectors.DefaultSelector() as watch:
        process = subprocess.Popen(cmd, env=env, stdin=subprocess.PIPE, stdout=subprocess.PIPE, bufsize=0)
        try:
            watch.register(process.stdout, selectors.EVENT_READ)
            for line in events(process, watch):
                elapsed = time.monotonic() - start
                stats = sample(process.pid)
                print(json.dumps(dict(seconds=elapsed, event=line, **stats)), file=log, flush=True)
                if line.startswith("HOME "):
                    homes.append(stats)
                    print(line, round(elapsed), stats, flush=True)
                if not suspended and len(homes) == 2:
                    process.send_signal(signal.SIGSTOP)
                    time.sleep(2)
                    process.send_signal(signal.SIGCONT)
                    suspended = True
                if line.startswith("HOME "):
                    process.stdin.write(b"sampled\n")
                if line == "CHECKPOINT 10800":
                    if elapsed < seconds or len(homes) != 120:
                        raise ValueError("Incomplete session")
                    return elapsed, homes
        finally:
            process.kill()
            process.wait()
            process.stdin.close()
            process.stdout.close()


def run(edition, seconds):
    report = metadata(edition)
    flags = ["--features", "ai"] if edition == "AI" else []
    build = subprocess.check_output(["cargo", "test", "--bin", "panelight", "--locked",
                                     "--release", "--no-run", "--message-format=json", *flags],
                                    text=True)
    exe, = [msg["executable"] for msg in map(json.loads, build.splitlines())
            if msg.get("executable") and msg["target"]["name"] == "panelight"]
    cmd = [exe, "endurance::session", "--exact", "--ignored", "--nocapture"]
    OUT.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory() as tmp:
        root = Path(tmp).resolve()
        for name, width in [("a", 320), ("b", 360)]:
            with zipfile.ZipFile(root / (name + ".cbz"), "w") as book:
                for n in range(1024):
                    page = root / "page.png"
                    row = bytes([n % 210]) * width
                    png(page, [row] * 230 + [b"\xff" * width] * 20 + [row] * 230)
                    book.write(page, f"{n:04}.png")
        env = dict(os.environ, PANELIGHT_STRESS=str(root), PANELIGHT_SECONDS=str(seconds),
                   XDG_STATE_HOME=str(root / "state"), XDG_CONFIG_HOME=str(root / "config"))
        env.pop("PANELIGHT_RESTART", None)
        elapsed, homes = session(cmd, env, seconds)
        result = subprocess.check_output(cmd, env=dict(env, PANELIGHT_RESTART="1"),
                                         text=True, timeout=90)
        if "RESTORED" not in result:
            raise RuntimeError("Failed to reopen after forced shutdown")
    trend = [{key: round(statistics.median(s[key] for s in homes[i:i+10]), 2)
              for key in homes[0]} for i in range(0, 120, 10)]
    report.update(seconds=elapsed, home_medians=trend, switches=119, jumps=10800, restart=True)
    publish("endurance", report, [f"{elapsed:.1f}s, 10800 jumps, 119 switches, restart passed",
                                  "Home medians per ten rounds (cumulative CPU seconds)",
                                  *[f"- {s}" for s in trend]])


if __name__ == "__main__":
    run(sys.argv[1], int(sys.argv[2]) if len(sys.argv) > 2 else 14400)
