//! Machine kinematics model for cycle-time estimation (F-034).
//!
//! The simulator's pre-F-034 `total_runtime_s` is a naive sum of
//! `segment_length / feed_rate` accumulated across every dexel sample.
//! That treats the machine as if it is always at commanded feed —
//! no spool-up, no spool-down through corners, no rapid acceleration.
//!
//! Real machines obey a trapezoidal (with optional jerk-limit smoothing)
//! velocity profile: accelerate from `v_in` up to commanded feed
//! (capped by `max_feed`), cruise at peak feed for the remaining
//! distance, decelerate to the junction velocity entering the next
//! move. On a corner-heavy 3D rough toolpath the difference between
//! the naive sum and an acceleration-aware integrator can run 30–50 %.
//!
//! This module is intentionally minimal — it computes a single
//! per-toolpath time estimate from the `Toolpath` IR. The integrator
//! is deliberately conservative for v1:
//!
//! * The integrator is a planner with look-ahead (P48, 2026-11-22). A
//!   backward pass and a forward pass lower the junction speeds until
//!   every move can reach its exit speed from its entry speed inside its
//!   own length ([`plan_junction_speeds`]). Then one trapezoid per move
//!   gives the time. The planner looks ahead over the whole program. A
//!   real controller has a block buffer of finite size, so it can run
//!   slower on a path of many short moves. Before P48 the walk had no
//!   such pass and a higher feed gave a longer time on short moves with
//!   sharp corners.
//! * Junction velocity uses GRBL's junction-deviation cornering model
//!   (`v = √(accel · R)`, `R = δ·sin(θ/2)/(1−sin(θ/2))`, δ = `$11`), so
//!   the predicted feeds and cycle time match the real GRBL planner;
//!   capped by the smaller commanded feed and optionally clamped by
//!   `MachineKinematics::max_junction_velocity_mm_min`. Straight-through
//!   runs at the commanded feed; direction reversals full-stop.
//! * Arc moves are treated as straight moves of equal arc length (a
//!   helix: `hypot(r * sweep, dz)`, [`move_length`]) with the commanded
//!   feed; accel and rate ceiling read the chord direction. Until
//!   2026-09-30 the integrator took the chord length, which under-read a
//!   half circle by a factor pi / 2. The cornering at a junction reads
//!   each arc's own tangent at that end ([`move_end_tangents`]; a helix's
//!   tangent carries its Z slope), not the chord: two arcs that meet
//!   tangent-continuous in 3D run through at the commanded feed.
//! * Jerk is ignored unless `jerk_mm_s3` is `Some` — even then it
//!   only smooths the accel ramp by adding a small fixed time
//!   penalty per accel/decel ramp (the asymmetry between trapezoidal
//!   and S-curve profiles is second-order for v1).
//!
//! ## Per-axis maximum rate (P1, 2026-09-07)
//!
//! `MachineKinematics::max_rate_xyz_mm_min` carries GRBL `$110/$111/$112`.
//! The integrator caps every move's cruise ceiling by the direction-aware
//! `min_i(rate_i / |dir_i|)` (see
//! [`MachineKinematics::effective_max_rate_mm_min`]), so a Z-dominant move
//! is throttled by the slow `$112` while a planar move keeps the X/Y rate.
//! Two integrator rulings go with it:
//!
//! * **Rapids obey the rate cap too.** GRBL clamps `G0` by `$110-112`
//!   exactly as it clamps `G1`, so a Z-only rapid runs at `$112`, not at
//!   the machine's XY travel rate. The cap therefore applies to every
//!   move, cutting or rapid, and does not read the rapid flag.
//! * **Junction velocity is capped by the rate too.** GRBL computes a
//!   block's nominal speed (command ∧ `$110-112`) before the junction
//!   limiter runs, so the corner speed entering or leaving a Z-dominant
//!   move can never exceed that move's own rate ceiling. Measured on the
//!   wanaka Back Rough calibration fixture (827 s wall-clock, 2026-05-26)
//!   the two arms both predict 1053 s — see
//!   [`MachineKinematics::shapeoko_xxl_ricky_tuned`] for the recorded
//!   numbers — because a cornering limit at δ = 0.020 sits far below the
//!   16.7 mm/s Z ceiling on every non-straight junction. The
//!   GRBL-faithful arm is the one that ships.
//!
//! All of this is inert while `max_rate_xyz_mm_min` is `None`: the cruise
//! ceiling is then the commanded feed itself, so old project files and
//! every built-in preset integrate byte-identically.
//!
//! Refinements (jerk-limited S-curve integrator, junction velocity
//! derived from path curvature, a finite block buffer for the planner)
//! can land in follow-up findings once F-034's predictions are
//! ground-truthed against real-machine measurements.
//!
//! The feature is **purely additive**. Presence or absence of
//! `MachineKinematics` IS the flag — when `MachineProfile::kinematics`
//! is `None` (the default for every preset), the entire integrator
//! is bypassed and `total_runtime_s` keeps its pre-F-034 dexel-sample
//! sum. See `planning/feed_modulation_roadmap.md` for the workstream
//! that consumes the kinematics model in F-035 (predicted feed in
//! gates) and F-036 (per-segment feed modulation).

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

use crate::feeds::entry_rule::EntryPlungeFeed;
use crate::geo::P3;
use crate::toolpath::{MoveType, Toolpath};

/// Per-machine linear-axis kinematics limits used by the cycle-time
/// integrator.
///
/// Field units match the rest of the crate: `mm/s²`, `mm/s³`,
/// `mm/min` for `max_junction_velocity`. The integrator converts
/// commanded feed rates from `mm/min` to `mm/s` internally so all
/// time arithmetic is in seconds.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct MachineKinematics {
    /// Linear-axis acceleration limit (mm/s²) — the **isotropic scalar**.
    ///
    /// Sets the slope of the trapezoidal accel ramp. Shapeoko XXL
    /// ships with a stock value of 250 mm/s²; community-tuned builds
    /// land around 500–800 mm/s². Industrial routers run 2000+
    /// mm/s². When `acceleration_xyz_mm_s2` is `Some`, this scalar is
    /// only used as a direction-less fallback (e.g. the synthetic
    /// [`predicted_achieved_feed`] helper).
    pub acceleration_mm_s2: f64,
    /// Optional per-axis acceleration limits `[X, Y, Z]` (mm/s²), e.g.
    /// from GRBL `$120/$121/$122`. When `Some`, the integrator computes
    /// a **direction-aware** path acceleration `min_i(a_i / |dir_i|)`
    /// per move (see [`MachineKinematics::effective_accel`]), so a
    /// Z-dominant plunge is correctly throttled by the slow `$122`
    /// while a planar XY move runs at the X/Y limit. When `None` the
    /// scalar `acceleration_mm_s2` is used isotropically — the
    /// pre-per-axis behaviour, so old project files and every built-in
    /// preset deserialize byte-identically.
    #[serde(default)]
    pub acceleration_xyz_mm_s2: Option<[f64; 3]>,
    /// Optional per-axis maximum rate limits `[X, Y, Z]` (mm/min), e.g.
    /// from GRBL `$110/$111/$112`. When `Some`, the integrator computes
    /// a **direction-aware** cruise ceiling `min_i(rate_i / |dir_i|)`
    /// per move (see
    /// [`MachineKinematics::effective_max_rate_mm_min`]), so a Z-dominant
    /// descent is correctly throttled by the slow `$112` while a planar
    /// XY move keeps the X/Y rate. The cap applies to rapids as well as
    /// fed moves, because the controller clamps `G0` the same way. When
    /// `None` the cruise ceiling is the commanded feed alone — the
    /// pre-per-axis-rate behaviour, so old project files and every
    /// built-in preset deserialize byte-identically.
    #[serde(default)]
    pub max_rate_xyz_mm_min: Option<[f64; 3]>,
    /// GRBL junction-deviation (`$11`) in mm — sets how far the virtual
    /// cornering arc may bow from the exact corner. GRBL's stock
    /// default is 0.010 mm and few users change it. Old project files
    /// without this field deserialize to that default.
    #[serde(default = "default_junction_deviation_mm")]
    pub junction_deviation_mm: f64,
    /// Linear-axis jerk limit (mm/s³). When `None` the integrator
    /// treats jerk as infinite (pure trapezoidal accel ramps). When
    /// `Some`, a small fixed time penalty is added per accel/decel
    /// segment to approximate the rounding the jerk limit introduces.
    pub jerk_mm_s3: Option<f64>,
    /// Optional hard cap (mm/min) on junction velocity through any corner.
    /// When `None`, the integrator uses GRBL's junction-deviation model alone
    /// (`v = √(accel · R)`, capped by the smaller commanded feed). When `Some`,
    /// that result is additionally clamped by this constant.
    pub max_junction_velocity_mm_min: Option<f64>,
}

/// GRBL `$11` stock default (mm). Used as the serde default for
/// `MachineKinematics::junction_deviation_mm` on legacy project files.
pub fn default_junction_deviation_mm() -> f64 {
    0.010
}

impl Default for MachineKinematics {
    /// Conservative isotropic wood-router default (200 mm/s², no
    /// per-axis limits, no per-axis rates, stock junction deviation, no
    /// jerk/clamp).
    /// Lets new struct literals spread `..Default::default()` so a
    /// future field add stays one-line at each call site.
    fn default() -> Self {
        Self {
            acceleration_mm_s2: 200.0,
            acceleration_xyz_mm_s2: None,
            max_rate_xyz_mm_min: None,
            junction_deviation_mm: default_junction_deviation_mm(),
            jerk_mm_s3: None,
            max_junction_velocity_mm_min: None,
        }
    }
}

impl MachineKinematics {
    /// F210 (W6b): check every field against
    /// [`crate::machine::domain::MachineDimension::domain`].
    ///
    /// # Errors
    ///
    /// The [`crate::machine::domain::MachineDomainError`] of the first
    /// field outside its domain.
    pub fn validate(&self) -> Result<(), crate::machine::domain::MachineDomainError> {
        use crate::machine::domain::MachineDimension as D;
        D::Acceleration.check(self.acceleration_mm_s2, None)?;
        for (dimension, axes) in [
            (D::AxisAcceleration, self.acceleration_xyz_mm_s2),
            (D::AxisMaxRate, self.max_rate_xyz_mm_min),
        ] {
            for (axis, value) in axes.iter().flatten().enumerate() {
                dimension.check(*value, Some(axis))?;
            }
        }
        D::JunctionDeviation.check(self.junction_deviation_mm, None)?;
        if let Some(jerk) = self.jerk_mm_s3 {
            D::Jerk.check(jerk, None)?;
        }
        if let Some(cap) = self.max_junction_velocity_mm_min {
            D::MaxJunctionVelocity.check(cap, None)?;
        }
        Ok(())
    }
}

/// Result of parsing a GRBL / grblHAL `$$` settings dump
/// ([`MachineKinematics::from_grbl_settings`]).
///
/// Every field is a fact the dump STATED, or `None` when the dump did not
/// carry it. [`Self::apply_to`] writes the stated facts onto a machine
/// profile and keeps every other field (B6).
///
/// Stays `pub`: `MachineKinematics::from_grbl_settings` returns it, so a
/// crate-private form raises `private_interfaces` (S29, 2026-09-16).
#[derive(Debug, Clone, PartialEq)]
pub struct GrblImport {
    /// Junction deviation (`$11`, mm).
    pub junction_deviation_mm: Option<f64>,
    /// Per-axis acceleration `[X, Y, Z]` (mm/s²) from `$120/$121/$122`.
    /// `Some` only when the dump carries all three.
    pub acceleration_xyz_mm_s2: Option<[f64; 3]>,
    /// The isotropic acceleration (mm/s²): the mean of the three axes, or,
    /// when the dump carries only part of the triple, the first one it
    /// carries (best effort).
    pub acceleration_mm_s2: Option<f64>,
    /// Travel/max-rate cap (mm/min) for the XY plane — the larger of
    /// `$110`/`$111` — suitable for `MachineProfile::max_feed_mm_min`.
    pub max_feed_mm_min: Option<f64>,
    /// Z max-rate (`$112`, mm/min), surfaced separately (the XY cap
    /// above intentionally ignores the slow Z axis so planar cutting
    /// isn't throttled to the plunge rate).
    pub max_z_feed_mm_min: Option<f64>,
    /// Per-axis maximum rates `[X, Y, Z]` (mm/min) from `$110/$111/$112`.
    /// `Some` only when the dump carries all three, like
    /// [`Self::acceleration_xyz_mm_s2`].
    pub max_rate_xyz_mm_min: Option<[f64; 3]>,
    /// Arc tolerance (`$12`, mm) — feeds the post / arc-fit advice.
    pub arc_tolerance_mm: Option<f64>,
    /// Max spindle RPM (`$30`), if the dump carries it.
    pub max_spindle_rpm: Option<f64>,
    /// Count of `$N` settings seen but not consumed — lets the UI note
    /// "imported N of M settings" without pretending it used them all.
    /// F202: a `$32` or `$341` value outside its enum counts here too.
    pub ignored_count: usize,
    /// F202: each `$32` / `$341` value the import did not know. The field
    /// stays `None` and the setting counts in [`Self::ignored_count`]; the
    /// import never reads an unknown mode as a known one.
    pub unknown_values: Vec<crate::machine::UnknownSettingValue>,
    /// G10: the controller facts the export reads: the firmware (from the
    /// welcome line or `$I`), `$30 $31 $32 $340 $341 $342 $394`, and the
    /// mist output (from `$I`). [`Self::apply_to`] merges them into
    /// `MachineProfile::controller`.
    pub controller: crate::machine::ControllerSettings,
}

impl GrblImport {
    /// True when the dump carried any controller fact (G10).
    pub fn has_controller_facts(&self) -> bool {
        self.controller != crate::machine::ControllerSettings::default()
    }

    /// True when the text was a `$$` / `$I` dump at all: it carried a
    /// setting the import uses. The GUI panel and MCP
    /// `import_machine_settings` ask this one question.
    pub fn is_recognized(&self) -> bool {
        self.junction_deviation_mm.is_some()
            || self.acceleration_mm_s2.is_some()
            || self.max_feed_mm_min.is_some()
            || self.arc_tolerance_mm.is_some()
            || self.max_spindle_rpm.is_some()
            || self.has_controller_facts()
    }

    /// Write the facts the dump stated onto `machine` (B6).
    ///
    /// Only a stated field changes. A dump that states a kinematics
    /// setting writes into the machine's own block (the default block when
    /// it has none), so it does not reset the jerk limit or the
    /// junction-velocity clamp, which no `$$` setting carries. A dump that
    /// states none leaves the block as it is. The controller facts merge through
    /// [`crate::machine::ControllerSettings::merge_stated`].
    ///
    /// The GUI machine panel and the `ImportMachineSettings` command row
    /// both call it, so the draft and the session cannot differ.
    pub fn apply_to(&self, machine: &mut crate::machine::MachineProfile) {
        let states_kinematics = self.junction_deviation_mm.is_some()
            || self.acceleration_mm_s2.is_some()
            || self.max_rate_xyz_mm_min.is_some();
        if states_kinematics {
            let mut kinematics = machine.kinematics.unwrap_or_default();
            if let Some(jd) = self.junction_deviation_mm {
                kinematics.junction_deviation_mm = jd;
            }
            if let Some(xyz) = self.acceleration_xyz_mm_s2 {
                kinematics.acceleration_xyz_mm_s2 = Some(xyz);
            }
            if let Some(a) = self.acceleration_mm_s2 {
                kinematics.acceleration_mm_s2 = a;
            }
            if let Some(rates) = self.max_rate_xyz_mm_min {
                kinematics.max_rate_xyz_mm_min = Some(rates);
            }
            machine.kinematics = Some(kinematics);
        }
        if let Some(max_feed) = self.max_feed_mm_min {
            machine.max_feed_mm_min = max_feed;
        }
        if self.has_controller_facts() {
            machine
                .controller
                .get_or_insert_with(Default::default)
                .merge_stated(&self.controller);
        }
    }
}

