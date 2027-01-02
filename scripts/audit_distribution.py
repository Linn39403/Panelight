"""Audit extracted Panelight packages and the generated web distribution."""

import hashlib
import json
from pathlib import Path
import re
import subprocess
import sys


REPOSITORY_ROOT = Path(__file__).resolve().parents[1]


def digest(path):
    result = hashlib.sha256()
    with path.open("rb") as stream:
        for chunk in iter(lambda: stream.read(1024 * 1024), b""):
            result.update(chunk)
    return result.hexdigest()


def dependency_inventory(edition, source_root=REPOSITORY_ROOT):
    args = {
        "Lite": [],
        "AI": ["--features", "ai"],
        "web": ["-p", "panelight-web", "-p", "panelight-pdf",
                "--target", "wasm32-unknown-unknown"],
    }[edition]
    output = subprocess.check_output(
        ["cargo", "tree", "--locked", "-e", "normal", "--prefix", "none",
         "-f", "{p} {l}", *args],
        cwd=source_root,
        text=True,
    )
    rows = set()
    for raw_line in output.splitlines():
        line = raw_line.removesuffix(" (*)").strip()
        if not line:
            continue
        fields = line.split()
        if len(fields) < 3:
            raise ValueError(f"Dependency has no declared license: {line}")
        name, version = fields[:2]
        license_text = " ".join(fields[2:])
        if name in {"panelight", "panelight-web", "panelight-pdf"}:
            continue
        rows.add((name, version, license_text))
    if not rows:
        raise ValueError("Dependency inventory is empty")
    return sorted(rows)


def _one_named_file(files, name):
    matches = [path for path in files if path.name == name]
    if len(matches) != 1 or matches[0].stat().st_size == 0:
        raise ValueError(f"Expected one non-empty {name}")
    return matches[0]


def audit(root, edition, rows, source_root=REPOSITORY_ROOT):
    root = Path(root).resolve()
    files = sorted(path for path in root.rglob("*") if path.is_file())
    notice_name = "licenses.txt" if edition == "web" else "ThirdPartyNotices.txt"
    notices = _one_named_file(files, notice_name)
    notice_lines = {" ".join(line.split()) for line in notices.read_text(errors="replace").splitlines()}
    missing = [" ".join(row) for row in rows if " ".join(row) not in notice_lines]
    if missing:
        raise ValueError(f"Missing dependency notices: {missing}")

    models = [path for path in files if path.suffix.lower() == ".onnx"]
    runtime = [path for path in files if "onnxruntime" in path.name.lower()]
    if edition == "AI":
        model = _one_named_file(files, "panels.onnx")
        script = (Path(source_root) / "scripts/fetch-model.sh").read_text()
        match = re.search(r"^sha=([a-f0-9]{64})$", script, re.MULTILINE)
        if models != [model] or not match or digest(model) != match.group(1):
            raise ValueError("Unexpected AI weights")
        for name in ("LICENSE", "NOTICE", "ONNXRuntime.txt"):
            if digest(model.with_name(name)) != digest(Path(source_root) / "assets/model" / name):
                raise ValueError(f"Changed model {name}")
    elif models or runtime:
        raise ValueError("Unexpected AI model or runtime in non-AI output")

    return {
        "edition": edition,
        "dependencies": [
            {"name": name, "version": version, "license": license_text}
            for name, version, license_text in rows
        ],
        "files": {
            path.relative_to(root).as_posix(): digest(path)
            for path in files
        },
    }


if __name__ == "__main__":
    if len(sys.argv) != 3 or sys.argv[1] not in {"Lite", "AI", "web"}:
        raise SystemExit("usage: audit_distribution.py Lite|AI|web DIRECTORY")
    edition, directory = sys.argv[1:]
    rows = dependency_inventory(edition)
    print(json.dumps(audit(directory, edition, rows), indent=2, sort_keys=True))
