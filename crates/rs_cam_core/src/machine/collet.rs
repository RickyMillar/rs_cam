//! The spindle collet system and the sourced nut tightening torque
//! (`planning/research_2026-11-24/COLLET_GRIP.md`).
//!
//! On 2026-11-23 an 18 mm cutter on a 6 mm shank turned in the collet
//! until the operator tightened the nut hard. A correctly torqued ER
//! collet holds about 50 times that cutting torque, so the cause is at the
//! machine: a nut far below its torque, a dirty or worn collet, or a 1/4"
//! collet on a 6 mm shank. The run book prints the nut torque of each tool
//! from this table, and a check of the collet bore.
//!
//! # Sources
//!
//! - The nut torque rows (Nm) come from the PreciseBits "ER Collet Torque
//!   Chart" ([`PRECISEBITS_PATH`]). Each row keeps the line of the file
//!   that prints it ([`NutTorqueRow::printed`]).
//! - The maximum, 25 % above the recommended torque, comes from the
//!   REGO-FIX ER Technical Information, Edition 9/2009, p. 14.03
//!   ([`REGO_FIX_PATH`]). The REGO-FIX tables print "ft-lbs"; the repo
//!   does not read their rows (the research note, source S6, reports unit
//!   errors in them).
//!
//! The collet system is a machine fact. It is unset by default: no
//! default has a derivation.

use serde::{Deserialize, Serialize};

/// The ER collet system of the spindle.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ColletSystem {
    Er11,
    Er16,
    Er20,
    Er25,
    Er32,
}

impl ColletSystem {
    /// Every system, in size order.
    pub const ALL: [Self; 5] = [Self::Er11, Self::Er16, Self::Er20, Self::Er25, Self::Er32];

    /// The name that every surface prints.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Er11 => "ER11",
            Self::Er16 => "ER16",
            Self::Er20 => "ER20",
            Self::Er25 => "ER25",
            Self::Er32 => "ER32",
        }
    }
}

/// The clamping nut of the collet.
///
/// PreciseBits prints one row for "Hex, Std, UM", so a hex nut and a
/// standard nut read the same row: [`Self::Standard`] covers both. A mini
/// nut has its own rows (lower torque on a small thread).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ColletNut {
    /// A standard, hex or UM nut (the source row "Hex, Std, UM").
    Standard,
    /// A mini nut (the source row "Mini").
    Mini,
}

impl ColletNut {
    /// Both nuts.
    pub const ALL: [Self; 2] = [Self::Standard, Self::Mini];

    /// The name that every surface prints.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Standard => "standard nut (hex, std, UM)",
            Self::Mini => "mini nut",
        }
    }
}

/// The collet of the spindle: the system and the nut. The machine file
/// holds it as `[collet]` (`[job.machine.collet]` in a project).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ColletSpec {
    pub system: ColletSystem,
    pub nut: ColletNut,
}

impl ColletSpec {
    /// "ER11 standard nut (hex, std, UM)".
    #[must_use]
    pub fn label(self) -> String {
        format!("{} {}", self.system.label(), self.nut.label())
    }
}

/// The source file of the nut torque rows, relative to the repo root.
pub const PRECISEBITS_PATH: &str =
    "crates/rs_cam_core/data/collet/precisebits_er_collet_torque_chart.txt";

/// The text of [`PRECISEBITS_PATH`]. A test checks each printed row in it.
pub const PRECISEBITS_TEXT: &str =
    include_str!("../../data/collet/precisebits_er_collet_torque_chart.txt");

/// The source file of the maximum-torque rule, relative to the repo root.
pub const REGO_FIX_PATH: &str =
    "crates/rs_cam_core/data/collet/rego_fix_er_technical_information_2009_p14_03.txt";

/// The text of [`REGO_FIX_PATH`].
pub const REGO_FIX_TEXT: &str =
    include_str!("../../data/collet/rego_fix_er_technical_information_2009_p14_03.txt");

/// The maximum nut torque as a factor of the recommended torque. REGO-FIX
/// p. 14.03: "The maximum torque must not be more than 25% above the
/// recommended tightening torque": 1 + 0.25 = 1.25.
pub const MAX_OVER_RECOMMENDED: f64 = 1.0 + 0.25;

