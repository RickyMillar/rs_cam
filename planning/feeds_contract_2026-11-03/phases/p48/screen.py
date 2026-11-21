"""P48 screening run: the front finish ops of one variant alone (the other
front ops skipped, feed modulation off), then the time of each op.
usage: screen.py <tag> <specs.json> [--suggest]
Output: $S/p48/<tag>.toml, $S/p48/<tag>.nc, $S/p48/<tag>.log, $S/p48/out_<tag>/
"""
import json, os, subprocess, sys
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from variant import write_variant

S = "/tmp/claude-1001/-home-ricky-personal-repos-rs-cam/ce846d39-41d4-4e44-be56-d5dd5295a423/scratchpad/p48"
CLI = "/home/ricky/personal_repos/rs_cam/target/release/rs_cam_cli"
tag, specs = sys.argv[1], json.load(open(sys.argv[2]))
toml = write_variant(f"{S}/{tag}.toml", specs)
cmd = ["timeout", "3000", CLI, "project", toml, "--setup", "3 Front", "--skip", "18,19,20,21,24",
       "--feed-modulation", "off", "--output-dir", f"{S}/out_{tag}", "--emit-gcode", f"{S}/{tag}.nc", "--summary"]
if "--suggest" in sys.argv:
    cmd.append("--apply-suggest")
with open(f"{S}/{tag}.log", "w") as log:
    r = subprocess.run(cmd, stdout=log, stderr=subprocess.STDOUT)
print(tag, "exit", r.returncode)
for line in open(f"{S}/{tag}.log"):
    if "Time:" in line or "moves," in line or "runs " in line or "refus" in line.lower() or "error" in line.lower():
        print("  ", line.rstrip()[:200])
subprocess.run([sys.executable, os.path.join(os.path.dirname(os.path.abspath(__file__)), "optime.py"), f"{S}/{tag}.nc"])
