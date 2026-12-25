//! The series tier of a vendor row (operator ruling 2026-10-31).
//!
//! The ruling: "A specialty-series row (ZrN carving, etc.) serves only a
//! tool of that series; a generic tool uses standard rows first and falls
//! back to a specialty row only when no standard row exists." The lead's
//! rulings of the same day name the specialty series: compression,
//! downcut, the ZrN carving rows, O-flute, single flute and the chipbreaker
//! spirals (row 15 adds the Onsrud chipbreaker finishers). A standard row is a
//! plain (upcut) spiral row. The facing-bit `2_wing` rows stay unclassified:
//! only a facing tool reads them. An Onsrud series whose geometry no stored
//! text states stays standard.
//!
//! # The row's series ([`row_series`])
//!
//! 1. An entry of [`SERIES_RULES`] names the `(source_id, tool_subfamily)`
//!    pair: its series (or `None`, a standard row) and its reason. The
//!    table holds the ZrN rows (no subfamily states the coating in a
//!    form the rule below can read) and the rows whose subfamily does not
//!    state a geometry that the same vendor states elsewhere.
//! 2. Else an entry of [`ONSRUD_CATALOGUE_SERIES`] names the Onsrud series
//!    number that the subfamily starts with: the stored catalogue text
//!    states the geometry of the series.
//! 3. Else the subfamily states the geometry, in this order:
//!    `straight_flute` is [`ToolSeries::Straight`] (P24a); `compression`
//!    is [`ToolSeries::Compression`]; `roughing_` with `spiral` is
//!    [`ToolSeries::Rougher`]; `o_flute` or `o-flute` is
//!    [`ToolSeries::OFlute`]; `single_flute` is [`ToolSeries::SingleFlute`];
//!    `downcut` or `down_spiral` is [`ToolSeries::Downcut`].
//! 4. Else the row is standard (`None`).
//!
//! # The tool's series ([`ToolSeries::for_cut_direction`])
//!
//! The tool declares its geometry series through the existing
//! `ToolConfig::cut_direction`: `UpCut` is a generic tool (no series),
//! `DownCut`, `Compression` and `Straight` name their series. A straight
//! row serves only a straight tool ([`serves_only_its_own_series`]). No tool field names the
//! ZrN carving series yet: a lookup query can name it
//! (`LookupQuery::tool_subfamily = Some("zrn_carving")`), the product
//! doors do not.
//!
//! # The rank ([`series_rank`])
//!
//! The rank is 0 for the tool's own series, 1 for a standard row and 2 for
//! the other specialty rows. The score selects the row, and the rank
//! decides a tie on material and size (`vendor_lookup::prefer_series`).
//!
//! Row 15 adds one rule, a lead rule of 2026-12-24 that adds a detail to
//! the operator ruling of 2026-10-31 (`vendor_lookup::series_first`): when
//! the score selects a row of rank 2, the best row of rank 0 or 1 takes its
//! place. Limits of the rule:
//!
//! - it applies to flat end mills in the wood materials
//!   (`vendor_lookup::is_flat_end_in_wood`); other shapes and materials keep
//!   the score and the tie rule;
//! - a row that gives no chip at the tool's size (no printed chip, a
//!   refused size) takes no place, so the specialty row still serves and
//!   the rule refuses no operation. The shipped row then names the bit type
//!   that it belongs to (`vendor_lookup::VendorBand::series_fallback`).

use super::vendor_lut::{Vendor, VendorObservation};
use crate::compute::tool_config::BitCutDirection;

/// A cutter series that a generic (plain upcut spiral) end mill does not
/// have.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToolSeries {
    /// A compression spiral (up and down cut on one tool).
    Compression,
    /// A downcut spiral.
    Downcut,
    /// The Amana ZrN-coated carving series.
    ZrnCarving,
    /// An O-flute (single or double, plastics and aluminium) cutter.
    OFlute,
    /// A single-flute cutter that is not an O-flute.
    SingleFlute,
    /// A chipbreaker roughing spiral.
    Rougher,
    /// A chipbreaker finishing spiral (Onsrud 60-300 and 60-350).
    ChipbreakerFinisher,
    /// A straight-flute bit (P24a): the edge is parallel to the axis
    /// (helix 0). The one exclusive series: a straight row serves only a
    /// straight tool ([`serves_only_its_own_series`], lead ruling
    /// 2026-11-10).
    Straight,
}

