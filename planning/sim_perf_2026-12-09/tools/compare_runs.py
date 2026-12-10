#!/usr/bin/env python3
"""Compare two output folders of `rs_cam_cli project` for identity.

Usage: compare_runs.py <baseline_dir> <candidate_dir> [--allow-reports]
                       [--volume-abs-tol <T|auto>] [--keys <k1,k2,..>]

The script compares:
- each `*.nc` file, byte for byte (the G-code);
- `summary.json` and each `tp_*.json`, with the wall-clock keys removed;
- `simulation.json` (the cut trace of `--sim-artifact`), by SHA-256, when
  one of the folders has it. A file `simulation.json.sha256` is accepted in
  place of the large file. When the two hashes differ and both full files
  are present, a streaming compare lists each key that differs, with the
  count and the largest |a - b|.

Tolerance mode (item T, `T_R3_DESIGN.md` 2.6, the identity gate):
- `--keys` names the keys whose float values can move in the last bits
  (a removed volume, or a value computed from one). A key matches the
  nearest object key of a value, so a list under a key takes that key.
- `--volume-abs-tol` gives the bound T in mm^3. `auto` computes
  T = 4 n u V from the baseline `simulation.json` (`job_tolerance`).
- A named float passes when |a - b| <= s T. s is the `sample_count` of the
  object that holds the key (a total over s samples), else 1 (one sample).
- An integer never takes the tolerance: a count compares exactly, also
  under a named key. The G-code stays byte for byte. Each other value
  compares exactly.

Exit code 0: identical (or within the bound for the named keys). Exit code
1: a difference; the first differences are printed. `--allow-reports` makes
a report difference a warning (exit 0) while a G-code or cut-trace
difference stays an error. Use it only for a work item whose hand-over
section says that a report can move.
"""
import hashlib
import json
import math
import re
import sys
from pathlib import Path

# Wall-clock fields. They differ between two runs of one binary.
TIMING_KEYS = {"start_us", "elapsed_us"}

# The cell floor of `budget::grid::floor_cell` (`budget/grid.rs`,
# `MIN_CELL_MM`).
MIN_CELL_MM = 1e-6


def is_timing(key: str) -> bool:
    return key in TIMING_KEYS or key.endswith("_elapsed_us")


def strip(value):
    if isinstance(value, dict):
        return {k: strip(v) for k, v in value.items() if not is_timing(k)}
    if isinstance(value, list):
        return [strip(v) for v in value]
    return value


class Stats:
    """The differences per key: count, largest |a - b|, first path."""

    def __init__(self, keys, tol):
        self.keys = keys
        self.tol = tol
        self.per_key = {}
        self.hard = []

    def note(self, key, path, delta, passed):
        count, worst, first, fails = self.per_key.get(key, (0, 0.0, path, 0))
        self.per_key[key] = (count + 1, max(worst, delta), first, fails + (0 if passed else 1))

    def float_pair(self, key, path, a, b, samples):
        """A float pair that is not equal. True: within the bound."""
        delta = abs(a - b)
        passed = key in self.keys and self.tol is not None and delta <= samples * self.tol
        self.note(key, path, delta, passed)
        if not passed:
            self.hard.append(f"{path}: {a!r} != {b!r}")
        return passed

    def other(self, key, path, a, b):
        delta = abs(a - b) if isinstance(a, int) and isinstance(b, int) else math.nan
        self.note(key, path, delta, False)
        self.hard.append(f"{path}: {a!r} != {b!r}")

    def lines(self):
        out = []
        for key in sorted(self.per_key, key=lambda k: (k is None, str(k))):
            count, worst, first, fails = self.per_key[key]
            named = "named" if key in self.keys else "NOT NAMED"
            out.append(f"key {key!r} ({named}): {count} differences, "
                       f"{fails} over the bound, largest |a - b| = {worst!r}, first at {first}")
        return out


