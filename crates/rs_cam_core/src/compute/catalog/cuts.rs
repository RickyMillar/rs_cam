//! Feeds contract P29-3 (commit B): the cuts that each op declares.
//!
//! [`OperationConfig::cuts`] is the one list of the planned cuts of an op:
//! the body pass, the wider cuts that the plan makes first or holds as a
//! cap, the slot ring, the spring passes, the row connectors, the cleanup
//! cuts, the capped steps, the wall finish of a Bore, the drill cycle and
//! the entry kinds. P29-7 7b: each cut that the generator makes is in the
//! list, with its feed rule ([`DeclaredFeed`]) and its presence
//! ([`Presence`]), with one exception: the capped steps, where each op
//! declares one `FeedCapSource` of the several that its planner can write.
//! P29-8 8d: an entry is a declared cut with an engagement, a feed and a
//! presence. A ramp or a helix is a slot at its own depth
//! ([`DeclaredDepth::Own`]); the planned limits judge it as a value check,
//! never as a ceiling of the body plane. The configured kind
//! ([`ConfiguredEntry`]) is `Always`; every other kind of the op's entry
//! contract is `MayOccur` (row `U-EntryFallback`). A straight descent into
//! stock that is not the configured entry (a tab descent under the style
//! None, a clip re-entry under the style None, a ramp with no run) is the
//! plunge entry cut (P29-8e). A cut that the plan makes only where a generation fact
//! asks is [`Presence::MayOccur`]; it names a row of `limits::EXEMPTIONS`,
//! because no limit caps it before the simulation.
//!
//! `cuts()` is the one filler of the facts of a cut (`limits::CutFacts`).
//! In P29-3 each fact holds the value of today's label (rows `F-*` of the
//! exemption list); P29-4 to P29-7 replace each value with geometry.
//!
//! The readers: `feeds::planned` (P29-7 7c: every limit before the
//! simulation judges every declared cut, and the pre-sim power is the
//! largest power over them), [`CutList::full_feed_width`] (the width of
//! the Suggest lift), the depth rule of the envelope, Suggest and the feed
//! modulator, the offset-ring test of the envelope and Suggest, the
//! thinning rule of the session and Suggest doors, the slot ring of
//! `feeds::geometry::UnliftedFeed::of_slot_ring`, and (P29-5c) the body
//! width that the force-budget solve reads (`feeds::envelope` and
//! `feeds::force_budget::cap_cut_of_operation`).
//!
//! The sentry is `tests/every_op_declares_its_cuts_p29_3.rs`.

use crate::compute::tool_config::ToolConfig;
use crate::feeds::cut_load::OperatingPoint;
use crate::feeds::engagement::{EngagedDiameter, Engagement};
use crate::feeds::entry_rule::ConfiguredEntry;
use crate::feeds::envelope::CutPoint;
use crate::feeds::geometry::RadialThinning;
use crate::feeds::{CutBody, OperationFamily as FeedsOperationFamily, PassRole};
use crate::limits::{
    Cut, CutEngagement, CutFacts, CutKind, CutSource, EntryKind, FirstPassKind, Leave,
    NoEngagementModel,
};

use super::{Axial, FirstPass, OperationConfig, PlannerWidth, Radial};

/// The most cuts that one op declares (P29-7 7b: a geodesic 3D Rough
/// declares 10). A cut over the bound is not lost silently:
/// [`CutList::dropped`] names it, and the sentry holds every op fixture
/// with no dropped cut.
pub const MAX_DECLARED_CUTS: usize = 12;

/// The tool of a planned cut: what [`DeclaredCut::at`] reads to make a
/// [`Cut`]. `cuts()` reads no tool: the list of an op is the same for
/// every tool.
#[derive(Debug, Clone, Copy)]
pub struct CutContext<'a> {
    /// The tool config.
    pub tool: &'a ToolConfig,
    /// The cutting cap and the core of the built tool.
    pub body: CutBody,
}

impl<'a> CutContext<'a> {
    /// The context of `tool`, with the body of the built tool
    /// ([`CutBody::of_tool`]).
    #[must_use]
    pub fn of_tool(tool: &'a ToolConfig) -> Self {
        Self {
            tool,
            body: CutBody::of_tool(tool),
        }
    }
}

/// The width that a declared cut states.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum DeclaredWidth {
    /// A stated width (mm).
    Stated(f64),
    /// A full slot: the tool diameter. A groove declares it too (P29-5c):
    /// on a V-bit the engagement clamps the width at the cone at the depth.
    Slot,
    /// The pass ceiling `c D` of the stated stepover (`None`: not set).
    PassCeiling {
        /// The stated stepover (mm).
        stepover: Option<f64>,
    },
    /// `mult x stepover`, at most D (the unsourced `trochoid_cap_mult`).
    CapMult {
        /// The stated stepover (mm).
        stepover: Option<f64>,
        /// The multiplier.
        mult: f64,
    },
    /// The width that the scallop target `mm` gives on the tool.
    Scallop(f64),
    /// No width is stated.
    None(NoEngagementModel),
}

/// The depth that a declared cut states.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum DeclaredDepth {
    /// A stated depth (mm): a depth of the body plane.
    Stated(f64),
    /// P29-8 8d: the cut's own depth, not the body depth (an entry). The
    /// planned limits judge it as a value check, never as a ceiling of the
    /// body plane (lead ruling Q1).
    Own(OwnDepth),
    /// P29-8 8d: a straight descent (a plunge or a peck ladder entry): the
    /// axial circle of the tool at its own feed, with no side-cut depth.
    /// Only the spindle power reads it (`CutLoad`, the axial section); no
    /// side-cut limit has a model for it.
    Axial,
    /// P29-9 9a: a depth of the tool, a depth of the body plane. The tool
    /// resolves it ([`ToolDepth::mm`]); `feeds::planned::DeclaredCuts::
    /// body_depth` is the one door that reads it.
    OfTool(ToolDepth),
    /// P29-9 9b: a lower bound of the depth into the material (a Project
    /// Curve: the tip below the model surface; the stock above the surface
    /// adds to it). The setup frame resolves it ([`TipDepth::lower_bound_mm`]).
    AtLeast(TipDepth),
    /// P29-9 9c (ruling Q1 (a)): the axial stock that the earlier op leaves
    /// (a finish pass on one side). The session gives the leave
    /// (`feeds::planned::EarlierLeave`); the calculator does not read it
    /// (ruling Q3: the speeds keep the default table, row `P28-31`).
    EarlierLeave,
    /// No depth is stated, or the simulation gives it.
    None(NoEngagementModel),
}

/// P29-9 9b: the stated depth of a Project Curve tip and its direction. The
/// sign rule is `ops::project_curve::tip_depth_into_material_mm`, the rule
/// the kernel emits its Z by.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TipDepth {
    /// The stated depth (mm), signed as the op states it.
    pub depth_mm: f64,
    /// The side the curve is projected from.
    pub direction: crate::ops::project_curve::ProjectDirection,
}