impl MachineKinematics {
    /// Stock Shapeoko XXL kinematics (250 mm/s², no jerk limit, no
    /// junction-velocity clamp). This is the conservative ground
    /// truth most rs_cam users start from; calibration measurements
    /// for F-034 are anchored on a stock-tuned XXL.
    pub fn shapeoko_xxl_stock() -> Self {
        Self {
            acceleration_mm_s2: 250.0,
            ..Self::default()
        }
    }

    /// Conservative "any wood router" defaults — slightly under stock
    /// Shapeoko XXL to be safe for the lowest-rigidity hobby machines
    /// in the wild.
    pub fn generic_wood_router() -> Self {
        Self {
            acceleration_mm_s2: 200.0,
            ..Self::default()
        }
    }

    /// Shapeoko XXL with user-tuned (above-stock) accel + travel rates.
    /// Captured from `$$` on 2026-05-26: `$120 = $121 = 500 mm/s²`
    /// (X/Y), `$122 = 270 mm/s²` (Z), `$110 = $111 = 10000 mm/min`
    /// (X/Y), `$112 = 1000 mm/min` (Z).
    ///
    /// The scalar `acceleration_mm_s2` uses a **blended 350 mm/s²** —
    /// not the pure X/Y or Z value. Empirically calibrated against
    /// wanaka Back Rough wall-clock 827 s (2026-05-26): pure X/Y (500)
    /// over-predicts speed by 22 %; pure Z (270) under-predicts by
    /// ~5 %. 350 lands within ±10 % on the mixed-axis adaptive3d
    /// toolpath. Tuning a per-axis kinematics struct is a F-034
    /// follow-up; until then this scalar absorbs the geometry mix.
    /// The `max_feed_mm_min` cap should be set on the `MachineProfile`
    /// itself to match the user's `$110/$111 = 10000 mm/min`. F4
    /// (2026-06-10): that field is the TRAVEL rate consumed here by
    /// the cycle-time integrator; cutting feeds are bounded separately
    /// by `MachineProfile::cutting_feed_ceiling_mm_min`, so setting
    /// travel to 10000 no longer lets the optimizer propose cutting
    /// hardwood at 10000.
    /// Phase E (2026-06-21): superseded the calibration blend with the
    /// machine's **actual** `$$` — per-axis accel `$120/$121/$122 =
    /// 500/500/270` and junction deviation `$11 = 0.020` (Shapeoko XXL
    /// community/standard values, confirmed against the user's dump).
    /// The direction-aware integrator now reads the real per-axis limits
    /// (XY at 500, Z at 270) instead of the hand-tuned scalar 350, so the
    /// scalar below is only the direction-less fallback (their mean). The
    /// doubled δ (0.020 vs the old 0.010 const) widens the cornering arc
    /// and pulls the Phase-4 over-prediction back down toward the real
    /// wall-clock.
    /// P1 (2026-09-07): the per-axis **rates** from the same capture join
    /// the accels — `$110/$111 = 10000`, `$112 = 1000` mm/min. Before
    /// this the model ran every Z-dominant move at the X/Y travel rate,
    /// which the controller never permits. Measured on the wanaka Back
    /// Rough calibration (827 s wall-clock, measured 2026-09-07): the
    /// prediction moves **1030 s → 1053 s** with the rate cap applied to
    /// fed moves, rapids and junction velocities alike (ratio 1.246 →
    /// 1.273). The junction-uncapped arm reads **1053 s** as well — the
    /// two agree to the nearest second, because at δ = 0.020 every
    /// non-straight corner is limited far below the 16.7 mm/s Z ceiling,
    /// so the fixture does not discriminate them. The GRBL-faithful
    /// capped arm therefore ships. The +23 s is the model learning a
    /// real controller limit that was already inside the 827 s
    /// measurement; the residual over-prediction is the known
    /// stale-anchor / cornering-model conservatism, not this cap.
    pub fn shapeoko_xxl_ricky_tuned() -> Self {
        Self {
            acceleration_mm_s2: (500.0 + 500.0 + 270.0) / 3.0,
            acceleration_xyz_mm_s2: Some([500.0, 500.0, 270.0]),
            max_rate_xyz_mm_min: Some([10_000.0, 10_000.0, 1_000.0]),
            junction_deviation_mm: 0.020,
            ..Self::default()
        }
    }

    /// Direction-aware path acceleration (mm/s²) for a **unit** move
    /// direction `dir`.
    ///
    /// With per-axis limits set (`acceleration_xyz_mm_s2 = Some`),
    /// returns the GRBL per-axis cap `min_i(a_i / |dir_i|)`: the path
    /// may accelerate *faster* than any single axis on a diagonal
    /// (both axes share the load) and is throttled on a Z-heavy move by
    /// the slow Z axis. Without per-axis limits, returns the isotropic
    /// scalar `acceleration_mm_s2`. Always ≥ 1e-3 so downstream
    /// division is safe.
    pub fn effective_accel(&self, dir: &[f64; 3]) -> f64 {
        let scalar = self.acceleration_mm_s2.max(1e-3);
        match self.acceleration_xyz_mm_s2 {
            Some(axes) => {
                let mut lim = f64::INFINITY;
                for (a, d) in axes.iter().zip(dir.iter()) {
                    let d_abs = d.abs();
                    if d_abs > 1e-9 {
                        lim = lim.min(a.max(1e-3) / d_abs);
                    }
                }
                if lim.is_finite() {
                    lim.max(1e-3)
                } else {
                    scalar
                }
            }
            None => scalar,
        }
    }

    /// Direction-aware path velocity ceiling (mm/min) for a **unit** move
    /// direction `dir` — the exact analogue of [`Self::effective_accel`].
    ///
    /// With per-axis rates set (`max_rate_xyz_mm_min = Some`), returns the
    /// GRBL per-axis cap `min_i(rate_i / |dir_i|)`: the path may travel
    /// *faster* than any single axis on a diagonal (each axis carries only
    /// its own component) and is throttled on a Z-heavy move by the slow
    /// `$112`. Returns `None` when the field is `None`, and also for a
    /// degenerate direction whose every component is below the 1e-9
    /// epsilon (unreachable from the integrator, which builds unit
    /// vectors and skips zero-length moves).
    pub fn effective_max_rate_mm_min(&self, dir: &[f64; 3]) -> Option<f64> {
        self.governing_max_rate(dir).map(|(rate, _)| rate)
    }

    /// P20c: the feed (mm/min) the machine can run on a move of **unit**
    /// direction `dir` when the toolpath commands `commanded_mm_min`:
    /// `min(commanded, effective_max_rate_mm_min(dir))`.
    ///
    /// It only lowers. With no per-axis rates, or a degenerate direction,
    /// it returns `commanded_mm_min` unchanged. It reads the one projection
    /// ([`Self::effective_max_rate_mm_min`]); the integrator's cruise
    /// ceiling reads the same one.
    #[must_use]
    pub fn rate_bound_feed_mm_min(&self, commanded_mm_min: f64, dir: &[f64; 3]) -> f64 {
        match self.effective_max_rate_mm_min(dir) {
            Some(rate) if rate < commanded_mm_min => rate,
            Some(_) | None => commanded_mm_min,
        }
    }

    /// [`Self::effective_max_rate_mm_min`] plus the index of the axis that
    /// produced it — the smallest `rate_i / |dir_i|`, first axis on a tie.
    /// Feeds `KinematicBinding::RateBound { axis }`.
    fn governing_max_rate(&self, dir: &[f64; 3]) -> Option<(f64, usize)> {
        let rates = self.max_rate_xyz_mm_min?;
        let mut best: Option<(f64, usize)> = None;
        for (axis, (r, d)) in rates.iter().zip(dir.iter()).enumerate() {
            let d_abs = d.abs();
            if d_abs > 1e-9 {
                let lim = r.max(1e-3) / d_abs;
                if best.is_none_or(|(cur, _)| lim < cur) {
                    best = Some((lim, axis));
                }
            }
        }
        best
    }

    /// Parse a GRBL / grblHAL `$$` settings dump into kinematics + rate
    /// caps. Accepts the universal `$N=value` line format, tolerating
    /// trailing `(description)` comments (grblHAL verbose form), CRLF,
    /// blank lines, and any unknown `$N`. Lines that don't match
    /// `$<int>=<number>` are skipped, so pasting a whole console session
    /// (with `ok`, banners, etc.) is fine.
    ///
    /// Mapping:
    /// * `$11`  → `junction_deviation_mm`
    /// * `$120/$121/$122` → per-axis `acceleration_xyz_mm_s2` (all three
    ///   required for the array; scalar fallback = their mean. A partial
    ///   set just updates the scalar.)
    /// * `$110/$111` → `max_feed_mm_min` (XY travel; the larger)
    /// * `$112` → `max_z_feed_mm_min`
    /// * `$110/$111/$112` → per-axis `max_rate_xyz_mm_min` (all three
    ///   required for the array, like the accel triple above)
    /// * `$12`  → `arc_tolerance_mm`
    /// * `$30`  → `max_spindle_rpm`
    ///
    /// Non-GRBL formats (Marlin `M201`, LinuxCNC INI) won't match and
    /// yield an all-default import — the caller should treat an import
    /// that changed nothing as "unrecognised, fall back to manual".
    pub fn from_grbl_settings(dump: &str) -> GrblImport {
        let mut map: BTreeMap<u32, f64> = BTreeMap::new();
        for line in dump.lines() {
            let line = line.trim();
            let Some(rest) = line.strip_prefix('$') else {
                continue;
            };
            let Some((num, val)) = rest.split_once('=') else {
                continue;
            };
            let Ok(n) = num.trim().parse::<u32>() else {
                continue;
            };
            // Value may carry a trailing comment: "0.010 (Junction deviation)"
            // or be directly followed by '(' with no space.
            let val_tok = val.trim();
            let val_tok = val_tok.split_whitespace().next().unwrap_or("");
            let val_tok = val_tok.split('(').next().unwrap_or(val_tok);
            if let Ok(v) = val_tok.parse::<f64>() {
                map.insert(n, v);
            }
        }

        const KNOWN: [u32; 15] = [
            11, 12, 30, 31, 32, 110, 111, 112, 120, 121, 122, 340, 341, 342, 394,
        ];
        let mut ignored_count = map.keys().filter(|k| !KNOWN.contains(k)).count();

        let (ax, ay, az) = (
            map.get(&120).copied(),
            map.get(&121).copied(),
            map.get(&122).copied(),
        );
        let acceleration_xyz_mm_s2 = match (ax, ay, az) {
            (Some(ax), Some(ay), Some(az)) => Some([ax, ay, az]),
            _ => None,
        };
        // A partial axis set gives a best-effort scalar and no array.
        let acceleration_mm_s2 = match acceleration_xyz_mm_s2 {
            Some([ax, ay, az]) => Some((ax + ay + az) / 3.0),
            None => ax.or(ay).or(az),
        };

        let (rx, ry, rz) = (
            map.get(&110).copied(),
            map.get(&111).copied(),
            map.get(&112).copied(),
        );
        let max_feed_mm_min = match (rx, ry) {
            (Some(x), Some(y)) => Some(x.max(y)),
            (Some(x), None) => Some(x),
            (None, Some(y)) => Some(y),
            (None, None) => None,
        };
        // All three required, mirroring the `$120/$121/$122` accel triple:
        // a partial set cannot describe a direction-aware ceiling.
        let max_rate_xyz_mm_min = match (rx, ry, rz) {
            (Some(x), Some(y), Some(z)) => Some([x, y, z]),
            _ => None,
        };

        let as_int = |n: u32| {
            map.get(&n)
                .copied()
                .filter(|v| v.is_finite() && *v >= 0.0 && v.fract() == 0.0)
                .map(|v| v as u32)
        };
        // F202: a mode the enum does not name stays `None`, counts as
        // ignored and is listed. It is never read as a known mode.
        let mut unknown_values = Vec::new();
        let mode = typed_mode(as_int(32), &mut unknown_values);
        let tool_change_mode = typed_mode(as_int(341), &mut unknown_values);
        ignored_count += unknown_values.len();
        let controller = crate::machine::ControllerSettings {
            firmware: detect_firmware(dump),
            rpm_max: map.get(&30).copied(),
            rpm_min: map.get(&31).copied(),
            mode,
            spindle_at_speed_tolerance_pct: map.get(&340).copied(),
            tool_change_mode,
            tool_change_probing_distance_mm: map.get(&342).copied(),
            spindle_on_delay_s: map.get(&394).copied(),
            mist_output: detect_mist_output(dump),
            spindle_drive: detect_spindle_drive(dump),
        };

        GrblImport {
            junction_deviation_mm: map.get(&11).copied(),
            acceleration_xyz_mm_s2,
            acceleration_mm_s2,
            max_feed_mm_min,
            max_z_feed_mm_min: rz,
            max_rate_xyz_mm_min,
            arc_tolerance_mm: map.get(&12).copied(),
            max_spindle_rpm: map.get(&30).copied(),
            ignored_count,
            unknown_values,
            controller,
        }
    }
}

/// F202: turn a `$N` integer into its enum. A value the enum does not name
/// is pushed onto `unknown` and gives `None`.
fn typed_mode<T>(
    value: Option<u32>,
    unknown: &mut Vec<crate::machine::UnknownSettingValue>,
) -> Option<T>
where
    T: TryFrom<u32, Error = crate::machine::UnknownSettingValue>,
{
    value.and_then(|v| match T::try_from(v) {
        Ok(mode) => Some(mode),
        Err(refused) => {
            unknown.push(refused);
            None
        }
    })
}

/// G10: the firmware a pasted console text names.
///
/// grblHAL prints `GrblHAL <version> ['$' or '$HELP' for help]` on reset
/// (report.c:312) and `[FIRMWARE:grblHAL]` in `$I` (report.c:1111). A build
/// with `COMPATIBILITY_LEVEL` above 0 prints the Grbl welcome line instead
/// (report.c:314) and `$I` prints the FIRMWARE line only in the extended
/// form (report.c:917-919, 1012). So "Grbl 1.1" in the text does not prove
/// Grbl 1.1, and the answer is then `Unknown`: the import never moves a
/// project to the Grbl 1.1 dialect on a guess.
fn detect_firmware(dump: &str) -> crate::machine::ControllerFirmware {
    let hal = dump.lines().map(str::trim).any(|line| {
        line.starts_with("GrblHAL ") || line.eq_ignore_ascii_case("[FIRMWARE:grblHAL]")
    });
    if hal {
        crate::machine::ControllerFirmware::GrblHal
    } else {
        crate::machine::ControllerFirmware::Unknown
    }
}

/// G10/G5: how the board drives the spindle, from the `$I` text. A
/// `[PLUGIN:<name> v<n>]` line whose name says VFD or spindle is a spindle
/// plugin. `$I` output with no such line is the PWM spindle. `None` when
/// the text holds no `$I` output (no `[OPT:` line).
fn detect_spindle_drive(dump: &str) -> Option<crate::machine::SpindleDrive> {
    use crate::machine::SpindleDrive;
    let mut has_build_info = false;
    for line in dump.lines().map(str::trim) {
        if line.starts_with("[OPT:") {
            has_build_info = true;
        }
        if let Some(rest) = line.strip_prefix("[PLUGIN:") {
            let body = rest.trim_end_matches(']');
            let name = body.rsplit_once(" v").map_or(body, |(n, _)| n).trim();
            let upper = name.to_ascii_uppercase();
            if upper.contains("VFD") || upper.contains("SPINDLE") {
                return Some(SpindleDrive::Plugin(name.to_owned()));
            }
        }
    }
    has_build_info.then_some(SpindleDrive::Pwm)
}

/// G10: the mist output, from the `$I` option letters. grblHAL adds `M`
/// to the `[OPT:` letters when the board has a mist output
/// (report.c:934-935). `None` when the text holds no `[OPT:` line.
fn detect_mist_output(dump: &str) -> Option<bool> {
    dump.lines().map(str::trim).find_map(|line| {
        let rest = line.strip_prefix("[OPT:")?;
        let letters = rest.split([',', ']']).next().unwrap_or("");
        Some(letters.contains('M'))
    })
}

