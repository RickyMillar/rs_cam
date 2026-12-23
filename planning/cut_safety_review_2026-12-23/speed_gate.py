"""Speed gate of the repair campaign (operator, 2026-12-23): a repair adds machine time only for useful cutting.

Make the programs of one CLI:   python3 speed_gate.py make CLI OUT_FOLDER [extra_project.toml ...]
Compare two folders:            python3 speed_gate.py compare BEFORE AFTER TIMER_CLI

Each program is split at its toolpaths. One timer CLI (`nc-time`, one machine preset) reads both sides.
A row with SLOWER is not a failure by itself: the stage report must name the wood that the added time removes.
"""
import json, math, re, subprocess, sys
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
FLAG_S, FLAG_REL = 1.0, 0.002  # nc-time prints whole seconds, so 1 s is its step


def dxf(path, loops):
    o = ["0", "SECTION", "2", "ENTITIES"]
    for p in loops:
        o += ["0", "LWPOLYLINE", "8", "0", "90", str(len(p)), "70", "1"]
        for x, y in p:
            o += ["10", f"{x:.6f}", "20", f"{y:.6f}"]
    path.write_text("\n".join(o + ["0", "ENDSEC", "0", "EOF"]) + "\n")


def stl(path):
    """A 64.3 x 51.7 x 18 block with a 9 mm pocket, not on whole millimetres."""
    X, Y, H, D, a, b, c, d = 64.3, 51.7, 18.0, 9.0, 16.37, 12.71, 49.12, 38.43
    o, i = [(0, 0), (X, 0), (X, Y), (0, Y)], [(a, b), (c, b), (c, d), (a, d)]
    q = []
    for k in range(4):
        m = (k + 1) % 4
        q += [((*o[k], H), (*o[m], H), (*i[m], H), (*i[k], H)), ((*o[k], 0), (*o[m], 0), (*o[m], H), (*o[k], H)),
              ((*i[m], H - D), (*i[k], H - D), (*i[k], H), (*i[m], H))]
    q += [tuple((*p, H - D) for p in i), tuple((*p, 0) for p in o[::-1])]
    t = ["solid p"]
    for f in q:
        for tri in ((f[0], f[1], f[2]), (f[0], f[2], f[3])):
            t += ["facet normal 0 0 0", "outer loop", *("vertex %f %f %f" % v for v in tri), "endloop", "endfacet"]
    path.write_text("\n".join(t + ["endsolid p"]) + "\n")


PARAMS = {"pocket": 'climb = true\npattern = "contour"\nangle = 0.0\nfinishing_passes = 0\n', "zigzag": "angle = 0.0\n",
          "adaptive": "tolerance = 0.1\nslot_clearing = false\nmin_cutting_radius = 0.0\n"}


def project_2d(out, name, op, shape):
    """`cli run` cannot state a floor, so these ops use a project: 6 mm tool, stepover 2.4, 5 mm deep in 2 mm passes."""
    t = (Path(__file__).parent / "speed_gate_pocket.toml").read_text().replace("h1_pocket", shape)
    t = re.sub(r"(?m)^x = .*$", "x = 140.0", re.sub(r"(?m)^y = .*$", "y = 140.0", t, count=1), count=1)
    t = t.replace('kind = "pocket"', f'kind = "{op}"')
    a, b = t.split("depth_per_pass = 2.0\n"); b = b[b.index("[setups.toolpaths.dressups]"):]
    p = out / f"{name}.toml"
    p.write_text(a + "depth_per_pass = 2.0\n" + PARAMS[op] + b)
    return p