impl TipDepth {
    /// The lower bound (mm) of the depth into the material, given whether
    /// the setup inverts Z (`None`: the setup is not known). `None` when
    /// the tip is on or outside the surface, or when the sign needs the
    /// setup and the setup is not known (from below).
    #[must_use]
    pub fn lower_bound_mm(self, setup_z_flipped: Option<bool>) -> Option<f64> {
        use crate::ops::project_curve::ProjectDirection;
        let flipped = match self.direction {
            // The rule does not read the setup from above.
            ProjectDirection::FromAbove => setup_z_flipped.unwrap_or(false),
            ProjectDirection::FromBelow => setup_z_flipped?,
        };
        let b = crate::ops::project_curve::tip_depth_into_material_mm(
            self.depth_mm,
            self.direction,
            flipped,
        );
        (b > 0.0).then_some(b)
    }
}

/// P29-9 9a: a depth that the tool gives. One match names every rule
/// ([`Self::mm`]): a new rule does not compile until it states its depth.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ToolDepth {
    /// The depth of a chamfer: the tip below the stock top that cuts the
    /// stated width (`ops::chamfer::chamfer_depth_mm`, the formula of the
    /// generator). The op states the width and the tip offset.
    Chamfer {
        /// The chamfer width (mm).
        width_mm: f64,
        /// The tip offset into the air (mm).
        tip_offset_mm: f64,
    },
}

impl ToolDepth {
    /// The depth (mm) on a tool of shape `hint` (P29-9 c8: the shape, so a
    /// reader that holds a built tool and a reader that holds a tool config
    /// read one rule).
    ///
    /// # Errors
    ///
    /// [`NoEngagementModel::NotAVBit`] for a chamfer on a tool that is not
    /// a V-bit (no cone gives the depth).
    pub fn mm(self, hint: crate::feeds::ToolGeometryHint) -> Result<f64, NoEngagementModel> {
        use crate::feeds::ToolGeometryHint;
        match self {
            Self::Chamfer {
                width_mm,
                tip_offset_mm,
            } => match hint {
                ToolGeometryHint::VBit {
                    included_angle,
                    tip_diameter,
                } => Ok(crate::ops::chamfer::chamfer_depth_mm(
                    width_mm,
                    tip_offset_mm,
                    crate::ops::chamfer::half_angle_of_included_deg(included_angle),
                    tip_diameter / 2.0,
                )),
                ToolGeometryHint::Flat
                | ToolGeometryHint::Ball
                | ToolGeometryHint::Bull { .. }
                | ToolGeometryHint::TaperedBall { .. } => Err(NoEngagementModel::NotAVBit),
            },
        }
    }
}

/// P29-8 8d: the own depth of a cut that is not on the body plane (an
/// entry), and the rule that gives it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct OwnDepth {
    /// The depth (mm).
    pub mm: f64,
    /// The rule that gives the depth.
    pub rule: OwnDepthRule,
}

/// The rule of an [`OwnDepth`]. One match names every rule
/// ([`Self::clause`]): a new rule does not compile until it states its
/// words for the card.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OwnDepthRule {
    /// A ramp entry: the depth per pass. The ramp takes the full material
    /// depth (operator ruling 2026-09-24), so its last lap is a slot of that
    /// depth. The worst case (lead ruling Q1b): a lap ladder engages less.
    RampDepthPerPass,
    /// A helix entry: one pitch. One lap engages one pitch at the leading
    /// edge (the Bore rule of P29-5b).
    HelixPitch,
}

impl OwnDepthRule {
    /// The rule in words, for the card and MCP.
    #[must_use]
    pub const fn clause(self) -> &'static str {
        match self {
            Self::RampDepthPerPass => "the ramp's last lap at full depth (worst case)",
            Self::HelixPitch => "one helix pitch at the leading edge",
        }
    }
}

/// The feed at which the emitter cuts a declared cut (P29-7 7b).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DeclaredFeed {
    /// The op feed (the emitter writes `feed_rate`).
    OpFeed,
    /// The op feed over the lift of the body (P23d: the slot ring,
    /// `feeds::geometry::UnliftedFeed::of_slot_ring`).
    Unlifted,
    /// A feed the planner caps on its own stock read; no number before the
    /// simulation.
    PlannerCapped,
    /// The feed of the entry rule of this entry kind (P29-8 8d: the ramp
    /// feed of a ramp or a helix, the plunge feed of the door for a plunge
    /// or a peck ladder; `ConfiguredEntry::planned_feed_mm_min`).
    EntryRule(EntryKind),
    /// The feed of the drill cycle (Step 9c).
    DrillCycle,
}

impl DeclaredFeed {
    /// The feed rule of a cut of `kind`. One match names every kind and
    /// has no wildcard arm: a new kind does not compile until it states its
    /// feed.
    #[must_use]
    pub const fn of_kind(kind: CutKind) -> Self {
        match kind {
            CutKind::Body
            | CutKind::FirstPass(_)
            | CutKind::SpringPass
            | CutKind::Cleanup(_)
            | CutKind::WallFinish
            | CutKind::LeadIn
            | CutKind::LeadOut
            | CutKind::Link
            | CutKind::DressupRelief => Self::OpFeed,
            CutKind::SlotRing => Self::Unlifted,
            CutKind::CappedStep(_) => Self::PlannerCapped,
            CutKind::Entry(kind) => Self::EntryRule(kind),
            // The air lead runs at the plunge feed of the door.
            CutKind::EntryApproach => Self::EntryRule(EntryKind::Plunge),
            CutKind::Drill => Self::DrillCycle,
        }
    }
}

/// A declared cut that the plan cuts only where a generation fact asks.
/// No limit caps it before the simulation, so it is an exemption: `row`
/// is the id of its row of `limits::EXEMPTIONS` (lead ruling Q1 of
/// P29-7). The sentry `the_exemption_list_only_shrinks_p29_3` holds the
/// link, as for a `limits::NotJudged` cell.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MayOccur {
    /// The id of the row of `EXEMPTIONS`.
    pub row: &'static str,
    /// The generation fact that asks for the cut.
    pub reason: &'static str,
}

/// Whether the plan always cuts a declared cut (P29-7 7b).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Presence {
    /// The plan cuts it wherever its rule applies (a spring pass at the
    /// final depth, a wall finish, a capped step where the planner caps):
    /// no generation fact can leave it out. The limits read it as a ceiling.
    Always,
    /// The plan cuts it only where a generation fact asks.
    MayOccur(MayOccur),
}