/// What limited a single move's peak velocity (P1, 2026-09-07).
///
/// Named by [`move_kinematics`], which is the one site that solves a
/// move's trapezoid. Phase 2's confidence instrument and the runtime
/// integrator both read it, so a verdict and a runtime prediction can
/// never disagree about which limit bound a move.
///
/// The variants are decided in this order:
///
/// 1. The move reached its cruise ceiling and the ceiling is the
///    commanded feed → [`Self::FeedBound`]. The machine did what it was
///    asked; the only way to go faster is to command more.
/// 2. The move reached its cruise ceiling but a per-axis rate had
///    lowered that ceiling below the command →
///    [`Self::RateBound`], naming the axis with the smallest
///    `rate_i / |dir_i|`. The command was not realisable.
/// 3. The move never reached the ceiling and never rose above its faster
///    junction velocity → [`Self::JunctionBound`]. Cornering, not the
///    ramp, set the speed.
/// 4. The move never reached the ceiling but did rise above both
///    junctions → [`Self::AccelBound`]. It ran out of length.
///
/// Note that 3 and 4 outrank 2: when a rate cap lowered the ceiling AND
/// the move was too short to reach even that, the rate never bound, so
/// the move is not reported as `RateBound`.
///
/// Named `KinematicBinding`, not `BindingConstraint` — `feed_modulation`
/// owns that name for the modulator's own cap list.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum KinematicBinding {
    /// The peak equals the commanded feed — the machine reached the
    /// command.
    FeedBound,
    /// The trapezoid could not reach the cruise ceiling within the
    /// move's length, having risen above both junction velocities.
    AccelBound,
    /// A per-axis maximum rate (`$110/$111/$112`) capped the cruise
    /// ceiling below the commanded feed. `axis` is 0 = X, 1 = Y, 2 = Z.
    RateBound { axis: usize },
    /// The entry / exit junction velocities set the peak: the move never
    /// rose above the faster of the two.
    JunctionBound,
}

/// One move's solved kinematics (P1, 2026-09-07) — what
/// [`move_kinematics`] returns.
///
/// Stays `pub`: `move_kinematics` returns it, so a crate-private form raises
/// `private_interfaces` (S29, 2026-09-16).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct MoveKinematics {
    /// Peak velocity the move actually reaches (mm/min).
    pub peak_mm_min: f64,
    /// What limited that peak.
    pub binding: KinematicBinding,
}

/// Internal result of the one physics site. Carries the integrated time
/// as well as the peak so the runtime integrator and the Phase 2
/// instrument read the *same* trapezoid rather than two copies of it.
struct MoveSolution {
    /// Peak velocity actually reached, mm/s.
    peak_mm_s: f64,
    /// Integrated time for the move, seconds (no jerk penalty).
    time_s: f64,
    binding: KinematicBinding,
}

/// The one cruise-ceiling site: the commanded velocity, throttled by the
/// direction-aware per-axis rate when the machine carries one.
///
/// `v_command_mm_s` must already be the commanded feed capped by the
/// machine's scalar `max_feed`. Returns the ceiling and, when a per-axis
/// rate is what lowered it, the governing axis.
///
/// With no per-axis rates the ceiling is `v_command_mm_s` **unchanged**
/// — not `min`-ed against an infinity — so the integrator stays
/// bit-identical to its pre-P1 self on every machine that has none.
fn cruise_ceiling(
    v_command_mm_s: f64,
    dir: &[f64; 3],
    kinematics: &MachineKinematics,
) -> (f64, Option<usize>) {
    match kinematics.governing_max_rate(dir) {
        Some((rate_mm_min, axis)) => {
            let rate_mm_s = rate_mm_min / 60.0;
            if rate_mm_s < v_command_mm_s {
                (rate_mm_s, Some(axis))
            } else {
                (v_command_mm_s, None)
            }
        }
        None => (v_command_mm_s, None),
    }
}

/// The one physics site (P1 reviewer ruling): solve one move's
/// trapezoid. Everything is in mm/s; `v_command_mm_s` is the commanded
/// feed already capped by the machine's scalar `max_feed`.
fn solve_move(
    length: f64,
    dir: &[f64; 3],
    v_in_mm_s: f64,
    v_out_mm_s: f64,
    v_command_mm_s: f64,
    kinematics: &MachineKinematics,
) -> MoveSolution {
    let accel = kinematics.effective_accel(dir);
    let (ceiling_mm_s, rate_axis) = cruise_ceiling(v_command_mm_s, dir, kinematics);
    let peak_mm_s = trapezoidal_peak_velocity(length, v_in_mm_s, v_out_mm_s, ceiling_mm_s, accel);
    let time_s = trapezoidal_time(length, v_in_mm_s, v_out_mm_s, ceiling_mm_s, accel);
    // `trapezoidal_peak_velocity` returns the ceiling exactly when the
    // move reaches it, so this comparison needs no epsilon.
    let binding = if peak_mm_s < ceiling_mm_s {
        if peak_mm_s <= v_in_mm_s.max(v_out_mm_s) {
            KinematicBinding::JunctionBound
        } else {
            KinematicBinding::AccelBound
        }
    } else if let Some(axis) = rate_axis {
        KinematicBinding::RateBound { axis }
    } else {
        KinematicBinding::FeedBound
    };
    MoveSolution {
        peak_mm_s,
        time_s,
        binding,
    }
}

/// P1 — solve one move's kinematics: the peak velocity the machine
/// reaches, and what limited it.
///
/// This is the single trapezoid the runtime integrator
/// ([`compute_cycle_time_breakdown`]), the predicted-feed map
/// ([`predicted_feeds_for_toolpath`]) and the Phase 2 confidence
/// instrument all share, so a "the machine cannot realise this command"
/// verdict and the cycle time it implies always agree.
///
/// * `dir` is the **unit** move direction.
/// * The cruise ceiling is `min(v_cmd, max_feed, effective_max_rate(dir))`.
/// * The trapezoid uses `effective_accel(dir)`.
/// * `binding` follows the order documented on [`KinematicBinding`].
///
/// Velocities in and out are mm/min, matching the IR's `feed_rate`.
pub fn move_kinematics(
    length_mm: f64,
    dir: &[f64; 3],
    v_in_mm_min: f64,
    v_out_mm_min: f64,
    v_cmd_mm_min: f64,
    kinematics: &MachineKinematics,
    max_feed_mm_min: f64,
) -> MoveKinematics {
    let max_feed_mm_s = (max_feed_mm_min / 60.0).max(1e-6);
    let v_command_mm_s = (v_cmd_mm_min / 60.0).max(1e-6).min(max_feed_mm_s);
    let v_in_mm_s = (v_in_mm_min / 60.0).max(0.0);
    let v_out_mm_s = (v_out_mm_min / 60.0).max(0.0);
    let solution = solve_move(
        length_mm,
        dir,
        v_in_mm_s,
        v_out_mm_s,
        v_command_mm_s,
        kinematics,
    );
    MoveKinematics {
        peak_mm_min: solution.peak_mm_s * 60.0,
        binding: solution.binding,
    }
}

/// P1 quantitative linker — the machine envelope a generator needs to
/// cost link candidates with the F-034 integrator at emit time.
/// Owned (`MachineKinematics` is a small copyable config) so the
/// `ExecutionContext` doesn't grow another lifetime.
#[derive(Debug, Clone, PartialEq)]
pub struct LinkKinematics {
    pub kinematics: MachineKinematics,
    pub max_feed_mm_min: f64,
    pub rapid_feed_mm_min: f64,
}

/// Compute the wall-clock cycle time (seconds) the configured machine
/// would take to execute `toolpath`, given commanded feeds in the IR,
/// the machine's `max_feed_mm_min` cap, and the rapid-move feed used
/// for `MoveType::Rapid`.
///
/// The integrator plans the junction velocity of every move pair over
/// the whole move list (the corner limit, then the reachability pass of
/// [`plan_junction_speeds`]). For each move the time is the standard
/// trapezoidal-profile integral:
///
/// 1. accelerate from `v_in` toward the move's cruise ceiling at
///    [`MachineKinematics::effective_accel`] for that direction,
/// 2. cruise at the peak velocity actually reached,
/// 3. decelerate to `v_out` at the same accel limit.
///
/// The cruise ceiling is the commanded feed capped by `max_feed_mm_min`
/// and, when the machine carries per-axis rates, by
/// [`MachineKinematics::effective_max_rate_mm_min`]. [`move_kinematics`]
/// is the one site that solves it.
///
/// If the move is too short to reach that ceiling even using all of its
/// length on the accel + decel ramps, the integrator solves for the
/// triangular profile's peak velocity.
///
/// Returns 0.0 for an empty toolpath (no moves to traverse). Delegates
/// to [`compute_cycle_time_breakdown`] and returns its `total_s`.
pub fn compute_cycle_time(
    toolpath: &Toolpath,
    kinematics: &MachineKinematics,
    max_feed_mm_min: f64,
    rapid_feed_mm_min: f64,
) -> f64 {
    compute_cycle_time_breakdown(toolpath, kinematics, max_feed_mm_min, rapid_feed_mm_min).total_s
}

/// P1 quantitative linker — integrated time of a retract-rapid-replunge
/// link from `from` to the next chain's first point `to`.
///
/// Candidate move sequence: rapid up to `safe_z` above `from`, rapid over
/// to above `to`, then either (a) when `descend_rapid_to` is `Some(z)`
/// with `to.z < z < safe_z`: rapid down to `z` and plunge the rest at
/// `plunge_rate`, or (b) plunge from `safe_z` at `plunge_rate`.
/// Integrated rest-to-rest, which is conservative for both this and
/// [`surface_link_time`] equally — the comparison stays fair.
#[expect(
    clippy::too_many_arguments,
    reason = "link geometry + machine envelope are irreducible inputs"
)]
pub fn retract_link_time(
    from: P3,
    to: P3,
    safe_z: f64,
    descend_rapid_to: Option<f64>,
    plunge_rate_mm_min: f64,
    kinematics: &MachineKinematics,
    max_feed_mm_min: f64,
    rapid_feed_mm_min: f64,
) -> f64 {
    let mut tp = Toolpath::new();
    tp.rapid_to(from); // seed — move 0 contributes no segment
    tp.rapid_to(P3::new(from.x, from.y, safe_z));
    tp.rapid_to(P3::new(to.x, to.y, safe_z));
    match descend_rapid_to {
        Some(z) if to.z < z && z < safe_z => {
            tp.rapid_to(P3::new(to.x, to.y, z));
            tp.feed_to(to, plunge_rate_mm_min);
        }
        _ => {
            tp.feed_to(to, plunge_rate_mm_min);
        }
    }
    compute_cycle_time(&tp, kinematics, max_feed_mm_min, rapid_feed_mm_min)
}

/// How a retract link goes back down to the point where the cut resumes.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum RetractDescent {
    /// A plunge at the given feed (mm/min) from `safe_z`: the run start of
    /// an op that enters each run with a fed descent (Waterline).
    Plunge { rate_mm_min: f64 },
    /// A rapid all the way down: the resume point is in air (the air-cut
    /// filter's bridge).
    Rapid,
}

/// The one rule that decides between a feed through a stretch of air and a
/// retract over it (W6.1, operator ruling 2026-10-15). Both sides come from
/// the one cycle-time model:
///
/// - the feed: [`surface_link_time`] through `from → path` at `feed_rate`;
/// - the retract: a rapid up to `safe_z`, a rapid across to above the end
///   of `path`, and `descent` back down to it.
///
/// Returns true only when the retract is SHORTER. A tie keeps the feed: a
/// retract that saves no time adds a re-entry for nothing. An empty `path`
/// is no stretch, and returns false.
///
/// Two callers read it: the Waterline contour filter
/// (`ops::waterline::bridge_air_stretches`) and the air-cut filter
/// (`dressup::filter_air_cuts`).
pub fn retract_saves_time(
    from: P3,
    path: &[P3],
    feed_rate_mm_min: f64,
    safe_z: f64,
    descent: RetractDescent,
    timing: &LinkKinematics,
) -> bool {
    let Some(&to) = path.last() else {
        return false;
    };
    // The plunge rate of the op, where the caller states it: a `Plunge`
    // descent carries the op plunge rate. A `Rapid` descent (the air-cut
    // filter) carries none, so its legs keep the feed.
    let plunge = match descent {
        RetractDescent::Plunge { rate_mm_min } => {
            EntryPlungeFeed::of_op_plunge_rate(Some(rate_mm_min)).ok()
        }
        RetractDescent::Rapid => None,
    };
    let feed_s = surface_link_time(
        from,
        path,
        feed_rate_mm_min,
        plunge,
        &timing.kinematics,
        timing.max_feed_mm_min,
        timing.rapid_feed_mm_min,
    );
    let retract_s = match descent {
        RetractDescent::Plunge { rate_mm_min } => retract_link_time(
            from,
            to,
            safe_z,
            None,
            rate_mm_min,
            &timing.kinematics,
            timing.max_feed_mm_min,
            timing.rapid_feed_mm_min,
        ),
        RetractDescent::Rapid => {
            let mut tp = Toolpath::new();
            tp.rapid_to(from); // seed — move 0 contributes no segment
            tp.rapid_to(P3::new(from.x, from.y, safe_z));
            tp.rapid_to(P3::new(to.x, to.y, safe_z));
            tp.rapid_to(to);
            compute_cycle_time(
                &tp,
                &timing.kinematics,
                timing.max_feed_mm_min,
                timing.rapid_feed_mm_min,
            )
        }
    };
    retract_s < feed_s
}

/// P1 quantitative linker — integrated time of a surface-following feed
/// link. `path` are the sampled link points (drop-cutter gouge-checked by
/// the caller); `from` is the tool's current position (seed only).
///
/// Entry feeds stage 5 (option A): the machine runs a leg of the plunge
/// class at or below the op plunge rate (`EntryFeedRule`, operator ruling
/// O1). So each leg costs at `min(feed_rate, plunge)` when
/// `crate::feeds::entry_rule::plunge_limit` gives a limit for it. `plunge`
/// is the op plunge rate; `None` means the op states no usable plunge rate
/// (S11), and then no leg has a limit.
pub fn surface_link_time(
    from: P3,
    path: &[P3],
    feed_rate_mm_min: f64,
    plunge: Option<EntryPlungeFeed>,
    kinematics: &MachineKinematics,
    max_feed_mm_min: f64,
    rapid_feed_mm_min: f64,
) -> f64 {
    let mut tp = Toolpath::new();
    tp.rapid_to(from); // seed — move 0 contributes no segment
    let mut prev = from;
    for p in path {
        let move_type = MoveType::Linear {
            feed_rate: feed_rate_mm_min,
        };
        let delta = [p.x - prev.x, p.y - prev.y, p.z - prev.z];
        let feed = plunge
            .and_then(|plunge| crate::feeds::entry_rule::plunge_limit(plunge, move_type, delta))
            .map_or(feed_rate_mm_min, |limit| feed_rate_mm_min.min(limit));
        tp.feed_to(*p, feed);
        prev = *p;
    }
    compute_cycle_time(&tp, kinematics, max_feed_mm_min, rapid_feed_mm_min)
}

/// P0 unified-finishing probe — kinematics-integrator cycle time
/// decomposed by `MoveIntent` class. Buckets are disjoint and sum to
/// `total_s` (same accumulation order as [`compute_cycle_time`], so
/// `total_s` is bit-identical to its return value).
///
/// Classing: a `MoveType::Rapid` move lands in `rapid_s` regardless of
/// its intent tag; feed moves are bucketed by intent. `unknown_s`
/// collects feed moves from legacy generators that never tagged
/// intents — report it honestly rather than folding it into cutting.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct CycleTimeBreakdown {
    /// Sum of every move's integrated time (== `compute_cycle_time`).
    pub total_s: f64,
    /// `MoveType::Rapid` moves (any intent).
    pub rapid_s: f64,
    /// ClearingCut | FinishingCut | Drilling feed moves.
    pub cutting_s: f64,
    /// EntryPlunge | EntryApproach | EntryHelix | EntryRamp | LeadIn feed moves.
    pub entry_s: f64,
    /// Linking | LeadOut feed moves (position-to-position at feed).
    pub linking_s: f64,
    /// Retract feed moves.
    pub retract_s: f64,
    /// Untagged (`MoveIntent::Unknown`) feed moves.
    pub unknown_s: f64,
}

