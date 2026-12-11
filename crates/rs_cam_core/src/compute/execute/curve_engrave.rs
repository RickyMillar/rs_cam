//! The curve and V-bit engraving family: inlay, V-carve, chamfer and
//! projected curve.
//!
//! These adapters cut along a curve rather than clearing an area, so they
//! share the V-bit half-angle read and the projected-curve chaining pass.
//! Chamfer runs on the Layered runner (`layered.rs`, W3.5): one level from
//! the tool angle, and the `LevelSkip` rest rule.
//! V-Carve runs on the height-field runner (`height_field.rs`, W6.3), on
//! the analytic V-depth field of its outlines.
//! Split out of `compute/execute.rs` (P4).

use crate::compute::catalog::{OperationConfig, OperationType, RestUse};
use crate::compute::operation_configs::{
    ProjectCurveConfig, ProjectCurveDirection, RegionOrdering,
};
use crate::finish::unified_finish::RelinkTotals;
use crate::interrupt::CancelCheck;
use crate::ops::chamfer::vbit_half_angle;
use crate::ops::project_curve::ProjectCurveParams;
use crate::polygon::Polygon2;
use crate::tool::MillingCutter;
use crate::toolpath::Toolpath;
use crate::trace::toolpath_spans::AnnotatedToolpath;
use crate::trace::transform_provenance::ReconcileSet;
use std::borrow::Cow;

use super::curve::{CurveFrame, CurveLink, CurveOp, FluteLimit, PlannedCurve, run_curve};
use super::height_field::{
    AnalyticField, HeightFieldOp, HeightQuery, NoLabel, PlanCtx, Planned, SpanRule,
    run_height_field,
};
use super::layered::{LayerCtx, LayeredOp, LevelInfo, LevelRest, ReachBand, run_layered};
use super::shared::{generated_with_cut_run_spans, with_depth_run_annotation};
use super::territory::Territory;
use super::{
    ExecutionContext, GeneratedToolpath, MeshInput, OffsetFailures, OperationError, Prepared,
};

/// Inlay adapter: the V walls of the female pocket only (ruling R2). The
/// plug is [`generate_inlay_plug`], in its own project. Cancellable: the
/// cooperative cancel closure is built by `ctx.cancel_fn()` (pinned by
/// `every_generator_polls_a_preset_cancel_flag_past_the_prologue`).
pub(crate) fn generate_inlay(
    ctx: &ExecutionContext<'_>,
    prepared: &Prepared<'_>,
    op: &OperationConfig,
) -> Result<GeneratedToolpath, OperationError> {
    let cfg = config_guard!(op, Inlay, "generate_inlay");
    let polys = prepared.regions()?.as_slice();
    let ha = vbit_half_angle(ctx.tool_cfg);
    let pocket_depth = crate::compute::not_set::required_depth(
        cfg.pocket_depth,
        op.op_type().label(),
        "pocket_depth",
    )?;
    let safe_z = ctx.heights.retract_z;
    let cancel_fn = ctx.cancel_fn();
    let mut out = Toolpath::new();
    for poly in polys {
        let tp = crate::ops::inlay::inlay_pocket_toolpath_with_cancel(
            poly,
            &crate::ops::inlay::InlayPocketParams {
                half_angle: ha,
                pocket_depth,
                floor_overlap: cfg.floor_overlap_for(ctx.tool_def.diameter()),
                floor_ridge: cfg.floor_ridge,
                tip_flat: 2.0 * crate::ops::chamfer::vbit_tip_radius(ctx.tool_cfg),
                stepover: crate::compute::not_set::required_geometry(
                    cfg.stepover,
                    op.op_type().label(),
                    "stepover",
                )?,
                feed_rate: op.cut_feeds()?.feed_rate,
                plunge_rate: op.cut_feeds()?.plunge_rate,
                safe_z,
                tolerance: cfg.tolerance,
                top_z: ctx.heights.top_z,
            },
            &cancel_fn,
        )?;
        out.moves.extend(tp.moves);
    }
    Ok(with_depth_run_annotation(
        generated_with_cut_run_spans(out, "Inlay run"),
        ctx.semantic_ctx,
    ))
}

