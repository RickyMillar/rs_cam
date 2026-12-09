#!/usr/bin/env python3
"""Compare two output folders of `rs_cam_cli project` for identity.

Usage: compare_runs.py <baseline_dir> <candidate_dir> [--allow-reports]

The script compares:
- each `*.nc` file, byte for byte (the G-code);
- `summary.json` and each `tp_*.json`, with the wall-clock keys removed;
- `simulation.json` (the cut trace of `--sim-artifact`), by SHA-256, when
  one of the folders has it. A file `simulation.json.sha256` is accepted in
  place of the large file.

Exit code 0: identical. Exit code 1: a difference; the first differences
are printed. `--allow-reports` makes a report difference a warning (exit 0)
while a G-code or cut-trace difference stays an error. Use it only for a
work item whose hand-over section says that a report can move.
"""
import hashlib
import json
import sys
from pathlib import Path

# Wall-clock fields. They differ between two runs of one binary.
TIMING_KEYS = {"start_us", "elapsed_us"}


def is_timing(key: str) -> bool:
    return key in TIMING_KEYS or key.endswith("_elapsed_us")


def strip(value):
    if isinstance(value, dict):
        return {k: strip(v) for k, v in value.items() if not is_timing(k)}
    if isinstance(value, list):
        return [strip(v) for v in value]
    return value


def walk(a, b, path, out, limit=20):
    if len(out) >= limit:
        return
    if type(a) is not type(b):
        out.append(f"{path}: type {type(a).__name__} != {type(b).__name__}")
    elif isinstance(a, dict):
        for key in sorted(a.keys() | b.keys()):
            if key not in a or key not in b:
                out.append(f"{path}/{key}: only in one file")
            else:
                walk(a[key], b[key], f"{path}/{key}", out, limit)
    elif isinstance(a, list):
        if len(a) != len(b):
            out.append(f"{path}: length {len(a)} != {len(b)}")
        else:
            for i, (x, y) in enumerate(zip(a, b)):
                walk(x, y, f"{path}[{i}]", out, limit)
    elif a != b:
        out.append(f"{path}: {a!r} != {b!r}")


def sha256(path: Path) -> str:
    side = path.with_name(path.name + ".sha256")
    if not path.exists() and side.exists():
        return side.read_text().split()[0]
    digest = hashlib.sha256()
    with path.open("rb") as handle:
        for block in iter(lambda: handle.read(1 << 20), b""):
            digest.update(block)
    return digest.hexdigest()


def has(folder: Path, name: str) -> bool:
    return (folder / name).exists() or (folder / (name + ".sha256")).exists()


def main() -> int:
    args = [a for a in sys.argv[1:] if not a.startswith("--")]
    allow_reports = "--allow-reports" in sys.argv
    if len(args) != 2:
        print(__doc__)
        return 2
    base, cand = Path(args[0]), Path(args[1])
    hard, soft = [], []

    gcode = sorted(p.name for p in base.glob("*.nc"))
    if gcode != sorted(p.name for p in cand.glob("*.nc")):
        hard.append("the two folders do not hold the same *.nc files")
    for name in gcode:
        if (cand / name).exists() and (base / name).read_bytes() != (cand / name).read_bytes():
            a = (base / name).read_text(errors="replace").splitlines()
            b = (cand / name).read_text(errors="replace").splitlines()
            first = next((i for i, (x, y) in enumerate(zip(a, b)) if x != y), min(len(a), len(b)))
            hard.append(f"{name}: G-code differs, first at line {first + 1} "
                        f"({len(a)} and {len(b)} lines)")
    if not gcode:
        soft.append("no *.nc file: the run did not use --emit-gcode")

    if has(base, "simulation.json") or has(cand, "simulation.json"):
        if not (has(base, "simulation.json") and has(cand, "simulation.json")):
            hard.append("simulation.json: only in one folder")
        elif sha256(base / "simulation.json") != sha256(cand / "simulation.json"):
            hard.append("simulation.json: the cut trace differs (SHA-256)")
    else:
        soft.append("no simulation.json: the run did not use --sim-artifact")

    reports = sorted({p.name for p in base.glob("tp_*.json")} | {p.name for p in cand.glob("tp_*.json")})
    for name in ["summary.json", *reports]:
        if not ((base / name).exists() and (cand / name).exists()):
            hard.append(f"{name}: only in one folder")
            continue
        out = []
        walk(strip(json.loads((base / name).read_text())),
             strip(json.loads((cand / name).read_text())), "", out)
        if out:
            (soft if allow_reports else hard).append(
                f"{name}: {len(out)} or more differences\n    " + "\n    ".join(out[:8]))

    for line in soft:
        print("NOTE  " + line)
    for line in hard:
        print("DIFF  " + line)
    print("IDENTICAL" if not hard else "NOT IDENTICAL")
    return 1 if hard else 0


if __name__ == "__main__":
    sys.exit(main())