impl std::ops::AddAssign for CycleTimeBreakdown {
    fn add_assign(&mut self, rhs: Self) {
        self.total_s += rhs.total_s;
        self.rapid_s += rhs.rapid_s;
        self.cutting_s += rhs.cutting_s;
        self.entry_s += rhs.entry_s;
        self.linking_s += rhs.linking_s;
        self.retract_s += rhs.retract_s;
        self.unknown_s += rhs.unknown_s;
    }
}

/// EDG-07 — one move's pre-computed integrator inputs.
///
/// [`compute_cycle_time_breakdown`] and [`predicted_feeds_for_toolpath`]
/// built this digest twice and walked the junction integrator twice. They
/// now share [`digest_moves`] and [`walk_junctions`], so the cycle time and
/// the predicted feed always read the same trapezoid. The digest carries
/// both callers' extra column: `source_index` for the feed map's key and
/// `intent` for the breakdown's buckets.
struct MoveDigest {
    /// Index of this move in the original `Toolpath::moves`.
    source_index: usize,
    length: f64,
    dir: [f64; 3],
    /// Unit tangent at the start and at the end of the move, for the
    /// junction geometry ([`move_end_tangents`]). Equal to `dir` for a
    /// line.
    dir_start: [f64; 3],
    dir_end: [f64; 3],
    v_cmd_mm_s: f64,
    /// Cruise ceiling: `v_cmd_mm_s` throttled by the direction-aware
    /// per-axis rate. Equals `v_cmd_mm_s` when the machine carries no
    /// per-axis rates.
    v_ceiling_mm_s: f64,
    accel: f64,
    is_rapid: bool,
    intent: crate::toolpath::MoveIntent,
}

/// EDG-07 — the one digest pass. Pre-computes every move's per-move
/// velocity cap (commanded feed capped by machine max feed), direction
/// vector, and the direction-aware path acceleration (per-axis limits when
/// set). Zero-length moves are skipped, which keeps the junction-velocity
/// geometry well-defined; a skipped move still leaves the surviving moves'
/// `source_index` untouched.
///
/// `max_feed_mm_s` and `rapid_feed_mm_s` are mm/s: the caller converts the
/// mm/min inputs once.
fn digest_moves(
    toolpath: &Toolpath,
    kinematics: &MachineKinematics,
    max_feed_mm_s: f64,
    rapid_feed_mm_s: f64,
) -> Vec<MoveDigest> {
    let mut digests: Vec<MoveDigest> = Vec::with_capacity(toolpath.moves.len());
    #[expect(
        clippy::indexing_slicing,
        reason = "bounded by `toolpath.moves.len()`."
    )]
    for i in 1..toolpath.moves.len() {
        let p0 = &toolpath.moves[i - 1].target;
        let p1 = &toolpath.moves[i].target;
        let move_type = toolpath.moves[i].move_type;
        let length = move_length(p0, p1, move_type);
        if length <= 1e-9 {
            continue;
        }
        let (dir, dir_start, dir_end) = move_directions(p0, p1, move_type);
        // A rapid is capped by the per-axis rate exactly like a fed move —
        // GRBL clamps `G0` by `$110-112` too.
        let (v_cmd_mm_s, is_rapid) = match toolpath.moves[i].move_type {
            MoveType::Rapid => (rapid_feed_mm_s, true),
            MoveType::Linear { feed_rate }
            | MoveType::ArcCW { feed_rate, .. }
            | MoveType::ArcCCW { feed_rate, .. } => {
                let cmd = (feed_rate / 60.0).max(1e-6).min(max_feed_mm_s);
                (cmd, false)
            }
        };
        let accel = kinematics.effective_accel(&dir);
        let (v_ceiling_mm_s, _) = cruise_ceiling(v_cmd_mm_s, &dir, kinematics);
        digests.push(MoveDigest {
            source_index: i,
            length,
            dir,
            dir_start,
            dir_end,
            v_cmd_mm_s,
            v_ceiling_mm_s,
            accel,
            is_rapid,
            intent: toolpath.moves[i].intent,
        });
    }
    digests
}

/// The reachability pass of the planner (P48, 2026-11-22). `speeds` holds
/// the limit of every junction: `speeds[i]` is the speed into move `i` and
/// `speeds[i + 1]` the speed out of it, so a path of `n` moves has `n + 1`
/// entries. `ramp(i)` gives the `(length, accel)` of move `i`.
///
/// The function lowers each junction speed until every move can reach its
/// exit speed from its entry speed inside its own length:
///
/// 1. Backward: `v[i] <= sqrt(v[i + 1]^2 + 2 a L)`. A move can brake to its
///    exit speed.
/// 2. Forward: `v[i + 1] <= sqrt(v[i]^2 + 2 a L)`. A move can accelerate to
///    its exit speed.
///
/// It only lowers a speed. A junction that is reachable keeps its exact
/// value. These are the two passes of the GRBL planner
/// (`planner_recalculate`).
///
/// Assumption: the planner looks ahead over the whole program. A real
/// controller holds a block buffer of finite size and plans only the
/// blocks in it. On a path of many short moves the controller can thus
/// run slower than this function says.
///
/// `pub(crate)` so [`crate::machine::kinematic_utilization`] plans its
/// junctions with the same function. Do not write a second copy.
pub(crate) fn plan_junction_speeds(
    mut speeds: Vec<f64>,
    ramp: impl Fn(usize) -> (f64, f64),
) -> Vec<f64> {
    let n = speeds.len().saturating_sub(1);
    #[expect(
        clippy::indexing_slicing,
        reason = "i < n and `speeds.len()` is n + 1, so i + 1 is in bounds."
    )]
    {
        for i in (0..n).rev() {
            let (length, accel) = ramp(i);
            let reach = (speeds[i + 1] * speeds[i + 1] + 2.0 * accel * length)
                .max(0.0)
                .sqrt();
            if reach < speeds[i] {
                speeds[i] = reach;
            }
        }
        for i in 0..n {
            let (length, accel) = ramp(i);
            let reach = (speeds[i] * speeds[i] + 2.0 * accel * length)
                .max(0.0)
                .sqrt();
            if reach < speeds[i + 1] {
                speeds[i + 1] = reach;
            }
        }
    }
    speeds
}

/// EDG-07 — the one junction walk. It is a GRBL-style planner over the
/// whole move list:
///
/// 1. It computes the corner limit of every junction
///    ([`junction_velocity`]). The first move starts at rest and the last
///    move ends at rest.
/// 2. It lowers the junction speeds until every move can reach its exit
///    speed inside its length ([`plan_junction_speeds`]).
/// 3. It solves each move's trapezoid at [`solve_move`] and hands the
///    caller the digest, the solution and the junction velocities in and
///    out.
///
/// Before P48 (2026-11-22) the walk had no step 2. A short move before a
/// sharp corner then entered at the full feed, and its time was not
/// physical: a higher commanded feed gave a longer cycle time.
///
/// Assumption: the planner looks ahead over the whole program. A real
/// controller has a block buffer of finite size, so it can run slower on a
/// path of many short moves. The walk holds one `Vec<f64>` of junction
/// speeds (one more than the number of moves).
///
/// The junction limiter sees each block's CEILING (command ∧ per-axis
/// rate), which is what GRBL calls the block's nominal speed — see the
/// module doc's "Per-axis maximum rate" section.
///
/// The caller accumulates: the cycle-time breakdown buckets time by intent,
/// the predicted-feed map records the peak velocity per source move.
fn walk_junctions(
    digests: &[MoveDigest],
    kinematics: &MachineKinematics,
    mut visit: impl FnMut(&MoveDigest, &MoveSolution, f64, f64),
) {
    if digests.is_empty() {
        return;
    }
    // The corner limit of every junction. The first move starts at rest and
    // the last move ends at rest.
    let mut limits: Vec<f64> = Vec::with_capacity(digests.len() + 1);
    limits.push(0.0);
    for pair in digests.windows(2) {
        if let [d, next] = pair {
            limits.push(junction_velocity(
                &d.dir_end,
                &next.dir_start,
                d.v_ceiling_mm_s,
                next.v_ceiling_mm_s,
                d.accel.min(next.accel),
                kinematics.junction_deviation_mm,
                kinematics.max_junction_velocity_mm_min,
                d.is_rapid || next.is_rapid,
            ));
        }
    }
    limits.push(0.0);
    let speeds = plan_junction_speeds(limits, |i| {
        digests.get(i).map_or((0.0, 0.0), |d| (d.length, d.accel))
    });
    for (d, ends) in digests.iter().zip(speeds.windows(2)) {
        if let [v_in, v_out] = *ends {
            let solution = solve_move(d.length, &d.dir, v_in, v_out, d.v_cmd_mm_s, kinematics);
            visit(d, &solution, v_in, v_out);
        }
    }
}

/// P20c: the rate bound (mm/min) of a fed move from `p0` to `p1` of kind
/// `move_type` commanded at `commanded_mm_min`, read on the direction the
/// integrator reads ([`move_directions`]: the chord, the start tangent for a
/// full turn). A zero-length move keeps `commanded_mm_min`.
#[must_use]
pub fn rate_bound_feed_of_move(
    p0: &P3,
    p1: &P3,
    move_type: MoveType,
    commanded_mm_min: f64,
    kinematics: &MachineKinematics,
) -> f64 {
    if move_length(p0, p1, move_type) <= 1e-9 {
        return commanded_mm_min;
    }
    let (dir, _, _) = move_directions(p0, p1, move_type);
    kinematics.rate_bound_feed_mm_min(commanded_mm_min, &dir)
}

/// P20c: lower every fed move's commanded feed to the feed the machine can
/// run on that move ([`MachineKinematics::rate_bound_feed_mm_min`] on the
/// move's own direction). Returns the number of moves it lowered.
///
/// The controller clamps a block to its per-axis rates (`$110-$112`)
/// whatever the F word says, so this pass does not change the motion. It
/// makes the IR, the G-code and every reader of the commanded feed state
/// the feed the machine runs. It only lowers. With no per-axis rates it
/// changes nothing.
///
/// Generation calls it once, after the last stage that writes a feed
/// (`session::compute::JobPhases::run_stages`).
pub fn cap_feeds_at_axis_rates(toolpath: &mut Toolpath, kinematics: &MachineKinematics) -> usize {
    if kinematics.max_rate_xyz_mm_min.is_none() {
        return 0;
    }
    let mut lowered = 0;
    let mut prev: Option<P3> = None;
    for m in &mut toolpath.moves {
        if let (Some(p0), Some(commanded)) = (prev, m.move_type.feed_rate()) {
            let bound = rate_bound_feed_of_move(&p0, &m.target, m.move_type, commanded, kinematics);
            if bound < commanded {
                m.move_type = m.move_type.with_feed_rate(bound);
                lowered += 1;
            }
        }
        prev = Some(m.target);
    }
    lowered
}

/// Same integrator as [`compute_cycle_time`], additionally bucketing
/// each move's integrated time by `MoveIntent` class. See
/// [`compute_cycle_time`] for the physical model; this function's
/// `total_s` is bit-identical to that function's return value.
pub fn compute_cycle_time_breakdown(
    toolpath: &Toolpath,
    kinematics: &MachineKinematics,
    max_feed_mm_min: f64,
    rapid_feed_mm_min: f64,
) -> CycleTimeBreakdown {
    if toolpath.moves.len() < 2 {
        return CycleTimeBreakdown::default();
    }

    // Convert feed rates from mm/min → mm/s once up front.
    let max_feed_mm_s = (max_feed_mm_min / 60.0).max(1e-6);
    let rapid_feed_mm_s = (rapid_feed_mm_min / 60.0).max(max_feed_mm_s);

    let digests = digest_moves(toolpath, kinematics, max_feed_mm_s, rapid_feed_mm_s);
    if digests.is_empty() {
        return CycleTimeBreakdown::default();
    }

    let mut breakdown = CycleTimeBreakdown::default();
    walk_junctions(&digests, kinematics, |digest, solution, v_in, v_out| {
        // Jerk penalty: if a jerk limit is configured, the accel and
        // decel ramps each take an additional `accel / jerk` seconds
        // to round their edges. This is a first-order approximation
        // of the S-curve profile and only fires when v_in != ceiling
        // or v_out != ceiling (i.e. there's an actual ramp to round).
        // The ceiling, not the raw command: a move the per-axis rate
        // caps has no ramp up to the command it never runs at.
        let jerk_penalty = if let Some(jerk) = kinematics.jerk_mm_s3 {
            if jerk > 1e-3 {
                let rounding = digest.accel / jerk;
                let v_ceiling = digest.v_ceiling_mm_s;
                let in_ramp = if (v_ceiling - v_in).abs() > 1e-6 {
                    rounding
                } else {
                    0.0
                };
                let out_ramp = if (v_ceiling - v_out).abs() > 1e-6 {
                    rounding
                } else {
                    0.0
                };
                in_ramp + out_ramp
            } else {
                0.0
            }
        } else {
            0.0
        };
        let dt = solution.time_s + jerk_penalty;
        breakdown.total_s += dt;
        if digest.is_rapid {
            breakdown.rapid_s += dt;
        } else {
            use crate::toolpath::MoveIntent as MI;
            match digest.intent {
                MI::ClearingCut | MI::FinishingCut | MI::Drilling => breakdown.cutting_s += dt,
                MI::EntryPlunge
                | MI::EntryApproach
                | MI::EntryHelix
                | MI::EntryRamp
                | MI::LeadIn => {
                    breakdown.entry_s += dt;
                }
                MI::Linking | MI::LeadOut => breakdown.linking_s += dt,
                // K3: the obstacle clearance is always a rapid (the arm
                // above). A fed one lifts off the work, as a retract does.
                MI::Retract | MI::ObstacleClearance => breakdown.retract_s += dt,
                MI::Unknown => breakdown.unknown_s += dt,
            }
        }
    });

    breakdown
}

/// F-035 — Per-move predicted achieved feed (mm/min) keyed by
/// `(toolpath_id, move_index)`.
///
/// Constructed once per simulation when the
/// `use_predicted_feed_in_gates` flag is on **and** the active
/// `MachineProfile` carries kinematics. The chipload and power gates
/// look up `(sample.toolpath_id, sample.move_index)` to retrieve the
/// realistic feed the machine reached on that move under accel
/// limits, instead of trusting the commanded feed the controller was
/// asked to hit.
///
/// Stored as a single flat `BTreeMap` (toolpath_id, move_index) → feed
/// so a single trace can carry predictions for any mix of toolpaths.
/// Empty / absent → fall back to commanded feed (pre-F-035 behaviour).
pub type PredictedFeedMap = BTreeMap<(crate::ids::ToolpathId, usize), f64>;

/// F-035 — Compute the per-move predicted achieved feed (mm/min) for a
/// single toolpath under the given kinematics limits.
///
/// Walks the same planner F-034's [`compute_cycle_time`]
/// uses, but instead of accumulating time, records the *peak velocity*
/// reached on each non-degenerate move. The peak velocity is the
/// trapezoidal/triangular profile's cruise speed — for long moves
/// between two junctions with high junction velocity this equals the
/// commanded feed; for short moves between two tight corners it
/// drops below the commanded feed because the move runs out of
/// distance before the accel ramp reaches `v_cmd`.
///
/// Out:
/// * `feeds_mm_min` — entries keyed by **original** `Toolpath::moves`
///   index. Move 0 (the initial seed `rapid_to`) and zero-length
///   moves are omitted; the gates skip those samples too (rapids are
///   `!is_cutting` and zero-length moves emit no samples).
/// * Returned values are in `mm/min` to match the simulator's
///   `feed_rate_mm_min` units.
///
/// Rapid moves get their commanded `rapid_feed_mm_min` capped by
/// `max_feed_mm_min` and the same accel-aware peak calculation. They
/// don't reach the chipload/power gates (which filter
/// `!is_cutting` samples) but including them in the map keeps the
/// `(toolpath_id, move_index)` indexing consistent with the
/// simulator's sample stream.
pub fn predicted_feeds_for_toolpath(
    toolpath: &Toolpath,
    kinematics: &MachineKinematics,
    max_feed_mm_min: f64,
    rapid_feed_mm_min: f64,
) -> BTreeMap<usize, f64> {
    let mut out = BTreeMap::new();
    if toolpath.moves.len() < 2 {
        return out;
    }

    let max_feed_mm_s = (max_feed_mm_min / 60.0).max(1e-6);
    let rapid_feed_mm_s = (rapid_feed_mm_min / 60.0).max(max_feed_mm_s);

    let digests = digest_moves(toolpath, kinematics, max_feed_mm_s, rapid_feed_mm_s);
    if digests.is_empty() {
        return out;
    }

    walk_junctions(&digests, kinematics, |digest, solution, _v_in, _v_out| {
        out.insert(digest.source_index, solution.peak_mm_s * 60.0);
    });

    out
}