/// Inlay plug adapter: the mirrored male plug of the whole design, on the
/// plug board of its own project (ruling R2). All polygons go to the
/// kernel at once, so one polygon is never cut as the background of
/// another. Refuses a glue gap that is not smaller than the pocket depth.
/// Cancellable as [`generate_inlay`].
pub(crate) fn generate_inlay_plug(
    ctx: &ExecutionContext<'_>,
    prepared: &Prepared<'_>,
    op: &OperationConfig,
) -> Result<GeneratedToolpath, OperationError> {
    let cfg = config_guard!(op, InlayPlug, "generate_inlay_plug");
    let polys = prepared.regions()?.as_slice();
    let ha = vbit_half_angle(ctx.tool_cfg);
    let pocket_depth = crate::compute::not_set::required_depth(
        cfg.pocket_depth,
        op.op_type().label(),
        "pocket_depth",
    )?;
    if crate::ops::inlay::plug_start_depth(pocket_depth, cfg.glue_gap) <= 0.0 {
        return Err(OperationError::InvalidParam(format!(
            "InlayPlug: glue_gap {} mm must be smaller than pocket_depth {pocket_depth} mm",
            cfg.glue_gap
        )));
    }
    let safe_z = ctx.heights.retract_z;
    let cancel_fn = ctx.cancel_fn();
    let out = crate::ops::inlay::inlay_plug_toolpath_with_cancel(
        polys,
        &crate::ops::inlay::InlayPlugParams {
            half_angle: ha,
            tip_flat: 2.0 * crate::ops::chamfer::vbit_tip_radius(ctx.tool_cfg),
            pocket_depth,
            glue_gap: cfg.glue_gap,
            proud_height: cfg.proud_height,
            outer_margin: cfg.outer_margin,
            depth_per_pass: crate::compute::not_set::required_geometry(
                cfg.depth_per_pass,
                op.op_type().label(),
                "depth_per_pass",
            )?,
            stepover: crate::compute::not_set::required_geometry(
                cfg.stepover,
                op.op_type().label(),
                "stepover",
            )?,
            feed_rate: op.cut_feeds()?.feed_rate,
            plunge_rate: op.cut_feeds()?.plunge_rate,
            safe_z,
            tolerance: cfg.tolerance,
            top_z: ctx.heights.top_z,
        },
        &cancel_fn,
    )?;
    Ok(with_depth_run_annotation(
        generated_with_cut_run_spans(out, "Inlay plug run"),
        ctx.semantic_ctx,
    ))
}

/// VCarve family adapter (W6.3): [`VCarvePass`] on the height-field runner,
/// on the analytic V-depth field of the outlines. The dispatch prologue
/// refuses a tool that is not a V-bit. The kernel polls the cancel (pinned
/// by `every_generator_polls_a_preset_cancel_flag_past_the_prologue`).
pub(crate) fn generate_vcarve(
    ctx: &ExecutionContext<'_>,
    prepared: &Prepared<'_>,
    op: &OperationConfig,
) -> Result<GeneratedToolpath, OperationError> {
    let cfg = config_guard!(op, VCarve, "generate_vcarve");
    let pass = VCarvePass {
        field: VCarveField {
            outlines: prepared.regions()?.as_slice(),
        },
        params: crate::ops::vcarve::VCarveParams {
            half_angle: vbit_half_angle(ctx.tool_cfg),
            tip_radius: crate::ops::chamfer::vbit_tip_radius(ctx.tool_cfg),
            max_depth: crate::compute::not_set::required_depth(
                cfg.max_depth,
                op.op_type().label(),
                "max_depth",
            )?,
            stepover: crate::compute::not_set::required_geometry(
                cfg.stepover,
                op.op_type().label(),
                "stepover",
            )?,
            feed_rate: op.cut_feeds()?.feed_rate,
            plunge_rate: op.cut_feeds()?.plunge_rate,
            safe_z: ctx.heights.retract_z,
            tolerance: cfg.tolerance,
            top_z: ctx.heights.top_z,
        },
    };
    run_height_field(&pass, ctx, prepared)
}

/// The domain of the V-depth field: the checked outlines. The depth at a
/// point is the height of the V-bit shape at the cone radius `dist`, the
/// distance to the outline edge, clamped to `max_depth`; the kernel
/// (`ops::vcarve`) holds that formula.
struct VCarveField<'a> {
    outlines: &'a [Polygon2],
}

