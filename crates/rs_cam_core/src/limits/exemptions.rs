//! Feeds contract P29-3 (commit A): the one list of every exemption from a
//! limit.
//!
//! An exemption is a cut, a kind of cut or a reader that a limit does not
//! judge today. Each one is a row of [`EXEMPTIONS`]. A row is physical (it
//! names a [`Geometry`] reason), it needs a ruling, or it quotes the
//! operator ruling that keeps it. No fourth class exists.
//!
//! Each scope read in product code carries a marker comment: the word
//! `EXEMPT` with the row ids in parentheses, on the line above the read.
//! The sentry `tests/the_exemption_list_only_shrinks_p29_3.rs` holds the
//! link both ways and pins the count of rows that need a ruling. A step
//! that closes a row deletes the row and its markers, and lowers the pin.
//!
//! The row ids `P28-*` are the 34 rows of `phases/P28_limit_audit.md`; the
//! ids `M1` to `M12` are section 3.3 of `phases/P29_parts/A_cuts_and_limits.md`.
//! The other ids are named on their rows. P29-6 6d closed every row of a
//! cut group that no gate judged (`P28-22`, `P28-23`, `M2`, `M3`, `M8`,
//! the `Q10-*`, `Q4-*` and `C-*` rows): a gate now asks
//! [`super::scope`] for each group.

use super::{CutKind, EntryKind, Geometry, LimitId};

/// Who is exempt.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Who {
    /// The cuts whose facts (today: label values) hold this condition.
    Facts(&'static str),
    /// The cuts of these kinds.
    Kind(&'static [CutKind]),
    /// A cut that the generator makes and no reader reads before the
    /// simulation (`P29-3_DESIGN.md` section 2.1).
    Undeclared(&'static str),
    /// A reader that judges by its own rule.
    Reader(&'static str),
}

/// The class of an exemption.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExemptionClass {
    /// The limit has no meaning for the cut, for this geometry reason.
    Physical(Geometry),
    /// No ruling keeps it. An operator ruling closes it or makes it
    /// [`Self::Ruled`].
    NeedsRuling,
    /// An operator ruling keeps it.
    Ruled {
        /// Who ruled, and where the ruling is recorded.
        by: &'static str,
        /// The date of the ruling (`YYYY-MM-DD`).
        date: &'static str,
        /// The words of the ruling.
        text: &'static str,
    },
}

/// One exemption from one or more limits.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Exemption {
    /// The row id.
    pub id: &'static str,
    /// The limit or the rule, in words: the "Limit" column of the audit.
    /// Some rules are no [`LimitId`] (a width rule, a default cut).
    pub what: &'static str,
    /// The limits that the row exempts from; empty for a rule that is no
    /// [`LimitId`].
    pub limit: &'static [LimitId],
    /// Who is exempt.
    pub who: Who,
    /// The class.
    pub class: ExemptionClass,
    /// The files (from the crate root) that hold the scope read and its
    /// marker; empty for a cut that no reader reads.
    pub where_: &'static [&'static str],
    /// The step that closes the row, or why it stays.
    pub closes_in: &'static str,
}

/// P29-11 11-2: the geometry reason of the row `id` when its class is
/// [`ExemptionClass::Physical`], else `None` (a row that needs a ruling, a
/// ruled row, or no such row). A scope cell (`limits::scope`) whose row is
/// physical shows `CheckState::NotApplicable` with that reason; any other
/// scope cell stays `NoNumber(NotJudgedHere)` (invariant 3).
#[must_use]
pub fn physical_geometry_of(id: &str) -> Option<Geometry> {
    let row = EXEMPTIONS.iter().find(|e| e.id == id)?;
    match row.class {
        ExemptionClass::Physical(geometry) => Some(geometry),
        ExemptionClass::NeedsRuling | ExemptionClass::Ruled { .. } => None,
    }
}

