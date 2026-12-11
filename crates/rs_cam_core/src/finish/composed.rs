//! W6.4: the Composed-surface shape. A composed op classifies the surface
//! into regions, cuts each region with one sub-kernel, and routes the cut
//! regions into one toolpath:
//!
//! ```text
//! classify -> cut_region (one per region) -> route
//! ```
//!
//! Two ops have this shape: Unified Finish (`decompose` regions; waterline,
//! scallop and raster sub-kernels; the greedy router) and Steep and Shallow
//! (two cell-mask regions; its own contour and raster emitters; a fixed
//! order). Pencil does not: it has no classifier, only a detector stage
//! (`finish::rest_detector`).
//!
//! [`compose`] is THE sequence. It polls the cancel before the classifier
//! and before each region, and hands one region memo to every
//! [`ComposedSurfaceOp::cut_region`] call. The region cuts run serially.
//! Then [`ComposedSurfaceOp::finish_regions`] finishes each cut (Unified
//! Finish: the intra-region relink), on more than one thread when the op
//! allows it, and [`compose`] absorbs the report deltas in region order.
//! The finish polls the cancel before each cut, or before each batch of
//! cuts on the pool ([`finish_in_parallel`]). The op binds its inputs (mesh,
//! cutter, dials, territory) when it is built, so this module reads no
//! execution context. The compute runner
//! (`compute::execute::composed::run_composed`) reads the territory, the
//! link ceiling, the link stage and the rest rule ([`ComposedRest`]) once
//! and gives them to the op it builds. It adds the record, the spans, the
//! semantic trace (its `ComposedAnnotate` hook) and the side channel.
//!
//! # The order constraints
//!
//! A composed toolpath is a stitch of nodes. The dressup TSP may reorder
//! the cutting runs inside a node, but not the nodes, and not the Z ladder
//! of a node that ladders down. [`ComposedSurfaceOp::order_constraints`]
//! states the nodes, and [`composed_spans`] turns them into barriers
//! through the ONE builder `compute::spans::region_node_barriers`. No op
//! builds a barrier list by hand.

use crate::compute::spans::{RegionNode, region_node_barriers};
use crate::geo::P3;
use crate::interrupt::{CancelCheck, Cancelled, check_cancel};
use crate::machine::kinematics::LinkKinematics;
use crate::toolpath::Toolpath;
use crate::trace::produced::Produced;
use crate::trace::toolpath_spans::Span;

/// The rest rule of a composed op on a rest pass (W6.4.6, ruling R-W6.4b):
/// the `RestUse::ContourFilter` rule that the compute runner owns
/// (`standing_material::ContourFilterRule`). Steep and Shallow folds
/// `standing` into the per-point keep of both halves.
pub(crate) struct ComposedRest<'a> {
    /// True when material stands in the reach of the tool at a point. The
    /// point carries the tool tip Z before `stock_to_leave`.
    pub standing: Box<dyn Fn(P3) -> bool + 'a>,
    /// The machine envelope that times a stretch the rule drops
    /// (`ops::waterline::bridge_air_stretches`). `None`: no time model, so
    /// the rule drops no stretch between two kept points.
    pub split_timing: Option<&'a LinkKinematics>,
}

/// The finished cuts of a composed op, in cut order: the fragment (if
/// any) and the report delta of each cut.
pub(crate) type Finished<O> = Vec<(
    Option<<O as ComposedSurfaceOp>::Fragment>,
    <O as ComposedSurfaceOp>::RegionDelta,
)>;

/// An op of the Composed-surface shape. See the module doc.
pub(crate) trait ComposedSurfaceOp {
    /// The classifier output that every region cut and the route read.
    type Classified;
    /// One cut region, as the route reads it.
    type Fragment;
    /// One region after its serial cut and before its finish.
    type Cut;
    /// What one region finish adds to the report.
    /// [`ComposedSurfaceOp::absorb`] adds it, in region order.
    type RegionDelta;
    /// State that the region cuts share (Unified Finish: the shared 0 deg
    /// raster grid). Built empty, once per run.
    type Memo: Default;
    /// The per-move label of the stitched toolpath.
    type Annotation;
    /// The op's report. The classifier makes it; the cuts and the route
    /// add to it.
    type Report;
    /// Why a region cut stops: the cancel flag, or (Unified Finish) the
    /// ring limit of the scallop cascade (`ScallopStop`). The classifier and
    /// the route stop only on the cancel flag.
    type Stop: From<Cancelled>;