def make(cli, out, extra):
    out.mkdir(parents=True, exist_ok=True)
    star = [(50 + r * math.sin(k * math.pi / 5), 50 + r * math.cos(k * math.pi / 5)) for k in range(10) for r in [45 if k % 2 == 0 else 20]]
    wave = [(60 + (40 + 6 * math.sin(7 * t)) * math.cos(t), 60 + (40 + 6 * math.sin(7 * t)) * math.sin(t))
            for t in [2 * math.pi * k / 400 for k in range(400)]]
    dense = [(60 + (40 + 6 * math.sin(7 * t)) * math.cos(t), 60 + (40 + 6 * math.sin(7 * t)) * math.sin(t))
             for t in [2 * math.pi * k / 1400 for k in range(1400)]]
    dxf(out / "dense.dxf", [dense]); dxf(out / "star.dxf", [star]); dxf(out / "wave.dxf", [wave]); stl(out / "part.stl")
    jobs = [(f"{op}_{s}", op, out / f"{s}.dxf", "end_mill:6", ["--stock-z", "12"])
            for s in ("star", "wave", "dense") for op in ("pocket", "profile", "zigzag", "adaptive")]
    jobs += [(op, op, out / "part.stl", t, []) for op, t in [
        ("steep_shallow", "end_mill:6"), ("adaptive3d", "end_mill:6"), ("ramp_finish", "ball_nose:6"), ("radial_finish", "ball_nose:6"),
        ("spiral_finish", "ball_nose:6"), ("drop_cutter", "ball_nose:6"), ("scallop", "ball_nose:6"), ("waterline", "ball_nose:6")]]

    def run(j):
        name, op, inp, tool, x = j
        sets = ["flute_count=2", "centre_cutting=yes", "cutting_length=30", "stickout=45"]
        c = [cli, "run", op, "--input", inp, "--tool", tool, *sum((["--tool-set", s] for s in sets), []), "--set", "feed_rate=2000",
             "--set", "plunge_rate=500", "--memory-limit", "3GiB", *x, "-o", out / f"{name}.nc"]
        if op in PARAMS:
            c = [cli, "project", project_2d(out, name, op, inp.stem), "--output-dir", out / f"d_{name}", "--memory-limit", "3GiB",
                 "--emit-gcode", out / f"{name}.nc"]
        r = subprocess.run(list(map(str, c)), capture_output=True, text=True)
        return name, r.returncode, "" if r.returncode == 0 else (r.stderr or r.stdout)[-200:]

    def project(p):
        r = subprocess.run([str(cli), "project", str(p), "--output-dir", str(out / p.stem), "--resolution", "0.5", "--memory-limit", "8GiB",
                            "--emit-gcode", str(out / f"{p.stem}.nc")], capture_output=True, text=True)
        (out / f"{p.stem}.log").write_text(r.stdout + r.stderr)
        return p.stem, r.returncode, ""

    projects = [ROOT / "planning/fixtures/rivmap100/rivmap100_live_0925.toml", *map(Path, extra)]
    with ThreadPoolExecutor(1) as big, ThreadPoolExecutor(3) as small:  # one large job at a time: memory
        a, b = big.map(project, projects), small.map(run, jobs)
        bad = [r for r in [*a, *b] if r[1] != 0]
    for r in bad:
        print("FAILED", *r)
    print(len(jobs) + len(projects), "jobs,", len(bad), "failed")
    sys.exit(bool(bad))


def split(nc, to):
    """One file per toolpath: a name comment is the one directly before a `(feeds` comment."""
    L = nc.read_text().splitlines()
    cuts = [k for k in range(len(L) - 1) if L[k].startswith("(") and L[k + 1].startswith("(feeds: ")]
    if not cuts:
        cuts = [0]
    out, pos, g, f, n = [], {}, "G0", None, 0
    for k, (a, b) in enumerate(zip(cuts, cuts[1:] + [len(L)])):
        for line in L[n:a]:
            if line.startswith("("): continue
            for w, v in re.findall(r"([XYZF])(-?[\d.]+)", line):
                if w == "F": f = v
                else: pos[w] = v
        n = a
        head = ["G90", "G21"] + (["G0 " + " ".join(w + v for w, v in pos.items())] if pos else []) + ([f"F{f}"] if f else [])
        name = f"{k:02d} " + (L[a].strip("()") if len(cuts) > 1 else "whole program")
        p = to / f"{nc.stem}__{k:02d}.nc"
        p.write_text("\n".join(head + L[a:b]) + "\n")
        out.append((nc.stem, name, p))
    return out


def times(folder, timer):
    to = folder / "split"; to.mkdir(exist_ok=True)
    parts = [x for nc in sorted(folder.glob("*.nc")) for x in split(nc, to)]
    r = subprocess.run([timer, "nc-time", *(str(p) for *_, p in parts)], capture_output=True, text=True, check=True)
    t = {}
    for line in r.stdout.splitlines():
        m = re.match(r"\s*(?:(\d+)h)?\s*(\d+)m\s*(\d+)s\s+(\d+)\s+\S+\s+(\S+\.nc)$", line)
        if m: t[Path(m[5]).name] = (int(m[1] or 0) * 3600 + int(m[2]) * 60 + int(m[3]), int(m[4]))
    return {(a, b): t[p.name] for a, b, p in parts}


def compare(a, b, timer):
    A, B = times(a, timer), times(b, timer)
    print(f"{'program':22} {'toolpath':44} {'before':>8} {'after':>8} {'change':>8}  moves")
    for k in sorted(A.keys() | B.keys()):
        if k not in A or k not in B:
            print(f"{k[0]:22} {k[1][:44]:44} only {'after' if k in B else 'before'}"); continue
        (s, m), (u, n) = A[k], B[k]
        flag = "SLOWER" if u - s > max(FLAG_S, FLAG_REL * s) else ("faster" if s - u > max(FLAG_S, FLAG_REL * s) else "")
        print(f"{k[0]:22} {k[1][:44]:44} {s:7d}s {u:7d}s {u - s:+7d}s  {m} -> {n} {flag}")
    c = A.keys() & B.keys()
    print("total", sum(A[k][0] for k in c), "->", sum(B[k][0] for k in c), "s")


if sys.argv[1] == "make": make(Path(sys.argv[2]).resolve(), Path(sys.argv[3]).resolve(), sys.argv[4:])
else: compare(Path(sys.argv[2]).resolve(), Path(sys.argv[3]).resolve(), sys.argv[4])