/// P29-11 11-2b: THE state of a cell that `limits::scope` does not judge,
/// from the class of its row `id`: a physical row gives
/// `NotApplicable(geometry)`, any other row `NoNumber(NotJudgedHere)`. One
/// classification for both sides: the envelope cell (`feeds::envelope`,
/// `CutRow::of_cell`) and the gate cell (`row::rows_of_verdict`) call it.
#[must_use]
pub fn scope_cell_state(id: &str) -> super::CheckState {
    physical_geometry_of(id).map_or(
        super::CheckState::NoNumber(super::NoNumberReason::NotJudgedHere),
        super::CheckState::NotApplicable,
    )
}

/// The load caps of the feed modulator.
const MODULATOR_CAPS: &[LimitId] = &[
    LimitId::ChipMax,
    LimitId::ChipMin,
    LimitId::SpindlePower,
    LimitId::ToolDeflection,
    LimitId::ForceBudget,
];

const DRILL: &[CutKind] = &[CutKind::Drill];

const R2: ExemptionClass = ExemptionClass::Ruled {
    by: "operator, ruling R2 (feeds_matrix_2026-09-23/RULINGS.md)",
    date: "2026-09-23",
    text: "I want the most flexibility for the user",
};

const NR: ExemptionClass = ExemptionClass::NeedsRuling;