impl ToolSeries {
    /// Every series.
    pub const ALL: [Self; 8] = [
        Self::Compression,
        Self::Downcut,
        Self::ZrnCarving,
        Self::OFlute,
        Self::SingleFlute,
        Self::Rougher,
        Self::ChipbreakerFinisher,
        Self::Straight,
    ];

    /// The key that a lookup query carries (`LookupQuery::tool_subfamily`).
    #[must_use]
    pub const fn key(self) -> &'static str {
        match self {
            Self::Compression => "compression",
            Self::Downcut => "downcut",
            Self::ZrnCarving => "zrn_carving",
            Self::OFlute => "o_flute",
            Self::SingleFlute => "single_flute",
            Self::Rougher => "rougher",
            Self::ChipbreakerFinisher => "chipbreaker_finisher",
            Self::Straight => "straight",
        }
    }

    /// The bit type in words, for a surface that names the series of a row.
    #[must_use]
    pub const fn bit_name(self) -> &'static str {
        match self {
            Self::Compression => "compression bit",
            Self::Downcut => "down-cut bit",
            Self::ZrnCarving => "ZrN carving bit",
            Self::OFlute => "O-flute bit",
            Self::SingleFlute => "single-flute bit",
            Self::Rougher => "chipbreaker roughing bit",
            Self::ChipbreakerFinisher => "chipbreaker finishing bit",
            Self::Straight => "straight bit",
        }
    }

    /// The series of a query key, if the key names one.
    #[must_use]
    pub fn from_key(key: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|s| s.key() == key)
    }

    /// The series that a tool's cut direction declares. `UpCut` is a
    /// generic tool.
    #[must_use]
    pub const fn for_cut_direction(direction: BitCutDirection) -> Option<Self> {
        match direction {
            BitCutDirection::UpCut => None,
            BitCutDirection::DownCut => Some(Self::Downcut),
            BitCutDirection::Compression => Some(Self::Compression),
            BitCutDirection::Straight => Some(Self::Straight),
        }
    }
}

/// One entry of [`SERIES_RULES`].
#[derive(Debug, Clone, Copy)]
pub struct SeriesRule {
    /// The row's `source_id`.
    pub source_id: &'static str,
    /// The row's `tool_subfamily`.
    pub tool_subfamily: &'static str,
    /// The series of the rows that this entry names; `None` is standard.
    pub series: Option<ToolSeries>,
    /// Why the rows have this series.
    pub reason: &'static str,
}

const ZRN_COATED: &str = "ZrN-coated carving series (operator ruling 2026-10-31: a specialty \
                          series serves only a tool of that series)";

/// The series table. A row that no entry names takes the subfamily rule
/// of [`row_series`].
pub const SERIES_RULES: &[SeriesRule] = &[
    SeriesRule {
        source_id: "amana_zrn_3d_profiling_v8",
        tool_subfamily: "zrn_2d3d_carving",
        series: Some(ToolSeries::ZrnCarving),
        reason: ZRN_COATED,
    },
    SeriesRule {
        source_id: "amana_zrn_3d_profiling_v8",
        tool_subfamily: "zrn",
        series: Some(ToolSeries::ZrnCarving),
        reason: ZRN_COATED,
    },
    SeriesRule {
        source_id: "amana_zrn_3d_profiling",
        tool_subfamily: "zrn",
        series: Some(ToolSeries::ZrnCarving),
        reason: ZRN_COATED,
    },
    SeriesRule {
        source_id: "amana_ball_nose_v7",
        tool_subfamily: "zrn",
        series: Some(ToolSeries::ZrnCarving),
        reason: "ZrN-coated ball nose rows of the v7 chart (aluminium columns); the uncoated \
                 rows of the chart are `solid_carbide`",
    },
    SeriesRule {
        source_id: "onsrud_cutting_data_recommendations",
        tool_subfamily: "zrn",
        series: Some(ToolSeries::ZrnCarving),
        reason: ZRN_COATED,
    },
    SeriesRule {
        source_id: "amana_zrn_aluminum_oflute_v13",
        tool_subfamily: "zrn_aluminum_o_flute",
        series: Some(ToolSeries::ZrnCarving),
        reason: "ZrN-coated single O-flute aluminium series",
    },
    SeriesRule {
        source_id: "amana_zrn_3d_profiling_v8",
        tool_subfamily: "zrn_2d3d_carving_tapered",
        series: None,
        reason: "the printed tip rows of the tapered ball nose: G3 ruling 2026-10-01 serves \
                 them to contour, scallop and trace; the lead kept them standard on \
                 2026-10-31",
    },
    SeriesRule {
        source_id: "amana_zrn_3d_profiling",
        tool_subfamily: "3d_profiling",
        series: None,
        reason: "the tapered ball nose rows of the ZrN 3D profiling chart: the same tapered \
                 ruling as the v8 tapered rows",
    },
    SeriesRule {
        source_id: "freud_router_bit_feed_and_speed_for_cnc_20170822",
        tool_subfamily: "carbide_tipped_straight_and_profile",
        series: Some(ToolSeries::Straight),
        reason: "the Freud table \"CARBIDE TIPPED STRAIGHT AND PROFILE BITS ONLY\" \
                 (`sources/freud_router_bit_feed_and_speed_for_cnc_20170822.txt`): a second \
                 table of the sheet, apart from the solid carbide (spiral) table",
    },
];