/// Feeds contract P21c (`P21_DESIGN.md` section 2.4, candidate A3): the
/// time of the fed moves of one toolpath, and the part of it on moves that
/// reach their commanded feed. It is a report. No rule turns it into an
/// RPM cap (that is P21d, after the operator rules).
///
/// A higher constant-chip RPM commands a higher feed. A short move then
/// runs out of distance before it reaches that feed, and its chip falls.
/// The share says how much of the cut runs at the chip that Suggest
/// printed.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct ReachedFeedShare {
    /// The time of every fed (non-rapid) move, seconds.
    pub fed_time_s: f64,
    /// The time of the fed moves whose peak velocity is their commanded
    /// feed, seconds.
    pub at_feed_time_s: f64,
}

impl ReachedFeedShare {
    /// `at_feed_time_s / fed_time_s`, or `None` for a toolpath with no
    /// fed move.
    #[must_use]
    pub fn share(&self) -> Option<f64> {
        (self.fed_time_s > 0.0).then(|| self.at_feed_time_s / self.fed_time_s)
    }
}

/// P21c (A3): the [`ReachedFeedShare`] of `toolpath` under `kinematics`.
/// The same digest and junction walk as [`predicted_feeds_for_toolpath`]
/// and the cycle time (EDG-07); the arguments are the same.
///
/// A move reaches its feed when the peak velocity of its trapezoid is the
/// commanded feed (after the machine maximum feed). A move that a per-axis
/// rate holds below its command does not reach it.
#[must_use]
pub fn reached_feed_share(
    toolpath: &Toolpath,
    kinematics: &MachineKinematics,
    max_feed_mm_min: f64,
    rapid_feed_mm_min: f64,
) -> ReachedFeedShare {
    let mut out = ReachedFeedShare::default();
    if toolpath.moves.len() < 2 {
        return out;
    }
    let max_feed_mm_s = (max_feed_mm_min / 60.0).max(1e-6);
    let rapid_feed_mm_s = (rapid_feed_mm_min / 60.0).max(max_feed_mm_s);
    let digests = digest_moves(toolpath, kinematics, max_feed_mm_s, rapid_feed_mm_s);
    walk_junctions(&digests, kinematics, |digest, solution, _v_in, _v_out| {
        if digest.is_rapid {
            return;
        }
        out.fed_time_s += solution.time_s;
        // A relative step of 1e-9 covers the rounding of the solver.
        if solution.peak_mm_s >= digest.v_cmd_mm_s * (1.0 - 1e-9) {
            out.at_feed_time_s += solution.time_s;
        }
    });
    out
}

/// F-035 — single-move predicted achieved feed (mm/min) given the
/// move's commanded feed, distance, and junction velocities with
/// its prev/next neighbours.
///
/// Light-weight wrapper around the same trapezoidal peak-velocity
/// solver [`predicted_feeds_for_toolpath`] uses, exposed for the
/// synthetic-toolpath acceptance tests which build their inputs
/// directly without staging a full `Toolpath`.
pub fn predicted_achieved_feed(
    length_mm: f64,
    v_in_mm_min: f64,
    v_out_mm_min: f64,
    v_cmd_mm_min: f64,
    kinematics: &MachineKinematics,
    max_feed_mm_min: f64,
) -> f64 {
    let accel = kinematics.acceleration_mm_s2.max(1e-3);
    let v_cmd_mm_s = (v_cmd_mm_min / 60.0).max(1e-6).min(max_feed_mm_min / 60.0);
    let v_in_mm_s = (v_in_mm_min / 60.0).max(0.0);
    let v_out_mm_s = (v_out_mm_min / 60.0).max(0.0);
    trapezoidal_peak_velocity(length_mm, v_in_mm_s, v_out_mm_s, v_cmd_mm_s, accel) * 60.0
}

/// Peak velocity reached on a single trapezoidal/triangular profile
/// move. Mirrors the regime split in [`trapezoidal_time`] but
/// returns velocity (mm/s) instead of time.
///
/// * Full trapezoid (`d_accel + d_decel ≤ length`) → returns `v_cmd`,
///   the cruise velocity.
/// * Triangular profile (move too short for full ramps) → returns the
///   smaller peak velocity solved from
///   `v_peak² = a·length + (v_in² + v_out²)/2`, clamped to `v_cmd`.
///
/// All velocities are mm/s and `v_cmd` is the move's **cruise ceiling**
/// (command ∧ machine max feed ∧ per-axis rate), not the raw command —
/// [`solve_move`] is the site that resolves the ceiling.
pub fn trapezoidal_peak_velocity(
    length: f64,
    v_in: f64,
    v_out: f64,
    v_cmd: f64,
    accel: f64,
) -> f64 {
    if length <= 1e-9 || accel <= 1e-9 {
        return v_cmd.max(0.0);
    }
    let v_in = v_in.max(0.0).min(v_cmd);
    let v_out = v_out.max(0.0).min(v_cmd);
    let d_accel = (v_cmd * v_cmd - v_in * v_in) / (2.0 * accel);
    let d_decel = (v_cmd * v_cmd - v_out * v_out) / (2.0 * accel);
    if d_accel + d_decel <= length {
        v_cmd
    } else {
        let v_peak_sq = accel * length + 0.5 * (v_in * v_in + v_out * v_out);
        v_peak_sq.max(0.0).sqrt().min(v_cmd)
    }
}

/// The XY geometry of an arc move from `p0` to `p1`: centre `p0 + (i, j)`,
/// the radius at each end, the sweep in the arc's sense in (0, 2 pi] (the
/// G-code convention the emitter uses: coincident XY ends are a full
/// turn) and the sense. `None` for a line, a rapid, or an arc whose radius
/// is below 1e-9 mm at either end.
struct ArcSpan {
    radius: f64,
    radius_end: f64,
    r0: (f64, f64),
    r1: (f64, f64),
    sweep: f64,
    ccw: bool,
}

fn arc_span(p0: &P3, p1: &P3, move_type: MoveType) -> Option<ArcSpan> {
    let (i, j, ccw) = match move_type {
        MoveType::ArcCW { i, j, .. } => (i, j, false),
        MoveType::ArcCCW { i, j, .. } => (i, j, true),
        MoveType::Rapid | MoveType::Linear { .. } => return None,
    };
    let (cx, cy) = (p0.x + i, p0.y + j);
    let r0 = (p0.x - cx, p0.y - cy);
    let r1 = (p1.x - cx, p1.y - cy);
    let radius = r0.0.hypot(r0.1);
    let radius_end = r1.0.hypot(r1.1);
    if radius <= 1e-9 || radius_end <= 1e-9 {
        return None;
    }
    let a0 = r0.1.atan2(r0.0);
    let a1 = r1.1.atan2(r1.0);
    let raw = if ccw { a1 - a0 } else { a0 - a1 };
    let mut sweep = raw.rem_euclid(std::f64::consts::TAU);
    if sweep <= 1e-12 {
        sweep = std::f64::consts::TAU;
    }
    Some(ArcSpan {
        radius,
        radius_end,
        r0,
        r1,
        sweep,
        ccw,
    })
}

/// The length the machine travels on a move: the chord for a line or a
/// rapid, the arc length for an arc (a helix: `hypot(r * sweep, dz)`, the
/// XY arc at the start radius). A full turn with no Z change has chord 0
/// and length `2 pi r`.
pub(crate) fn move_length(p0: &P3, p1: &P3, move_type: MoveType) -> f64 {
    let dz = p1.z - p0.z;
    match arc_span(p0, p1, move_type) {
        Some(arc) => (arc.radius * arc.sweep).hypot(dz),
        None => {
            let dx = p1.x - p0.x;
            let dy = p1.y - p0.y;
            (dx * dx + dy * dy + dz * dz).sqrt()
        }
    }
}

/// The directions a move is read on: the chord direction (the accel and
/// the per-axis rate ceiling read it) and the unit tangent at the start
/// and the end (the junctions read them, [`move_end_tangents`]). For a
/// full turn with no Z change (chord 0) the chord direction is the start
/// tangent. The caller has checked that [`move_length`] is not zero.
pub(crate) fn move_directions(
    p0: &P3,
    p1: &P3,
    move_type: MoveType,
) -> ([f64; 3], [f64; 3], [f64; 3]) {
    let (dx, dy, dz) = (p1.x - p0.x, p1.y - p0.y, p1.z - p0.z);
    let chord = (dx * dx + dy * dy + dz * dz).sqrt();
    let chord_dir = if chord > 1e-9 {
        [dx / chord, dy / chord, dz / chord]
    } else {
        [0.0, 0.0, 0.0]
    };
    let (start, end) = move_end_tangents(p0, p1, move_type, chord_dir);
    let dir = if chord > 1e-9 { chord_dir } else { start };
    (dir, start, end)
}

/// The unit tangent of a move at its start and at its end: the directions
/// the junction geometry ([`junction_velocity`]) reads. `chord_dir` is the
/// unit chord from `p0` to `p1`, the answer for a line and for a
/// degenerate arc (radius below 1e-9 mm).
///
/// An arc (`ArcCW` / `ArcCCW`, centre `p0 + (i, j)`) turns its XY tangent
/// with it; a helix (Z changes along it) rises or falls at the constant
/// slope `dz / (r * sweep)`. The 3D tangent at an end is the XY tangent
/// (the radius there turned a quarter turn in the arc's sense) scaled by
/// the XY length `r * sweep`, with `dz` as its Z part, normalised. The
/// sweep follows the G-code convention the emitter uses: coincident XY
/// ends are a full turn.
///
/// No angle threshold decides "tangent": the junction-deviation rule
/// reads the true angle, and a junction whose angle the rule allows at
/// the commanded feed runs at the commanded feed.
pub(crate) fn move_end_tangents(
    p0: &P3,
    p1: &P3,
    move_type: MoveType,
    chord_dir: [f64; 3],
) -> ([f64; 3], [f64; 3]) {
    let Some(arc) = arc_span(p0, p1, move_type) else {
        return (chord_dir, chord_dir);
    };
    let ccw = arc.ccw;
    let xy_len = arc.radius * arc.sweep;
    let dz = p1.z - p0.z;
    // The XY unit tangent at a radius vector (rx, ry) of length `len`.
    let tangent = |rx: f64, ry: f64, len: f64| -> [f64; 3] {
        let (tx, ty) = if ccw {
            (-ry / len, rx / len)
        } else {
            (ry / len, -rx / len)
        };
        let v = [tx * xy_len, ty * xy_len, dz];
        let n = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt().max(1e-12);
        [v[0] / n, v[1] / n, v[2] / n]
    };
    (
        tangent(arc.r0.0, arc.r0.1, arc.radius),
        tangent(arc.r1.0, arc.r1.1, arc.radius_end),
    )
}

/// Estimate the junction velocity (mm/s) between two moves using GRBL's
/// **junction-deviation** cornering model — the same one the Shapeoko's GRBL
/// planner runs, so the predicted feeds and cycle time match what the machine
/// actually does (replacing the old dot-product heuristic that full-stopped at
/// every ≥90° corner).
///
/// GRBL fits a virtual arc of radius `R` into the corner that deviates from the
/// exact vertex by at most `JUNCTION_DEVIATION_MM` ($11), then limits the
/// corner speed to the centripetal bound `v = √(accel · R)`:
///
/// ```text
///   cos θ = dir_in · dir_out       (aligned = +1, 90° = 0, reversal = −1)
///   sin(θ/2) = √((1 + cos θ) / 2)
///   R = δ · sin(θ/2) / (1 − sin(θ/2))
///   v_junction = √(accel · R)
/// ```
///
/// * Aligned / straight-through → `R → ∞` → no slowdown (capped by the smaller
///   commanded feed).
/// * 90° turn → `v = √(accel · 2.414 · δ)` (≈ 2.9 mm/s at 350 mm/s², δ=0.01).
/// * Reversal → `R = 0` → full stop.
///
/// `junction_deviation_mm` is the machine's `$11`; `accel` is the corner's
/// path acceleration (the smaller of the two adjacent moves' direction-aware
/// accels). Result is capped by the smaller of the two commanded feeds and any
/// explicit `max_junction_velocity_mm_min`. Rapid-adjacent junctions full-stop,
/// matching the conservative planner convention (clean accel/decel transition).
///
/// P2 (2026-09-07): `pub` so
/// [`crate::machine::kinematic_utilization`] reads the SAME corner model the two
/// integrators read. Do not reimplement it.
#[expect(
    clippy::too_many_arguments,
    reason = "Shared integrator helper: the corner geometry genuinely needs both directions, both commanded feeds, corner accel, δ, the optional clamp, and the rapid flag. Bundling them into a struct would only obscure the call sites in the two junction walks (`walk_junctions` and `kinematic_utilization::analyse_toolpath`)."
)]
pub fn junction_velocity(
    dir_in: &[f64; 3],
    dir_out: &[f64; 3],
    v_cmd_in: f64,
    v_cmd_out: f64,
    accel: f64,
    junction_deviation_mm: f64,
    max_junction_velocity_mm_min: Option<f64>,
    rapid_adjacent: bool,
) -> f64 {
    if rapid_adjacent {
        return 0.0;
    }
    let cap = v_cmd_in.min(v_cmd_out);
    let apply_clamp = |v: f64| match max_junction_velocity_mm_min {
        Some(limit_mm_min) => v.min(limit_mm_min / 60.0),
        None => v,
    };
    let dot =
        (dir_in[0] * dir_out[0] + dir_in[1] * dir_out[1] + dir_in[2] * dir_out[2]).clamp(-1.0, 1.0);
    let sin_half = (0.5 * (1.0 + dot)).max(0.0).sqrt();
    if sin_half <= 1e-9 {
        return 0.0; // direction reversal → full stop
    }
    if sin_half >= 1.0 - 1e-9 {
        return apply_clamp(cap); // straight-through → no cornering limit
    }
    let r = junction_deviation_mm * sin_half / (1.0 - sin_half);
    apply_clamp((accel * r).sqrt().min(cap))
}

/// Trapezoidal-profile time for a single move of length `length`
/// starting at `v_in`, ending at `v_out`, accelerating toward `v_cmd`
/// at `accel`.
///
/// Returns the wall-clock seconds the segment takes. Handles the
/// three regimes:
///
/// * The move is long enough to reach `v_cmd` — full trapezoid.
/// * The move is too short to reach `v_cmd` even on a triangular
///   accel/decel profile — solve for triangular peak.
/// * `v_in > v_cmd` or `v_out > v_cmd` (caller's responsibility to
///   keep the junction velocities ≤ both commanded feeds; we clamp
///   defensively).
fn trapezoidal_time(length: f64, v_in: f64, v_out: f64, v_cmd: f64, accel: f64) -> f64 {
    if length <= 1e-9 || accel <= 1e-9 {
        return 0.0;
    }
    let v_in = v_in.max(0.0).min(v_cmd);
    let v_out = v_out.max(0.0).min(v_cmd);

    // Distance to accel from v_in → v_cmd and decel from v_cmd → v_out.
    let d_accel = (v_cmd * v_cmd - v_in * v_in) / (2.0 * accel);
    let d_decel = (v_cmd * v_cmd - v_out * v_out) / (2.0 * accel);

    if d_accel + d_decel <= length {
        // Full trapezoid: accel ramp + cruise + decel ramp.
        let t_accel = (v_cmd - v_in) / accel;
        let t_decel = (v_cmd - v_out) / accel;
        let d_cruise = length - d_accel - d_decel;
        let t_cruise = if v_cmd > 1e-9 { d_cruise / v_cmd } else { 0.0 };
        t_accel + t_cruise + t_decel
    } else {
        // Triangular profile: solve for peak velocity v_peak such that
        //   (v_peak² - v_in²)/(2a) + (v_peak² - v_out²)/(2a) = length
        //   v_peak² = a·length + (v_in² + v_out²)/2
        let v_peak_sq = accel * length + 0.5 * (v_in * v_in + v_out * v_out);
        let v_peak = v_peak_sq.max(0.0).sqrt().min(v_cmd);
        let t_accel = (v_peak - v_in).max(0.0) / accel;
        let t_decel = (v_peak - v_out).max(0.0) / accel;
        t_accel + t_decel
    }
}