/// The generation fact of an entry kind that the op does not configure
/// (row `U-EntryFallback`). One match names every kind.
const fn entry_fallback_reason(kind: EntryKind) -> &'static str {
    match kind {
        EntryKind::Plunge => {
            "a ramp with no run or a helix with no room falls back to a plunge; the K1 \
             obstacle backstop re-enters by a plunge"
        }
        EntryKind::Ramp => {
            "a helix with no room falls back to a ramp at the op's own angle; a non-centre-cutting \
             tool ramps under the style None; a Pencil ramps its crease on rest stock"
        }
        EntryKind::Helix => "the contract allows a helix, and the op states another entry kind",
        EntryKind::PeckLadder => {
            "the contract allows a peck ladder, and the op states another entry kind"
        }
    }
}

/// The generation fact of the residual sweep of a geodesic 3D Rough.
const GEODESIC_SWEEP: &str =
    "the residual full-slot sweep of a geodesic level where the grow refuses";

/// One cut that an op declares before the simulation: the stated numbers,
/// the feed rule, the presence and the facts. [`Self::at`] makes the
/// [`Cut`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DeclaredCut {
    /// The kind.
    pub kind: CutKind,
    /// The width.
    pub width: DeclaredWidth,
    /// The depth.
    pub depth: DeclaredDepth,
    /// The feed rule ([`DeclaredFeed::of_kind`]).
    pub feed: DeclaredFeed,
    /// Whether the plan always cuts it.
    pub presence: Presence,
    /// The facts.
    pub facts: CutFacts,
}

impl DeclaredCut {
    /// The planned cut of this declaration on the tool of `ctx` at `point`
    /// (`None`: the feed is not known yet).
    ///
    /// The engagement:
    ///
    /// - [`CutKind::Drill`]: the straight plunge of the tool
    ///   ([`CutEngagement::axial_plunge`]).
    /// - A plunge or a peck ladder entry: the straight plunge of the tool.
    /// - A ramp or a helix entry (P29-8 8d), and every other kind: a side
    ///   cut at the stated width and depth (an entry: the slot at its own
    ///   depth), with no helix (as the calculator's power door), or no model
    ///   when one of the two is not stated. A scallop width is not stated
    ///   here.
    #[must_use]
    pub fn at(&self, ctx: &CutContext<'_>, point: Option<OperatingPoint>) -> Cut {
        Cut {
            kind: self.kind,
            engagement: self.engagement(ctx),
            point,
            source: CutSource::Planned,
            facts: self.facts,
        }
    }

    fn engagement(&self, ctx: &CutContext<'_>) -> CutEngagement {
        let hint = ctx.tool.geometry_hint();
        let d = ctx.tool.diameter;
        let side = || -> CutEngagement {
            let ae = match self.width_mm(d) {
                Ok(ae) => ae,
                Err(reason) => return CutEngagement::NoModel(reason),
            };
            let ap = match self.depth {
                DeclaredDepth::Stated(ap) => ap,
                DeclaredDepth::Own(own) => own.mm,
                DeclaredDepth::OfTool(depth) => match depth.mm(hint) {
                    Ok(ap) => ap,
                    Err(reason) => return CutEngagement::NoModel(reason),
                },
                // A lower bound needs the setup; this reader holds none.
                DeclaredDepth::AtLeast(tip) => match tip.lower_bound_mm(None) {
                    Some(ap) => ap,
                    None => {
                        return CutEngagement::NoModel(NoEngagementModel::DepthAfterSimulation);
                    }
                },
                // The earlier leave needs the session; this reader holds none.
                DeclaredDepth::EarlierLeave => {
                    return CutEngagement::NoModel(NoEngagementModel::NoStatedDepth);
                }
                // Not reached: an axial cut is the straight plunge above.
                DeclaredDepth::Axial => {
                    return CutEngagement::NoModel(NoEngagementModel::NoStatedDepth);
                }
                DeclaredDepth::None(reason) => return CutEngagement::NoModel(reason),
            };
            CutEngagement::Side(Engagement::from_cut(
                CutPoint {
                    ap_mm: ap,
                    ae_mm: ae,
                },
                hint,
                EngagedDiameter::of_hint(hint, d, ctx.body.max_cut_diameter_mm, ap),
                None,
            ))
        };
        match self.kind {
            CutKind::Drill | CutKind::Entry(EntryKind::Plunge | EntryKind::PeckLadder) => {
                CutEngagement::axial_plunge(hint, d, ctx.body.core_diameter_mm)
            }
            CutKind::Entry(EntryKind::Ramp | EntryKind::Helix)
            | CutKind::Body
            | CutKind::FirstPass(_)
            | CutKind::SpringPass
            | CutKind::WallFinish
            | CutKind::EntryApproach
            | CutKind::Cleanup(_)
            | CutKind::CappedStep(_)
            | CutKind::SlotRing
            | CutKind::LeadIn
            | CutKind::LeadOut
            | CutKind::Link
            | CutKind::DressupRelief => side(),
        }
    }

    /// The width (mm) on a tool of diameter `d`, or why none exists.
    fn width_mm(&self, d: f64) -> Result<f64, NoEngagementModel> {
        let not_stated = NoEngagementModel::NoStatedWidth;
        match self.width {
            DeclaredWidth::Stated(ae) => Ok(ae),
            DeclaredWidth::Slot => Ok(d),
            DeclaredWidth::PassCeiling { stepover } => stepover
                .map(|ae| PlannerWidth::PassCeiling.full_feed_width_mm(ae, d))
                .ok_or(not_stated),
            DeclaredWidth::CapMult { stepover, mult } => stepover
                .and_then(|ae| PlannerWidth::CapMult(mult).power_width_mm(ae, d))
                .ok_or(not_stated),
            // The scallop width needs the tool's ball radius, a rule of the
            // envelope (`axes_plan`); no reader asks for it yet (P29-9).
            DeclaredWidth::Scallop(_) => Err(not_stated),
            DeclaredWidth::None(reason) => Err(reason),
        }
    }
}

/// The cuts of one op, in the declaration order: the body, the planner
/// cap, the first slot, the slot ring, the other cuts of the op, the drill
/// cycle, then the entry kinds in the order of `EntryKind::ALL`. A fixed
/// array: no heap.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CutList {
    cuts: [Option<DeclaredCut>; MAX_DECLARED_CUTS],
    /// The kind of the first cut that the full list could not hold.
    dropped: Option<CutKind>,
    /// P29-11 L-1 (S5): the hole of the drill cycle, `Some` exactly when
    /// the list declares [`CutKind::Drill`].
    drill_hole: Option<DrillHole>,
}

/// P29-11 L-1 (S5): the hole of a drill cycle, a fact of the drill cut. The
/// envelope's peck rule reads it (`feeds::envelope`, card row 29), not the
/// op variant.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DrillHole {
    /// The bounds of the schema range of the op's `peck_depth` (the start
    /// and the end of `ParamRange::inclusive_bounds`), or `None` when the
    /// op has none.
    peck_range: Option<(f64, f64)>,
    /// The depth of the hole.
    depth: HoleDepth,
}