    /// Classify the surface into regions.
    fn classify(
        &self,
        cancel: &dyn CancelCheck,
    ) -> Result<(Self::Classified, Self::Report), Cancelled>;

    /// The count of regions the classifier made.
    fn region_count(&self, classified: &Self::Classified) -> usize;

    /// Cut region `region`. `None`: the region gives no fragment. The
    /// sub-kernel polls the cancel inside its own loops. The cuts run
    /// serially, in region order: they share the memo and the report.
    fn cut_region(
        &self,
        classified: &Self::Classified,
        region: usize,
        memo: &mut Self::Memo,
        report: &mut Self::Report,
        cancel: &dyn CancelCheck,
    ) -> Result<Option<Self::Cut>, Self::Stop>;

    /// Finish one cut region. `None`: the region gives no fragment. It
    /// reads no report and writes no report: the report part goes into the
    /// delta. So the finishes of two regions are independent.
    fn finish_region(
        &self,
        classified: &Self::Classified,
        cut: Self::Cut,
    ) -> (Option<Self::Fragment>, Self::RegionDelta);

    /// Finish every cut, and give the results in cut order. Default: one
    /// thread, with a cancel poll before each cut, as the serial loop had
    /// before the finish split off the cut. An op that is `Sync` overrides
    /// it with [`finish_in_parallel`].
    fn finish_regions(
        &self,
        classified: &Self::Classified,
        cuts: Vec<Self::Cut>,
        cancel: &dyn CancelCheck,
    ) -> Result<Finished<Self>, Cancelled> {
        finish_serially(self, classified, cuts, cancel)
    }

    /// Add one region delta to the report. The only writer of the report
    /// fields that a delta holds.
    fn absorb(report: &mut Self::Report, delta: Self::RegionDelta);

    /// Order the fragments and stitch them into one toolpath.
    fn route(
        &self,
        classified: Self::Classified,
        fragments: Vec<Self::Fragment>,
        report: &mut Self::Report,
        cancel: &dyn CancelCheck,
    ) -> Result<Routed<Self::Annotation>, Cancelled>;

    /// The nodes of the stitched toolpath, as the report records them.
    fn order_constraints(report: &Self::Report) -> Vec<RegionNode>;

    /// The op's own spans: labels and node regions, no barriers.
    fn label_spans(
        toolpath: &Toolpath,
        annotations: &[Self::Annotation],
        report: &Self::Report,
    ) -> Vec<Span>;

    /// Move the side channel out of the report. Default: empty.
    fn take_produced(_report: &mut Self::Report) -> Produced {
        Produced::default()
    }
}

/// What [`ComposedSurfaceOp::route`] gives back.
pub(crate) struct Routed<A> {
    pub toolpath: Toolpath,
    pub annotations: Vec<A>,
}

/// The output of [`compose`].
pub(crate) struct Composed<A, R> {
    pub toolpath: Toolpath,
    pub annotations: Vec<A>,
    pub report: R,
}

/// THE sequence of a composed op: classify, cut each region, finish each
/// cut, route.
///
/// The output does not depend on the finish threads. Each finish reads only
/// `&op`, `&classified` and its own cut. [`finish_in_parallel`] gives the
/// results in cut order, and this loop absorbs the deltas in that order, so
/// every sum in the report adds in the serial order.
pub(crate) fn compose<O: ComposedSurfaceOp>(
    op: &O,
    cancel: &dyn CancelCheck,
) -> Result<Composed<O::Annotation, O::Report>, O::Stop> {
    check_cancel(cancel)?;
    let (classified, mut report) = op.classify(cancel)?;
    let mut memo = O::Memo::default();
    let mut cuts = Vec::new();
    for region in 0..op.region_count(&classified) {
        check_cancel(cancel)?;
        if let Some(cut) = op.cut_region(&classified, region, &mut memo, &mut report, cancel)? {
            cuts.push(cut);
        }
    }
    let mut fragments = Vec::new();
    for (fragment, delta) in op.finish_regions(&classified, cuts, cancel)? {
        O::absorb(&mut report, delta);
        if let Some(fragment) = fragment {
            fragments.push(fragment);
        }
    }
    let Routed {
        toolpath,
        annotations,
    } = op.route(classified, fragments, &mut report, cancel)?;
    Ok(Composed {
        toolpath,
        annotations,
        report,
    })
}

/// [`ComposedSurfaceOp::finish_region`] over every cut on one thread, with
/// a cancel poll before each cut.
fn finish_serially<O: ComposedSurfaceOp + ?Sized>(
    op: &O,
    classified: &O::Classified,
    cuts: Vec<O::Cut>,
    cancel: &dyn CancelCheck,
) -> Result<Finished<O>, Cancelled> {
    let mut finished = Vec::with_capacity(cuts.len());
    for cut in cuts {
        check_cancel(cancel)?;
        finished.push(op.finish_region(classified, cut));
    }
    Ok(finished)
}