/// The text of [`REGO_FIX_PATH`] that prints [`MAX_OVER_RECOMMENDED`].
pub const MAX_OVER_RECOMMENDED_PRINTED: &str = "25% above the recommended tightening";

/// The short name of the nut torque source that a run book line prints.
pub const NUT_TORQUE_SOURCE: &str = "PreciseBits ER Collet Torque Chart";

/// The short name of the maximum-torque source.
pub const MAX_TORQUE_SOURCE: &str = "REGO-FIX ER Technical Information 9/2009 p. 14.03";

/// One printed nut torque row: a system, a nut and a shank range.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct NutTorqueRow {
    pub system: ColletSystem,
    pub nut: ColletNut,
    /// The smallest shank of the row (mm), inclusive.
    pub shank_min_mm: f64,
    /// The largest shank of the row (mm), inclusive.
    pub shank_max_mm: f64,
    /// The recommended nut torque (Nm).
    pub torque_nm: f64,
    /// The line of [`PRECISEBITS_PATH`] that prints the row.
    pub printed: &'static str,
}

impl NutTorqueRow {
    /// Does the shank range of the row hold `shank_mm`?
    #[must_use]
    pub fn holds(&self, shank_mm: f64) -> bool {
        shank_mm >= self.shank_min_mm && shank_mm <= self.shank_max_mm
    }

    /// The maximum nut torque (Nm): the row times [`MAX_OVER_RECOMMENDED`].
    #[must_use]
    pub fn max_torque_nm(&self) -> f64 {
        self.torque_nm * MAX_OVER_RECOMMENDED
    }
}

const fn row(
    system: ColletSystem,
    nut: ColletNut,
    shank_min_mm: f64,
    shank_max_mm: f64,
    torque_nm: f64,
    printed: &'static str,
) -> NutTorqueRow {
    NutTorqueRow {
        system,
        nut,
        shank_min_mm,
        shank_max_mm,
        torque_nm,
        printed,
    }
}

use ColletNut::{Mini, Standard};
use ColletSystem::{Er11, Er16, Er20, Er25, Er32};

