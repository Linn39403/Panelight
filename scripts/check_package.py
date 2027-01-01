"""Launch trusted local release packages with disposable reader profiles."""
import hashlib
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import time

from bench import distribution, metadata, publish


def unpack(archive, dest, edition):
    dest.mkdir()
    if archive.suffix == ".zip":
        shutil.unpack_archive(archive, dest)
    else:
        subprocess.run(["tar", "-xzf", archive, "-C", dest], check=True)
    exe, = dest.rglob("panelight.exe" if os.name == "nt" else "panelight")
    sample, = dest.rglob("Last Train to Orbit.cbz")
    if bool(list(dest.rglob("panels.onnx"))) != (edition == "AI"):
        raise ValueError("Incorrect model packaging")
    if os.name == "nt" and os.getenv("PANELIGHT_TEST_MESA") == "1":
        for name in ("opengl32.dll", "libgallium_wgl.dll"):
            shutil.copyfile(Path("target/mesa/x64") / name, exe.parent / name)
    return exe, sample


def resources(pid):
    proc = Path("/proc") / str(pid)
    def cpu():
        fields = (proc / "stat").read_text().rsplit(")", 1)[1].split()
        return (int(fields[11]) + int(fields[12])) / os.sysconf("SC_CLK_TCK")

    time.sleep(3)
    start = time.monotonic()
    before = cpu()
    time.sleep(2)
    percent = 100 * (cpu() - before) / (time.monotonic() - start)
    peak = next(line for line in (proc / "status").read_text().splitlines()
                if line.startswith("VmHWM:"))
    return dict(peak_mib=int(peak.split()[1]) / 1024, idle_percent=percent)


def launch(exe, book, profile, edition, upgrade=False, monitor=False):
    state = profile / "state"
    config = profile / "config"
    env = dict(os.environ, XDG_STATE_HOME=str(state), XDG_CONFIG_HOME=str(config))
    if os.name == "nt" and env.get("PANELIGHT_TEST_MESA") == "1":
        env.update(GALLIUM_DRIVER="llvmpipe", LIBGL_ALWAYS_SOFTWARE="1")
    profile.mkdir(exist_ok=True)
    expected = ["0", "1" if upgrade else "0", "true", "false"]
    if edition == "AI":
        expected.append("true")
    start = time.monotonic()
    app = subprocess.Popen([exe, book], cwd=profile, env=env, stdout=sys.stdout, stderr=sys.stderr)
    try:
        found = {}
        while time.monotonic() - start < 90:
            if app.poll() is not None:
                raise RuntimeError(f"{exe.name} exited early ({app.returncode:#x})")
            for path in (state / "panelight/positions").glob("?" * 16):
                try:
                    fields = path.read_text().split()
                except (FileNotFoundError, PermissionError):
                    continue
                found[path.name] = fields
                if fields == expected:
                    elapsed = (time.monotonic() - start) * 1000
                    stats = resources(app.pid) if monitor else {}
                    return path, dict(launch_ms=elapsed, **stats)
            time.sleep(.01)
        raise TimeoutError(f"Expected {expected}, saw {found}")
    finally:
        if app.poll() is None:
            app.kill()
        app.wait()


def check(edition, previous, root):
    archive, = Path("dist").glob(f"Panelight-{edition}-*")
    old = previous / archive.name
    checksums = (previous / "SHA256SUMS").read_text().splitlines()
    if f"{hashlib.sha256(old.read_bytes()).hexdigest()}  {archive.name}" not in checksums:
        raise ValueError("v0.5.2 checksum mismatch")
    exe, sample = unpack(archive, root / "new", edition)
    earlier, _ = unpack(old, root / "previous", edition)
    book = root / "漫画 10.cbz"
    shutil.copyfile(sample, book)
    samples = []
    linux = sys.platform == "linux"
    for n in range(5 if linux else 1):
        _, metrics = launch(exe, book, root / str(n), edition, monitor=linux)
        samples.append(metrics)
    print("Fresh package passed", archive.name, flush=True)
    profile = root / "upgrade"
    position, _ = launch(earlier, book, profile, edition)
    # An out-of-range panel must clamp to the second corrected panel,
    # distinct from both default index zero and the unedited five panels.
    layout = position.parents[1] / "layouts" / position.name
    layout.parent.mkdir(exist_ok=True)
    correction = "0 1024 1536 0 0 512 1536 512 0 1024 1536\n"
    layout.write_text(correction)
    tint = profile / "config/panelight/tint"
    tint.parent.mkdir(parents=True, exist_ok=True)
    tint.write_text("0.2 0.1 true")
    position.write_text(position.read_text().replace("0 0 ", "0 4 ", 1))
    restored, _ = launch(exe, book, profile, edition, upgrade=True)
    if restored != position or layout.read_text() != correction or tint.read_text() != "0.2 0.1 true":
        raise ValueError("Changed profile or lost corrections/preferences")
    timings = {k: distribution([s[k] for s in samples]) for k in samples[0]}
    report = metadata(edition)
    report["host"]["test_mesa"] = os.getenv("PANELIGHT_TEST_MESA") == "1"
    offline = linux and os.getenv("PANELIGHT_OFFLINE_TEST") == "1"
    if offline and [s.split(":")[0].strip() for s in Path("/proc/net/dev").read_text().splitlines()[2:]] != ["lo"]:
        raise RuntimeError("Expected an isolated network namespace")
    report.update(offline="pass" if offline else "skip", package=archive.name, sha256=hashlib.sha256(archive.read_bytes()).hexdigest(),
                  fresh="pass", upgrade="pass", timings=timings,
                  skipped=["physical input", "displays", "associations"]
                  + ([] if offline else ["network isolation"]))
    publish("package", report, [archive.name, "Fresh and v0.5.2 upgrade passed.",
                                "Network isolation " + report["offline"], "Skipped " + ", ".join(report["skipped"]),
                                *[f"- {k} {v}" for k, v in timings.items()]])


    if os.getenv("PANELIGHT_GUI") == "1":
        from desktop_gui import exercise
        outcome = exercise(exe, sample, root / "gui", edition)
        publish("gui", dict(report, input_result=outcome), [archive.name, outcome])


if __name__ == "__main__":
    with tempfile.TemporaryDirectory() as tmp:
        check(sys.argv[1], Path(sys.argv[2]), Path(tmp).resolve())