impl AnalyticField for VCarveField<'_> {
    fn outlines(&self) -> &[Polygon2] {
        self.outlines
    }
}

/// The V-Carve op: the V-depth field of each outline, one outline after
/// the other in input order. The territory XY is `ClipAfter`: the field
/// domain is the outline itself.
struct VCarvePass<'a> {
    field: VCarveField<'a>,
    params: crate::ops::vcarve::VCarveParams,
}

impl HeightFieldOp for VCarvePass<'_> {
    type Annotation = NoLabel;
    type Report = ();

    fn op_type(&self) -> OperationType {
        OperationType::VCarve
    }

    fn query<'q>(
        &'q self,
        _ctx: &'q ExecutionContext<'_>,
        _prepared: &'q Prepared<'_>,
    ) -> Result<HeightQuery<'q>, OperationError> {
        Ok(HeightQuery::Analytic(&self.field))
    }

    fn span_rule(&self) -> SpanRule {
        SpanRule::CutRuns("V-carve run")
    }

    fn plan(
        &self,
        query: HeightQuery<'_>,
        _territory: &Territory<'_>,
        pctx: &PlanCtx<'_>,
    ) -> Result<Planned<NoLabel, ()>, OperationError> {
        let field = query.analytic(self.op_type())?;
        let mut combined = Toolpath::new();
        for outline in field.outlines() {
            let tp = crate::ops::vcarve::vcarve_toolpath_with_cancel(
                outline,
                &self.params,
                pctx.cancel,
            )?;
            combined.moves.extend(tp.moves);
        }
        Ok(Planned::new(combined, ()))
    }
}

/// Chamfer family adapter (W3.5): [`ChamferPass`] on the Layered runner.
/// The ladder is one level, `top_z - (w + t) / tan(a)`, from the tool angle
/// and not from the heights. R-C / F21 (operator ruling 2026-10-23): each
/// outline has its own top ([`ChamferInput::top_z`]): a convex top edge of
/// a STEP model cuts from its own Z, a mesh face from its own plane under
/// an auto top, and a drawing area from the op Top Z, as before. The
/// dispatch prologue refuses a tool that is not a V-bit, and checks the
/// cancel flag ahead of the polygon and V-bit refusals (W2.2). The kernel
/// has no cancel of its own; the runner polls the cancel before each
/// (outline, level), which is one poll per outline here, as before
/// (pinned by `every_generator_polls_a_preset_cancel_flag_past_the_prologue`).
pub(crate) fn generate_chamfer(
    ctx: &ExecutionContext<'_>,
    prepared: &Prepared<'_>,
    op: &OperationConfig,
) -> Result<GeneratedToolpath, OperationError> {
    let cfg = config_guard!(op, Chamfer, "generate_chamfer");
    let pass = ChamferPass {
        rest_use: op.capabilities().rest_use,
        top_pinned: ctx.heights.top_pinned,
        params: crate::ops::chamfer::ChamferParams {
            chamfer_width: cfg.chamfer_width,
            tip_offset: cfg.tip_offset,
            tool_half_angle: vbit_half_angle(ctx.tool_cfg),
            tool_tip_radius: crate::ops::chamfer::vbit_tip_radius(ctx.tool_cfg),
            side: cfg.side,
            feed_rate: op.cut_feeds()?.feed_rate,
            plunge_rate: op.cut_feeds()?.plunge_rate,
            safe_z: ctx.heights.retract_z,
            top_z: ctx.heights.top_z,
        },
    };
    // Lead ruling 3: a bevel narrower than the tip face is a finding,
    // never a refusal. The op has no finding type for it (open point in
    // `VBIT_FLAT_TIP_REPORT.md`), so the adapter warns.
    if pass.params.tool_tip_radius > 0.0 && crate::ops::chamfer::chamfer_depth(&pass.params) <= 0.0
    {
        crate::tool::warn_bevel_inside_the_tip(
            "Chamfer",
            pass.params.tool_tip_radius,
            pass.params.chamfer_width,
            pass.params.tip_offset,
        );
    }
    run_layered(&pass, ctx, prepared)
}

