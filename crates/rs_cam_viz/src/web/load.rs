//! `GET /api/bulk/load/{id}?buckets=`: the load of the cut of one toolpath.
//!
//! Every number is of the set that the desktop Metrics tab draws
//! (`SimulationState::cached_cut_metrics`), and the plane follows its chart
//! (`ui::sim_cut_chart`). This file only puts them in arrays.

use std::collections::HashMap;
use std::sync::Arc;

use rs_cam_core::ids::ToolpathId;
use rs_cam_core::session::LoadReportStamp;
use rs_cam_core::tool_load::distribution::{DistributionMetric, DistributionOutcome};
use rs_cam_core::tool_load::force_field::BudgetRole;
use rs_cam_core::tool_load::verdict::CriterionKind;
use serde_json::{Value, json};

use super::bulk::{Bulk, RunTime};
use crate::app::RsCamApp;
use crate::state::StateParts;
use crate::state::freshness::simulation_freshness;
use crate::state::simulation::{CutMetricCard, CutMetricSet};
use crate::ui::feeds::envelope::EnvelopeScene;
use crate::ui::sim_cut_chart::{
    CellGrid, GRID_COLUMNS, GRID_ROWS, clip_below, contour_label, contour_lines, depth_view,
    over_budget_dots,
};

/// The most buckets of one line.
const MOST_BUCKETS: usize = 4000;

/// The room over a limit line for its name, as a share of the chart.
const NAME_ROOM: f64 = 0.08;

fn metric_word(metric: DistributionMetric) -> Option<&'static str> {
    match metric {
        DistributionMetric::Criterion(CriterionKind::Chipload) => Some("chip"),
        DistributionMetric::Criterion(CriterionKind::Power) => Some("power"),
        DistributionMetric::Criterion(CriterionKind::Deflection) => Some("deflection"),
        DistributionMetric::CutForce => Some("force"),
        DistributionMetric::Criterion(
            CriterionKind::DepthOfCut
            | CriterionKind::GantryPush
            | CriterionKind::DrillChipWelding
            | CriterionKind::DrillPeckAdequacy
            | CriterionKind::DrillPlungeFeed
            | CriterionKind::RubbingFloor
            | CriterionKind::VendorDepth,
        )
        | DistributionMetric::Engagement => None,
    }
}

/// The highest value in each bucket of the time. NaN means that the tool
/// is in air there. The values of one move are at equal steps in it.
///
/// The series holds no value for a cut that the gate leaves out. The line goes
/// straight over such a cut, as in the desktop chart. Only a NaN of the series
/// breaks it.
fn over_time(series: &[(usize, f64)], ends: &[f64], buckets: usize) -> Vec<f32> {
    let mut out = vec![f32::NAN; buckets];
    let total = ends.last().copied().unwrap_or(0.0);
    if total <= 0.0 {
        return out;
    }
    let slot = |s: f64| ((s / total * buckets as f64) as usize).min(buckets - 1);
    let mut before: Option<(usize, f32)> = None;
    for run in series.chunk_by(|a, b| a.0 == b.0) {
        let Some(&(at, _)) = run.first() else {
            continue;
        };
        let Some(&end) = ends.get(at) else { continue };
        let start = at
            .checked_sub(1)
            .and_then(|before| ends.get(before))
            .copied()
            .unwrap_or(0.0);
        let step = (end - start) / run.len() as f64;
        for (k, (_, value)) in run.iter().enumerate() {
            if !value.is_finite() {
                before = None;
                continue;
            }
            let from = start + step * k as f64;
            let (first, last) = (slot(from), slot(from + step * 0.999));
            if let Some((left, was)) = before {
                let wide = first.saturating_sub(left) as f32;
                for (i, cell) in out.iter_mut().enumerate().take(first).skip(left + 1) {
                    let share = (i - left) as f32 / wide;
                    *cell = cell.max(was + (*value as f32 - was) * share);
                }
            }
            before = Some((last, *value as f32));
            for cell in out.iter_mut().take(last + 1).skip(first) {
                *cell = cell.max(*value as f32);
            }
        }
    }
    out
}