/// Every ER11-ER32 row of the PreciseBits chart. The ER8, ER40 and ER50
/// rows are not here: the model has no such system. The chart prints no
/// ER32 mini nut row. The shank ranges have gaps (for example 2.9 to
/// 3.0 mm); a shank in a gap has no row.
#[rustfmt::skip]
pub const NUT_TORQUE_ROWS: &[NutTorqueRow] = &[
    row(Er11, Standard, 1.0, 2.9, 8.0, "ER 11 | Hex, Std, UM | M14 x 0.75 | 1.0-2.9 | 0.039-0.114 | 8 | 6 | 1.0 | 2.9"),
    row(Er11, Mini, 1.0, 2.9, 8.0, "ER 11 | Mini | M13 x 0.75 | 1.0-2.9 | 0.039-0.114 | 8 | 6 | 1.0 | 2.9"),
    row(Er11, Standard, 3.0, 7.0, 24.0, "ER 11 | Hex, Std, UM | M14 x 0.75 | 3.0-7.0 | 0.118-0.256 | 24 | 18 | 3.0 | 7.0"),
    row(Er11, Mini, 3.0, 7.0, 16.0, "ER 11 | Mini | M13 x 0.75 | 3.0-7.0 | 0.118-0.256 | 16 | 12 | 3.0 | 7.0"),
    row(Er16, Standard, 1.0, 1.4, 8.0, "ER 16 | Hex, Std, UM | M22 x 1.5 | 1.0-1.4 | 0.039-0.055 | 8 | 6 | 1.0 | 1.4"),
    row(Er16, Mini, 1.0, 1.4, 8.0, "ER 16 | Mini | M19 x 1.0 | 1.0-1.4 | 0.039-0.055 | 8 | 6 | 1.0 | 1.4"),
    row(Er16, Standard, 1.5, 3.9, 20.0, "ER 16 | Hex, Std, UM | M22 x 1.5 | 1.5-3.9 | 0.059-0.154 | 20 | 15 | 1.5 | 3.9"),
    row(Er16, Mini, 1.5, 3.9, 20.0, "ER 16 | Mini | M19 x 1.0 | 1.5-3.9 | 0.059-0.154 | 20 | 15 | 1.5 | 3.9"),
    row(Er16, Standard, 4.0, 4.9, 40.0, "ER 16 | Hex, Std, UM | M22 x 1.5 | 4.0-4.9 | 0.157-0.193 | 40 | 30 | 4.0 | 4.9"),
    row(Er16, Mini, 4.0, 4.9, 24.0, "ER 16 | Mini | M19 x 1.0 | 4.0-4.9 | 0.157-0.193 | 24 | 18 | 4.0 | 4.9"),
    row(Er16, Standard, 5.0, 10.0, 56.0, "ER 16 | Hex, Std, UM | M22 x 1.5 | 5.0-10.0 | 0.197-0.394 | 56 | 41 | 5.0 | 10.0"),
    row(Er16, Mini, 5.0, 10.0, 24.0, "ER 16 | Mini | M19 x 1.0 | 5.0-10.0 | 0.197-0.394 | 24 | 18 | 5.0 | 10.0"),
    row(Er20, Standard, 1.0, 1.4, 16.0, "ER 20 | Hex, Std, UM | M25 x 1.5 | 1.0-1.4 | 0.039-0.055 | 16 | 12 | 1.0 | 1.4"),
    row(Er20, Mini, 1.0, 1.4, 16.0, "ER 20 | Mini | M24 x 1.0 | 1.0-1.4 | 0.039-0.055 | 16 | 12 | 1.0 | 1.4"),
    row(Er20, Standard, 1.5, 6.9, 32.0, "ER 20 | Hex, Std, UM | M25 x 1.5 | 1.5-6.9 | 0.059-0.272 | 32 | 24 | 1.5 | 6.9"),
    row(Er20, Mini, 1.5, 6.9, 28.0, "ER 20 | Mini | M24 x 1.0 | 1.5-6.9 | 0.059-0.272 | 28 | 21 | 1.5 | 6.9"),
    row(Er20, Standard, 7.0, 13.0, 80.0, "ER 20 | Hex, Std, UM | M25 x 1.5 | 7.0-13.0 | 0.276-0.512 | 80 | 59 | 7.0 | 13.0"),
    row(Er20, Mini, 7.0, 13.0, 28.0, "ER 20 | Mini | M24 x 1.0 | 7.0-13.0 | 0.276-0.512 | 28 | 21 | 7.0 | 13.0"),
    row(Er25, Standard, 1.0, 3.9, 24.0, "ER 25 | Hex, Std, UM | M32 x 1.5 | 1.0-3.9 | 0.039-0.154 | 24 | 18 | 1.0 | 3.9"),
    row(Er25, Mini, 1.0, 3.9, 24.0, "ER 25 | Mini | M30 x 1.0 | 1.0-3.9 | 0.039-0.154 | 24 | 18 | 1.0 | 3.9"),
    row(Er25, Standard, 4.0, 4.9, 56.0, "ER 25 | Hex, Std, UM | M32 x 1.5 | 4.0-4.9 | 0.157-0.193 | 56 | 41 | 4.0 | 4.9"),
    row(Er25, Mini, 4.0, 4.9, 32.0, "ER 25 | Mini | M30 x 1.0 | 4.0-4.9 | 0.157-0.193 | 32 | 24 | 4.0 | 4.9"),
    row(Er25, Standard, 5.0, 7.9, 80.0, "ER 25 | Hex, Std, UM | M32 x 1.5 | 5.0-7.9 | 0.196-0.311 | 80 | 59 | 5.0 | 7.9"),
    row(Er25, Mini, 5.0, 7.9, 32.0, "ER 25 | Mini | M30 x 1.0 | 5.0-7.9 | 0.196-0.311 | 32 | 24 | 5.0 | 7.9"),
    row(Er25, Standard, 8.0, 17.0, 104.0, "ER 25 | Hex, Std, UM | M32 x 1.5 | 8.0-17.0 | 0.315-0.669 | 104 | 77 | 8.0 | 17.0"),
    row(Er25, Mini, 8.0, 17.0, 32.0, "ER 25 | Mini | M30 x 1.0 | 8.0-17.0 | 0.315-0.669 | 32 | 24 | 8.0 | 17.0"),
    row(Er32, Standard, 2.0, 2.9, 24.0, "ER 32 | Hex, Std, UM | M40 x 1.5 | 2.0-2.9 | 0.078-0.114 | 24 | 18 | 2.0 | 2.9"),
    row(Er32, Standard, 3.0, 22.0, 136.0, "ER 32 | Hex, Std, UM | M40 x 1.5 | 3.0-22.0 | 0.118-0.787 | 136 | 100 | 3.0 | 22.0"),
];