/// The depth of a drill hole.
#[derive(Debug, Clone, Copy, PartialEq)]
enum HoleDepth {
    /// The depth below the top that the floor states (`None`: not known).
    BelowTop(Option<f64>),
    /// Through the stock and into the spoilboard by `penetration_mm`.
    ThroughStock {
        /// The depth into the spoilboard (mm).
        penetration_mm: f64,
    },
}

impl DrillHole {
    /// The depth of the hole (mm) on a stock of thickness `stock_z`.
    /// `None` when it is not known.
    #[must_use]
    pub fn depth_mm(&self, stock_z: Option<f64>) -> Option<f64> {
        match self.depth {
            HoleDepth::BelowTop(depth) => depth,
            HoleDepth::ThroughStock { penetration_mm } => stock_z.map(|z| z + penetration_mm),
        }
    }

    /// The peck rule of the hole: `peck` under the hole and inside the
    /// schema range (`feeds::suggest::peck_for_hole`).
    #[must_use]
    pub fn peck_rule_mm(&self, peck: f64, stock_z: Option<f64>) -> f64 {
        crate::feeds::suggest::peck_in_range(
            self.peck_range.map(|(lo, hi)| lo..=hi),
            peck,
            self.depth_mm(stock_z),
        )
    }
}

/// The list holds [`MAX_DECLARED_CUTS`] cuts and has no free place.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CutListFull;

impl CutList {
    const EMPTY: Self = Self {
        cuts: [None; MAX_DECLARED_CUTS],
        dropped: None,
        drill_hole: None,
    };

    /// Adds `cut` in the first free place, or `Err(CutListFull)` when the
    /// list holds [`MAX_DECLARED_CUTS`] cuts.
    fn push(&mut self, cut: DeclaredCut) -> Result<(), CutListFull> {
        let free = self
            .cuts
            .iter_mut()
            .find(|c| c.is_none())
            .ok_or(CutListFull)?;
        *free = Some(cut);
        Ok(())
    }

    /// P29-11 L-1 (S5): the hole of the drill cycle, or `None` when the
    /// list declares no drill cycle.
    #[must_use]
    pub const fn drill_hole(&self) -> Option<DrillHole> {
        self.drill_hole
    }

    /// The kind of the first cut that the list could not hold, or `None`
    /// when it holds every cut of the op. The sentry
    /// `every_op_declares_its_cuts_p29_3` holds `None` for every op fixture.
    #[must_use]
    pub fn dropped(&self) -> Option<CutKind> {
        self.dropped
    }

    /// The declared cuts, in order.
    pub fn iter(&self) -> impl Iterator<Item = &DeclaredCut> {
        self.cuts.iter().flatten()
    }

    /// The count of declared cuts.
    #[must_use]
    pub fn len(&self) -> usize {
        self.iter().count()
    }

    /// True when the list declares no cut. Not reached: every op declares
    /// its body.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// The first cut of `kind`, if the op declares one.
    #[must_use]
    pub fn of_kind(&self, kind: CutKind) -> Option<&DeclaredCut> {
        self.iter().find(|c| c.kind == kind)
    }

    /// True when the op declares a cut of `kind`.
    #[must_use]
    pub fn declares(&self, kind: CutKind) -> bool {
        self.of_kind(kind).is_some()
    }

    /// P23a: the widest width (mm) that the planner holds at the full feed,
    /// at the stated stepover `ae` on a tool of diameter `d`: the width of
    /// the planner-cap cut ([`PlannerWidth::full_feed_width_mm`]), else
    /// `ae`. Every reader of the Suggest lift takes its width here: Step 5,
    /// the unlifted feed, the power ladder's width rung, pass 9, the
    /// efficiency figure and the load context of the gates.
    #[must_use]
    pub fn full_feed_width(&self, ae: f64, d: f64) -> f64 {
        self.planner_width().full_feed_width_mm(ae, d)
    }

    /// The planner width rule of the planner-cap cut, or
    /// [`PlannerWidth::None`] when the op declares none.
    #[must_use]
    pub fn planner_width(&self) -> PlannerWidth {
        match self.of_kind(CutKind::FirstPass(FirstPassKind::PlannerCap)) {
            Some(cap) => match cap.width {
                DeclaredWidth::PassCeiling { .. } => PlannerWidth::PassCeiling,
                DeclaredWidth::CapMult { mult, .. } => PlannerWidth::CapMult(mult),
                DeclaredWidth::Stated(_)
                | DeclaredWidth::Slot
                | DeclaredWidth::Scallop(_)
                | DeclaredWidth::None(_) => PlannerWidth::None,
            },
            None => PlannerWidth::None,
        }
    }

    /// The facts of the body pass. Every op declares its body first, so
    /// this is the facts of the first cut.
    #[must_use]
    pub fn body_facts(&self) -> CutFacts {
        match self.iter().next() {
            Some(first) => first.facts,
            // Not reached: `cuts()` declares the body of every op first.
            None => CutFacts::DRILL_CYCLE,
        }
    }
}

impl super::OperationType {
    /// P29-5 (ruling R3): the depth limit of the op's body cut, with no
    /// number. THE one filler of `limits::CutFacts::depth_rule`: it reads
    /// only the registry row (the family, the pass role and the material
    /// sides of the radial rule), so a reader with the op kind and no
    /// config reads the same limit as the cut list.
    /// `RigidityProfile::force_budget_of` adds the machine's numbers. P29-11
    /// L-1 (S4) moved the rule here from `machine/mod.rs`: a cut fact is
    /// declared in this file.
    #[must_use]
    pub fn body_depth_limit(self) -> crate::limits::DepthLimit {
        let spec = self.spec();
        depth_limit_of(
            spec.feeds_family,
            spec.feeds_pass_role,
            self.registry_entry()
                .capabilities
                .cut_rule
                .radial
                .body_sides(),
        )
    }
}

/// Feeds contract P11b2, decision L2: the radial chip-thinning rule of the
/// op's cuts, from its feeds style. A drill cycle has no radial cut; a
/// finish pass holds the band chip as its advance; every other cut thins.
/// P29-11 L-1 (S6) moved the rule here from `feeds::geometry`: a cut fact
/// is declared in this file, and a reader takes `CutFacts::thins_chip`.
const fn thins_chip_of(family: FeedsOperationFamily, role: PassRole) -> RadialThinning {
    // EXEMPT(P28-18, F-ThinsChip)
    match (family, role) {
        (FeedsOperationFamily::Drill, _) => RadialThinning::DrillCycle,
        (
            FeedsOperationFamily::Adaptive
            | FeedsOperationFamily::Pocket
            | FeedsOperationFamily::Contour
            | FeedsOperationFamily::Parallel
            | FeedsOperationFamily::Scallop
            | FeedsOperationFamily::Trace
            | FeedsOperationFamily::Face,
            PassRole::Finish,
        ) => RadialThinning::FinishPass,
        (
            FeedsOperationFamily::Adaptive
            | FeedsOperationFamily::Pocket
            | FeedsOperationFamily::Contour
            | FeedsOperationFamily::Parallel
            | FeedsOperationFamily::Scallop
            | FeedsOperationFamily::Trace
            | FeedsOperationFamily::Face,
            PassRole::Roughing | PassRole::SemiFinish,
        ) => RadialThinning::Applied,
    }
}