/// Every exemption from a limit today. See the module doc.
pub static EXEMPTIONS: [Exemption; 37] = [
    // P28: the limit audit.
    Exemption {
        id: "P28-02",
        what: "the machine force budget",
        limit: &[LimitId::ForceBudget],
        who: Who::Facts("no depth limit, finish pass: wall and surface finishes"),
        class: R2,
        where_: &["src/compute/catalog/cuts.rs", "src/tool_load/depth.rs"],
        closes_in: "stays, as a ruling",
    },
    Exemption {
        id: "P28-04",
        what: "the machine force budget",
        limit: &[LimitId::ForceBudget],
        who: Who::Facts("no depth limit, drill cycle"),
        class: ExemptionClass::Physical(Geometry::NoRadialEngagement),
        where_: &["src/compute/catalog/cuts.rs", "src/limits/scope.rs"],
        closes_in: "-",
    },
    Exemption {
        id: "P28-05",
        what: "the width rule (the most removal inside the limits)",
        limit: &[],
        who: Who::Facts("not an offset ring; the Adaptive family"),
        class: NR,
        where_: &["src/feeds/envelope.rs", "src/feeds/suggest.rs"],
        closes_in: "P29-4, or a width ruling",
    },
    Exemption {
        id: "P28-06",
        what: "the width rule",
        limit: &[],
        who: Who::Facts("finish cuts with a stepover"),
        class: NR,
        where_: &["src/feeds/envelope.rs", "src/feeds/suggest.rs"],
        closes_in: "later",
    },
    Exemption {
        id: "P28-07",
        what: "the corner coverage of an offset ring",
        limit: &[LimitId::CornerCoverage],
        who: Who::Facts("not an offset ring"),
        class: ExemptionClass::Physical(Geometry::NotAnOffsetRing),
        where_: &["src/feeds/envelope.rs", "src/feeds/suggest.rs"],
        closes_in: "-",
    },
    Exemption {
        id: "P28-08",
        what: "a width ceiling of an adaptive cut",
        limit: &[],
        who: Who::Facts("the Adaptive family: an unsourced default and a hint only"),
        class: NR,
        where_: &[
            "src/feeds/mod.rs",
            "src/compute/validate.rs",
            "src/feeds/predict.rs",
        ],
        closes_in: "ruling R2 of P29_FINDINGS.md section 7",
    },
    Exemption {
        id: "P28-09",
        what: "the move budget (a width floor)",
        limit: &[LimitId::MoveBudget],
        who: Who::Reader("ops with no move model, and ops with no stated stepover"),
        class: NR,
        where_: &["src/feeds/envelope.rs", "src/feeds/predict.rs"],
        closes_in: "later",
    },
    Exemption {
        id: "P28-10",
        what: "the spindle power as a limit (ladder, power edge, RPM limit)",
        limit: &[LimitId::SpindlePower],
        who: Who::Kind(DRILL),
        class: NR,
        where_: &[
            "src/feeds/calculator/power.rs",
            "src/feeds/calculator/spindle.rs",
            "src/feeds/calculator/close.rs",
            "src/limits/scope.rs",
        ],
        closes_in: "P29-8 (no end-cut force source)",
    },
    Exemption {
        id: "P28-13",
        what: "the spindle power, the planner width",
        limit: &[LimitId::SpindlePower],
        who: Who::Reader("the contour-parallel 3D rough reads trochoid_cap_mult (1.6)"),
        // The operator ruled on the 1.6 (Q2, P22_DESIGN.md section 9,
        // 2026-11-09): "not a magic number; choose the most correct one",
        // and to retire it. The lead kept the read for the power case
        // (P23a section 4). No operator ruling keeps the exemption.
        class: NR,
        where_: &["src/compute/catalog.rs"],
        closes_in: "later (a contour-parallel width rule)",
    },
    Exemption {
        id: "P28-14",
        what: "the pass ceiling that the planner holds",
        limit: &[],
        who: Who::Reader("the contour-parallel 3D rough holds no bound"),
        class: NR,
        where_: &["src/compute/catalog.rs"],
        closes_in: "later",
    },
    Exemption {
        id: "P28-16",
        what: "the tool deflection limit of the feed modulator",
        limit: &[LimitId::ToolDeflection],
        who: Who::Reader(
            "the feed modulator caps at 200 um; the gate and the envelope read min(leave, 200 um) \
             (P29-7 7d, lead ruling Q4)",
        ),
        class: NR,
        where_: &["src/session/compute.rs"],
        closes_in: "the modulation design step (the simulation shows the feeds that the export writes)",
    },
    Exemption {
        id: "P28-17",
        what: "the tool deflection",
        limit: &[LimitId::ToolDeflection],
        who: Who::Kind(DRILL),
        class: ExemptionClass::Physical(Geometry::NoRadialEngagement),
        where_: &["src/limits/scope.rs", "src/feeds/predict.rs"],
        closes_in: "-",
    },
    Exemption {
        id: "P28-18",
        what: "the radial chip-thinning lift",
        limit: &[LimitId::ChipMax],
        who: Who::Facts("thins_chip is the finish pass"),
        class: ExemptionClass::Ruled {
            by: "operator, P11 L1/L2 (feeds_contract_2026-11-03/STATUS.md)",
            date: "2026-11-05",
            text: "yes, as planned",
        },
        where_: &[
            "src/compute/catalog/cuts.rs",
            "src/feeds/calculator/feed.rs",
        ],
        closes_in: "stays, as a ruling",
    },
    Exemption {
        id: "P28-19",
        what: "the axial chip thinning of a ball at a shallow depth",
        limit: &[LimitId::ChipMax],
        who: Who::Reader("ball and tapered ball: observed, not applied"),
        class: NR,
        where_: &["src/feeds/calculator/feed.rs"],
        closes_in: "later",
    },
    Exemption {
        id: "P28-20",
        what: "the chip band, the rubbing floor, the vendor depth table and the vendor row depth",
        limit: &[
            LimitId::ChipMax,
            LimitId::ChipMin,
            LimitId::RubbingFloor,
            LimitId::VendorDepthTable,
            LimitId::VendorAxial,
        ],
        who: Who::Kind(DRILL),
        class: ExemptionClass::Physical(Geometry::NoRadialEngagement),
        where_: &["src/limits/scope.rs"],
        closes_in: "-",
    },
    Exemption {
        id: "P28-21",
        what: "the envelope finding of the simulation",
        limit: &[LimitId::SpindlePower],
        who: Who::Reader(
            "the envelope finding places the body group only; an entry is a different cut \
             (P29-6 ruling Q4)",
        ),
        class: NR,
        where_: &["src/compute/simulate.rs"],
        closes_in: "the modulation design step (the sample side; P29-8 changes no sample)",
    },
    Exemption {
        id: "P28-24",
        what: "the vendor depth table",
        limit: &[LimitId::VendorDepthTable],
        who: Who::Facts("a peck"),
        class: ExemptionClass::Physical(Geometry::NoRadialEngagement),
        where_: &["src/feeds/envelope.rs"],
        closes_in: "-",
    },
    Exemption {
        id: "P28-25",
        what: "the drawn vendor axial line (the rows of each cut judge every op)",
        limit: &[LimitId::VendorAxial],
        who: Who::Reader("ops whose axial envelope is NotApplied"),
        class: NR,
        where_: &[
            "src/feeds/envelope.rs",
            "src/feeds/suggest/axial_envelope.rs",
        ],
        closes_in: "later",
    },
    Exemption {
        id: "P28-26",
        what: "the cutting-feed cap arms (Step 7)",
        limit: &[LimitId::CuttingFeedCap],
        who: Who::Kind(DRILL),
        class: ExemptionClass::Physical(Geometry::NoRadialEngagement),
        where_: &["src/feeds/calculator/feed.rs"],
        closes_in: "- (the drill takes Step 9c)",
    },
    Exemption {
        id: "P28-27",
        what: "the tip plunge cap",
        limit: &[LimitId::PlungeRate],
        who: Who::Reader("flat, bull nose and V-bit tools"),
        class: NR,
        where_: &["src/tool_load/plunge_stress.rs"],
        closes_in: "later (no source)",
    },
    Exemption {
        id: "P28-28",
        what: "the plunge-entry warnings: the stability warning and the straight-plunge note",
        limit: &[],
        who: Who::Reader(
            "every family but Adaptive (the stability warning); a roughing op with no entry \
             (the straight-plunge note, `feeds::ramp::entry_notes`, P29-11 11-0)",
        ),
        class: NR,
        where_: &[
            "src/feeds/suggest/adaptive_entry.rs",
            "src/feeds/ramp.rs",
            "src/feeds/suggest/invariants.rs",
        ],
        closes_in: "later (a plunge deflection model)",
    },
    Exemption {
        id: "P28-29",
        what: "the load caps of the feed modulator",
        limit: MODULATOR_CAPS,
        who: Who::Kind(&[CutKind::LeadIn, CutKind::LeadOut]),
        class: NR,
        where_: &["src/dressup/feed_modulation.rs"],
        closes_in: "the modulation design step (P29-6 commit 6e was held, 8413af726)",
    },
    Exemption {
        id: "P28-30",
        what: "the load caps of the feed modulator",
        limit: MODULATOR_CAPS,
        who: Who::Kind(&[CutKind::Entry(EntryKind::Plunge)]),
        class: NR,
        where_: &["src/dressup/feed_modulation.rs"],
        closes_in: "the modulation design step (P29-8 gives the plunge a planned engagement; \
                    the modulator is held)",
    },
    Exemption {
        id: "P28-31",
        what: "the default cut when the operator states none",
        limit: &[],
        who: Who::Reader("one table of depth and width factors for each family and role"),
        class: NR,
        where_: &["src/feeds/mod.rs"],
        closes_in: "P27 (no source)",
    },
    Exemption {
        id: "P28-33",
        what: "the tool deflection and the chip at the tip of a V-bit",
        limit: &[LimitId::ToolDeflection, LimitId::ChipMax],
        who: Who::Reader("V-bit: a caveat, or no model"),
        class: NR,
        where_: &["src/feeds/predict.rs"],
        closes_in: "later",
    },
    // The physical half of P28 row 30 (the plunge half is P28-30).
    Exemption {
        id: "P28-30p",
        what: "the load caps of the feed modulator",
        limit: MODULATOR_CAPS,
        who: Who::Kind(&[CutKind::Drill, CutKind::EntryApproach]),
        class: ExemptionClass::Physical(Geometry::NoRadialEngagement),
        where_: &["src/dressup/feed_modulation.rs"],
        closes_in: "- (also a rapid and a retract: no cut)",
    },
    // M: the findings that P28 missed.
    Exemption {
        id: "M6",
        what: "the chip band",
        limit: &[LimitId::ChipMax, LimitId::ChipMin],
        who: Who::Reader("the vendor row is chosen by the op kind (3D Adaptive, Project Curve)"),
        class: NR,
        where_: &["src/feeds/vendor_normalize.rs"],
        closes_in: "P25 / P27",
    },
    Exemption {
        id: "M9",
        what: "the Z axis rate in the RPM choice",
        limit: &[LimitId::ZAxisRate],
        who: Who::Reader("a cut that is not a drill cycle: its plunge reads the rate"),
        class: ExemptionClass::Physical(Geometry::NoVerticalFeed),
        where_: &["src/feeds/calculator/spindle.rs"],
        closes_in: "-",
    },
    Exemption {
        id: "M10",
        what: "the planner engagement floor of the modulator",
        limit: &[],
        who: Who::Reader("by strategy and by move intent"),
        class: NR,
        where_: &["src/session/compute.rs"],
        closes_in: "later",
    },
    // S: the scope reasons. P29-2: `NoNumberReason::NoBound`. P29-11
    // 11-3 closed `S-NotJudgedHere`: the stated point is a value check.
    Exemption {
        id: "S-NoBound",
        what: "the machine force budget",
        limit: &[LimitId::ForceBudget],
        who: Who::Reader("the depth row of a finish pass (NoNumberReason::NoBound) = P28-02"),
        class: R2,
        where_: &[
            "src/compute/catalog/cuts.rs",
            "src/feeds/envelope.rs",
            "src/limits/project.rs",
            "src/limits/row.rs",
        ],
        closes_in: "stays, as P28-02",
    },
    // The finish depth gap (2026-12-07), operator ruling option A: the
    // vendor row depth judges only a cut with no force-budget depth.
    Exemption {
        id: "VD-ForceBudget",
        what: "the vendor row depth",
        limit: &[LimitId::VendorAxial],
        who: Who::Facts(
            "a cut whose depth the machine force budget sets (roughing, slots, entries)",
        ),
        class: ExemptionClass::Ruled {
            by: "operator, ruling on the finish depth gap (point 5, option A)",
            date: "2026-12-07",
            text: "judge the vendor depth only on cuts that have no force-budget depth limit",
        },
        where_: &[
            "src/feeds/planned.rs",
            "src/limits/row.rs",
            "src/tool_load/vendor_depth.rs",
        ],
        closes_in: "stays, as a ruling",
    },
    // P29-11 section 13, ruling 1 (2026-11-14): commit 11-8 is not built in
    // P29, so the gap of the sample gates has a row of its own. Check 2a
    // (2026-11-24) closed the rubbing floor: `tool_load::rubbing`.
    Exemption {
        id: "S-NoSampleGate",
        what: "the sample gate of the vendor depth table, the plunge rate and the plunge chip",
        limit: &[
            LimitId::VendorDepthTable,
            LimitId::PlungeRate,
            LimitId::PlungeChip,
        ],
        who: Who::Reader(
            "the samples after the simulation: the envelope judges each declared cut before the \
             simulation (VendorDepthTablePlanned, VerticalRatePlanned, PlungeChipPlanned), and \
             tool_load::groups::gate_of gives no gate. The plunge rate needs the Suggest \
             vertical-rate limit (VerticalRateLimit::limit_at) in the gate context, which holds \
             no Suggest result, and a ramp or a helix sample has no vertical-rate field \
             (P29-11_DESIGN.md 11.6.4)",
        ),
        class: NR,
        where_: &["src/feeds/planned.rs", "src/tool_load/groups.rs"],
        closes_in: "the modulation design step, option D-1 of P29-11_DESIGN.md 11.6.4 first",
    },
    // U: one row for each cut that no limit reads before the simulation
    // (ruling Q3). P29-7 7b declared six of them with their feed rules and
    // closed their rows. A cut that is still undeclared has no file; the
    // residual sweep names the files of its `MayOccur` filing. P29-8e: the
    // straight plunges of wanaka idx 17 under the Ramp style were
    // re-entries of the obstacle clip, not tab descents; every clip
    // re-entry now goes through the op's entry rule
    // (`compute::execute::enter_clip_reentries`). The check (c) closed the
    // row `U-TabReplunge`: every straight plunge that ships is the plunge
    // entry cut, and `LimitId::PlungeRate` judges it against
    // `VerticalRateLimit::bound` (`feeds::planned::VerticalRatePlanned`).
    // P29-8 8d (lead ruling Q5): the entry kinds of the contract that the
    // op does not configure.
    Exemption {
        id: "U-EntryFallback",
        what: "every limit as a ceiling (the entry is a value check)",
        limit: &[],
        who: Who::Kind(&[
            CutKind::Entry(EntryKind::Plunge),
            CutKind::Entry(EntryKind::Ramp),
            CutKind::Entry(EntryKind::Helix),
            CutKind::Entry(EntryKind::PeckLadder),
        ]),
        class: NR,
        where_: &["src/compute/catalog/cuts.rs"],
        closes_in: "stays open: a generation fact (a helix that has no room falls back to a \
                    ramp, a ramp with no run to a plunge); the gates judge it after the \
                    simulation",
    },
    Exemption {
        id: "U-PerimeterSweep",
        what: "every limit",
        limit: &[],
        who: Who::Undeclared(
            "the residual full-slot sweep of a geodesic 3D Adaptive level where the grow \
             refuses (a generation fact): P29-7 declares it with `Presence::MayOccur`, and no \
             limit caps it before the simulation; the gates judge it after the simulation",
        ),
        class: NR,
        where_: &["src/compute/catalog.rs", "src/compute/catalog/cuts.rs"],
        closes_in: "later (the planner feeds the sweep unlifted, or the sweep is a ceiling)",
    },
    // P29-11 11-7 narrowed `U-efficiency` (lead ruling 2 of P29-11 section
    // 13): the chip verdict reads the engaged diameter and the force
    // headroom the deflection limit of the cut; two numbers do not.
    Exemption {
        id: "U-efficiency",
        what: "the specific energy and the deflection chip ceiling of the efficiency card",
        limit: &[],
        who: Who::Reader(
            "feeds/efficiency.rs: specific_energy and force::immersion_angle(ae, D / 2) read the \
             nominal diameter (tool.diameter; the wear ratio too), and \
             deflection_chipload_ceiling_mm holds the flat EXCEEDS_BOUND_MM (200 um), not the \
             deflection limit of the cut (tool_load::deflection::exceeds_limit). The GUI card \
             reads rs_cam_viz ui/feeds/shared.rs applied_cut: a stated depth with the engaged \
             diameter of the recommendation",
        ),
        class: NR,
        where_: &["src/feeds/efficiency.rs"],
        closes_in: "the clean-up pass (the card reads the engagement of the kept cut and the \
                    deflection limit of the cut)",
    },
    // F: the facts of the cut that hold a label value (ruling Q2).
    Exemption {
        id: "F-ThinsChip",
        what: "the radial chip-thinning rule",
        limit: &[LimitId::ChipMax],
        who: Who::Facts("thins_chip is set from the family and the role"),
        class: NR,
        where_: &["src/compute/catalog/cuts.rs"],
        closes_in: "later (no geometry rule for a finish pass; P28-18 is a ruling)",
    },
    Exemption {
        id: "F-OffsetRing",
        what: "the corner coverage of an offset ring",
        limit: &[LimitId::CornerCoverage],
        who: Who::Facts("offset_ring is set from the Pocket family and the Roughing role"),
        class: NR,
        where_: &["src/compute/catalog/cuts.rs"],
        closes_in: "later (a raster width rule; P29-9 ruling Q2 (b))",
    },
];
