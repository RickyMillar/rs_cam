"""P48: the cycle time of each op of a .nc, by `rs_cam_cli nc-time` on the
machine of the job (library name shapeoko_pro_xxl_scylla).

The file is cut at each op comment line (the op name lines that gapmap.moves
reads). Each piece starts with a G0 to the last position of the piece before
it, so the integrator does not see a jump.
usage: optime.py <nc> [<nc> ...]
"""
import os, re, subprocess, sys, tempfile
sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "p37"))
import gapmap as g

CLI = "/home/ricky/personal_repos/rs_cam/target/release/rs_cam_cli"
MACHINE = "shapeoko_pro_xxl_scylla"
word = re.compile(r"([XYZ])(-?\d+\.?\d*)")


def split(nc):
    parts = []; cur = None; buf = []; pos = {"X": 0.0, "Y": 0.0, "Z": 36.0}; start = dict(pos)
    for line in open(nc):
        s = line.strip()
        if s.startswith("(") and not s[1:-1].startswith(g.SKIP):
            if cur is not None:
                parts.append((cur, start, buf))
            cur = s[1:-1]; buf = []; start = dict(pos)
            continue
        buf.append(line)
        if not s.startswith("("):
            for k, v in word.findall(s):
                pos[k] = float(v)
    if cur is not None:
        parts.append((cur, start, buf))
    return parts


def main():
    for nc in sys.argv[1:]:
        tot = 0.0
        print(nc)
        with tempfile.TemporaryDirectory() as d:
            for k, (name, st, buf) in enumerate(split(nc)):
                p = os.path.join(d, f"op{k}.nc")
                with open(p, "w") as f:
                    f.write("G21 G90\n")
                    f.write(f"G0 Z{max(st['Z'], 36.0):.3f}\nG0 X{st['X']:.3f} Y{st['Y']:.3f}\nG0 Z{st['Z']:.3f}\n")
                    f.writelines(buf)
                out = subprocess.run([CLI, "nc-time", "--machine", MACHINE, p], capture_output=True, text=True).stdout
                m = re.search(r"^\s*(\d+)m(\d+)s\s+(\d+)", out, re.M)
                sec = int(m.group(1)) * 60 + int(m.group(2)) if m else float("nan")
                tot += sec
                print(f"   {sec:7.0f} s  {name[:70]}")
        print(f"   {tot:7.0f} s  total")


if __name__ == "__main__":
    main()