#[cfg(test)]
#[expect(
    clippy::expect_used,
    clippy::indexing_slicing,
    reason = "test code: a panic is how a test reports a failure"
)]
mod tests {
    use super::*;
    use crate::toolpath::Toolpath;

    fn shapeoko() -> MachineKinematics {
        MachineKinematics::shapeoko_xxl_stock()
    }

    /// Phase 4: junction velocity follows GRBL's junction-deviation closed form.
    #[test]
    fn junction_velocity_matches_grbl_deviation_closed_form() {
        let accel = 350.0;
        let delta = default_junction_deviation_mm();
        let big = 1e9; // commanded feeds high → corner geometry binds, not the cap
        let x = [1.0, 0.0, 0.0];
        let y = [0.0, 1.0, 0.0];
        let neg_x = [-1.0, 0.0, 0.0];

        // Straight-through: no cornering limit → capped by the commanded feed.
        let straight = junction_velocity(&x, &x, 50.0, 50.0, accel, delta, None, false);
        assert!(
            (straight - 50.0).abs() < 1e-9,
            "straight = cap, got {straight}"
        );

        // 90° turn: sin(45°)=√0.5, R = δ·s/(1−s), v = √(accel·R).
        let s = 0.5_f64.sqrt();
        let expected_90 = (accel * (delta * s / (1.0 - s))).sqrt();
        let got_90 = junction_velocity(&x, &y, big, big, accel, delta, None, false);
        assert!(
            (got_90 - expected_90).abs() < 1e-6,
            "90°: expected {expected_90}, got {got_90}"
        );

        // Reversal → full stop.
        let rev = junction_velocity(&x, &neg_x, big, big, accel, delta, None, false);
        assert!(rev.abs() < 1e-9, "reversal = 0, got {rev}");

        // A shallow (10°) turn must corner faster than a 90° turn.
        let ten = 10.0_f64.to_radians();
        let shallow = [ten.cos(), ten.sin(), 0.0];
        let v_shallow = junction_velocity(&x, &shallow, big, big, accel, delta, None, false);
        assert!(
            v_shallow > got_90,
            "shallow turn must corner faster than 90°: {v_shallow} vs {got_90}"
        );

        // The smaller commanded feed caps the geometric limit when lower.
        let capped = junction_velocity(&x, &y, 0.5, 0.5, accel, delta, None, false);
        assert!(
            (capped - 0.5).abs() < 1e-9,
            "commanded-feed cap should bind, got {capped}"
        );

        // Rapid-adjacent junctions full-stop.
        assert_eq!(
            junction_velocity(&x, &x, big, big, accel, delta, None, true),
            0.0
        );
    }

    /// The junction speed out of each digested move (mm/s), and each
    /// move's cruise ceiling.
    fn junction_speeds(tp: &Toolpath, k: &MachineKinematics) -> Vec<(f64, f64)> {
        let digests = digest_moves(tp, k, 4000.0 / 60.0, 5000.0 / 60.0);
        let mut out = Vec::new();
        walk_junctions(&digests, k, |d, _, _, v_out| {
            out.push((v_out, d.v_ceiling_mm_s));
        });
        out
    }

    /// 2026-09-30: a circle of four CCW quarter arcs after a tangent lead is
    /// tangent-continuous at every junction, so every junction runs at the
    /// commanded feed. The chord geometry read each arc-to-arc junction as
    /// a 90 degree corner (sqrt(250 * 0.01 * 2.414) = 2.46 mm/s against
    /// 20 mm/s commanded) and the lead-to-arc junction as 45 degrees.
    #[test]
    fn a_tangent_arc_junction_runs_at_the_commanded_feed() {
        let mut tp = Toolpath::new();
        tp.rapid_to(P3::new(10.0, -20.0, 0.0));
        tp.feed_to(P3::new(10.0, 0.0, 0.0), 1200.0);
        let quarter = [
            (P3::new(0.0, 10.0, 0.0), -10.0, 0.0),
            (P3::new(-10.0, 0.0, 0.0), 0.0, -10.0),
            (P3::new(0.0, -10.0, 0.0), 10.0, 0.0),
            (P3::new(10.0, 0.0, 0.0), 0.0, 10.0),
        ];
        for (to, i, j) in quarter {
            tp.arc_ccw_to_with_intent(to, i, j, 1200.0, crate::toolpath::MoveIntent::ClearingCut);
        }
        let speeds = junction_speeds(&tp, &shapeoko());
        // The lead and four arcs (the seed rapid is not digested); the
        // last move ends at rest.
        assert_eq!(speeds.len(), 5);
        for (k, &(v_out, ceiling)) in speeds.iter().enumerate().take(4) {
            assert!(
                (v_out - ceiling).abs() < 1e-9,
                "junction after move {k}: {v_out:.4} mm/s, commanded {ceiling:.4} mm/s"
            );
        }
    }

    /// A helix that changes slope where two arcs meet is a real 3D corner:
    /// the XY tangent is continuous, the Z slope is not, and the junction
    /// reads the angle between the two 3D tangents, not zero and not the
    /// chord angle.
    #[test]
    fn a_helix_slope_change_is_read_as_its_3d_angle() {
        let mut tp = Toolpath::new();
        tp.rapid_to(P3::new(10.0, 0.0, 0.0));
        // Quarter turn descending 8 mm (27 degrees against the flat turn
        // after it; a 2 mm descent, 7 degrees, the rule allows at the
        // commanded feed), then a flat quarter turn.
        tp.arc_ccw_to_with_intent(
            P3::new(0.0, 10.0, -8.0),
            -10.0,
            0.0,
            1200.0,
            crate::toolpath::MoveIntent::EntryHelix,
        );
        tp.arc_ccw_to_with_intent(
            P3::new(-10.0, 0.0, -8.0),
            0.0,
            -10.0,
            1200.0,
            crate::toolpath::MoveIntent::EntryHelix,
        );
        let k = shapeoko();
        let speeds = junction_speeds(&tp, &k);
        assert_eq!(speeds.len(), 2);
        // At (0, 10) both XY tangents are -x. The descent's slope is
        // -8 / (10 * pi / 2).
        let xy_len = 10.0 * std::f64::consts::FRAC_PI_2;
        let n = (xy_len * xy_len + 64.0_f64).sqrt();
        let helix_end = [-xy_len / n, 0.0, -8.0 / n];
        let flat_start = [-1.0, 0.0, 0.0];
        let want = junction_velocity(
            &helix_end,
            &flat_start,
            speeds[0].1,
            speeds[1].1,
            k.acceleration_mm_s2,
            k.junction_deviation_mm,
            k.max_junction_velocity_mm_min,
            false,
        );
        let got = speeds[0].0;
        assert!(
            (got - want).abs() < 1e-9,
            "slope-change junction {got:.6} mm/s, the 3D tangent angle gives {want:.6}"
        );
        assert!(
            got < speeds[0].1,
            "a slope change is a corner: {got:.4} must be under {:.4}",
            speeds[0].1
        );
    }

    /// 2026-09-30: an arc is timed at its arc length. A half circle of
    /// radius 10 costs what a straight line of 10 pi costs at the same
    /// feed (this preset's accel is isotropic and has no per-axis rate);
    /// the chord reading timed it as a 20 mm line. A full turn with no Z
    /// change (chord 0) costs its 20 pi mm instead of nothing.
    #[test]
    fn an_arc_is_timed_at_its_arc_length() {
        let k = shapeoko();
        let feed = 1200.0;
        let mut arc = Toolpath::new();
        arc.rapid_to(P3::new(10.0, 0.0, 0.0));
        arc.arc_ccw_to_with_intent(
            P3::new(-10.0, 0.0, 0.0),
            -10.0,
            0.0,
            feed,
            crate::toolpath::MoveIntent::ClearingCut,
        );
        let mut line = Toolpath::new();
        line.rapid_to(P3::new(0.0, 0.0, 0.0));
        line.feed_to(P3::new(10.0 * std::f64::consts::PI, 0.0, 0.0), feed);
        let t_arc = compute_cycle_time(&arc, &k, 4000.0, 5000.0);
        let t_line = compute_cycle_time(&line, &k, 4000.0, 5000.0);
        assert!(
            (t_arc - t_line).abs() < 1e-9,
            "half circle {t_arc:.6} s, a line of its arc length {t_line:.6} s"
        );

        let mut turn = Toolpath::new();
        turn.rapid_to(P3::new(10.0, 0.0, 0.0));
        turn.arc_ccw_to_with_intent(
            P3::new(10.0, 0.0, 0.0),
            -10.0,
            0.0,
            feed,
            crate::toolpath::MoveIntent::ClearingCut,
        );
        let mut turn_line = Toolpath::new();
        turn_line.rapid_to(P3::new(0.0, 0.0, 0.0));
        turn_line.feed_to(P3::new(20.0 * std::f64::consts::PI, 0.0, 0.0), feed);
        let t_turn = compute_cycle_time(&turn, &k, 4000.0, 5000.0);
        let t_turn_line = compute_cycle_time(&turn_line, &k, 4000.0, 5000.0);
        assert!(
            (t_turn - t_turn_line).abs() < 1e-9,
            "full turn {t_turn:.6} s, a line of 20 pi {t_turn_line:.6} s"
        );
    }

    #[test]
    fn empty_toolpath_is_zero() {
        let tp = Toolpath::new();
        assert_eq!(compute_cycle_time(&tp, &shapeoko(), 4000.0, 5000.0), 0.0);
    }

    #[test]
    fn single_long_straight_line_matches_naive_within_accel_overhead() {
        // 100 mm at 3000 mm/min = 50 mm/s → naive 2.0 s.
        // With 250 mm/s² accel from rest to 50 mm/s, ramp takes 0.2 s
        // and covers 5 mm; same for decel. Cruise distance 90 mm at
        // 50 mm/s → 1.8 s. Total ≈ 2.2 s. So kinematic > naive by the
        // accel overhead — that's the whole point of F-034.
        let mut tp = Toolpath::new();
        tp.rapid_to(P3::new(0.0, 0.0, 0.0));
        tp.feed_to(P3::new(100.0, 0.0, 0.0), 3000.0);
        let kinematic_s = compute_cycle_time(&tp, &shapeoko(), 4000.0, 5000.0);
        let naive_s = 100.0 / (3000.0 / 60.0);
        assert!(
            kinematic_s >= naive_s - 1e-6,
            "kinematic {kinematic_s} should be ≥ naive {naive_s}"
        );
        // Accel overhead for one move = (v_cmd / accel) seconds
        // contributed by the asymmetry between ramp + cruise + ramp
        // and pure-cruise. Worst case: 50 / 250 = 0.2 s. Allow a
        // generous bound.
        assert!(
            kinematic_s <= naive_s + 0.3,
            "kinematic {kinematic_s} exceeded naive {naive_s} by too much"
        );
    }

    #[test]
    fn back_to_back_reversal_full_stops_between_moves() {
        // Two moves in opposite directions: planner must full-stop
        // between them. Kinematic time should noticeably exceed
        // naive distance/feed.
        let mut tp = Toolpath::new();
        tp.rapid_to(P3::new(0.0, 0.0, 0.0));
        tp.feed_to(P3::new(20.0, 0.0, 0.0), 3000.0);
        tp.feed_to(P3::new(0.0, 0.0, 0.0), 3000.0);
        let kinematic_s = compute_cycle_time(&tp, &shapeoko(), 4000.0, 5000.0);
        let naive_s = 40.0 / 50.0; // 0.8 s
        assert!(
            kinematic_s > naive_s * 1.2,
            "reversal should be at least 20 % slower than naive ({kinematic_s} vs {naive_s})"
        );
    }

    #[test]
    fn many_short_zigzag_moves_significantly_exceed_naive() {
        // 20 short reversals — corner-heavy synthetic case.
        let mut tp = Toolpath::new();
        tp.rapid_to(P3::new(0.0, 0.0, 0.0));
        let mut sign = 1.0;
        let mut total_dist = 0.0;
        for i in 1..=20 {
            let y = if sign > 0.0 { 1.0 } else { 0.0 };
            sign = -sign;
            tp.feed_to(P3::new(i as f64, y, 0.0), 3000.0);
            total_dist += 1.0_f64.hypot(if i == 1 { 0.0 } else { 1.0 });
        }
        let kinematic_s = compute_cycle_time(&tp, &shapeoko(), 4000.0, 5000.0);
        let naive_s = total_dist / 50.0;
        assert!(
            kinematic_s > naive_s * 1.3,
            "20-corner zigzag should be ≥ 30 % slower than naive ({kinematic_s} vs {naive_s})"
        );
    }

    #[test]
    fn triangular_profile_when_move_too_short() {
        // 1 mm at 3000 mm/min: ramps to 50 mm/s need 5 mm each. The
        // segment can't reach commanded feed; integrator must use the
        // triangular fallback. Peak velocity solves v² = a·length →
        // v_peak = sqrt(250·1) = 15.81 mm/s. Time = 2 · 15.81 / 250
        // ≈ 0.127 s. Naive: 1/50 = 0.02 s.
        let mut tp = Toolpath::new();
        tp.rapid_to(P3::new(0.0, 0.0, 0.0));
        tp.feed_to(P3::new(1.0, 0.0, 0.0), 3000.0);
        let t = compute_cycle_time(&tp, &shapeoko(), 4000.0, 5000.0);
        assert!(
            (t - 0.1265).abs() < 0.01,
            "triangular profile time should be ~0.127 s, got {t}"
        );
    }

    /// P0 unified-finishing probe — the breakdown's buckets must sum
    /// to the same total `compute_cycle_time` returns, and each
    /// exercised intent class must land in its expected bucket.
    #[test]
    fn cycle_time_breakdown_buckets_match_total_and_intent() {
        use crate::toolpath::MoveIntent;

        let mut tp = Toolpath::new();
        tp.rapid_to(P3::new(0.0, 0.0, 0.0));
        tp.feed_to_with_intent(P3::new(50.0, 0.0, 0.0), 3000.0, MoveIntent::FinishingCut);
        tp.feed_to_with_intent(P3::new(50.0, 50.0, 0.0), 3000.0, MoveIntent::Linking);
        tp.feed_to_with_intent(P3::new(50.0, 0.0, 0.0), 3000.0, MoveIntent::Retract);
        // The integrator walks segments from move 1 onward — the seed
        // rapid at move 0 contributes no segment, so a trailing rapid
        // is needed to exercise the rapid bucket.
        tp.rapid_to(P3::new(0.0, 0.0, 10.0));

        let kin = shapeoko();
        let total = compute_cycle_time(&tp, &kin, 4000.0, 5000.0);
        let breakdown = compute_cycle_time_breakdown(&tp, &kin, 4000.0, 5000.0);

        assert_eq!(
            breakdown.total_s, total,
            "breakdown total must be bit-identical to compute_cycle_time"
        );
        let bucket_sum = breakdown.rapid_s
            + breakdown.cutting_s
            + breakdown.entry_s
            + breakdown.linking_s
            + breakdown.retract_s
            + breakdown.unknown_s;
        assert!(
            (bucket_sum - breakdown.total_s).abs() < 1e-9,
            "buckets must sum to total: {bucket_sum} vs {}",
            breakdown.total_s
        );
        assert!(breakdown.rapid_s > 0.0, "rapid bucket should be non-zero");
        assert!(
            breakdown.cutting_s > 0.0,
            "cutting bucket should be non-zero"
        );
        assert!(
            breakdown.linking_s > 0.0,
            "linking bucket should be non-zero"
        );
        assert!(
            breakdown.retract_s > 0.0,
            "retract bucket should be non-zero"
        );
        assert_eq!(breakdown.entry_s, 0.0, "entry bucket should be untouched");
        assert_eq!(
            breakdown.unknown_s, 0.0,
            "unknown bucket should be untouched"
        );
    }