/// **The depth limit of one body cut, with no number.** S3 (2026-09-18),
/// P13c (O1), P29-3, P29-5.
///
/// | Family / role / sides | Limit |
/// |---|---|
/// | `Drill` | none: a drill cycle is Z-only |
/// | any other, `Roughing` | the force budget |
/// | any other, `SemiFinish` or `Finish`, `Both` | the force budget |
/// | any other, `SemiFinish` or `Finish`, `One` | none (R2) |
///
/// Feeds matrix R2 (2026-09-23): no vendor publishes an axial finishing cap
/// for wood; the deflection gate is the limit of a one-sided finish pass.
/// Ruling R3 (2026-11-11, "slot is a slot!"): a slot or a groove has
/// material on both sides, so it reads the force budget under every pass
/// role. P29-4 (ruling R1): the Adaptive family has no arm of its own.
const fn depth_limit_of(
    family: FeedsOperationFamily,
    pass_role: PassRole,
    sides: crate::limits::BodySides,
) -> crate::limits::DepthLimit {
    use crate::limits::{BodySides, DepthLimit, NoDepthLimit};
    match (family, pass_role, sides) {
        // EXEMPT(P28-04)
        (FeedsOperationFamily::Drill, _, _) => DepthLimit::NoLimit(NoDepthLimit::DrillCycle),
        (_, PassRole::Roughing, _) => DepthLimit::ForceBudget,
        // R3: a slot is a slot under every op.
        (_, PassRole::SemiFinish | PassRole::Finish, BodySides::Both) => DepthLimit::ForceBudget,
        // EXEMPT(P28-02, S-NoBound)
        (_, PassRole::SemiFinish | PassRole::Finish, BodySides::One) => {
            DepthLimit::NoLimit(NoDepthLimit::FinishPass)
        }
    }
}

impl OperationConfig {
    /// P29-11 L-1 (S5): the hole of a drill op: the schema range of its
    /// peck and the depth of its hole (a Drill: the floor below the top; a
    /// pin drill: through the stock into the spoilboard). Only the drill
    /// arm of [`Self::cuts`] calls it.
    fn drill_hole(&self) -> DrillHole {
        let peck_range =
            OperationConfig::param_range_for_type(self.op_type(), "peck_depth").map(|r| {
                let bounds = r.inclusive_bounds();
                (*bounds.start(), *bounds.end())
            });
        let depth = match self {
            OperationConfig::Drill(cfg) => HoleDepth::BelowTop(cfg.floor.depth_below_top()),
            OperationConfig::AlignmentPinDrill(cfg) => HoleDepth::ThroughStock {
                penetration_mm: cfg.spoilboard_penetration,
            },
            // Not reached: only the drill arm of `cuts()` asks.
            OperationConfig::Face(_)
            | OperationConfig::Pocket(_)
            | OperationConfig::Profile(_)
            | OperationConfig::Adaptive(_)
            | OperationConfig::VCarve(_)
            | OperationConfig::Inlay(_)
            | OperationConfig::InlayPlug(_)
            | OperationConfig::Zigzag(_)
            | OperationConfig::Trace(_)
            | OperationConfig::Bore(_)
            | OperationConfig::Chamfer(_)
            | OperationConfig::DropCutter(_)
            | OperationConfig::Adaptive3d(_)
            | OperationConfig::Waterline(_)
            | OperationConfig::Pencil(_)
            | OperationConfig::Scallop(_)
            | OperationConfig::UnifiedFinish(_)
            | OperationConfig::SteepShallow(_)
            | OperationConfig::RampFinish(_)
            | OperationConfig::SpiralFinish(_)
            | OperationConfig::RadialFinish(_)
            | OperationConfig::HorizontalFinish(_)
            | OperationConfig::ProjectCurve(_) => HoleDepth::BelowTop(None),
        };
        DrillHole { peck_range, depth }
    }
}

/// How [`OperationConfig::cuts`] declares the first slot of an op.
#[derive(Debug, Clone, Copy)]
enum FirstSlot {
    /// From the cut spec: a first pass that is a slot, or a slot cut.
    OfSpec,
    /// The slot ring of a contour Pocket, in the place of the first slot.
    Ring,
    /// A full slot that the plan cuts only where a generation fact asks.
    MayOccur(MayOccur),
}

/// The parallel rows of a raster op ([`OperationConfig::raster_rows`]).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RasterRows {
    /// The scan angle (degrees) from the X axis.
    pub angle_deg: f64,
    /// The distance (mm) between two rows.
    pub stepover_mm: f64,
}

/// The builder of one op's list. Every cut of the op takes the op's facts
/// and the feed rule of its kind.
struct Declare {
    list: CutList,
    facts: CutFacts,
}

impl Declare {
    fn cut(
        &mut self,
        kind: CutKind,
        width: DeclaredWidth,
        depth: DeclaredDepth,
        presence: Presence,
    ) {
        let cut = DeclaredCut {
            kind,
            width,
            depth,
            feed: DeclaredFeed::of_kind(kind),
            presence,
            facts: self.facts,
        };
        // The named fallback of a full list: the first cut that it could
        // not hold is kept by kind (`CutList::dropped`), not lost.
        if let Err(CutListFull) = self.list.push(cut) {
            self.list.dropped = self.list.dropped.or(Some(kind));
        }
    }

    /// A cut with no stated width and no stated depth.
    fn unstated(&mut self, kind: CutKind) {
        self.cut(
            kind,
            DeclaredWidth::None(NoEngagementModel::NoStatedWidth),
            DeclaredDepth::None(NoEngagementModel::NoStatedDepth),
            Presence::Always,
        );
    }
}