/// The row of `spec` that holds `shank_mm`, or `None` when the source
/// prints none.
#[must_use]
pub fn nut_torque_row(spec: ColletSpec, shank_mm: f64) -> Option<&'static NutTorqueRow> {
    NUT_TORQUE_ROWS
        .iter()
        .find(|r| r.system == spec.system && r.nut == spec.nut && r.holds(shank_mm))
}

/// Every row that holds `shank_mm`, in table order.
pub fn rows_for_shank(shank_mm: f64) -> impl Iterator<Item = &'static NutTorqueRow> {
    NUT_TORQUE_ROWS.iter().filter(move |r| r.holds(shank_mm))
}

/// The torque lever ratio of a tool: cutter diameter / shank diameter.
///
/// Math: the cutting force F acts at the cutter radius, so the cutting
/// torque is F x D/2. The collet grips the shank at its radius d/2. For
/// the same grip, the torque that the collet must hold rises with D/d.
#[must_use]
pub fn lever_ratio(cutter_diameter_mm: f64, shank_diameter_mm: f64) -> f64 {
    cutter_diameter_mm / shank_diameter_mm
}

/// The lever ratio at which the run book prints a caution: the lead's
/// rule of 2026-11-24 (cutter diameter / shank diameter >= 2). The ratio
/// itself is math ([`lever_ratio`]); the threshold is a stated rule, not a
/// measured limit.
pub const LEVER_CAUTION_RATIO: f64 = 2.0;

/// One inch in mm (the definition of the inch).
pub const MM_PER_INCH: f64 = 25.4;

/// The imperial collet step: 1/16 in.
const IMPERIAL_STEP_MM: f64 = MM_PER_INCH / 16.0;

/// The metric shank step that the unit rule reads: 0.5 mm.
const METRIC_STEP_MM: f64 = 0.5;

/// The tolerance of the unit rule (mm). A shank is metric when it is
/// within this distance of a multiple of 0.5 mm, imperial when it is
/// within it of a multiple of 1/16 in. Between 1 and 50 mm no multiple of
/// 1/16 in is within 0.025 mm of a multiple of 0.5 mm (the nearest is
/// 9.525 mm, 0.025 mm from 9.5 mm), so 0.01 mm never gives both.
const UNIT_TOLERANCE_MM: f64 = 0.01;

/// The unit system of a shank diameter, with the nearest size of the
/// other system. [`shank_unit`] builds it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ShankUnit {
    /// A multiple of 0.5 mm. `nearest_imperial_sixteenths` is the nearest
    /// multiple of 1/16 in, in sixteenths.
    Metric { nearest_imperial_sixteenths: u32 },
    /// A multiple of 1/16 in (`sixteenths`). `nearest_metric_mm` is the
    /// nearest whole millimetre.
    Imperial {
        sixteenths: u32,
        nearest_metric_mm: u32,
    },
    /// Neither rule holds.
    Neither,
}

fn near_multiple(value: f64, step: f64) -> Option<f64> {
    let n = (value / step).round();
    ((value - n * step).abs() <= UNIT_TOLERANCE_MM && n >= 1.0).then_some(n)
}

#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "a rounded positive shank count of a few hundred at most"
)]
fn to_count(n: f64) -> u32 {
    n.max(0.0) as u32
}

/// The unit rule of a shank (math, see `UNIT_TOLERANCE_MM`).
#[must_use]
pub fn shank_unit(shank_mm: f64) -> ShankUnit {
    if !shank_mm.is_finite() || shank_mm <= 0.0 {
        return ShankUnit::Neither;
    }
    if near_multiple(shank_mm, METRIC_STEP_MM).is_some() {
        return ShankUnit::Metric {
            nearest_imperial_sixteenths: to_count((shank_mm / IMPERIAL_STEP_MM).round()),
        };
    }
    if let Some(n) = near_multiple(shank_mm, IMPERIAL_STEP_MM) {
        return ShankUnit::Imperial {
            sixteenths: to_count(n),
            nearest_metric_mm: to_count(shank_mm.round()),
        };
    }
    ShankUnit::Neither
}