/// One entry of [`ONSRUD_CATALOGUE_SERIES`].
#[derive(Debug, Clone, Copy)]
pub struct CatalogueSeries {
    /// The start of the row's `tool_subfamily` (the Onsrud series number).
    pub subfamily_prefix: &'static str,
    /// The series of the rows.
    pub series: ToolSeries,
    /// What the stored catalogue text prints.
    pub reason: &'static str,
}

/// The Onsrud series whose geometry `sources/onsrud_pct19_catalog.txt`
/// prints (row 15). An Onsrud row whose subfamily starts with the series
/// number has the series, on every sheet.
pub const ONSRUD_CATALOGUE_SERIES: &[CatalogueSeries] = &[
    CatalogueSeries {
        subfamily_prefix: "60_000",
        series: ToolSeries::Rougher,
        reason: "page 49: \"High Helix Hogger\" and \"Low Helix Hogger\", three flute, \
                 \"unique scalloped cutting edge design for extremely fast machining and \
                 roughing\"",
    },
    CatalogueSeries {
        subfamily_prefix: "60_800",
        series: ToolSeries::Rougher,
        reason: "page 57: the two flute \"Rougher\"",
    },
    CatalogueSeries {
        subfamily_prefix: "60_300",
        series: ToolSeries::ChipbreakerFinisher,
        reason: "page 55: the two flute \"Chipbreaker Finisher\"",
    },
    CatalogueSeries {
        subfamily_prefix: "60_350",
        series: ToolSeries::ChipbreakerFinisher,
        reason: "page 55: the three flute \"Chipbreaker Finisher\"",
    },
    CatalogueSeries {
        subfamily_prefix: "60_200",
        series: ToolSeries::Downcut,
        reason: "page 54: the three flute \"Low Helix Finisher\", made as an upcut and as a \
                 downcut tool; the store files the series with the downcut rows \
                 (`60_200_downcut`)",
    },
];

/// Feeds contract P24a (lead ruling 2026-11-10): `true` when a row of
/// `series` is a candidate only for a tool of that series. The straight
/// flute is the one such series: a straight edge shears the whole depth at
/// once and a spiral edge slices it, so a straight-bit chip is not a value
/// for a spiral tool. Every other specialty series stays a fallback for a
/// generic tool: it serves when no standard row gives a chip ([`series_rank`]).
#[must_use]
pub const fn serves_only_its_own_series(series: ToolSeries) -> bool {
    match series {
        ToolSeries::Straight => true,
        ToolSeries::Compression
        | ToolSeries::Downcut
        | ToolSeries::ZrnCarving
        | ToolSeries::OFlute
        | ToolSeries::SingleFlute
        | ToolSeries::Rougher
        | ToolSeries::ChipbreakerFinisher => false,
    }
}

/// `true` when the query whose series key is `query_key` may read `obs`
/// under the exclusive-series rule ([`serves_only_its_own_series`]).
#[must_use]
pub fn row_admits_query(query_key: Option<&str>, obs: &VendorObservation) -> bool {
    match row_series(obs) {
        Some(series) if serves_only_its_own_series(series) => {
            query_key.is_some_and(|key| row_matches_key(key, obs))
        }
        Some(_) | None => true,
    }
}