/// One outline of the Chamfer (R-C): a closed area of a drawing or a mesh
/// face, or a convex top edge of a STEP model.
#[derive(Debug, Clone)]
pub(crate) struct ChamferInput {
    /// The area outline or the edge line (closed or open).
    outline: Polygon2,
    /// The Z the bevel starts from: the Z of a model edge, or the plane of
    /// a mesh face under an auto top. `None`: the op Top Z (a drawing
    /// area, or any area under a pinned top).
    top_z: Option<f64>,
    /// The side of the material that the model states, or `None` for an
    /// area (the `side` dial decides).
    material: Option<crate::selection::EdgeMaterial>,
}

impl super::layered::LayerInput for ChamferInput {
    fn outline(&self) -> Option<&Polygon2> {
        Some(&self.outline)
    }

    /// An area of the op Top Z with the `side` dial: a rest clip piece or
    /// a plain polygon list.
    fn from_polygons<'p>(polygons: Cow<'p, [Polygon2]>) -> Cow<'p, [Self]>
    where
        Self: 'p,
    {
        Cow::Owned(
            polygons
                .iter()
                .map(|outline| Self {
                    outline: outline.clone(),
                    top_z: None,
                    material: None,
                })
                .collect(),
        )
    }
}

/// The tool-centre lines of one Chamfer outline: the closed rings (with
/// their material side) and the open paths of a model edge chain.
pub(crate) struct ChamferGeometry {
    rings: Vec<crate::toolpath::MaterialRing>,
    open: Vec<Vec<crate::geo::P2>>,
}

/// The Chamfer op: the tip rings of each outline (the W1.3b side rule,
/// `ops::chamfer::chamfer_rings_reported`), or the tip line of each convex
/// top model edge (`ops::chamfer::chamfer_edge_reported`, R-C), cut at the
/// one level the tool angle gives below the top of that outline.
struct ChamferPass {
    rest_use: RestUse,
    /// True when the Top Z is pinned: a drawing area or a mesh face then
    /// cuts from it. A model edge always cuts from its own Z.
    top_pinned: bool,
    params: crate::ops::chamfer::ChamferParams,
}

impl ChamferPass {
    /// The cone radius (mm) at `top_z`: `depth · tan(a) = w + t`.
    fn cone_radius_at_top(&self) -> f64 {
        self.params.chamfer_width + self.params.tip_offset
    }
}

impl LayeredOp for ChamferPass {
    type Input = ChamferInput;
    type Geometry = ChamferGeometry;
    type Report = OffsetFailures;

    /// One level, so the order of the outlines is the order of the cuts in
    /// both modes. Chamfer has no ordering option.
    fn region_ordering(&self) -> RegionOrdering {
        RegionOrdering::ByArea
    }

    /// `LevelSkip`, as Profile: a chamfer whose edge a prior op removed
    /// skips its level, and a chamfer is never clipped, because a clipped
    /// ring starts and ends its bevel in the middle of an edge. With one
    /// level, the skip is the whole outline or nothing.
    fn rest_use(&self) -> RestUse {
        self.rest_use
    }

    /// The tip rings and paths and the cone radius at `top_z`. The cone
    /// removes material only within `w + t` of a tip line, between the
    /// level and `top_z` (`ops/chamfer.rs`, the geometry of
    /// `chamfer_toolpath`). The V-bit radius would read material at the
    /// full flute height, which the bevel never cuts.
    fn reach_band(&self, geometry: &Self::Geometry, _tool_radius: f64) -> ReachBand {
        ReachBand {
            rings: geometry
                .rings
                .iter()
                .map(|ring| ring.points.clone())
                .collect(),
            open: geometry.open.clone(),
            half_width: self.cone_radius_at_top(),
        }
    }