impl OperationConfig {
    /// P29-3: the cuts that this op declares before the simulation. One
    /// match names every op and has no wildcard arm: a new op does not
    /// compile until it states its cuts. Each arm states what is special
    /// to the op; the body, the planner cap and the first slot come from
    /// the op's cut spec and planner width (K1, P23a). P29-7 7b: each arm
    /// also states the spring passes, the row connectors, the cleanup cuts,
    /// the capped steps and the wall finish that its generator makes.
    ///
    /// P29-8 8d (lead ruling Q5): `entry` is the op's configured entry
    /// ([`ConfiguredEntry`]: from the toolpath's dressups, or the registry
    /// default for a reader that holds no toolpath). It sets which entry
    /// kind is `Always` and the depth of a helix entry.
    #[must_use]
    pub fn cuts(&self, entry: &ConfiguredEntry) -> CutList {
        use super::super::operation_configs::{ClearingStrategy, PocketPattern};
        use crate::adaptive::CleanupStrategy;
        use crate::adaptive3d::FeedCapSource;
        use crate::limits::CleanupKind;
        let mut declare = Declare {
            list: CutList::EMPTY,
            facts: self.label_facts(),
        };
        match self {
            // The descent is the cut. The drill door of `feeds` reads the
            // same facts (`CutFacts::DRILL_CYCLE`).
            OperationConfig::Drill(_) | OperationConfig::AlignmentPinDrill(_) => {
                declare.facts = CutFacts::DRILL_CYCLE;
                declare.list.drill_hole = Some(self.drill_hole());
                self.declare_side_cuts(&mut declare, FirstSlot::OfSpec);
                // P29-9 (ruling Q4): the drill cycle has no side-cut depth.
                declare.cut(
                    CutKind::Drill,
                    DeclaredWidth::None(NoEngagementModel::NoStatedWidth),
                    DeclaredDepth::None(NoEngagementModel::DrillCycle),
                    Presence::Always,
                );
            }
            OperationConfig::Pocket(c) => {
                match c.pattern {
                    // P23d: the first ring of each level of a contour Pocket
                    // is a full slot (`UnliftedFeed::of_slot_ring`). The
                    // ring IS the first slot: no second first-slot cut.
                    PocketPattern::Contour => self.declare_side_cuts(&mut declare, FirstSlot::Ring),
                    PocketPattern::Zigzag => {
                        self.declare_side_cuts(&mut declare, FirstSlot::OfSpec);
                        self.declare_row_connector(&mut declare);
                    }
                }
                if c.finishing_passes > 0 {
                    declare.unstated(CutKind::SpringPass);
                }
            }
            OperationConfig::Profile(c) => {
                self.declare_side_cuts(&mut declare, FirstSlot::OfSpec);
                if c.finishing_passes > 0 {
                    declare.unstated(CutKind::SpringPass);
                }
            }
            OperationConfig::Face(_) | OperationConfig::Zigzag(_) => {
                self.declare_side_cuts(&mut declare, FirstSlot::OfSpec);
                self.declare_row_connector(&mut declare);
            }
            OperationConfig::Adaptive(c) => {
                self.declare_side_cuts(&mut declare, FirstSlot::OfSpec);
                match c.cleanup_strategy {
                    CleanupStrategy::Legacy => {}
                    CleanupStrategy::ResidueMop | CleanupStrategy::ContourParallelNarrow => {
                        declare.unstated(CutKind::Cleanup(CleanupKind::ResidueMop));
                    }
                    CleanupStrategy::ContourParallelHybrid => {
                        declare.unstated(CutKind::Cleanup(CleanupKind::ContourResidue));
                    }
                }
                declare.unstated(CutKind::CappedStep(FeedCapSource::DepartureWindow));
            }
            OperationConfig::Adaptive3d(c) => {
                match c.clearing_strategy {
                    ClearingStrategy::ContourParallel => {
                        self.declare_side_cuts(&mut declare, FirstSlot::OfSpec);
                        declare.unstated(CutKind::Cleanup(CleanupKind::WaterlineSweep));
                    }
                    // P29-5b option A: the sweep runs only where the grow
                    // refuses, a generation fact. Lead ruling Q1 of P29-7:
                    // the cut is an exemption, so it names its row.
                    ClearingStrategy::GeodesicAdaptive => {
                        self.declare_side_cuts(
                            &mut declare,
                            // EXEMPT(U-PerimeterSweep)
                            FirstSlot::MayOccur(MayOccur {
                                row: "U-PerimeterSweep",
                                reason: GEODESIC_SWEEP,
                            }),
                        );
                        declare.unstated(CutKind::Cleanup(CleanupKind::WaterlineSweep));
                        declare.unstated(CutKind::Cleanup(CleanupKind::ResidueMop));
                    }
                }
                // One source stands for every cap of the planner (module doc).
                // A `DescentRate3d` move only lowers the feed of its cut, so
                // it gives no higher chip load than this one.
                declare.unstated(CutKind::CappedStep(FeedCapSource::StockRead3d));
            }
            // The finish pass of a Bore: out to the bore radius, one turn on
            // the floor, a helix up the wall (`ops::bore::bore_hole`). Its
            // width is the allowance; it states no side-cut depth.
            OperationConfig::Bore(c) => {
                self.declare_side_cuts(&mut declare, FirstSlot::OfSpec);
                if c.finish_allowance.is_finite() && c.finish_allowance > 0.0 {
                    declare.cut(
                        CutKind::WallFinish,
                        DeclaredWidth::Stated(c.finish_allowance),
                        DeclaredDepth::None(NoEngagementModel::NoStatedDepth),
                        Presence::Always,
                    );
                }
            }
            OperationConfig::VCarve(_)
            | OperationConfig::Inlay(_)
            | OperationConfig::InlayPlug(_)
            | OperationConfig::Trace(_)
            | OperationConfig::Chamfer(_)
            | OperationConfig::DropCutter(_)
            | OperationConfig::Waterline(_)
            | OperationConfig::Pencil(_)
            | OperationConfig::Scallop(_)
            | OperationConfig::UnifiedFinish(_)
            | OperationConfig::SteepShallow(_)
            | OperationConfig::RampFinish(_)
            | OperationConfig::SpiralFinish(_)
            | OperationConfig::RadialFinish(_)
            | OperationConfig::HorizontalFinish(_)
            | OperationConfig::ProjectCurve(_) => {
                self.declare_side_cuts(&mut declare, FirstSlot::OfSpec);
            }
        }
        self.declare_entries(&mut declare, entry);
        declare.list
    }