/// The entry of [`SERIES_RULES`] that names `obs`, if any.
#[must_use]
pub fn series_rule(obs: &VendorObservation) -> Option<&'static SeriesRule> {
    SERIES_RULES.iter().find(|rule| {
        obs.source_id == rule.source_id
            && obs.tool_subfamily.as_deref() == Some(rule.tool_subfamily)
    })
}

/// The entry of [`ONSRUD_CATALOGUE_SERIES`] that names `obs`, if any.
#[must_use]
pub fn catalogue_series(obs: &VendorObservation) -> Option<&'static CatalogueSeries> {
    let subfamily = obs.tool_subfamily.as_deref()?;
    ONSRUD_CATALOGUE_SERIES.iter().find(|entry| {
        obs.source_vendor == Vendor::Onsrud && subfamily.starts_with(entry.subfamily_prefix)
    })
}

/// The series of `obs`: its [`SERIES_RULES`] entry, else its
/// [`ONSRUD_CATALOGUE_SERIES`] entry, else the geometry that its subfamily
/// states, else `None` (a standard row).
#[must_use]
pub fn row_series(obs: &VendorObservation) -> Option<ToolSeries> {
    if let Some(rule) = series_rule(obs) {
        return rule.series;
    }
    if let Some(entry) = catalogue_series(obs) {
        return Some(entry.series);
    }
    let subfamily = obs.tool_subfamily.as_deref()?;
    if subfamily.contains("straight_flute") {
        Some(ToolSeries::Straight)
    } else if subfamily.contains("compression") {
        Some(ToolSeries::Compression)
    } else if subfamily.contains("roughing_") && subfamily.contains("spiral") {
        Some(ToolSeries::Rougher)
    } else if subfamily.contains("o_flute") || subfamily.contains("o-flute") {
        Some(ToolSeries::OFlute)
    } else if subfamily.contains("single_flute") {
        Some(ToolSeries::SingleFlute)
    } else if subfamily.contains("downcut") || subfamily.contains("down_spiral") {
        Some(ToolSeries::Downcut)
    } else {
        None
    }
}

/// True when `obs` is a standard row (no specialty series).
#[must_use]
pub fn is_standard(obs: &VendorObservation) -> bool {
    row_series(obs).is_none()
}

/// The rank of a specialty row of another series than the tool's
/// ([`series_rank`]).
pub const OTHER_SPECIALTY_RANK: u8 = 2;

/// The series rank of `obs` for a query whose series key is `query_key`
/// (`LookupQuery::tool_subfamily`): 0 for a row of the tool's own series
/// (or a row whose subfamily is the key), 1 for a standard row, 2 for any
/// other specialty row. The head of this file states how a lookup reads it.
#[must_use]
pub fn series_rank(query_key: Option<&str>, obs: &VendorObservation) -> u8 {
    if query_key.is_some_and(|key| row_matches_key(key, obs)) {
        0
    } else if is_standard(obs) {
        1
    } else {
        OTHER_SPECIALTY_RANK
    }
}

/// True when the row is of the series that `key` names, or its subfamily
/// is `key`.
#[must_use]
pub fn row_matches_key(key: &str, obs: &VendorObservation) -> bool {
    obs.tool_subfamily.as_deref() == Some(key)
        || ToolSeries::from_key(key).is_some_and(|s| row_series(obs) == Some(s))
}

