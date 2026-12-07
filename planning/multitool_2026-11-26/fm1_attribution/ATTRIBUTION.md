# FM1 simulated subset: attribution of every value that differs from the blessed file

Blessed file: `crates/rs_cam_core/tests/fixtures/feeds_matrix_2026-09-23/matrix_2026-09-23_sim.csv` (last bless 17b059da4, 2026-11-16).
Method: the test `feeds_matrix_instrument_fm1` in write mode, in a private worktree, at each commit below (`run_fm1.sh`); `cmp.py` and `bisect.py` compare the files. The files `sim_<commit>.csv` are the outputs. The pre-simulation matrix (1000 cells) equals the blessed file at every commit.

Values that differ from the blessed file at dc3ae5cfb (= HEAD code): 59.

| Commit | Values moved against its parent in this chain | Subject |
|---|---|---|
| e18913f83 | 0 |  |
| bd7769144 | 5 | P48: the cycle-time walk plans the junction speeds (2026-11-22) |
| be6dfe3b9 | 0 |  |
| 73b6142d8 | 40 | the engaged depth is the wood over the cutter (2026-11-25) |
| 71afc3a93 | 0 |  |
| 3f56065c9 | 0 |  |
| dc3ae5cfb | 18 | G-FINISHDEPTH (2026-12-07) |

e18913f83 is the last commit that equals the blessed file. be6dfe3b9 is the parent of 73b6142d8. 4 of the 5 values of bd7769144 move again at 73b6142d8, so 5 + 40 - 4 = 41 numeric cells differ at 71afc3a93.