    /// The drawing areas (each with the op Top Z, or the plane of a mesh
    /// face under an auto top), then the convex top model edges (each at
    /// its own Z, with its material side), R-C.
    fn outlines<'p>(
        &'p self,
        prepared: &'p Prepared<'p>,
    ) -> Result<Cow<'p, [Self::Input]>, OperationError>
    where
        Self::Input: 'p,
    {
        let edges = prepared.edges()?;
        let regions = edges.regions();
        let areas = regions
            .as_slice()
            .iter()
            .enumerate()
            .map(|(i, outline)| ChamferInput {
                outline: outline.clone(),
                top_z: if self.top_pinned {
                    None
                } else {
                    regions.plane_z(i)
                },
                material: None,
            });
        let lines = edges.lines().iter().map(|line| ChamferInput {
            outline: line.line.clone(),
            top_z: Some(line.z),
            material: Some(line.material),
        });
        Ok(Cow::Owned(areas.chain(lines).collect()))
    }

    /// One level: the tip at `top_z - (w + t) / tan(a)`. The catalogue
    /// gives Chamfer no `cutting_levels`, and the heights' depth is not its
    /// depth.
    fn ladder(&self, _ctx: &ExecutionContext<'_>) -> Result<Vec<f64>, OperationError> {
        Ok(vec![
            self.params.top_z - crate::ops::chamfer::chamfer_depth(&self.params),
        ])
    }

    /// F21: one level per outline, below the top of THAT outline. `None`
    /// when no outline has its own top (a drawing): the one ladder of
    /// [`Self::ladder`] then serves every outline, as before R-C.
    fn outline_ladders(&self, outlines: &[Self::Input]) -> Option<Vec<Vec<f64>>> {
        if outlines.iter().all(|o| o.top_z.is_none()) {
            return None;
        }
        let depth = crate::ops::chamfer::chamfer_depth(&self.params);
        Some(
            outlines
                .iter()
                .map(|o| vec![o.top_z.unwrap_or(self.params.top_z) - depth])
                .collect(),
        )
    }

    fn prepare(
        &self,
        region: &[Self::Input],
        _layer: &LayerCtx<'_, Self::Input>,
    ) -> Result<(Self::Geometry, Self::Report), OperationError> {
        let mut geometry = ChamferGeometry {
            rings: Vec::new(),
            open: Vec::new(),
        };
        let mut failures = 0;
        for piece in region {
            match piece.material {
                None => {
                    let (rings, piece_failures) =
                        crate::ops::chamfer::chamfer_rings_reported(&piece.outline, &self.params);
                    failures += piece_failures;
                    geometry.rings.extend(rings);
                }
                Some(material) => {
                    let (rings, open, piece_failures) = crate::ops::chamfer::chamfer_edge_reported(
                        &piece.outline,
                        material,
                        &self.params,
                    );
                    failures += piece_failures;
                    geometry.rings.extend(rings);
                    geometry.open.extend(open);
                }
            }
        }
        Ok((geometry, OffsetFailures(failures)))
    }

    fn emit_level(
        &self,
        geometry: &Self::Geometry,
        level: LevelInfo,
        _rest: &LevelRest<'_>,
        _cancel: &dyn CancelCheck,
    ) -> Result<crate::toolpath::SidedToolpath, OperationError> {
        let mut tp =
            crate::ops::chamfer::chamfer_rings_at_z(&geometry.rings, level.z, &self.params);
        tp.append(crate::ops::chamfer::chamfer_open_at_z(
            &geometry.open,
            level.z,
            &self.params,
        ));
        Ok(tp)
    }

    /// One cut run per ring, labelled "Chamfer run", as before W3.5.
    fn spans(&self, toolpath: Toolpath, _levels: &[f64]) -> GeneratedToolpath {
        generated_with_cut_run_spans(toolpath, "Chamfer run")
    }
}

/// ProjectCurve family adapter (W6.5: the Curve shape, `curve.rs`). The
/// runner owns the frame, the query, the loop, the link inputs, the
/// engagement guard and the spans; [`ProjectCurveOp`] owns the kernel
/// params and its link body.
pub(crate) fn generate_project_curve(
    ctx: &ExecutionContext<'_>,
    prepared: &Prepared<'_>,
    op: &OperationConfig,
) -> Result<GeneratedToolpath, OperationError> {
    let cfg = config_guard!(op, ProjectCurve, "generate_project_curve");
    let project_op = ProjectCurveOp {
        cfg,
        depth: crate::compute::not_set::required_depth(cfg.depth, op.op_type().label(), "depth")?,
        feed_rate: op.cut_feeds()?.feed_rate,
        plunge_rate: op.cut_feeds()?.plunge_rate,
        safe_z: ctx.heights.retract_z,
        tool_radius: ctx.tool_def.radius(),
    };
    run_curve(&project_op, ctx, prepared)
}