    /// P29-8 8d: the entry cuts, one per kind of the op's entry contract
    /// (`EntryContract::record_kinds`), in the order of `EntryKind::ALL`.
    ///
    /// | Kind | Width | Depth | Engagement |
    /// |---|---|---|---|
    /// | ramp | slot | own: the depth per pass ([`OwnDepthRule::RampDepthPerPass`]) | a slot at a slope |
    /// | helix | slot | own: one pitch ([`OwnDepthRule::HelixPitch`]) | a slot of depth `pitch` |
    /// | plunge, peck ladder | slot (the circle) | axial ([`DeclaredDepth::Axial`]) | the straight plunge |
    ///
    /// The configured kind is `Always` (the style None of a dressup op and
    /// a planner op with no style enter by the plunge); every other kind is
    /// `MayOccur` with the row `U-EntryFallback`. Under a ramp or helix
    /// style a clip re-entry takes the configured kind (P29-8e); a fallback
    /// plunge is the plunge cut.
    fn declare_entries(&self, declare: &mut Declare, entry: &ConfiguredEntry) {
        use super::EntryContract;
        let contract = self.op_type().registry_entry().entry;
        let always = match contract {
            EntryContract::Dressup { .. } | EntryContract::Planner { .. } => {
                Some(entry.kind().unwrap_or(EntryKind::Plunge))
            }
            EntryContract::StraightPlunge { .. } => Some(EntryKind::Plunge),
            EntryContract::DescentIsCut => None,
        };
        let body_depth = self.declared_depth();
        let no_width = DeclaredWidth::None(NoEngagementModel::NoStatedWidth);
        let no_depth = DeclaredDepth::None(NoEngagementModel::NoStatedDepth);
        // A slot at its own depth; with no own depth the entry has no
        // engagement, so it states no width either (a cut on the body plane
        // with no depth would read the body depth).
        let slot_at = |depth: DeclaredDepth| match depth {
            DeclaredDepth::Own(_) => (DeclaredWidth::Slot, depth),
            DeclaredDepth::Stated(_)
            | DeclaredDepth::Axial
            | DeclaredDepth::OfTool(_)
            | DeclaredDepth::AtLeast(_)
            | DeclaredDepth::EarlierLeave
            | DeclaredDepth::None(_) => (no_width, no_depth),
        };
        for kind in contract.record_kinds().kinds() {
            let (width, depth) = match kind {
                EntryKind::Ramp => slot_at(match body_depth {
                    DeclaredDepth::Stated(mm) => DeclaredDepth::Own(OwnDepth {
                        mm,
                        rule: OwnDepthRule::RampDepthPerPass,
                    }),
                    // The body depth is never an own depth. A depth of the
                    // tool (a chamfer) takes no ramp: its contract is a
                    // straight plunge.
                    DeclaredDepth::Own(_)
                    | DeclaredDepth::Axial
                    | DeclaredDepth::OfTool(_)
                    | DeclaredDepth::AtLeast(_)
                    | DeclaredDepth::EarlierLeave
                    | DeclaredDepth::None(_) => no_depth,
                }),
                EntryKind::Helix => {
                    let pitch = entry.helix_pitch_mm();
                    slot_at(if pitch.is_finite() && pitch > 0.0 {
                        DeclaredDepth::Own(OwnDepth {
                            mm: pitch,
                            rule: OwnDepthRule::HelixPitch,
                        })
                    } else {
                        no_depth
                    })
                }
                // The full circle of the tool, descending.
                EntryKind::Plunge | EntryKind::PeckLadder => {
                    (DeclaredWidth::Slot, DeclaredDepth::Axial)
                }
            };
            let presence = if always == Some(kind) {
                Presence::Always
            } else {
                // EXEMPT(U-EntryFallback)
                Presence::MayOccur(MayOccur {
                    row: "U-EntryFallback",
                    reason: entry_fallback_reason(kind),
                })
            };
            declare.cut(CutKind::Entry(kind), width, depth, presence);
        }
    }

    /// The body, the planner cap and the first slot of the op, in the tie
    /// order of the power cases (`feeds::planned::worst_power`: a later case wins a
    /// tie). `first_slot` says how the first slot is declared.
    fn declare_side_cuts(&self, declare: &mut Declare, first_slot: FirstSlot) {
        let spec = self.cut_spec();
        let depth = self.declared_depth();
        // P29-5c: a groove engages its whole cone on both sides, so its body
        // width is the slot width. The engagement clamps the width at the
        // cone at the depth (`EngagedDiameter::of_hint`).
        let body_width = match spec.radial {
            Radial::Width(Some(s)) => DeclaredWidth::Stated(s.mm()),
            Radial::Slot | Radial::Groove => DeclaredWidth::Slot,
            Radial::Scallop(s) => DeclaredWidth::Scallop(s.mm()),
            Radial::Width(None)
            | Radial::AngularStep(_)
            | Radial::SurfaceFollow
            | Radial::Axial => DeclaredWidth::None(NoEngagementModel::NoStatedWidth),
        };
        declare.cut(CutKind::Body, body_width, depth, Presence::Always);
        let stepover = self.stated_stepover();
        match self.planner_width() {
            PlannerWidth::None => {}
            PlannerWidth::PassCeiling => declare.cut(
                CutKind::FirstPass(FirstPassKind::PlannerCap),
                DeclaredWidth::PassCeiling { stepover },
                depth,
                Presence::Always,
            ),
            PlannerWidth::CapMult(mult) => declare.cut(
                CutKind::FirstPass(FirstPassKind::PlannerCap),
                DeclaredWidth::CapMult { stepover, mult },
                depth,
                Presence::Always,
            ),
        }
        match first_slot {
            FirstSlot::OfSpec => {
                // K7: a first pass that meets material on both sides, or a
                // radial cut that is a slot.
                if matches!(spec.first_pass, FirstPass::Slot) || matches!(spec.radial, Radial::Slot)
                {
                    declare.cut(
                        CutKind::FirstPass(FirstPassKind::Slot),
                        DeclaredWidth::Slot,
                        depth,
                        Presence::Always,
                    );
                }
            }
            FirstSlot::Ring => declare.cut(
                CutKind::SlotRing,
                DeclaredWidth::Slot,
                depth,
                Presence::Always,
            ),
            FirstSlot::MayOccur(may) => declare.cut(
                CutKind::FirstPass(FirstPassKind::Slot),
                DeclaredWidth::Slot,
                depth,
                Presence::MayOccur(may),
            ),
        }
    }

    /// The parallel rows that this op clears an area with, or `None`. The
    /// slot row stage reads it (G-ZIGZAGSLOT, `session/compute/slot_rows.rs`).
    /// `None` also where the stepover is not set. The match has no wildcard
    /// arm: a new op states its rows.
    #[must_use]
    pub fn raster_rows(&self) -> Option<RasterRows> {
        use super::super::operation_configs::PocketPattern;
        let angle_deg = match self {
            OperationConfig::Zigzag(c) => c.angle,
            OperationConfig::Pocket(c) => match c.pattern {
                PocketPattern::Zigzag => c.angle,
                PocketPattern::Contour => return None,
            },
            OperationConfig::Face(_) => crate::ops::face::FACE_ANGLE,
            // Not a raster in fresh stock: the rows of a Drop Cutter and of
            // a Horizontal finish carry no lift (`RadialThinning::FinishPass`).
            OperationConfig::Drill(_)
            | OperationConfig::AlignmentPinDrill(_)
            | OperationConfig::Profile(_)
            | OperationConfig::Adaptive(_)
            | OperationConfig::Adaptive3d(_)
            | OperationConfig::Bore(_)
            | OperationConfig::VCarve(_)
            | OperationConfig::Inlay(_)
            | OperationConfig::InlayPlug(_)
            | OperationConfig::Trace(_)
            | OperationConfig::Chamfer(_)
            | OperationConfig::DropCutter(_)
            | OperationConfig::Waterline(_)
            | OperationConfig::Pencil(_)
            | OperationConfig::Scallop(_)
            | OperationConfig::UnifiedFinish(_)
            | OperationConfig::SteepShallow(_)
            | OperationConfig::RampFinish(_)
            | OperationConfig::SpiralFinish(_)
            | OperationConfig::RadialFinish(_)
            | OperationConfig::HorizontalFinish(_)
            | OperationConfig::ProjectCurve(_) => return None,
        };
        let stepover_mm = self.stepover().filter(|s| s.is_finite() && *s > 0.0)?;
        Some(RasterRows {
            angle_deg,
            stepover_mm,
        })
    }