fn put_card(
    bulk: &mut Bulk,
    word: &str,
    card: &CutMetricCard,
    ends: &[f64],
    buckets: usize,
) -> Value {
    let DistributionOutcome::Measured(found) = &card.outcome else {
        return json!({ "min": null, "peak": null, "peak_move": null, "limit": null, "floor": null, "verdict": null });
    };
    let bars = &found.histogram;
    let edges: Vec<f32> = bars.edges.iter().map(|v| *v as f32).collect();
    let weights: Vec<f32> = bars.weights_s.iter().map(|v| *v as f32).collect();
    let moves: Vec<u32> = bars
        .first_move_per_bin
        .iter()
        .map(|at| at.map_or(0, |at| at as u32))
        .collect();
    bulk.f32(&format!("{word}_edge"), &edges);
    bulk.f32(&format!("{word}_time"), &weights);
    bulk.u32(&format!("{word}_move"), &moves);
    bulk.f32(word, &over_time(&card.series, ends, buckets));
    let cuts = || card.series.iter().filter(|(_, v)| v.is_finite());
    let peak = cuts().max_by(|a, b| a.1.total_cmp(&b.1));
    let least = cuts().min_by(|a, b| a.1.total_cmp(&b.1));
    json!({
        "min": least.map(|(_, v)| v),
        "peak": peak.map(|(_, v)| v),
        "peak_move": peak.map(|(at, _)| at),
        "limit": bars.ceiling,
        "floor": bars.floor,
        "verdict": found.state,
    })
}

/// The width and depth plane: the cells, the force lines and the cuts over
/// the force budget.
fn put_plane(bulk: &mut Bulk, set: &CutMetricSet) -> Value {
    let deepest = set
        .samples
        .iter()
        .map(|sample| sample.ap_mm)
        .filter(|ap| ap.is_finite())
        .fold(0.0_f64, f64::max);
    let depth = set.envelope.as_deref().map_or(deepest, |env| {
        let scene = EnvelopeScene::with_depth_mark(env, None, (deepest > 0.0).then_some(deepest));
        let planned = env.stated.map_or(0.0, |point| point.ap_mm);
        depth_view(&scene, deepest, planned, NAME_ROOM).ap_top
    });
    let depth = if depth > 0.0 { depth } else { 1.0 };
    let wide = set.diameter_mm;
    let grid = CellGrid::bin_rows(
        set.samples
            .iter()
            .map(|s| (s.ae_mm, s.ap_mm, s.weight_s, s.move_index)),
        (0.0, wide),
        (0.0, depth),
        GRID_ROWS,
    );
    let seconds: Vec<f32> = grid.cells().iter().map(|c| c.seconds as f32).collect();
    let moves: Vec<u32> = grid
        .cells()
        .iter()
        .map(|c| c.first_move.map_or(0, |at| at as u32))
        .collect();
    bulk.f32("heat", &seconds);
    bulk.u32("heat_move", &moves);
    let plane = set.force_plane.as_ref();
    let role = plane.map_or(BudgetRole::NoLimitHere, |plane| plane.role);
    let contours: Vec<Value> = contour_lines(plane)
        .into_iter()
        .map(|(share, lines)| {
            let lines: Vec<_> = lines.iter().flat_map(|l| clip_below(l, depth)).collect();
            json!({ "share": share, "label": contour_label(share, role), "lines": lines })
        })
        .collect();
    let (dots, hidden) = over_budget_dots(&set.samples, set.budget_n);
    let dots: Vec<Value> = dots
        .iter()
        .map(|dot| json!({ "ae_mm": dot.ae_mm, "ap_mm": dot.ap_mm, "force_n": dot.force_n, "move": dot.move_index }))
        .collect();
    json!({
        "nx": GRID_COLUMNS,
        "ny": grid.rows(),
        "width_max_mm": wide,
        "depth_max_mm": depth,
        "diameter_mm": wide,
        "budget_n": set.budget_n,
        "contours": contours,
        "over_budget": dots,
        "over_budget_more": hidden,
    })
}

/// The end of each move of one toolpath, from its own start.
fn own_ends(time: &RunTime, start: usize, end: usize) -> Vec<f64> {
    let zero = start
        .checked_sub(1)
        .and_then(|before| time.ends.get(before))
        .copied()
        .unwrap_or(0.0);
    time.ends
        .get(start..end.min(time.ends.len()))
        .unwrap_or_default()
        .iter()
        .map(|s| f64::from(s - zero))
        .collect()
}

