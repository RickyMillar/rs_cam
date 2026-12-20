"""Log facts of a CLI batch: per variant, the cavalier panics, the generation failures, and the time
that the last logged step started (index=16 is op 45 in these projects).

Usage: logfacts.py <key> <stdout.log>. Writes metrics/logfacts.json[<key>].
The t20b log is the record of the split R1 region (STAGE1.md, "The R1 region with a hole"):
ov1 refuses at the ring limit, ovr runs the cascade until the PID kill.
"""
import json
import re
import sys
from pathlib import Path

HERE = Path(__file__).resolve().parent
ANSI = re.compile(r"\x1b\[[0-9;]*m")
LINE = re.compile(r"^\s*([\d.]+)s\s+(\w+)\s+variant\{name=([^}]+)\}(?::generate_toolpath\{index=(\d+)\})?:\s*(.*)$")

key, log = sys.argv[1], Path(sys.argv[2])
res: dict[str, dict] = {}
for raw in log.open(errors="replace"):
    m = LINE.match(ANSI.sub("", raw))
    if not m:
        continue
    t, _lvl, v, idx, msg = float(m[1]), m[2], m[3], m[4], m[5]
    r = res.setdefault(v, {"first_s": t, "last_s": t, "cavalier_panics": 0, "failures": [], "op45_start_s": None})
    r["last_s"] = t
    if "cavalier_contours panicked" in msg:
        r["cavalier_panics"] += 1
    if "toolpath generation failed" in msg:
        r["failures"].append(msg.split("error=", 1)[-1][:300])
    if idx == "16" and r["op45_start_s"] is None:
        r["op45_start_s"] = t
for r in res.values():
    r["op45_run_s_until_last_line"] = round(r["last_s"] - r["op45_start_s"], 1) if r["op45_start_s"] is not None else None
out = HERE / "metrics" / "logfacts.json"
allres = json.loads(out.read_text()) if out.exists() else {}
allres[key] = res
out.write_text(json.dumps(allres, indent=1) + "\n")
print(json.dumps(res, indent=1))