def walk(a, b, path, stats, key=None, samples=1):
    if isinstance(a, bool) or isinstance(b, bool):
        if a != b:
            stats.other(key, path, a, b)
    elif isinstance(a, float) and isinstance(b, float):
        if a != b:
            stats.float_pair(key, path, a, b, samples)
    elif type(a) is not type(b):
        stats.other(key, path, f"type {type(a).__name__}", f"type {type(b).__name__}")
    elif isinstance(a, dict):
        count = a.get("sample_count")
        inner = count if isinstance(count, int) and count == b.get("sample_count") and count > 0 else 1
        for k in sorted(a.keys() | b.keys()):
            if k not in a or k not in b:
                stats.other(k, f"{path}/{k}", "present", "absent")
            else:
                walk(a[k], b[k], f"{path}/{k}", stats, k, inner)
    elif isinstance(a, list):
        if len(a) != len(b):
            stats.other(key, path, f"length {len(a)}", f"length {len(b)}")
        else:
            for i, (x, y) in enumerate(zip(a, b)):
                walk(x, y, f"{path}[{i}]", stats, key, samples)
    elif a != b:
        stats.other(key, path, a, b)


# ── Streaming compare of a large JSON file ──────────────────────────────

TOKEN = re.compile(
    rb'\s*(?:("(?:[^"\\]|\\.)*")|(-?\d+(?:\.\d+)?(?:[eE][+-]?\d+)?)'
    rb'|(true|false|null)|([{}\[\]:,]))'
)


def tokens(path: Path, chunk=1 << 24):
    """Yield (kind, bytes) for each JSON token. kind: s, n, l, p."""
    with path.open("rb") as handle:
        buf = b""
        eof = False
        while True:
            if not eof:
                more = handle.read(chunk)
                eof = not more
                buf += more
            pos = 0
            limit = len(buf) if eof else len(buf) - 64
            while pos < limit:
                m = TOKEN.match(buf, pos)
                if m is None or (not eof and m.end() >= len(buf)):
                    break
                pos = m.end()
                if m.group(1) is not None:
                    yield "s", m.group(1)
                elif m.group(2) is not None:
                    yield "n", m.group(2)
                elif m.group(3) is not None:
                    yield "l", m.group(3)
                else:
                    yield "p", m.group(4)
            buf = buf[pos:]
            if eof:
                if buf.strip():
                    raise ValueError(f"{path}: bad JSON near {buf[:40]!r}")
                return


def is_int(text: bytes) -> bool:
    return not any(c in text for c in b".eE")


def stream_compare(a_path: Path, b_path: Path, stats: Stats) -> bool:
    """Compare two JSON files token by token. False: the shapes differ."""
    # A frame: [kind, key or index, expect_key, pending, sample_count].
    stack = []
    for (ka, ta), (kb, tb) in zip(tokens(a_path), tokens(b_path)):
        top = stack[-1] if stack else None
        if top is not None and top[0] == "{" and top[2] and ka == "s":
            # An object key.
            if ta != tb:
                stats.other(None, path_of(stack), ta.decode(), tb.decode())
                return False
            top[1] = json.loads(ta)
            top[2] = False
            continue
        if ka != kb or (ka == "p" and ta != tb):
            stats.other(None, path_of(stack), ta.decode(), tb.decode())
            return False
        if ka == "p":
            if ta in b"{[":
                stack.append([ta.decode(), None if ta == b"{" else 0, ta == b"{", [], None])
            elif ta in b"}]":
                frame = stack.pop()
                samples = frame[4] if frame[4] else 1
                for key, path, a, b in frame[3]:
                    stats.float_pair(key, path, a, b, samples)
            elif ta == b",":
                if top[0] == "{":
                    top[2] = True
                else:
                    top[1] += 1
            continue
        # A value.
        key = nearest_key(stack)
        if top is not None and top[0] == "{" and top[1] == "sample_count" and ka == "n" and ta == tb:
            top[4] = int(ta)
        if key is not None and is_timing(key):
            continue
        if ta == tb:
            continue
        path = path_of(stack)
        if ka == "n" and not is_int(ta) and not is_int(tb):
            # Resolve at the close of the object: its `sample_count` can come
            # after the key.
            holder = next(f for f in reversed(stack) if f[0] == "{")
            holder[3].append((key, path, float(ta), float(tb)))
        elif ka == "n":
            stats.other(key, path, int(ta) if is_int(ta) else float(ta),
                        int(tb) if is_int(tb) else float(tb))
        else:
            stats.other(key, path, ta.decode(), tb.decode())
    return True


def nearest_key(stack):
    for frame in reversed(stack):
        if frame[0] == "{":
            return frame[1]
    return None


def path_of(stack):
    out = ""
    for frame in stack:
        out += f"/{frame[1]}" if frame[0] == "{" else f"[{frame[1]}]"
    return out


# ── The bound T ─────────────────────────────────────────────────────────