/// [`ComposedSurfaceOp::finish_region`] over every cut, on the rayon pool
/// when the `parallel` feature is on. The result keeps the cut order:
/// rayon's indexed `collect` writes each result at the index of its cut.
///
/// # The cancel
///
/// A caller's `&dyn CancelCheck` need not be `Sync`, so no pool thread
/// reads it. The calling thread polls it between batches, as
/// `ops::project_curve` does. A batch holds as many cuts as the pool has
/// threads, in cut order, so a batch takes about the wall time of its
/// longest finish. The time between two polls is then about one finish,
/// the same as in the serial loop. With one pool thread the batches are the
/// serial loop. A cancel gives `Err(Cancelled)` at the first poll after the
/// flag, whatever the thread timing.
pub(crate) fn finish_in_parallel<O>(
    op: &O,
    classified: &O::Classified,
    cuts: Vec<O::Cut>,
    cancel: &dyn CancelCheck,
) -> Result<Finished<O>, Cancelled>
where
    O: ComposedSurfaceOp + Sync,
    O::Classified: Sync,
    O::Cut: Send,
    O::Fragment: Send,
    O::RegionDelta: Send,
{
    #[cfg(feature = "parallel")]
    {
        use rayon::prelude::*;
        let batch = rayon::current_num_threads().max(1);
        let mut finished = Vec::with_capacity(cuts.len());
        let mut rest = cuts.into_iter();
        loop {
            let next: Vec<O::Cut> = rest.by_ref().take(batch).collect();
            if next.is_empty() {
                break;
            }
            check_cancel(cancel)?;
            let done: Vec<_> = next
                .into_par_iter()
                .map(|cut| op.finish_region(classified, cut))
                .collect();
            finished.extend(done);
        }
        Ok(finished)
    }
    #[cfg(not(feature = "parallel"))]
    {
        finish_serially(op, classified, cuts, cancel)
    }
}