struct KeptLoad {
    edit: u64,
    report: LoadReportStamp,
    bulk: Bulk,
}

/// The charts of each toolpath of the run. A build grades each sample of
/// the toolpath, which takes seconds on a long one.
#[derive(Default)]
pub(crate) struct LoadCharts(HashMap<(ToolpathId, usize), KeptLoad>);

impl RsCamApp {
    pub(super) fn load_bulk(&mut self, id: usize, buckets: usize) -> Result<Bulk, String> {
        let id = ToolpathId::from_wire(id);
        let buckets = buckets.clamp(1, MOST_BUCKETS);
        let state = self.controller.state();
        let edit = state.gui.edit_counter;
        let report = state.simulation.current_load_report(state.session());
        if let Some(kept) = self.host_loads.0.get(&(id, buckets))
            && kept.edit == edit
            && kept.report.answers(&report)
        {
            return Ok(kept.bulk.clone());
        }
        let bulk = self.build_load_bulk(id, buckets)?;
        let kept = &mut self.host_loads.0;
        kept.retain(|_, own| own.edit == edit && own.report.answers(&report));
        let entry = KeptLoad {
            edit,
            report: LoadReportStamp::of(&report),
            bulk: bulk.clone(),
        };
        kept.insert((id, buckets), entry);
        Ok(bulk)
    }

    fn build_load_bulk(&mut self, id: ToolpathId, buckets: usize) -> Result<Bulk, String> {
        let time = self.run_time().ok_or("No simulation is done")?;
        let StateParts {
            session,
            simulation: sim,
            ..
        } = self.controller.state_mut().split_mut();
        if simulation_freshness(session, sim).is_stale() {
            return Err("The simulation is out of date".to_owned());
        }
        let span = sim
            .boundaries()
            .iter()
            .find(|boundary| boundary.id == id)
            .map(|boundary| (boundary.start_move, boundary.end_move));
        let (start, end) = span.ok_or("The run does not hold this toolpath")?;
        let set: Arc<CutMetricSet> = sim.cached_cut_metrics(session, id);
        let ends = own_ends(&time, start, end);
        let total = ends.last().copied().unwrap_or(0.0);

        let mut bulk = Bulk::new(Value::Null);
        let times: Vec<f64> = (0..buckets)
            .map(|k| total * k as f64 / buckets as f64)
            .collect();
        let moves: Vec<u32> = times
            .iter()
            .map(|s| ends.partition_point(|end| end <= s) as u32)
            .collect();
        bulk.f32("s", &times.iter().map(|s| *s as f32).collect::<Vec<_>>());
        bulk.u32("move", &moves);
        let mut metrics = serde_json::Map::new();
        for card in &set.cards {
            if let Some(word) = metric_word(card.metric) {
                let meta = put_card(&mut bulk, word, card, &ends, buckets);
                metrics.insert(word.to_owned(), meta);
            }
        }
        let mut meta = put_plane(&mut bulk, &set);
        if let Some(fields) = meta.as_object_mut() {
            fields.insert("metrics".to_owned(), Value::Object(metrics));
        }
        bulk.set_meta(meta);
        Ok(bulk)
    }
}

#[cfg(test)]
mod tests {
    use super::over_time;

    #[test]
    fn a_bucket_keeps_the_peak_and_the_air_stays_empty() {
        // Move 0 is 2 s with two samples, move 1 is 2 s of air, move 2 is 4 s.
        let ends = [2.0, 4.0, 8.0];
        let series = [(0, 1.0), (0, 3.0), (1, f64::NAN), (2, 2.0)];
        let line = over_time(&series, &ends, 8);
        assert_eq!(line.first().copied(), Some(1.0));
        assert_eq!(line.get(1).copied(), Some(3.0));
        assert!(line.iter().skip(2).take(2).all(|v| v.is_nan()), "{line:?}");
        assert!(line.iter().skip(4).all(|v| *v == 2.0), "{line:?}");
        let short = over_time(&series, &ends, 2);
        assert_eq!(short, [3.0, 2.0]);
        // Move 1 cuts, but the gate leaves it out.
        let joined = over_time(&[(0, 1.0), (2, 4.0)], &ends, 4);
        assert_eq!(joined, [1.0, 2.5, 4.0, 4.0]);
    }
}