def job_tolerance(sim_path: Path):
    """T = 4 n u V (`T_R3_DESIGN.md` 2.5). Returns (T, a text of the terms).

    n: the cells of the Z grid of the stock box, with the rounding of
    `DexelGrid::from_bounds` (`stock/dexel.rs`): `cols = ceil(w / cell) + 1`,
    `rows = ceil(d / cell) + 1`, cell = `floor_cell(resolution_mm)`.
    V: n x cell area x stock height, the largest sum of absolute addends.
    u: the unit roundoff of f64, `sys.float_info.epsilon / 2`.
    """
    head = b""
    with sim_path.open("rb") as handle:
        head = handle.read(1 << 16)
    end = head.find(b'"included_toolpath_ids"')
    if end < 0:
        raise ValueError(f"{sim_path}: no head keys")
    meta = json.loads(head[:end].rstrip(b", \n") + b"}")
    cell = max(meta["resolution_mm"], MIN_CELL_MM)
    lo, hi = meta["stock_bbox_min"], meta["stock_bbox_max"]
    cols = math.ceil((hi[0] - lo[0]) / cell) + 1
    rows = math.ceil((hi[1] - lo[1]) / cell) + 1
    n = rows * cols
    volume = n * cell * cell * (hi[2] - lo[2])
    u = sys.float_info.epsilon / 2
    tol = 4 * n * u * volume
    return tol, (f"T = 4 n u V = {tol!r} mm^3 (n = {rows} x {cols} = {n} cells, "
                 f"cell {cell} mm, V = {volume!r} mm^3, u = {u!r})")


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


def option(name: str):
    if name in sys.argv:
        i = sys.argv.index(name)
        if i + 1 < len(sys.argv):
            return sys.argv[i + 1]
    return None


def main() -> int:
    tol_arg, keys_arg = option("--volume-abs-tol"), option("--keys")
    values = {tol_arg, keys_arg} - {None}
    args = [a for a in sys.argv[1:] if not a.startswith("--") and a not in values]
    allow_reports = "--allow-reports" in sys.argv
    if len(args) != 2:
        print(__doc__)
        return 2
    base, cand = Path(args[0]), Path(args[1])
    keys = set(keys_arg.split(",")) if keys_arg else set()
    tol = None
    if tol_arg == "auto":
        tol, text = job_tolerance(base / "simulation.json")
        print("NOTE  " + text)
    elif tol_arg is not None:
        tol = float(tol_arg)
        print(f"NOTE  T = {tol!r} mm^3 (given)")
    hard, soft, keyed = [], [], []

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
            if (base / "simulation.json").exists() and (cand / "simulation.json").exists():
                stats = Stats(keys, tol)
                same_shape = stream_compare(base / "simulation.json",
                                            cand / "simulation.json", stats)
                keyed += [f"simulation.json: {line}" for line in stats.lines()]
                if not same_shape:
                    hard.append("simulation.json: the shapes differ at "
                                + (stats.hard[-1] if stats.hard else "?"))
                elif stats.hard:
                    hard.append(f"simulation.json: {len(stats.hard)} differences over the "
                                "bound or under a key that is not named\n    "
                                + "\n    ".join(stats.hard[:8]))
                else:
                    soft.append("simulation.json: the SHA-256 differs; each difference is "
                                "a named float within the bound")
            else:
                hard.append("simulation.json: the cut trace differs (SHA-256)")
    else:
        soft.append("no simulation.json: the run did not use --sim-artifact")

    reports = sorted({p.name for p in base.glob("tp_*.json")} | {p.name for p in cand.glob("tp_*.json")})
    for name in ["summary.json", *reports]:
        if not ((base / name).exists() and (cand / name).exists()):
            hard.append(f"{name}: only in one folder")
            continue
        stats = Stats(keys, tol)
        walk(strip(json.loads((base / name).read_text())),
             strip(json.loads((cand / name).read_text())), "", stats)
        keyed += [f"{name}: {line}" for line in stats.lines()]
        if stats.hard:
            (soft if allow_reports else hard).append(
                f"{name}: {len(stats.hard)} differences\n    " + "\n    ".join(stats.hard[:8]))

    for line in keyed:
        print("KEY   " + line)
    for line in soft:
        print("NOTE  " + line)
    for line in hard:
        print("DIFF  " + line)
    print("IDENTICAL" if not hard else "NOT IDENTICAL")
    return 1 if hard else 0


if __name__ == "__main__":
    sys.exit(main())