    /// The row connectors of a raster (Face, Zigzag, a zigzag Pocket): a
    /// fed move along the boundary, one stepover long, at the depth of the
    /// level.
    fn declare_row_connector(&self, declare: &mut Declare) {
        let width = match self.stated_stepover() {
            Some(s) => DeclaredWidth::Stated(s),
            None => DeclaredWidth::None(NoEngagementModel::NoStatedWidth),
        };
        declare.cut(
            CutKind::Link,
            width,
            self.declared_depth(),
            Presence::Always,
        );
    }

    /// The stated stepover of a stepover cut, else `None`.
    fn stated_stepover(&self) -> Option<f64> {
        match self.cut_spec().radial {
            Radial::Width(s) => s.map(|s| s.mm()),
            Radial::Slot
            | Radial::Groove
            | Radial::Scallop(_)
            | Radial::AngularStep(_)
            | Radial::SurfaceFollow
            | Radial::Axial => None,
        }
    }

    /// The depth of the op's side cuts: a depth per pass, a Z step, a
    /// one-pass depth, the surface cap or a helix pitch (one helix turn,
    /// P29-5b). P29-9 9a: a chamfer states the depth of the tool that cuts
    /// its width ([`ToolDepth::Chamfer`]); a peck is a drill cycle (ruling
    /// Q4). P29-9 9b: a surface offset states a lower bound of the depth
    /// ([`TipDepth`]); the simulation gives the depth. P29-9 9c: a finish
    /// pass on one side with no cap states the earlier op's leave
    /// ([`DeclaredDepth::EarlierLeave`]).
    fn declared_depth(&self) -> DeclaredDepth {
        let not_stated = DeclaredDepth::None(NoEngagementModel::NoStatedDepth);
        match self.cut_spec().axial {
            // P29-9 9c (ruling Q1 (a)): a finish pass on one side (the depth
            // limit `FinishPass`) with no cap cuts the stock that the
            // earlier op leaves. A groove (VCarve) follows its outline: no
            // earlier op's leave is its depth.
            Axial::Surface { max: None }
                if self.op_type().body_depth_limit()
                    == crate::limits::DepthLimit::NoLimit(
                        crate::limits::NoDepthLimit::FinishPass,
                    ) =>
            {
                DeclaredDepth::EarlierLeave
            }
            Axial::PerPass(s) | Axial::ZStep(s) | Axial::OnePass(s) | Axial::Surface { max: s } => {
                s.map_or(not_stated, |s| DeclaredDepth::Stated(s.mm()))
            }
            Axial::HelixPitch(s) => DeclaredDepth::Stated(s.mm()),
            Axial::Peck(_) => DeclaredDepth::None(NoEngagementModel::DrillCycle),
            Axial::ChamferWidth(_) => match self {
                OperationConfig::Chamfer(c) => DeclaredDepth::OfTool(c.tool_depth()),
                // Not reached: only a Chamfer states a chamfer width.
                OperationConfig::Pocket(_)
                | OperationConfig::Profile(_)
                | OperationConfig::Adaptive(_)
                | OperationConfig::VCarve(_)
                | OperationConfig::Inlay(_)
                | OperationConfig::InlayPlug(_)
                | OperationConfig::Zigzag(_)
                | OperationConfig::Trace(_)
                | OperationConfig::Drill(_)
                | OperationConfig::Bore(_)
                | OperationConfig::Face(_)
                | OperationConfig::DropCutter(_)
                | OperationConfig::Adaptive3d(_)
                | OperationConfig::Waterline(_)
                | OperationConfig::Pencil(_)
                | OperationConfig::Scallop(_)
                | OperationConfig::UnifiedFinish(_)
                | OperationConfig::SteepShallow(_)
                | OperationConfig::RampFinish(_)
                | OperationConfig::SpiralFinish(_)
                | OperationConfig::RadialFinish(_)
                | OperationConfig::HorizontalFinish(_)
                | OperationConfig::ProjectCurve(_)
                | OperationConfig::AlignmentPinDrill(_) => not_stated,
            },
            // P29-9 9b: the tip depth of a Project Curve is a lower bound
            // of the depth into the material, resolved with the setup.
            Axial::SurfaceOffset(offset) => {
                let after = DeclaredDepth::None(NoEngagementModel::DepthAfterSimulation);
                match (self, offset) {
                    (OperationConfig::ProjectCurve(c), Some(offset)) => {
                        DeclaredDepth::AtLeast(TipDepth {
                            depth_mm: offset.mm(),
                            direction: c.direction.into(),
                        })
                    }
                    (OperationConfig::ProjectCurve(_), None) => after,
                    // Not reached: only a Project Curve states an offset.
                    (
                        OperationConfig::Pocket(_)
                        | OperationConfig::Profile(_)
                        | OperationConfig::Adaptive(_)
                        | OperationConfig::VCarve(_)
                        | OperationConfig::Inlay(_)
                        | OperationConfig::InlayPlug(_)
                        | OperationConfig::Zigzag(_)
                        | OperationConfig::Trace(_)
                        | OperationConfig::Drill(_)
                        | OperationConfig::Bore(_)
                        | OperationConfig::Face(_)
                        | OperationConfig::Chamfer(_)
                        | OperationConfig::DropCutter(_)
                        | OperationConfig::Adaptive3d(_)
                        | OperationConfig::Waterline(_)
                        | OperationConfig::Pencil(_)
                        | OperationConfig::Scallop(_)
                        | OperationConfig::UnifiedFinish(_)
                        | OperationConfig::SteepShallow(_)
                        | OperationConfig::RampFinish(_)
                        | OperationConfig::SpiralFinish(_)
                        | OperationConfig::RadialFinish(_)
                        | OperationConfig::HorizontalFinish(_)
                        | OperationConfig::AlignmentPinDrill(_),
                        _,
                    ) => after,
                }
            }
        }
    }

    /// The facts of the op's cuts: today's label values, filled here only
    /// (rows `F-*` of `limits::EXEMPTIONS`).
    fn label_facts(&self) -> CutFacts {
        let (family, role) = self.feeds_style();
        CutFacts::declared(
            thins_chip_of(family, role),
            // EXEMPT(F-OffsetRing)
            family == FeedsOperationFamily::Pocket
                && role == PassRole::Roughing
                && matches!(self.cut_spec().radial, Radial::Width(_)),
            // P29-7 7d (ruling R5): the radial leave field only.
            match self.radial_stock_to_leave_mm() {
                Some(mm) if mm.is_finite() && mm > 0.0 => Leave::Mm(mm),
                Some(_) | None => Leave::None,
            },
            self.op_type().body_depth_limit(),
        )
    }
}
