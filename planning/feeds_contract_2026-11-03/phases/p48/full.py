"""P48 full front run of a variant: the finish specs plus param edits of other ops.
usage: full.py <tag> <specs.json> '<edits json>'"""
import json, os, subprocess, sys
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from variant import write_variant, edit_params
S = "/tmp/claude-1001/-home-ricky-personal-repos-rs-cam/ce846d39-41d4-4e44-be56-d5dd5295a423/scratchpad/p48"
tag = sys.argv[1]
t = write_variant(f"{S}/full_{tag}.toml", json.load(open(sys.argv[2])))
edit_params(t, json.loads(sys.argv[3]) if len(sys.argv) > 3 else {})
with open(f"{S}/full_{tag}.log", "w") as log:
    subprocess.run(["timeout", "3000", "/home/ricky/personal_repos/rs_cam/target/release/rs_cam_cli", "project", t, "--setup", "3 Front",
                    "--output-dir", f"{S}/out_full_{tag}", "--emit-gcode", f"{S}/full_{tag}.nc", "--summary"], stdout=log, stderr=subprocess.STDOUT)
for line in open(f"{S}/full_{tag}.log"):
    if ("Time:" in line or "collisions" in line or "WARNING" in line) and "op_left_out" not in line:
        print("  ", line.rstrip()[:230])
subprocess.run([sys.executable, os.path.join(os.path.dirname(os.path.abspath(__file__)), "optime.py"), f"{S}/full_{tag}.nc"])