    // ---- F-035 — predicted-feed integrator unit tests --------------

    #[test]
    fn predicted_feed_long_move_reaches_commanded() {
        // 200 mm at 3000 mm/min — plenty of distance for the accel
        // ramp (5 mm) and decel ramp (5 mm) to reach the commanded
        // 50 mm/s cruise. Predicted feed should equal commanded.
        let kin = shapeoko();
        let pf = predicted_achieved_feed(200.0, 0.0, 0.0, 3000.0, &kin, 4000.0);
        assert!(
            (pf - 3000.0).abs() < 1e-6,
            "long move should hit commanded feed exactly, got {pf}"
        );
    }

    #[test]
    fn predicted_feed_short_corner_move_below_commanded() {
        // 1 mm between two full-stop junctions at 3000 mm/min — the
        // machine can't reach 50 mm/s in 0.5 mm of accel. Triangular
        // profile: v_peak = sqrt(a·length) = sqrt(250) ≈ 15.81 mm/s
        // → 949 mm/min, well below commanded 3000.
        let kin = shapeoko();
        let pf = predicted_achieved_feed(1.0, 0.0, 0.0, 3000.0, &kin, 4000.0);
        assert!(
            pf < 3000.0,
            "short move between corners should drop below commanded, got {pf}"
        );
        let expected_mm_s = (250.0_f64 * 1.0).sqrt();
        let expected_mm_min = expected_mm_s * 60.0;
        assert!(
            (pf - expected_mm_min).abs() < 1.0,
            "triangular peak should be {expected_mm_min:.1} mm/min, got {pf:.1}"
        );
    }

    #[test]
    fn predicted_feeds_for_toolpath_keys_match_move_indices() {
        // Two moves: an initial rapid + one long feed. The map should
        // carry exactly one entry, keyed by move-index 1 (the feed),
        // with predicted ≈ commanded.
        let mut tp = Toolpath::new();
        tp.rapid_to(P3::new(0.0, 0.0, 0.0));
        tp.feed_to(P3::new(200.0, 0.0, 0.0), 3000.0);
        let map = predicted_feeds_for_toolpath(&tp, &shapeoko(), 4000.0, 5000.0);
        assert_eq!(map.len(), 1, "expected one entry, got {map:?}");
        let pf = map.get(&1).copied().expect("move-index 1 should be set");
        assert!(
            (pf - 3000.0).abs() < 1e-6,
            "long feed move should hit commanded 3000 mm/min, got {pf}"
        );
    }

    #[test]
    fn predicted_feeds_for_toolpath_corner_drops_feed() {
        // Two short reversal moves at 3000 mm/min. Junction is full-
        // stop (direction reversal), so both feeds should be well
        // below commanded.
        let mut tp = Toolpath::new();
        tp.rapid_to(P3::new(0.0, 0.0, 0.0));
        tp.feed_to(P3::new(1.0, 0.0, 0.0), 3000.0);
        tp.feed_to(P3::new(0.0, 0.0, 0.0), 3000.0);
        let map = predicted_feeds_for_toolpath(&tp, &shapeoko(), 4000.0, 5000.0);
        assert_eq!(map.len(), 2);
        for (k, v) in &map {
            assert!(
                *v < 3000.0,
                "move {k} feed should drop below commanded between corner+endpoint, got {v}"
            );
        }
    }

    #[test]
    fn jerk_penalty_adds_time_proportional_to_ramp_count() {
        // Same toolpath; one with jerk = None (pure trapezoid), one
        // with jerk = Some(small). The jerk-penalty version must take
        // strictly longer.
        let mut tp = Toolpath::new();
        tp.rapid_to(P3::new(0.0, 0.0, 0.0));
        tp.feed_to(P3::new(20.0, 0.0, 0.0), 3000.0);
        tp.feed_to(P3::new(0.0, 0.0, 0.0), 3000.0);
        let pure = compute_cycle_time(&tp, &shapeoko(), 4000.0, 5000.0);
        let smooth_kin = MachineKinematics {
            jerk_mm_s3: Some(500.0),
            ..shapeoko()
        };
        let smooth = compute_cycle_time(&tp, &smooth_kin, 4000.0, 5000.0);
        assert!(
            smooth > pure,
            "jerk penalty should increase total time ({smooth} vs {pure})"
        );
    }

    // ---- per-axis acceleration -------------------------------------

    #[test]
    fn effective_accel_falls_back_to_scalar_without_per_axis() {
        let kin = MachineKinematics {
            acceleration_mm_s2: 350.0,
            ..MachineKinematics::default()
        };
        // Any direction → the scalar, isotropically.
        assert!((kin.effective_accel(&[1.0, 0.0, 0.0]) - 350.0).abs() < 1e-9);
        assert!((kin.effective_accel(&[0.0, 0.0, 1.0]) - 350.0).abs() < 1e-9);
    }

    #[test]
    fn effective_accel_per_axis_limits_by_governing_axis() {
        let kin = MachineKinematics {
            acceleration_xyz_mm_s2: Some([500.0, 500.0, 270.0]),
            ..MachineKinematics::default()
        };
        // Pure-axis moves return that axis' limit exactly.
        assert!((kin.effective_accel(&[1.0, 0.0, 0.0]) - 500.0).abs() < 1e-9);
        assert!((kin.effective_accel(&[0.0, 0.0, 1.0]) - 270.0).abs() < 1e-9);
        // A 45° XY diagonal accelerates *faster* than either axis alone
        // (both axes share the load): 500 / sin45 ≈ 707.
        let diag = kin.effective_accel(&[0.5_f64.sqrt(), 0.5_f64.sqrt(), 0.0]);
        assert!(
            (diag - 500.0 / 0.5_f64.sqrt()).abs() < 1e-6,
            "diagonal accel should be 500/sin45 ≈ 707, got {diag}"
        );
        // A move with any Z component is throttled toward the slow Z axis.
        let z_heavy = kin.effective_accel(&[0.1, 0.0, (1.0_f64 - 0.01).sqrt()]);
        assert!(
            z_heavy < 300.0,
            "Z-dominant move should be limited near $122=270, got {z_heavy}"
        );
    }

    /// P21c (A3): a long move reaches its feed, so its whole time counts;
    /// a short move that runs out of distance does not. The triangular
    /// peak of a move from rest to rest is `sqrt(a x L)`.
    #[test]
    fn the_reached_feed_share_counts_the_moves_that_reach_their_feed_p21c() {
        let kin = MachineKinematics {
            acceleration_mm_s2: 500.0,
            ..MachineKinematics::default()
        };
        let feed_mm_min = 3000.0;
        let v = feed_mm_min / 60.0;
        // The shortest rest-to-rest move that reaches `v`: `v^2 / a`.
        let reach_length = v * v / kin.acceleration_mm_s2;

        let mut long = Toolpath::new();
        long.rapid_to(P3::new(0.0, 0.0, 0.0));
        long.feed_to(P3::new(4.0 * reach_length, 0.0, 0.0), feed_mm_min);
        let share = reached_feed_share(&long, &kin, feed_mm_min, feed_mm_min);
        assert!(share.fed_time_s > 0.0);
        assert_eq!(share.share(), Some(1.0), "{share:?}");

        let mut short = Toolpath::new();
        short.rapid_to(P3::new(0.0, 0.0, 0.0));
        short.feed_to(P3::new(0.25 * reach_length, 0.0, 0.0), feed_mm_min);
        let share = reached_feed_share(&short, &kin, feed_mm_min, feed_mm_min);
        assert!(share.fed_time_s > 0.0);
        assert_eq!(share.share(), Some(0.0), "{share:?}");

        // A lower feed is reached on the same short move: the share falls
        // as the commanded feed rises.
        let low_feed = feed_mm_min / 4.0;
        let mut slow = Toolpath::new();
        slow.rapid_to(P3::new(0.0, 0.0, 0.0));
        slow.feed_to(P3::new(0.25 * reach_length, 0.0, 0.0), low_feed);
        let share = reached_feed_share(&slow, &kin, feed_mm_min, feed_mm_min);
        assert_eq!(share.share(), Some(1.0), "{share:?}");

        // No fed move: no share.
        let mut empty = Toolpath::new();
        empty.rapid_to(P3::new(0.0, 0.0, 0.0));
        assert_eq!(
            reached_feed_share(&empty, &kin, feed_mm_min, feed_mm_min).share(),
            None
        );
    }

    #[test]
    fn per_axis_z_plunge_slower_than_xy_cut_same_geometry() {
        // Identical-length move, one in X (fast axis) one in Z (slow
        // axis): the per-axis model must make the Z move take longer.
        let kin = MachineKinematics {
            acceleration_xyz_mm_s2: Some([500.0, 500.0, 270.0]),
            ..MachineKinematics::default()
        };
        let mut xy = Toolpath::new();
        xy.rapid_to(P3::new(0.0, 0.0, 0.0));
        xy.feed_to(P3::new(5.0, 0.0, 0.0), 3000.0);
        let mut z = Toolpath::new();
        z.rapid_to(P3::new(0.0, 0.0, 0.0));
        z.feed_to(P3::new(0.0, 0.0, -5.0), 3000.0);
        let t_xy = compute_cycle_time(&xy, &kin, 6000.0, 6000.0);
        let t_z = compute_cycle_time(&z, &kin, 6000.0, 6000.0);
        assert!(
            t_z > t_xy,
            "Z plunge (accel 270) should be slower than equal X cut (accel 500): {t_z} vs {t_xy}"
        );
    }

    // ---- GRBL $$ parser --------------------------------------------

    #[test]
    fn from_grbl_settings_maps_known_settings() {
        // A realistic (trimmed) Shapeoko XXL dump, grblHAL verbose form,
        // CRLF line endings, with a stray console line and unknown keys.
        let dump = "ok\r\n$11=0.020 (Junction deviation, mm)\r\n$12=0.002\r\n\
             $30=24000\r\n$110=10000.000\r\n$111=10000.000\r\n$112=1000.000\r\n\
             $120=500.000\r\n$121=500.000\r\n$122=270.000\r\n$100=40.000\r\n";
        let imp = MachineKinematics::from_grbl_settings(dump);
        assert!((imp.junction_deviation_mm.expect("$11 stated") - 0.020).abs() < 1e-9);
        assert_eq!(imp.acceleration_xyz_mm_s2, Some([500.0, 500.0, 270.0]));
        // Scalar fallback = mean of the three axis accels.
        assert!(
            (imp.acceleration_mm_s2.expect("the mean") - (500.0 + 500.0 + 270.0) / 3.0).abs()
                < 1e-9
        );
        assert_eq!(imp.max_feed_mm_min, Some(10000.0));
        assert_eq!(imp.max_z_feed_mm_min, Some(1000.0));
        assert_eq!(imp.max_rate_xyz_mm_min, Some([10000.0, 10000.0, 1000.0]));
        assert_eq!(imp.arc_tolerance_mm, Some(0.002));
        assert_eq!(imp.max_spindle_rpm, Some(24000.0));
        // $100 (steps/mm) is seen but not consumed.
        assert_eq!(imp.ignored_count, 1);
    }

    // ---- serde IO contract (project file + machine library) --------

    #[test]
    fn kinematics_json_round_trips_with_per_axis() {
        let kin = MachineKinematics {
            acceleration_mm_s2: 423.3,
            acceleration_xyz_mm_s2: Some([500.0, 500.0, 270.0]),
            max_rate_xyz_mm_min: Some([10_000.0, 10_000.0, 1_000.0]),
            junction_deviation_mm: 0.02,
            jerk_mm_s3: Some(1000.0),
            max_junction_velocity_mm_min: None,
        };
        let json = serde_json::to_string(&kin).expect("serialize");
        let back: MachineKinematics = serde_json::from_str(&json).expect("deserialize");
        assert_eq!(kin, back);
    }

    #[test]
    fn legacy_kinematics_json_defaults_new_fields() {
        // A pre-per-axis project file / library entry carries only the
        // three original fields. The serde defaults must fill the rest
        // so old files load with byte-identical behaviour.
        let legacy =
            r#"{"acceleration_mm_s2":250.0,"jerk_mm_s3":null,"max_junction_velocity_mm_min":null}"#;
        let kin: MachineKinematics = serde_json::from_str(legacy).expect("legacy deserialize");
        assert_eq!(kin.acceleration_xyz_mm_s2, None);
        assert_eq!(kin.max_rate_xyz_mm_min, None);
        assert!((kin.junction_deviation_mm - 0.010).abs() < 1e-12);
        assert!((kin.acceleration_mm_s2 - 250.0).abs() < 1e-12);
    }

    /// Phase E fixture: the user's real Shapeoko XXL `$$` dump (community
    /// values, 2026-06-21). Guards that the parser maps the calibration
    /// settings the cycle-time model now depends on, and that
    /// `shapeoko_xxl_ricky_tuned` stays in sync with it.
    #[test]
    fn from_grbl_settings_parses_real_shapeoko_xxl_dump() {
        let dump = "\
$0=10\n$1=255\n$2=0\n$3=5\n$4=0\n$5=0\n$6=0\n$10=255\n\
$11=0.020 (junction deviation, mm)\n$12=0.010 (arc tolerance, mm)\n\
$13=0\n$20=0\n$21=0\n$22=1\n$23=0\n$24=100.000\n$25=2000.000\n$26=25\n\
$27=3.000\n$30=1000 (max spindle speed, RPM)\n$31=0\n$32=0\n\
$100=40.000\n$101=40.000\n$102=200.000\n\
$110=10000.000\n$111=10000.000\n$112=1000.000\n\
$120=500.000\n$121=500.000\n$122=270.000\n\
$130=845.000\n$131=850.000\n$132=95.000\n";
        let imp = MachineKinematics::from_grbl_settings(dump);
        assert_eq!(imp.acceleration_xyz_mm_s2, Some([500.0, 500.0, 270.0]));
        assert!((imp.junction_deviation_mm.expect("$11 stated") - 0.020).abs() < 1e-9);
        assert_eq!(imp.max_feed_mm_min, Some(10000.0));
        assert_eq!(imp.max_z_feed_mm_min, Some(1000.0));
        assert_eq!(imp.max_rate_xyz_mm_min, Some([10000.0, 10000.0, 1000.0]));
        assert_eq!(imp.arc_tolerance_mm, Some(0.010));
        assert_eq!(imp.max_spindle_rpm, Some(1000.0));

        // The canonical preset must equal what importing this dump produces
        // (per-axis accel + rates + δ) — keeps preset and parser from drifting.
        let preset = MachineKinematics::shapeoko_xxl_ricky_tuned();
        assert_eq!(preset.acceleration_xyz_mm_s2, imp.acceleration_xyz_mm_s2);
        assert_eq!(preset.max_rate_xyz_mm_min, imp.max_rate_xyz_mm_min);
        assert!(
            (preset.junction_deviation_mm - imp.junction_deviation_mm.expect("$11 stated")).abs()
                < 1e-9
        );
    }