#[cfg(test)]
mod tests {
    #![expect(
        clippy::panic,
        reason = "test code: a panic is how a test reports a failure"
    )]
    use super::*;
    use crate::feeds::vendor_lut::VendorLut;

    fn names_zrn(obs: &VendorObservation) -> bool {
        obs.source_title.contains("ZrN")
            || obs
                .tool_subfamily
                .as_deref()
                .is_some_and(|s| s.contains("zrn"))
    }

    /// Every row that names ZrN in its source title or subfamily has an
    /// entry, so a new ZrN row cannot become standard by omission.
    #[test]
    fn every_zrn_row_is_classified() {
        let lut = VendorLut::embedded();
        let missing: Vec<_> = lut
            .observations
            .iter()
            .filter(|o| names_zrn(o) && series_rule(o).is_none())
            .map(|o| {
                format!(
                    "{} ({}, {:?})",
                    o.observation_id, o.source_id, o.tool_subfamily
                )
            })
            .collect();
        assert!(
            missing.is_empty(),
            "rows that name ZrN with no SERIES_RULES entry: {missing:?}"
        );
    }

    /// Every entry names at least one row: no dead entry.
    #[test]
    fn every_series_rule_names_a_row() {
        let lut = VendorLut::embedded();
        for rule in SERIES_RULES {
            assert!(
                lut.observations.iter().any(|o| {
                    o.source_id == rule.source_id
                        && o.tool_subfamily.as_deref() == Some(rule.tool_subfamily)
                }),
                "SERIES_RULES entry ({}, {}) names no row",
                rule.source_id,
                rule.tool_subfamily
            );
            assert!(!rule.reason.is_empty());
        }
    }

    /// Every catalogue entry names a row, and every Onsrud 60-series row has
    /// a series, so a new row of these series cannot become standard.
    #[test]
    fn the_onsrud_60_series_rows_have_the_class_of_the_catalogue() {
        let lut = VendorLut::embedded();
        for entry in ONSRUD_CATALOGUE_SERIES {
            assert!(
                lut.observations.iter().any(|o| {
                    catalogue_series(o)
                        .is_some_and(|e| e.subfamily_prefix == entry.subfamily_prefix)
                }),
                "no row for {}",
                entry.subfamily_prefix
            );
            assert!(!entry.reason.is_empty());
        }
        for o in &lut.observations {
            let sub = o.tool_subfamily.as_deref().unwrap_or("");
            if o.source_vendor == Vendor::Onsrud && sub.starts_with("60_") {
                assert!(
                    row_series(o).is_some(),
                    "{} ({sub}) reads as a standard row",
                    o.observation_id
                );
            }
            if sub == "52_200_upcut_spiral" {
                assert_eq!(row_series(o), None, "{}", o.observation_id);
            }
        }
    }

    /// The classes of the rows that the rulings name.
    #[test]
    fn the_ruled_rows_have_their_series() {
        let lut = VendorLut::embedded();
        let series_of = |id: &str| {
            let obs = lut
                .observations
                .iter()
                .find(|o| o.observation_id == id)
                .unwrap_or_else(|| panic!("row {id} is in the LUT"));
            row_series(obs)
        };
        assert_eq!(
            series_of("amana-zrn-flat-softwood-pocket-6000-2f"),
            Some(ToolSeries::ZrnCarving)
        );
        assert_eq!(
            series_of("amana-flat-softwood-pocket-6000-2f-spektra"),
            None
        );
        assert_eq!(series_of("amana-flat-softwood-pocket-6000-2f"), None);
        assert_eq!(
            series_of("onsrud-softwood-60-200-1_4-finish"),
            Some(ToolSeries::Downcut)
        );
        for obs in &lut.observations {
            let sub = obs.tool_subfamily.as_deref().unwrap_or("");
            if sub == "roughing_up_spiral" {
                assert_eq!(row_series(obs), Some(ToolSeries::Rougher));
            }
            if sub.contains("o_flute") && series_rule(obs).is_none() {
                assert_eq!(row_series(obs), Some(ToolSeries::OFlute));
            }
            if sub == "single_flute" {
                assert_eq!(row_series(obs), Some(ToolSeries::SingleFlute));
            }
            match obs.tool_subfamily.as_deref() {
                Some("zrn_2d3d_carving_tapered") => assert_eq!(row_series(obs), None),
                Some(s) if s.contains("compression") => {
                    assert_eq!(row_series(obs), Some(ToolSeries::Compression));
                }
                _ => {}
            }
        }
    }

    #[test]
    fn the_cut_direction_declares_the_series() {
        assert_eq!(ToolSeries::for_cut_direction(BitCutDirection::UpCut), None);
        assert_eq!(
            ToolSeries::for_cut_direction(BitCutDirection::DownCut),
            Some(ToolSeries::Downcut)
        );
        assert_eq!(
            ToolSeries::for_cut_direction(BitCutDirection::Compression),
            Some(ToolSeries::Compression)
        );
        for s in ToolSeries::ALL {
            assert_eq!(ToolSeries::from_key(s.key()), Some(s));
        }
    }
}
