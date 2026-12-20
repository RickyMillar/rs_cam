"""The sweep's extract.py on a stage-1 batch: metrics/<batch>.json in this folder.

Run:  uv run --with numpy --with scipy python extract_t.py <batch> <heavy dir>
Same numbers as wide_finish_sweep_2026-12-19/extract.py (surface metrics, per-op runtime, collisions,
sim_triage "crosses material" lines); only the output folder differs.
"""
import sys
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parent / "rivmap_block_job" / "wide_finish_sweep_2026-12-19"))
import extract  # noqa: E402

extract.HERE = HERE
extract.main()