    /// G10: the REAL controller output (the operator's BTT Scylla with an
    /// H-100 VFD, 2026-10-08): the welcome line, `$I` and `$$` (129 lines,
    /// CRLF). Fixture: `tests/fixtures/grblhal_dump_2026-10-08/`.
    #[test]
    fn from_grbl_settings_parses_grblhal_dump() {
        use crate::machine::{ControllerFirmware, SpindleDrive};
        let dump = [
            include_str!("../../tests/fixtures/grblhal_dump_2026-10-08/welcome.txt"),
            include_str!("../../tests/fixtures/grblhal_dump_2026-10-08/dollar_I.txt"),
            include_str!("../../tests/fixtures/grblhal_dump_2026-10-08/dollar_dollar.txt"),
        ]
        .join("\n");
        let imp = MachineKinematics::from_grbl_settings(&dump);
        let c = &imp.controller;
        assert_eq!(c.firmware, ControllerFirmware::GrblHal);
        assert_eq!(c.rpm_max, Some(1_000.0));
        assert_eq!(c.rpm_min, Some(0.0));
        assert_eq!(c.mode, Some(crate::machine::ControllerMode::Normal));
        assert_eq!(c.spindle_at_speed_tolerance_pct, Some(5.0));
        assert_eq!(
            c.tool_change_mode,
            Some(crate::machine::ControllerToolChangeMode::Normal),
            "$341=0: normal mode"
        );
        assert!(imp.unknown_values.is_empty());
        assert_eq!(c.tool_change_probing_distance_mm, Some(30.0));
        assert_eq!(c.spindle_on_delay_s, Some(0.0));
        assert_eq!(c.mist_output, Some(true), "[OPT:VNMHSL2,...] lists M");
        assert_eq!(
            c.spindle_drive,
            Some(SpindleDrive::Plugin("H-100 VFD".to_owned()))
        );
        // A VFD plugin overrides $30 (settings.c:2593): no S range.
        assert_eq!(c.rpm_range(), None);
        // $340=5.0: M3 waits for the spindle.
        assert!(c.waits_for_spindle());
        assert!(!c.ignores_m6());
        // Kinematics from the same dump.
        assert!((imp.junction_deviation_mm.expect("$11 stated") - 0.020).abs() < 1e-9);
        assert_eq!(imp.acceleration_xyz_mm_s2, Some([500.0, 500.0, 270.0]));
        assert_eq!(imp.max_rate_xyz_mm_min, Some([10_000.0, 10_000.0, 1_000.0]));
        assert!(imp.is_recognized());

        // `$341=4`: the board ignores M6.
        let ignore = MachineKinematics::from_grbl_settings("$341=4\n");
        assert!(ignore.controller.ignores_m6());

        // F202: `$341=5` and `$32=7` name no mode. Each stays unknown,
        // counts as ignored and is listed; neither reads as a known mode.
        let unknown = MachineKinematics::from_grbl_settings("$341=5\n$32=7\n");
        assert_eq!(unknown.controller.tool_change_mode, None);
        assert_eq!(unknown.controller.mode, None);
        assert!(!unknown.controller.ignores_m6());
        assert_eq!(unknown.ignored_count, 2);
        assert_eq!(
            unknown.unknown_values,
            vec![
                crate::machine::UnknownSettingValue {
                    setting: 32,
                    value: 7
                },
                crate::machine::UnknownSettingValue {
                    setting: 341,
                    value: 5
                },
            ]
        );
    }

    /// G5: a PWM spindle (SYNTHETIC `$I`: option letters, no spindle
    /// plugin) makes `$31`/`$30` the S range. With no `$I` at all the
    /// range stays unknown.
    #[test]
    fn a_pwm_spindle_gives_the_s_range_synthetic() {
        use crate::machine::SpindleDrive;
        let pwm = MachineKinematics::from_grbl_settings(
            "[OPT:VNSL,35,1024,3,0]\n[FIRMWARE:grblHAL]\n$30=24000.000\n$31=6000.000\n",
        );
        assert_eq!(pwm.controller.spindle_drive, Some(SpindleDrive::Pwm));
        assert_eq!(pwm.controller.mist_output, Some(false));
        assert_eq!(pwm.controller.rpm_range(), Some((6_000.0, 24_000.0)));
        let bare = MachineKinematics::from_grbl_settings("$30=24000.000\n$31=6000.000\n");
        assert_eq!(bare.controller.spindle_drive, None);
        assert_eq!(bare.controller.rpm_range(), None);
    }

    /// G10: a Grbl welcome line does not prove Grbl 1.1. grblHAL prints it
    /// too when built with `COMPATIBILITY_LEVEL` above 0 (report.c:314).
    #[test]
    fn a_grbl_welcome_line_leaves_the_firmware_unknown() {
        use crate::machine::ControllerFirmware;
        let imp = MachineKinematics::from_grbl_settings("Grbl 1.1f ['$' for help]\n$30=1000\n");
        assert_eq!(imp.controller.firmware, ControllerFirmware::Unknown);
        assert_eq!(imp.controller.firmware.post_format(), None);
    }

    #[test]
    fn from_grbl_settings_partial_and_garbage_are_tolerated() {
        // Only $11 present; no axis accels → no per-axis array, no
        // scalar; everything else None.
        let imp = MachineKinematics::from_grbl_settings("garbage\n$11=0.015\nM201 X9\n");
        assert!((imp.junction_deviation_mm.expect("$11 stated") - 0.015).abs() < 1e-9);
        assert_eq!(imp.acceleration_xyz_mm_s2, None);
        assert_eq!(imp.acceleration_mm_s2, None);
        assert_eq!(imp.max_feed_mm_min, None);
        assert_eq!(imp.arc_tolerance_mm, None);
    }

    #[test]
    fn retract_link_beats_surface_link_on_long_gaps() {
        // 60 mm gap. Surface-following at 300 mm/min ≈ 12 s naive.
        // Retract loop: 4 mm up + 60 mm over at rapid 5000 mm/min
        // (≈0.77 s naive) + 4 mm plunge at 300 mm/min (≈0.8 s naive) —
        // well under 2 s even with accel overhead. Retract must win.
        let from = P3::new(0.0, 0.0, 0.0);
        let to = P3::new(60.0, 0.0, 0.0);
        let path = [
            P3::new(20.0, 0.0, 0.0),
            P3::new(40.0, 0.0, 0.0),
            P3::new(60.0, 0.0, 0.0),
        ];
        let kin = shapeoko();
        let retract = retract_link_time(from, to, 4.0, None, 300.0, &kin, 4000.0, 5000.0);
        let surface = surface_link_time(from, &path, 300.0, None, &kin, 4000.0, 5000.0);
        assert!(
            retract < surface,
            "long gap: retract {retract} should beat surface {surface}"
        );
    }

    /// Entry feeds stage 5 (option A): the planner costs a hop with a
    /// vertical landing at the time the machine runs it. The machine runs
    /// the 0.5 mm landing at the op plunge rate (`EntryFeedRule`), so the
    /// costed time equals the time of the same path with the landing fed at
    /// the plunge rate. Both sides go through one `compute_cycle_time` on
    /// the same moves, so they agree to the rounding of the sum: the
    /// tolerance is 1e-12 of the time. The legs outside the plunge class
    /// (the rise and the traverse) keep the cut feed.
    #[test]
    fn a_vertical_landing_costs_the_plunge_feed() {
        let kin = shapeoko();
        let (feed, plunge_mm_min) = (2000.0, 240.0);
        let plunge = EntryPlungeFeed::of_op_plunge_rate(Some(plunge_mm_min)).ok();
        let from = P3::new(0.0, 0.0, 0.0);
        let path = [
            P3::new(0.0, 0.0, 0.5),
            P3::new(5.0, 0.0, 0.5),
            P3::new(5.0, 0.0, 0.0),
        ];
        let costed = surface_link_time(from, &path, feed, plunge, &kin, 4000.0, 5000.0);

        let mut run = Toolpath::new();
        run.rapid_to(from);
        run.feed_to(path[0], feed);
        run.feed_to(path[1], feed);
        run.feed_to(path[2], plunge_mm_min);
        let machine = compute_cycle_time(&run, &kin, 4000.0, 5000.0);
        assert!(
            (costed - machine).abs() <= 1e-12 * machine,
            "a hop with a vertical landing costs {costed} s; the machine runs it in {machine} s"
        );

        let at_feed = surface_link_time(from, &path, feed, None, &kin, 4000.0, 5000.0);
        assert!(
            costed > at_feed,
            "the landing at the plunge feed ({costed} s) must cost more than at the cut feed \
             ({at_feed} s)"
        );

        // A leg outside the 15 deg plunge cone keeps the cut feed.
        let lateral = [P3::new(5.0, 0.0, -0.5)];
        let with = surface_link_time(from, &lateral, feed, plunge, &kin, 4000.0, 5000.0);
        let without = surface_link_time(from, &lateral, feed, None, &kin, 4000.0, 5000.0);
        assert!(
            (with - without).abs() <= 1e-12 * without,
            "a lateral leg costs {with} s with the plunge rule, {without} s without it"
        );
    }

    #[test]
    fn surface_link_beats_retract_on_short_gaps() {
        // 2 mm gap at feed 2000: the surface link barely moves. The
        // retract loop must climb to a safe_z 10 mm above both
        // endpoints, so it covers 22 mm regardless of the gap being
        // tiny — surface must win.
        let from = P3::new(0.0, 0.0, 0.0);
        let to = P3::new(2.0, 0.0, 0.0);
        let path = [to];
        let kin = shapeoko();
        let retract = retract_link_time(from, to, 10.0, None, 300.0, &kin, 4000.0, 5000.0);
        let surface = surface_link_time(from, &path, 2000.0, None, &kin, 4000.0, 5000.0);
        assert!(
            surface < retract,
            "short gap: surface {surface} should beat retract {retract}"
        );
    }

    #[test]
    fn descend_rapid_shortens_retract_link() {
        // safe_z is 10 mm above `to.z`; a slow 150 mm/min plunge rate
        // makes the plunge distance the dominant cost. Descending most
        // of the way at rapid before switching to feed should shave
        // 8 mm of slow plunge off for ~8 mm of much-faster rapid —
        // strictly cheaper.
        let from = P3::new(0.0, 0.0, 0.0);
        let to = P3::new(50.0, 0.0, 0.0);
        let kin = shapeoko();
        let without_descend = retract_link_time(from, to, 10.0, None, 150.0, &kin, 4000.0, 5000.0);
        let with_descend = retract_link_time(
            from,
            to,
            10.0,
            Some(to.z + 2.0),
            150.0,
            &kin,
            4000.0,
            5000.0,
        );
        assert!(
            with_descend < without_descend,
            "descend_rapid_to should shorten the link: {with_descend} vs {without_descend}"
        );
    }

    /// The machine of the planner tests: the per-axis acceleration, the
    /// per-axis rates and the junction deviation of the P48 reproduction
    /// (2026-11-22). With them the old walk gave 17.10 s at F3000 and
    /// 25.02 s at F8000 on the zigzag below, the times that `nc-time`
    /// printed for the `shapeoko_pro_xxl_scylla` library profile. The
    /// integrator reads only the per-axis acceleration; the scalar is the
    /// fallback and no move of these tests reads it.
    fn fast_router() -> MachineKinematics {
        MachineKinematics {
            acceleration_mm_s2: 1200.0,
            acceleration_xyz_mm_s2: Some([1200.0, 1200.0, 550.0]),
            max_rate_xyz_mm_min: Some([15_000.0, 15_000.0, 2500.0]),
            junction_deviation_mm: 0.1,
            ..MachineKinematics::default()
        }
    }

    /// 3000 moves of 0.2 mm in X. Z changes by 0.1 mm for each move and the
    /// sign flips every 10 moves: a zigzag with 26.6 degree flanks.
    fn short_segment_zigzag(feed_mm_min: f64) -> Toolpath {
        let mut tp = Toolpath::new();
        tp.rapid_to(P3::new(0.0, 0.0, 10.0));
        let mut z = 10.0;
        for k in 1..=3000_u32 {
            let rising = ((k - 1) / 10) % 2 == 0;
            z += if rising { 0.1 } else { -0.1 };
            tp.feed_to(P3::new(f64::from(k) * 0.2, 0.0, z), feed_mm_min);
        }
        tp
    }

    /// P48, 2026-11-22: the walk had no reachability pass. A 0.2 mm move
    /// before a sharp corner entered at the full feed and "slowed" to the
    /// corner speed in a length too short for that. The time of that move
    /// was not physical and it grew with the commanded feed: 17 s at
    /// F3000, 25 s at F8000 on this path. A planner gives a time that does
    /// not increase when the feed increases.
    #[test]
    fn a_higher_feed_never_gives_a_longer_cycle_time_on_a_zigzag() {
        let k = fast_router();
        let feeds = [1000.0, 2317.0, 3000.0, 5000.0, 8000.0];
        let times: Vec<f64> = feeds
            .iter()
            .map(|&f| compute_cycle_time(&short_segment_zigzag(f), &k, 15_000.0, 15_000.0))
            .collect();
        for (pair, f) in times.windows(2).zip(feeds.windows(2)) {
            assert!(
                pair[1] <= pair[0] * (1.0 + 1e-9),
                "F{} takes {:.4} s, F{} takes {:.4} s; all times {times:?}",
                f[0],
                pair[0],
                f[1],
                pair[1]
            );
        }
    }

    /// Every move of the walk can reach its exit speed from its entry
    /// speed inside its length (`|v_out^2 - v_in^2| <= 2 a L`), and no move
    /// costs more than its length at its lower end speed.
    #[test]
    fn every_move_of_the_walk_reaches_its_exit_speed_inside_its_length() {
        let k = fast_router();
        let tp = short_segment_zigzag(8000.0);
        let digests = digest_moves(&tp, &k, 15_000.0 / 60.0, 15_000.0 / 60.0);
        let mut moves = 0_usize;
        walk_junctions(&digests, &k, |d, solution, v_in, v_out| {
            moves += 1;
            let budget = 2.0 * d.accel * d.length;
            let need = (v_out * v_out - v_in * v_in).abs();
            assert!(
                need <= budget * (1.0 + 1e-9),
                "move {}: {v_in:.3} -> {v_out:.3} mm/s needs {need:.3}, 2aL is {budget:.3}",
                d.source_index
            );
            let low = v_in.min(v_out);
            if low > 0.0 {
                assert!(
                    solution.time_s <= d.length / low * (1.0 + 1e-9),
                    "move {}: {:.6} s is more than its length at {low:.3} mm/s",
                    d.source_index,
                    solution.time_s
                );
            }
        });
        assert_eq!(moves, 3000);
    }

    /// One short move between a fast junction and a stop. The move before
    /// it is long and straight, so the corner limit of their junction is
    /// the full feed. The planner lowers that junction to the speed from
    /// which 0.2 mm can stop, and the long move pays for the brake.
    #[test]
    fn a_short_move_before_a_stop_lowers_the_junction_before_it() {
        let k = fast_router();
        let mut tp = Toolpath::new();
        tp.rapid_to(P3::new(0.0, 0.0, 0.0));
        tp.feed_to(P3::new(100.0, 0.0, 0.0), 8000.0);
        tp.feed_to(P3::new(100.2, 0.0, 0.0), 8000.0);
        let digests = digest_moves(&tp, &k, 15_000.0 / 60.0, 15_000.0 / 60.0);
        let mut ends = Vec::new();
        walk_junctions(&digests, &k, |d, solution, v_in, v_out| {
            ends.push((d.accel, d.length, v_in, v_out, solution.time_s));
        });
        assert_eq!(ends.len(), 2);
        let (accel, length, v_in, v_out, time_s) = ends[1];
        let stop_speed = (2.0 * accel * length).sqrt();
        assert!(
            (v_in - stop_speed).abs() < 1e-9,
            "entry {v_in:.6} mm/s, 0.2 mm stops from {stop_speed:.6} mm/s"
        );
        assert!(v_out.abs() < 1e-12, "the program ends at rest: {v_out}");
        assert!(
            (ends[0].3 - v_in).abs() < 1e-12,
            "one junction, one speed: out {} in {v_in}",
            ends[0].3
        );
        // A constant brake from `stop_speed` to rest.
        let want = stop_speed / accel;
        assert!(
            (time_s - want).abs() < 1e-9,
            "brake time {time_s:.6} s, v / a is {want:.6} s"
        );
    }

    /// One planner, two readers: the utilization instrument plans its
    /// junctions with [`plan_junction_speeds`] too, so its achieved feed of
    /// each move is the predicted feed of that move.
    #[test]
    fn the_utilization_instrument_reads_the_planned_junction_speeds() {
        let k = fast_router();
        let tp = short_segment_zigzag(8000.0);
        let predicted = predicted_feeds_for_toolpath(&tp, &k, 15_000.0, 15_000.0);
        let report = crate::machine::kinematic_utilization::analyse_toolpath(
            &tp,
            crate::ids::ToolpathId::from_raw(1),
            &k,
            15_000.0,
            15_000.0,
            0.0,
        );
        assert_eq!(report.moves.len(), 3000);
        for m in &report.moves {
            let want = predicted
                .get(&m.move_index)
                .copied()
                .expect("the feed map has every digested move");
            assert!(
                (m.achieved_mm_min - want).abs() <= want * 1e-12,
                "move {}: the instrument reads {} mm/min, the feed map {want}",
                m.move_index,
                m.achieved_mm_min
            );
        }
    }
}