/// The spans of a composed result: the op's own spans, then the barriers
/// of its order constraints.
pub(crate) fn composed_spans<O: ComposedSurfaceOp>(
    toolpath: &Toolpath,
    annotations: &[O::Annotation],
    report: &O::Report,
) -> Vec<Span> {
    let mut spans = O::label_spans(toolpath, annotations, report);
    spans.extend(region_node_barriers(
        toolpath,
        &O::order_constraints(report),
    ));
    spans
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

    use super::*;
    use crate::interrupt::FlagCancel;

    /// A composed op with `regions` regions. Cut `k` is `k`, and its finish
    /// gives fragment `k` and delta `k`. The last region cut sets `flag`
    /// when `cancel_after_cuts` is true. With `slow_first`, the finish of
    /// cut 0 waits until the finish of cut 1 is done, so cut 0 ends last
    /// whatever the thread timing.
    struct ProbeOp<'a> {
        regions: usize,
        parallel: bool,
        cancel_after_cuts: bool,
        slow_first: bool,
        flag: &'a AtomicBool,
        finished: AtomicUsize,
        second_done: AtomicBool,
    }

    impl<'a> ProbeOp<'a> {
        fn new(regions: usize, parallel: bool, flag: &'a AtomicBool) -> Self {
            Self {
                regions,
                parallel,
                cancel_after_cuts: false,
                slow_first: false,
                flag,
                finished: AtomicUsize::new(0),
                second_done: AtomicBool::new(false),
            }
        }
    }

    impl ComposedSurfaceOp for ProbeOp<'_> {
        type Classified = ();
        type Fragment = usize;
        type Cut = usize;
        type RegionDelta = usize;
        type Memo = ();
        type Annotation = usize;
        type Report = Vec<usize>;
        type Stop = Cancelled;

        fn classify(&self, _cancel: &dyn CancelCheck) -> Result<((), Vec<usize>), Cancelled> {
            Ok(((), Vec::new()))
        }

        fn region_count(&self, _classified: &()) -> usize {
            self.regions
        }

        fn cut_region(
            &self,
            _classified: &(),
            region: usize,
            _memo: &mut (),
            _report: &mut Vec<usize>,
            _cancel: &dyn CancelCheck,
        ) -> Result<Option<usize>, Cancelled> {
            if self.cancel_after_cuts && region + 1 == self.regions {
                self.flag.store(true, Ordering::SeqCst);
            }
            Ok(Some(region))
        }

        fn finish_region(&self, _classified: &(), cut: usize) -> (Option<usize>, usize) {
            if self.slow_first && cut == 0 {
                while !self.second_done.load(Ordering::SeqCst) {
                    // Run a waiting pool job on this thread (cut 1 can be
                    // one), else give the core to the other pool thread.
                    if rayon::yield_now() != Some(rayon::Yield::Executed) {
                        std::thread::yield_now();
                    }
                }
            }
            if cut == 1 {
                self.second_done.store(true, Ordering::SeqCst);
            }
            self.finished.fetch_add(1, Ordering::SeqCst);
            (Some(cut), cut)
        }

        fn finish_regions(
            &self,
            classified: &(),
            cuts: Vec<usize>,
            cancel: &dyn CancelCheck,
        ) -> Result<Vec<(Option<usize>, usize)>, Cancelled> {
            if self.parallel {
                finish_in_parallel(self, classified, cuts, cancel)
            } else {
                finish_serially(self, classified, cuts, cancel)
            }
        }

        fn absorb(report: &mut Vec<usize>, delta: usize) {
            report.push(delta);
        }

        fn route(
            &self,
            _classified: (),
            fragments: Vec<usize>,
            _report: &mut Vec<usize>,
            _cancel: &dyn CancelCheck,
        ) -> Result<Routed<usize>, Cancelled> {
            Ok(Routed {
                toolpath: Toolpath::new(),
                annotations: fragments,
            })
        }

        fn order_constraints(_report: &Vec<usize>) -> Vec<RegionNode> {
            Vec::new()
        }

        fn label_spans(
            _toolpath: &Toolpath,
            _annotations: &[usize],
            _report: &Vec<usize>,
        ) -> Vec<Span> {
            Vec::new()
        }
    }

    /// A cancel that comes after the last region cut stops the finish
    /// before the first region finish, on one thread and on the pool.
    #[test]
    fn a_cancel_before_the_finish_stops_the_finish() {
        for parallel in [false, true] {
            let flag = AtomicBool::new(false);
            let mut op = ProbeOp::new(5, parallel, &flag);
            op.cancel_after_cuts = true;
            let cancel = FlagCancel(&flag);
            let result = compose(&op, &cancel);
            assert!(result.is_err(), "parallel {parallel}: no cancel error");
            assert_eq!(
                op.finished.load(Ordering::SeqCst),
                0,
                "parallel {parallel}: a region finish ran after the cancel"
            );
        }
    }

    /// Each batch on the pool starts with a cancel poll: a pool of two
    /// threads polls three times for five cuts.
    #[cfg(feature = "parallel")]
    #[test]
    #[expect(clippy::unwrap_used, reason = "test")]
    fn the_pool_finish_polls_the_cancel_per_batch() {
        let flag = AtomicBool::new(false);
        let op = ProbeOp::new(5, true, &flag);
        let polls = AtomicUsize::new(0);
        let cancel = || {
            polls.fetch_add(1, Ordering::SeqCst);
            false
        };
        let pool = rayon::ThreadPoolBuilder::new()
            .num_threads(2)
            .build()
            .unwrap();
        let finished = pool
            .install(|| finish_in_parallel(&op, &(), (0..5).collect(), &cancel))
            .unwrap();
        assert_eq!(finished.len(), 5);
        assert_eq!(polls.load(Ordering::SeqCst), 3);
    }

    /// The pool finish gives the results in cut order when the cuts end out
    /// of order: `finish_region` returns for cut 1 before it returns for
    /// cut 0. The indexed collect gives `[0, 1]` on every run. A collector that
    /// records each result when its finish returns can still record cut 0
    /// first, so a lost order is a race that this test catches often, not
    /// always (GEN_ROUTE_STAGE_REPORT, injections I7 and I8).
    #[cfg(feature = "parallel")]
    #[test]
    #[expect(clippy::unwrap_used, reason = "test")]
    fn the_pool_finish_keeps_cut_order_when_cut_zero_ends_last() {
        let flag = AtomicBool::new(false);
        let mut op = ProbeOp::new(2, true, &flag);
        op.slow_first = true;
        let pool = rayon::ThreadPoolBuilder::new()
            .num_threads(2)
            .build()
            .unwrap();
        let composed = pool
            .install(|| compose(&op, &crate::interrupt::NeverCancel))
            .unwrap();
        assert_eq!(composed.annotations, vec![0, 1]);
        assert_eq!(composed.report, vec![0, 1]);
    }
}