/// The Project Curve op: the config and the resolved rates of one run.
struct ProjectCurveOp<'a> {
    cfg: &'a ProjectCurveConfig,
    /// The set depth (S11: the adapter refuses an unset one).
    depth: f64,
    feed_rate: f64,
    plunge_rate: f64,
    safe_z: f64,
    tool_radius: f64,
}

impl ProjectCurveOp<'_> {
    /// The kernel params in `frame`.
    fn kernel_params(&self, frame: CurveFrame) -> ProjectCurveParams {
        ProjectCurveParams {
            depth: self.depth,
            point_spacing: self.cfg.point_spacing,
            feed_rate: self.feed_rate,
            plunge_rate: self.plunge_rate,
            safe_z: self.safe_z,
            direction: self.cfg.direction.into(),
            tool_radius: self.tool_radius,
            side: self.cfg.side.into(),
            projection: self.cfg.projection.into(),
            setup_z_flipped: frame.z_flipped,
        }
    }
}

impl CurveOp for ProjectCurveOp<'_> {
    const SPAN_LABEL: &'static str = "Projected curve";

    fn commanded_depth_mm(&self) -> f64 {
        self.depth
    }

    fn plan(
        &self,
        curve: &Polygon2,
        query: HeightQuery<'_>,
        frame: CurveFrame,
        cancel: &dyn CancelCheck,
    ) -> Result<PlannedCurve, OperationError> {
        let (MeshInput { mesh, index }, cutter) = query.mesh(OperationType::ProjectCurve)?;
        let params = self.kernel_params(frame);
        let project = |curve: &Polygon2| {
            crate::ops::project_curve::project_curve_toolpath_with_cancel(
                curve, mesh, index, cutter, &params, cancel,
            )
        };
        // No lateral offset (no key, or 0): the curve itself, as before.
        let offset = self.cfg.lateral_offset.unwrap_or(0.0);
        if offset.abs() <= 0.0 {
            return Ok(PlannedCurve {
                toolpath: project(curve)?,
                notes: Vec::new(),
                offset_failures: None,
            });
        }
        // P35 F: the curve moves in XY before the projection, so the tip Z
        // of each sample is the projection at the moved position.
        let moved = crate::ops::project_curve::lateral_curves(curve, offset, frame.z_flipped);
        let mut toolpath = Toolpath::new();
        for piece in &moved.curves {
            toolpath.moves.extend(project(piece)?.moves);
        }
        Ok(PlannedCurve {
            toolpath,
            notes: moved.notes,
            offset_failures: Some(moved.failures),
        })
    }

    /// P35 G: `keep_within_flute_length`. The kernel puts its samples at
    /// most `point_spacing` apart.
    fn flute_limit(&self) -> Option<FluteLimit> {
        self.cfg.keep_within_flute_length.then_some(FluteLimit {
            sample_spacing_mm: self.cfg.point_spacing,
        })
    }

    /// P33: the depth ladder (`depth_per_pass`). With no key the op has
    /// one pass, the planned path.
    fn passes(
        &self,
        planned: Toolpath,
        top: crate::ops::project_curve::LadderTop,
        frame: CurveFrame,
    ) -> Vec<Toolpath> {
        match self.cfg.depth_per_pass {
            Some(depth_per_pass) => crate::ops::project_curve::ladder_passes(
                planned,
                &crate::ops::project_curve::PassLadder {
                    top,
                    depth_per_pass,
                },
                &self.kernel_params(frame),
            ),
            None => vec![planned],
        }
    }

    /// The chain link stage (`chain_distance_mm`). Its `RelinkParams`
    /// choices are this op's policy.
    fn link(
        &self,
        planned: Toolpath,
        query: HeightQuery<'_>,
        frame: CurveFrame,
        link: &CurveLink<'_>,
    ) -> (Toolpath, Option<RelinkTotals>) {
        let cfg = self.cfg;
        if cfg.chain_distance_mm <= 0.0 {
            return (planned, None);
        }
        // Frame guard. The standalone `FromBelow` arm projects against a
        // Z-FLIPPED copy of the mesh it builds internally and flips the
        // result back, so the emitted cut Z lives in a frame the query
        // cannot answer for. A relink here would drop-cutter the un-flipped
        // mesh and link through the workpiece. A standalone caller reaches
        // this, and so does a session op from below on a setup that is not
        // flipped (P47), so refuse rather than emit geometry from two
        // frames.
        if matches!(cfg.direction, ProjectCurveDirection::FromBelow) && !frame.z_flipped {
            tracing::info!(
                chain_distance_mm = cfg.chain_distance_mm,
                "Project-curve chaining skipped: standalone FromBelow projects \
                 against an internally Z-flipped mesh, so a link costed against \
                 the un-flipped mesh would be geometrically wrong"
            );
            return (planned, None);
        }
        let Ok((MeshInput { mesh, index }, cutter)) = query.mesh(OperationType::ProjectCurve)
        else {
            // `plan` read the same query, so this arm is not reached.
            return (planned, None);
        };
        let rp = crate::finish::surface_link::RelinkParams {
            link_tolerance: None,
            hookup_distance: cfg.link_hookup_mm(),
            // The link does not ride the surface at all — see `link_ceiling`
            // below — so there is no crest to stand off from here.
            stock_to_leave: 0.0,
            sampling: cfg.point_spacing.max(0.01),
            // Read off the SAME resolved rates the kernel emitted with, so
            // a link and the cut it joins can never quote different rates.
            feed_rate: self.feed_rate,
            plunge_rate: self.plunge_rate,
            safe_z: self.safe_z,
            link_kinematics: link.kinematics,
            // Chains arrive in DXF-entity order, which is authoring order, not
            // travel order. Forward-only nearest-first: no chain is reversed,
            // so no projected curve changes direction.
            reorder: true,
            // A link is a fed move over the workpiece; one that leaves the
            // operation's territory travels over ground the boundary
            // deliberately excluded.
            boundary: link.regions,
            // …and being AIRBORNE does not buy an exemption here. This op's
            // boundary is machining territory, which the operator may have drawn
            // around a clamp or a keep-out; the ceiling below reads its clearance
            // from the dexel stock, which does not model workholding at all. The
            // finishing families waive this for their region polygons (see the
            // field); an engraving pass must not.
            airborne_links_may_leave_territory: false,
            // THE reason this op needs more than the finishing families do:
            // project_curve engraves into stock that has usually NOT been
            // cleared down to the mesh, so the mesh is not the material. Links
            // travel above whatever the input stock still has standing.
            // Engraving prior: flush ground is the RAW workpiece face — a fed
            // slide across it drags the cutter over stock this op must not
            // touch (`stock_safety_links_clear_standing_material` pins it).
            flush_ride: false,
            // R1: the one builder, from the runner. Project Curve needs the
            // ceiling on fresh stock too (`LinkCeilingNeed::Always`), so this
            // is always `Some`. On fresh stock it reads the stock top, not a
            // pinned `top_z` below it: a link at the pinned top rides inside
            // the standing stock.
            link_ceiling: link.ceiling,
        };
        let (linked, rep) = crate::finish::surface_link::relink_fragments(
            AnnotatedToolpath::new(planned),
            mesh,
            index,
            cutter,
            &rp,
        );
        tracing::info!(
            chain_distance_mm = cfg.chain_distance_mm,
            fragments = rep.fragments,
            surface_links = rep.surface_links,
            retract_links = rep.retract_links,
            too_far = rep.too_far,
            off_surface = rep.off_surface,
            slower_than_retract = rep.slower_than_retract,
            outside_boundary = rep.outside_boundary,
            ceiling_above_safe_z = rep.ceiling_above_safe_z,
            "Project-curve chaining"
        );
        let mut totals = RelinkTotals::default();
        totals.add(&rep);
        // Spans are built from the RESULT (the runner builds them after
        // this), and this op owns no other index-carrying channel, so there
        // is nothing to reconcile — but the type still has to be told so,
        // rather than the provenance being dropped by convention.
        let toolpath = linked
            .reconcile(&mut ReconcileSet::empty())
            .into_inner()
            .toolpath;
        (toolpath, Some(totals))
    }
}