/// An inch size in sixteenths as a reduced fraction: 4 -> `1/4"`,
/// 16 -> `1"`, 20 -> `1-1/4"`.
#[must_use]
pub fn inch_fraction(sixteenths: u32) -> String {
    let whole = sixteenths / 16;
    let mut num = sixteenths % 16;
    let mut den = 16;
    while num != 0 && num.is_multiple_of(2) {
        num /= 2;
        den /= 2;
    }
    match (whole, num) {
        (0, 0) => "0\"".to_owned(),
        (w, 0) => format!("{w}\""),
        (0, n) => format!("{n}/{den}\""),
        (w, n) => format!("{w}-{n}/{den}\""),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_nut_torque_row_is_printed_in_its_source() {
        assert!(!NUT_TORQUE_ROWS.is_empty());
        for r in NUT_TORQUE_ROWS {
            assert!(
                PRECISEBITS_TEXT.lines().any(|l| l == r.printed),
                "the row {:?} is not a line of {PRECISEBITS_PATH}",
                r.printed
            );
            let cells: Vec<&str> = r.printed.split(" | ").collect();
            assert_eq!(cells.len(), 9, "{}", r.printed);
            assert_eq!(
                cells.first().copied(),
                r.system
                    .label()
                    .strip_prefix("ER")
                    .map(|n| format!("ER {n}"))
                    .as_deref()
            );
            let nut = match r.nut {
                ColletNut::Standard => "Hex, Std, UM",
                ColletNut::Mini => "Mini",
            };
            assert_eq!(cells.get(1).copied(), Some(nut));
            assert_eq!(
                cells.get(3).copied(),
                Some(format!("{:.1}-{:.1}", r.shank_min_mm, r.shank_max_mm).as_str())
            );
            assert_eq!(
                cells.get(5).copied(),
                Some(format!("{}", r.torque_nm).as_str())
            );
        }
        assert!(REGO_FIX_TEXT.contains(MAX_OVER_RECOMMENDED_PRINTED));
    }

    #[test]
    fn a_6_mm_shank_reads_the_printed_rows() {
        let er11 = |nut| ColletSpec {
            system: ColletSystem::Er11,
            nut,
        };
        let t = |spec| nut_torque_row(spec, 6.0).map(|r| r.torque_nm);
        assert_eq!(t(er11(ColletNut::Standard)), Some(24.0));
        assert_eq!(t(er11(ColletNut::Mini)), Some(16.0));
        assert_eq!(
            t(ColletSpec {
                system: ColletSystem::Er20,
                nut: ColletNut::Standard
            }),
            Some(32.0)
        );
        assert_eq!(
            t(ColletSpec {
                system: ColletSystem::Er32,
                nut: ColletNut::Mini
            }),
            None
        );
        // The 80 Nm ER20 row is for 7-13 mm shanks only.
        assert!(rows_for_shank(6.0).all(|r| r.torque_nm != 80.0 || r.system != Er20));
        let max = nut_torque_row(er11(ColletNut::Standard), 6.0).map(NutTorqueRow::max_torque_nm);
        assert_eq!(max, Some(30.0));
    }

    #[test]
    fn the_unit_rule_names_metric_and_imperial_shanks() {
        assert_eq!(
            shank_unit(6.0),
            ShankUnit::Metric {
                nearest_imperial_sixteenths: 4
            }
        );
        assert_eq!(
            shank_unit(6.35),
            ShankUnit::Imperial {
                sixteenths: 4,
                nearest_metric_mm: 6
            }
        );
        assert_eq!(
            shank_unit(3.175),
            ShankUnit::Imperial {
                sixteenths: 2,
                nearest_metric_mm: 3
            }
        );
        assert_eq!(shank_unit(6.2), ShankUnit::Neither);
        assert_eq!(inch_fraction(4), "1/4\"");
        assert_eq!(inch_fraction(2), "1/8\"");
        assert_eq!(inch_fraction(16), "1\"");
        assert_eq!(inch_fraction(20), "1-1/4\"");
        // No multiple of 1/16 in between 1 and 50 mm is metric too.
        for n in 1..=31_u32 {
            let d = f64::from(n) * IMPERIAL_STEP_MM;
            assert!(
                !matches!(shank_unit(d), ShankUnit::Metric { .. }),
                "{n}/16 in reads as metric"
            );
        }
    }
}