| Commit | Tool | Dia | Operation | Material | Column | Before | After |
|---|---|---|---|---|---|---|---|
| bd7769144 | EndMill | 6.0000 | Profile | mdf | depth_cap_mm | 17.7397 | 17.9923 |
| bd7769144 | BallNose | 6.0000 | Scallop | softwood | power_peak_kw | 0.0614 | 0.0588 |
| bd7769144 | TaperedBallNose | 6.0000 | Scallop | softwood | force_peak_n | 41.6292 | 41.1062 |
| bd7769144 | TaperedBallNose | 6.0000 | Scallop | hardwood | deflection_peak_mm | 0.0029 | 0.0028 |
| bd7769144 | TaperedBallNose | 6.0000 | Scallop | hardwood | force_peak_n | 69.7675 | 68.8910 |
| 73b6142d8 | BullNose | 6.0000 | Pocket | hardwood | power_peak_kw | 0.0566 | 0.0569 |
| 73b6142d8 | BullNose | 6.0000 | Pocket | hardwood | force_peak_n | 22.2217 | 22.3109 |
| 73b6142d8 | BullNose | 6.0000 | Pocket | hardwood | depth_peak_mm | 2.5000 | 2.5103 |
| 73b6142d8 | BullNose | 6.0000 | Pocket | mdf | power_peak_kw | 0.0368 | 0.0369 |
| 73b6142d8 | BullNose | 6.0000 | Pocket | mdf | force_peak_n | 17.1321 | 17.2009 |
| 73b6142d8 | BullNose | 6.0000 | Pocket | mdf | depth_peak_mm | 2.5000 | 2.5103 |
| 73b6142d8 | BullNose | 6.0000 | Adaptive | softwood | power_peak_kw | 0.0087 | 0.0090 |
| 73b6142d8 | BullNose | 6.0000 | Adaptive | softwood | deflection_peak_mm | 0.0024 | 0.0025 |
| 73b6142d8 | BullNose | 6.0000 | Adaptive | softwood | force_peak_n | 11.3266 | 11.6497 |
| 73b6142d8 | BullNose | 6.0000 | Adaptive | softwood | depth_peak_mm | 1.7953 | 1.8000 |
| 73b6142d8 | BullNose | 6.0000 | Adaptive | softwood | depth_cap_mm | 17.9184 | 17.5845 |
| 73b6142d8 | BullNose | 6.0000 | Adaptive | hardwood | power_peak_kw | 0.0170 | 0.0175 |
| 73b6142d8 | BullNose | 6.0000 | Adaptive | hardwood | deflection_peak_mm | 0.0034 | 0.0035 |
| 73b6142d8 | BullNose | 6.0000 | Adaptive | hardwood | force_peak_n | 16.0577 | 16.4685 |
| 73b6142d8 | BullNose | 6.0000 | Adaptive | hardwood | depth_peak_mm | 1.7436 | 1.8000 |
| 73b6142d8 | BullNose | 6.0000 | Adaptive | mdf | power_peak_kw | 0.0112 | 0.0116 |
| 73b6142d8 | BullNose | 6.0000 | Adaptive | mdf | deflection_peak_mm | 0.0026 | 0.0027 |
| 73b6142d8 | BullNose | 6.0000 | Adaptive | mdf | force_peak_n | 12.2014 | 12.4938 |
| 73b6142d8 | BullNose | 6.0000 | Adaptive | mdf | depth_peak_mm | 1.7953 | 1.8000 |
| 73b6142d8 | BullNose | 6.0000 | Adaptive | mdf | depth_cap_mm | 17.2995 | 16.9992 |
| 73b6142d8 | BallNose | 6.0000 | Scallop | softwood | power_peak_kw | 0.0588 | 0.0723 |
| 73b6142d8 | BallNose | 6.0000 | Scallop | softwood | deflection_peak_mm | 0.0040 | 0.0043 |
| 73b6142d8 | BallNose | 6.0000 | Scallop | softwood | force_peak_n | 21.8752 | 25.1300 |
| 73b6142d8 | BallNose | 6.0000 | Scallop | softwood | depth_peak_mm | 7.1960 | 7.9991 |
| 73b6142d8 | BallNose | 6.0000 | Scallop | hardwood | power_peak_kw | 0.0912 | 0.1080 |
| 73b6142d8 | BallNose | 6.0000 | Scallop | hardwood | deflection_peak_mm | 0.0059 | 0.0064 |
| 73b6142d8 | BallNose | 6.0000 | Scallop | hardwood | force_peak_n | 32.0150 | 37.1663 |
| 73b6142d8 | BallNose | 6.0000 | Scallop | hardwood | depth_peak_mm | 7.1960 | 7.9991 |
| 73b6142d8 | TaperedBallNose | 6.0000 | Scallop | softwood | power_peak_kw | 0.0913 | 0.0863 |
| 73b6142d8 | TaperedBallNose | 6.0000 | Scallop | softwood | deflection_peak_mm | 0.0017 | 0.0018 |
| 73b6142d8 | TaperedBallNose | 6.0000 | Scallop | softwood | force_peak_n | 41.1062 | 47.9241 |
| 73b6142d8 | TaperedBallNose | 6.0000 | Scallop | softwood | depth_peak_mm | 7.0154 | 7.9991 |
| 73b6142d8 | TaperedBallNose | 6.0000 | Scallop | hardwood | power_peak_kw | 0.1530 | 0.1446 |
| 73b6142d8 | TaperedBallNose | 6.0000 | Scallop | hardwood | deflection_peak_mm | 0.0028 | 0.0030 |
| 73b6142d8 | TaperedBallNose | 6.0000 | Scallop | hardwood | force_peak_n | 68.8910 | 80.3172 |
| 73b6142d8 | TaperedBallNose | 6.0000 | Scallop | hardwood | depth_peak_mm | 7.0154 | 7.9991 |
| 73b6142d8 | BallNose | 6.0000 | DropCutter | softwood | power_peak_kw | 0.0063 | 0.0175 |
| 73b6142d8 | BallNose | 6.0000 | DropCutter | softwood | deflection_peak_mm | 0.0011 | 0.0022 |
| 73b6142d8 | BallNose | 6.0000 | DropCutter | softwood | force_peak_n | 5.0110 | 10.8030 |
| 73b6142d8 | BallNose | 6.0000 | DropCutter | softwood | depth_peak_mm | 1.4472 | 3.4762 |
| dc3ae5cfb | EndMill | 6.0000 | Waterline | softwood | diagnostic_ids_after_sim | (list) | adds load.vendor_depth.exceeds |
| dc3ae5cfb | EndMill | 6.0000 | Waterline | softwood | diagnostic_severities_after_sim | (list) | the severities of the added rows: Caution |
| dc3ae5cfb | EndMill | 6.0000 | Waterline | hardwood | diagnostic_ids_after_sim | (list) | adds load.vendor_depth.exceeds |
| dc3ae5cfb | EndMill | 6.0000 | Waterline | hardwood | diagnostic_severities_after_sim | (list) | the severities of the added rows: Caution |
| dc3ae5cfb | EndMill | 6.0000 | DropCutter | softwood | diagnostic_ids_after_sim | (list) | adds load.vendor_depth.within |
| dc3ae5cfb | EndMill | 6.0000 | DropCutter | softwood | diagnostic_severities_after_sim | (list) | the severities of the added rows: Info |
| dc3ae5cfb | EndMill | 6.0000 | DropCutter | hardwood | diagnostic_ids_after_sim | (list) | adds load.vendor_depth.within |
| dc3ae5cfb | EndMill | 6.0000 | DropCutter | hardwood | diagnostic_severities_after_sim | (list) | the severities of the added rows: Info |
| dc3ae5cfb | BallNose | 6.0000 | Scallop | softwood | diagnostic_ids_after_sim | (list) | adds load.vendor_depth.exceeds, load.vendor_depth.exceeds, load.vendor_depth.exceeds |
| dc3ae5cfb | BallNose | 6.0000 | Scallop | softwood | diagnostic_severities_after_sim | (list) | the severities of the added rows: Critical, Critical, Info |
| dc3ae5cfb | BallNose | 6.0000 | Scallop | hardwood | diagnostic_ids_after_sim | (list) | adds load.vendor_depth.exceeds, load.vendor_depth.exceeds, load.vendor_depth.exceeds |
| dc3ae5cfb | BallNose | 6.0000 | Scallop | hardwood | diagnostic_severities_after_sim | (list) | the severities of the added rows: Critical, Critical, Info |
| dc3ae5cfb | TaperedBallNose | 6.0000 | Scallop | softwood | diagnostic_ids_after_sim | (list) | adds load.vendor_depth.exceeds, load.vendor_depth.exceeds, load.vendor_depth.exceeds |
| dc3ae5cfb | TaperedBallNose | 6.0000 | Scallop | softwood | diagnostic_severities_after_sim | (list) | the severities of the added rows: Critical, Critical, Info |
| dc3ae5cfb | TaperedBallNose | 6.0000 | Scallop | hardwood | diagnostic_ids_after_sim | (list) | adds load.vendor_depth.exceeds, load.vendor_depth.exceeds, load.vendor_depth.exceeds |
| dc3ae5cfb | TaperedBallNose | 6.0000 | Scallop | hardwood | diagnostic_severities_after_sim | (list) | the severities of the added rows: Critical, Critical, Info |
| dc3ae5cfb | BallNose | 6.0000 | DropCutter | softwood | diagnostic_ids_after_sim | (list) | adds load.vendor_depth.exceeds |
| dc3ae5cfb | BallNose | 6.0000 | DropCutter | softwood | diagnostic_severities_after_sim | (list) | the severities of the added rows: Info |
