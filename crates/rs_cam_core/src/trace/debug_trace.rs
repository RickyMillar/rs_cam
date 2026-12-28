use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};
use std::sync::{Arc, Mutex};
use std::time::Instant;

pub const TOOLPATH_DEBUG_SCHEMA_VERSION: u32 = 1;

pub trait ToolpathPhaseSink: Send + Sync {
    fn set_phase(&self, phase: Option<String>);
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ToolpathDebugOptions {
    pub enabled: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct ToolpathDebugBounds2 {
    pub min_x: f64,
    pub max_x: f64,
    pub min_y: f64,
    pub max_y: f64,
}

impl ToolpathDebugBounds2 {
    pub fn from_points<'a, I>(points: I) -> Option<Self>
    where
        I: IntoIterator<Item = &'a (f64, f64)>,
    {
        let mut min_x = f64::INFINITY;
        let mut max_x = f64::NEG_INFINITY;
        let mut min_y = f64::INFINITY;
        let mut max_y = f64::NEG_INFINITY;
        let mut saw_any = false;

        for &(x, y) in points {
            min_x = min_x.min(x);
            max_x = max_x.max(x);
            min_y = min_y.min(y);
            max_y = max_y.max(y);
            saw_any = true;
        }

        saw_any.then_some(Self {
            min_x,
            max_x,
            min_y,
            max_y,
        })
    }

    pub fn center(&self) -> (f64, f64) {
        (
            (self.min_x + self.max_x) * 0.5,
            (self.min_y + self.max_y) * 0.5,
        )
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ToolpathDebugSpan {
    pub id: u64,
    pub parent_id: Option<u64>,
    /// The [`DebugSpanKind::as_key`] of the kind the emitter named.
    pub kind: String,
    pub label: String,
    pub start_us: u64,
    pub elapsed_us: u64,
    pub xy_bbox: Option<ToolpathDebugBounds2>,
    pub z_level: Option<f64>,
    pub move_start: Option<usize>,
    pub move_end: Option<usize>,
    pub exit_reason: Option<String>,
    pub counters: BTreeMap<String, f64>,
}

/// The kind of one debug span: what part of the generation it times.
///
/// F017: an emitter used to pass the kind as a free string, and the viz help
/// table and the MCP synonym table typed the names again with wildcard
/// arms. The three lists drifted: help named kinds nothing emitted, and most
/// emitted kinds had no help. An emitter now names a variant, and
/// [`Self::as_key`], [`Self::help`] and [`Self::structural`] are exhaustive,
/// so a new kind is a compile error until each decision names it.
///
/// The record keeps the key as a string ([`ToolpathDebugSpan::kind`]), so
/// the serialized trace (schema version 1) does not change.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DebugSpanKind {
    // The session stages (`session::compute`).
    CoreGenerate,
    Dressups,
    BoundaryClip,
    ObstacleClip,
    FinalStats,
    // 2D adaptive (`adaptive::path`).
    SlotClearing,
    ContourSpiral,
    AdaptivePass,
    EntrySearch,
    ForcedClear,
    BoundaryCleanup,
    // 3D adaptive (`adaptive3d::path`, `adaptive3d::clearing`).
    SurfaceHeightmap,
    BorderClear,
    ZLevelPlan,
    RegionDetect,
    ZLevelClear,
    ZLevel,
    Agent2dRegion,
    WaterlineCleanup,
    // Pencil (`finish::pencil::detectors`).
    RestField,
    // The dressup stages (`compute::execute::dressup_apply`). The three
    // entry stages share `EntryStyle`; the label tells them apart.
    RapidOrder,
    EntryStyle,
    Dogbones,
    LeadInOut,
    LinkMoves,
    ArcFit,
    SegmentMerge,
    AirCutFilter,
    FeedOptimization,
}

impl DebugSpanKind {
    /// Every kind, in declaration order.
    pub const ALL: [Self; 29] = crate::all_variants!(DebugSpanKind:
        CoreGenerate, Dressups, BoundaryClip, ObstacleClip, FinalStats,
        SlotClearing, ContourSpiral, AdaptivePass, EntrySearch, ForcedClear, BoundaryCleanup,
        SurfaceHeightmap, BorderClear, ZLevelPlan, RegionDetect, ZLevelClear, ZLevel,
        Agent2dRegion, WaterlineCleanup,
        RestField,
        RapidOrder, EntryStyle, Dogbones, LeadInOut, LinkMoves, ArcFit, SegmentMerge,
        AirCutFilter, FeedOptimization,
    );

    /// The stable snake_case key the trace records and an agent filters on.
    #[must_use]
    pub const fn as_key(self) -> &'static str {
        match self {
            Self::CoreGenerate => "core_generate",
            Self::Dressups => "dressups",
            Self::BoundaryClip => "boundary_clip",
            Self::ObstacleClip => "obstacle_clip",
            Self::FinalStats => "final_stats",
            Self::SlotClearing => "slot_clearing",
            Self::ContourSpiral => "contour_spiral",
            Self::AdaptivePass => "adaptive_pass",
            Self::EntrySearch => "entry_search",
            Self::ForcedClear => "forced_clear",
            Self::BoundaryCleanup => "boundary_cleanup",
            Self::SurfaceHeightmap => "surface_heightmap",
            Self::BorderClear => "border_clear",
            Self::ZLevelPlan => "z_level_plan",
            Self::RegionDetect => "region_detect",
            Self::ZLevelClear => "z_level_clear",
            Self::ZLevel => "z_level",
            Self::Agent2dRegion => "agent2d_region",
            Self::WaterlineCleanup => "waterline_cleanup",
            Self::RestField => "rest_field",
            Self::RapidOrder => "rapid_order",
            Self::EntryStyle => "entry_style",
            Self::Dogbones => "dogbones",
            Self::LeadInOut => "lead_in_out",
            Self::LinkMoves => "link_moves",
            Self::ArcFit => "arc_fit",
            Self::SegmentMerge => "segment_merge",
            Self::AirCutFilter => "air_cut_filter",
            Self::FeedOptimization => "feed_optimization",
        }
    }

    /// The kind whose key is `key`, or `None` for a key no emitter writes.
    #[must_use]
    pub fn from_key(key: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|kind| kind.as_key() == key)
    }

    /// One line on what the span times. The simulation debug view shows it
    /// on hover.
    #[must_use]
    pub const fn help(self) -> &'static str {
        match self {
            Self::CoreGenerate => "The main toolpath kernel for the selected operation.",
            Self::Dressups => {
                "Apply entries, links, leads, clips, and other post-generation modifiers."
            }
            Self::BoundaryClip => "Clip the toolpath to the machining boundary.",
            Self::ObstacleClip => "Keep the tool out of the setup's obstacles.",
            Self::FinalStats => "Compute final toolpath statistics and summarize the result.",
            Self::SlotClearing => {
                "Cut sparse zigzag slots at tool-diameter spacing that the adaptive passes widen."
            }
            Self::ContourSpiral => {
                "Clear the region with a contour spiral out from the starter pocket."
            }
            Self::AdaptivePass => {
                "Constant-engagement stepping: direction search, local material checks, and tool stamping."
            }
            Self::EntrySearch => {
                "Search the remaining-material grid for the next viable entry point."
            }
            Self::ForcedClear => {
                "Clear a circle of material at a stalled position so the next pass can start."
            }
            Self::BoundaryCleanup => {
                "Cut the region boundary contours to remove material the passes left."
            }
            Self::SurfaceHeightmap => {
                "Drop-cutter sampling over a grid to approximate the model surface."
            }
            Self::BorderClear => {
                "Mark the cells outside the stock box as cleared before the levels run."
            }
            Self::ZLevelPlan => {
                "Build Z levels from stepdown, optional shelf detection, and optional fine-stepdown expansion."
            }
            Self::RegionDetect => {
                "Flood-fill connected remaining-material regions on the heightmap."
            }
            Self::ZLevelClear => "Clear one Z level, or one region of a Z level.",
            Self::ZLevel => "Per-level orchestration and remaining-material accounting.",
            Self::Agent2dRegion => "Plan one region of a Z level with the 2D adaptive planner.",
            Self::WaterlineCleanup => {
                "Contour steep walls to clean boundary material missed by the adaptive spiral."
            }
            Self::RestField => "Build the rest-depth field and report the rest volume and regions.",
            Self::RapidOrder => "Reorder the cut fragments to shorten the rapid travel.",
            Self::EntryStyle => "Replace each plunge with a ramp, a helix or a stock-aware plunge.",
            Self::Dogbones => "Add dogbone overcuts at inside corners.",
            Self::LeadInOut => "Add tangential lead-in and lead-out arcs.",
            Self::LinkMoves => "Keep the tool down between near passes instead of retracting.",
            Self::ArcFit => "Fit linear segments into XY arcs where possible.",
            Self::SegmentMerge => "Merge dense runs of short linear cuts into longer moves.",
            Self::AirCutFilter => {
                "Turn fed moves through air into rapids where the rapid saves time."
            }
            Self::FeedOptimization => {
                "Estimate cutter engagement and retime feed rates against stock."
            }
        }
    }

    /// The structural span kind this debug kind contributes to, when one
    /// applies. An MCP `span_kind` filter that names a structural kind
    /// expands to the debug kinds that map to it here.
    #[must_use]
    pub const fn structural(self) -> Option<crate::trace::toolpath_spans::SpanKind> {
        use crate::trace::toolpath_spans::SpanKind;
        match self {
            Self::ZLevelClear | Self::AdaptivePass | Self::ZLevel => Some(SpanKind::DepthPass),
            Self::EntrySearch => Some(SpanKind::Entry),
            Self::WaterlineCleanup => Some(SpanKind::WaterlineCleanup),
            Self::CoreGenerate
            | Self::Dressups
            | Self::BoundaryClip
            | Self::ObstacleClip
            | Self::FinalStats
            | Self::SlotClearing
            | Self::ContourSpiral
            | Self::ForcedClear
            | Self::BoundaryCleanup
            | Self::SurfaceHeightmap
            | Self::BorderClear
            | Self::ZLevelPlan
            | Self::RegionDetect
            | Self::Agent2dRegion
            | Self::RestField
            | Self::RapidOrder
            | Self::EntryStyle
            | Self::Dogbones
            | Self::LeadInOut
            | Self::LinkMoves
            | Self::ArcFit
            | Self::SegmentMerge
            | Self::AirCutFilter
            | Self::FeedOptimization => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ToolpathHotspot {
    pub kind: String,
    pub center_x: f64,
    pub center_y: f64,
    pub z_bucket_center: Option<f64>,
    pub bucket_size_xy: f64,
    pub bucket_size_z: Option<f64>,
    pub total_elapsed_us: u64,
    pub span_count: u32,
    pub pass_count: u32,
    pub step_count: u64,
    pub low_yield_exit_count: u32,
    pub representative_span_id: Option<u64>,
    pub move_start: Option<usize>,
    pub move_end: Option<usize>,
    pub semantic_item_id: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ToolpathDebugAnnotation {
    pub move_index: usize,
    pub label: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ToolpathDebugSummary {
    pub total_elapsed_us: u64,
    pub span_count: usize,
    pub hotspot_count: usize,
    pub dominant_span_kind: Option<String>,
    pub dominant_span_label: Option<String>,
    pub dominant_span_elapsed_us: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ToolpathDebugTrace {
    pub schema_version: u32,
    pub toolpath_name: String,
    pub operation_label: String,
    pub summary: ToolpathDebugSummary,
    pub spans: Vec<ToolpathDebugSpan>,
    pub hotspots: Vec<ToolpathHotspot>,
    pub annotations: Vec<ToolpathDebugAnnotation>,
}

#[derive(Clone)]
pub struct ToolpathDebugRecorder {
    inner: Arc<Mutex<RecorderState>>,
    phase_sink: Option<Arc<dyn ToolpathPhaseSink>>,
}

#[derive(Clone)]
pub struct ToolpathDebugContext {
    recorder: ToolpathDebugRecorder,
    parent_id: Option<u64>,
}

pub struct ToolpathDebugScope {
    recorder: ToolpathDebugRecorder,
    span_id: u64,
    finished: bool,
}

struct RecorderState {
    started_at: Instant,
    next_span_id: u64,
    toolpath_name: String,
    operation_label: String,
    spans: BTreeMap<u64, ToolpathDebugSpan>,
    annotations: Vec<ToolpathDebugAnnotation>,
    hotspots: HashMap<HotspotKey, HotspotAccumulator>,
}

/// Bundled parameters for recording a hotspot measurement.
pub struct HotspotRecord {
    pub kind: String,
    pub center_x: f64,
    pub center_y: f64,
    pub z_level: Option<f64>,
    pub bucket_size_xy: f64,
    pub bucket_size_z: Option<f64>,
    pub elapsed_us: u64,
    pub pass_count: u32,
    pub step_count: u64,
    pub low_yield_exit_count: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
struct HotspotKey {
    kind: String,
    x_bucket: i64,
    y_bucket: i64,
    z_bucket: Option<i64>,
    bucket_size_xy_bits: u64,
    bucket_size_z_bits: Option<u64>,
}

#[derive(Debug, Clone)]
struct HotspotAccumulator {
    kind: String,
    x_bucket: i64,
    y_bucket: i64,
    z_bucket: Option<i64>,
    bucket_size_xy: f64,
    bucket_size_z: Option<f64>,
    total_elapsed_us: u64,
    span_count: u32,
    pass_count: u32,
    step_count: u64,
    low_yield_exit_count: u32,
}

impl ToolpathDebugRecorder {
    pub fn new(toolpath_name: impl Into<String>, operation_label: impl Into<String>) -> Self {
        Self {
            inner: Arc::new(Mutex::new(RecorderState {
                started_at: Instant::now(),
                next_span_id: 1,
                toolpath_name: toolpath_name.into(),
                operation_label: operation_label.into(),
                spans: BTreeMap::new(),
                annotations: Vec::new(),
                hotspots: HashMap::new(),
            })),
            phase_sink: None,
        }
    }

    pub fn with_phase_sink(mut self, phase_sink: Arc<dyn ToolpathPhaseSink>) -> Self {
        self.phase_sink = Some(phase_sink);
        self
    }

    pub fn root_context(&self) -> ToolpathDebugContext {
        ToolpathDebugContext {
            recorder: self.clone(),
            parent_id: None,
        }
    }

    #[expect(
        clippy::expect_used,
        reason = "Mutex::lock only fails if poisoned (panic in another thread)"
    )]
    pub fn finish(self) -> ToolpathDebugTrace {
        self.publish_phase(None);
        let state = self.inner.lock().expect("debug recorder poisoned");
        let mut spans: Vec<_> = state.spans.values().cloned().collect();
        spans.sort_by_key(|span| (span.start_us, span.id));

        let mut hotspots: Vec<_> = state
            .hotspots
            .values()
            .map(|agg| ToolpathHotspot {
                kind: agg.kind.clone(),
                center_x: (agg.x_bucket as f64 + 0.5) * agg.bucket_size_xy,
                center_y: (agg.y_bucket as f64 + 0.5) * agg.bucket_size_xy,
                z_bucket_center: agg
                    .z_bucket
                    .zip(agg.bucket_size_z)
                    .map(|(bucket, size)| (bucket as f64 + 0.5) * size),
                bucket_size_xy: agg.bucket_size_xy,
                bucket_size_z: agg.bucket_size_z,
                total_elapsed_us: agg.total_elapsed_us,
                span_count: agg.span_count,
                pass_count: agg.pass_count,
                step_count: agg.step_count,
                low_yield_exit_count: agg.low_yield_exit_count,
                representative_span_id: None,
                move_start: None,
                move_end: None,
                semantic_item_id: None,
            })
            .collect();
        hotspots.sort_by(|a, b| {
            b.total_elapsed_us
                .cmp(&a.total_elapsed_us)
                .then_with(|| b.step_count.cmp(&a.step_count))
        });

        let dominant = spans.iter().max_by_key(|span| span.elapsed_us);
        let summary = ToolpathDebugSummary {
            total_elapsed_us: state.started_at.elapsed().as_micros() as u64,
            span_count: spans.len(),
            hotspot_count: hotspots.len(),
            dominant_span_kind: dominant.map(|span| span.kind.clone()),
            dominant_span_label: dominant.map(|span| span.label.clone()),
            dominant_span_elapsed_us: dominant.map(|span| span.elapsed_us),
        };

        ToolpathDebugTrace {
            schema_version: TOOLPATH_DEBUG_SCHEMA_VERSION,
            toolpath_name: state.toolpath_name.clone(),
            operation_label: state.operation_label.clone(),
            summary,
            spans,
            hotspots,
            annotations: state.annotations.clone(),
        }
    }

    #[expect(
        clippy::expect_used,
        reason = "Mutex::lock only fails if poisoned (panic in another thread)"
    )]
    fn start_span_with_parent(
        &self,
        parent_id: Option<u64>,
        kind: DebugSpanKind,
        label: impl Into<String>,
    ) -> ToolpathDebugScope {
        let kind = kind.as_key().to_owned();
        let label = label.into();
        let mut state = self.inner.lock().expect("debug recorder poisoned");
        let id = state.next_span_id;
        state.next_span_id += 1;
        let start_us = state.started_at.elapsed().as_micros() as u64;
        state.spans.insert(
            id,
            ToolpathDebugSpan {
                id,
                parent_id,
                kind: kind.clone(),
                label: label.clone(),
                start_us,
                elapsed_us: 0,
                xy_bbox: None,
                z_level: None,
                move_start: None,
                move_end: None,
                exit_reason: None,
                counters: BTreeMap::new(),
            },
        );
        drop(state);
        self.publish_phase(Some(if label.is_empty() { kind } else { label }));

        ToolpathDebugScope {
            recorder: self.clone(),
            span_id: id,
            finished: false,
        }
    }

    /// Add an annotation at its place in the order of move index, then label.
    /// It goes after the older annotations with the same key. A run can add
    /// more than ten thousand, so the list is not sorted at each call.
    #[expect(
        clippy::expect_used,
        reason = "Mutex::lock only fails if poisoned (panic in another thread)"
    )]
    pub fn add_annotation(&self, move_index: usize, label: impl Into<String>) {
        let label = label.into();
        let mut state = self.inner.lock().expect("debug recorder poisoned");
        let at = state.annotations.partition_point(|held| {
            (held.move_index, held.label.as_str()) <= (move_index, label.as_str())
        });
        state
            .annotations
            .insert(at, ToolpathDebugAnnotation { move_index, label });
    }

    pub fn record_hotspot(&self, record: &HotspotRecord) {
        if record.bucket_size_xy <= 0.0 {
            return;
        }

        let kind = record.kind.clone();
        let x_bucket = (record.center_x / record.bucket_size_xy).floor() as i64;
        let y_bucket = (record.center_y / record.bucket_size_xy).floor() as i64;
        let z_bucket = record
            .bucket_size_z
            .zip(record.z_level)
            .map(|(size, z)| (z / size).floor() as i64);

        let key = HotspotKey {
            kind: kind.clone(),
            x_bucket,
            y_bucket,
            z_bucket,
            bucket_size_xy_bits: record.bucket_size_xy.to_bits(),
            bucket_size_z_bits: record.bucket_size_z.map(f64::to_bits),
        };

        #[expect(
            clippy::expect_used,
            reason = "Mutex::lock only fails if poisoned (panic in another thread)"
        )]
        let mut state = self.inner.lock().expect("debug recorder poisoned");
        let entry = state
            .hotspots
            .entry(key)
            .or_insert_with(|| HotspotAccumulator {
                kind,
                x_bucket,
                y_bucket,
                z_bucket,
                bucket_size_xy: record.bucket_size_xy,
                bucket_size_z: record.bucket_size_z,
                total_elapsed_us: 0,
                span_count: 0,
                pass_count: 0,
                step_count: 0,
                low_yield_exit_count: 0,
            });
        entry.total_elapsed_us += record.elapsed_us;
        entry.span_count += 1;
        entry.pass_count += record.pass_count;
        entry.step_count += record.step_count;
        entry.low_yield_exit_count += record.low_yield_exit_count;
    }

    fn publish_phase(&self, phase: Option<String>) {
        if let Some(phase_sink) = self.phase_sink.as_ref() {
            phase_sink.set_phase(phase);
        }
    }
}

impl ToolpathDebugContext {
    pub fn start_span(&self, kind: DebugSpanKind, label: impl Into<String>) -> ToolpathDebugScope {
        self.recorder
            .start_span_with_parent(self.parent_id, kind, label)
    }

    pub fn record_hotspot(&self, record: &HotspotRecord) {
        self.recorder.record_hotspot(record);
    }

    pub fn add_annotation(&self, move_index: usize, label: impl Into<String>) {
        self.recorder.add_annotation(move_index, label);
    }
}

impl ToolpathDebugScope {
    pub fn id(&self) -> u64 {
        self.span_id
    }

    pub fn context(&self) -> ToolpathDebugContext {
        ToolpathDebugContext {
            recorder: self.recorder.clone(),
            parent_id: Some(self.span_id),
        }
    }

    pub fn set_xy_bbox(&self, bbox: ToolpathDebugBounds2) {
        self.update_span(|span| span.xy_bbox = Some(bbox));
    }

    pub fn set_z_level(&self, z_level: f64) {
        self.update_span(|span| span.z_level = Some(z_level));
    }

    pub fn set_move_range(&self, move_start: usize, move_end: usize) {
        self.update_span(|span| {
            span.move_start = Some(move_start);
            span.move_end = Some(move_end);
        });
    }

    pub fn set_exit_reason(&self, exit_reason: impl Into<String>) {
        self.update_span(|span| span.exit_reason = Some(exit_reason.into()));
    }

    pub fn set_counter(&self, key: impl Into<String>, value: f64) {
        self.update_span(|span| {
            span.counters.insert(key.into(), value);
        });
    }

    pub fn finish(mut self) {
        self.finish_inner();
    }

    #[expect(
        clippy::expect_used,
        reason = "Mutex::lock only fails if poisoned (panic in another thread)"
    )]
    fn update_span(&self, apply: impl FnOnce(&mut ToolpathDebugSpan)) {
        let mut state = self.recorder.inner.lock().expect("debug recorder poisoned");
        if let Some(span) = state.spans.get_mut(&self.span_id) {
            apply(span);
        }
    }

    #[expect(
        clippy::expect_used,
        reason = "Mutex::lock only fails if poisoned (panic in another thread)"
    )]
    fn finish_inner(&mut self) {
        if self.finished {
            return;
        }
        let mut state = self.recorder.inner.lock().expect("debug recorder poisoned");
        let parent_phase = state.spans.get(&self.span_id).and_then(|span| {
            span.parent_id.and_then(|parent_id| {
                state.spans.get(&parent_id).map(|parent| {
                    if parent.label.is_empty() {
                        parent.kind.clone()
                    } else {
                        parent.label.clone()
                    }
                })
            })
        });
        let elapsed_us = state.started_at.elapsed().as_micros() as u64;
        if let Some(span) = state.spans.get_mut(&self.span_id) {
            span.elapsed_us = elapsed_us.saturating_sub(span.start_us);
        }
        drop(state);
        self.recorder.publish_phase(parent_phase);
        self.finished = true;
    }
}

impl Drop for ToolpathDebugScope {
    fn drop(&mut self) {
        self.finish_inner();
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

    /// F017: every kind has its own key, and the key reads back as the kind.
    #[test]
    fn every_debug_span_kind_has_a_distinct_key() {
        let mut keys: Vec<&str> = DebugSpanKind::ALL.iter().map(|k| k.as_key()).collect();
        keys.sort_unstable();
        keys.dedup();
        assert_eq!(
            keys.len(),
            DebugSpanKind::ALL.len(),
            "two kinds share a key"
        );
        for kind in DebugSpanKind::ALL {
            assert_eq!(DebugSpanKind::from_key(kind.as_key()), Some(kind));
            assert!(!kind.help().is_empty(), "{kind:?} has no help");
        }
        assert_eq!(DebugSpanKind::from_key("pre_stamp"), None);
    }

    /// Row 56: the sorted insert gives the list of a push and a stable sort.
    #[test]
    fn add_annotation_keeps_the_order_of_a_stable_sort_row56() {
        let added = [
            (7, "cap end"),
            (2, "region"),
            (7, "cap start"),
            (0, "level"),
            (2, "region"),
            (7, "cap end"),
            (2, "band"),
            (9, ""),
            (7, "cap"),
            (0, "level"),
        ];
        let recorder = ToolpathDebugRecorder::new("Adaptive 3D", "3D Rough");
        let ctx = recorder.root_context();
        let mut sorted: Vec<ToolpathDebugAnnotation> = Vec::new();
        for (move_index, label) in added {
            ctx.add_annotation(move_index, label);
            sorted.push(ToolpathDebugAnnotation {
                move_index,
                label: label.to_owned(),
            });
            sorted.sort_by_key(|held| (held.move_index, held.label.clone()));
        }
        assert_eq!(recorder.finish().annotations, sorted);
    }

    #[test]
    fn recorder_serializes_spans_and_hotspots() {
        let recorder = ToolpathDebugRecorder::new("Adaptive 3D", "3D Rough");
        let ctx = recorder.root_context();
        let span = ctx.start_span(DebugSpanKind::CoreGenerate, "Generate");
        span.set_z_level(-2.5);
        span.set_counter("passes", 3.0);
        span.finish();
        ctx.record_hotspot(&HotspotRecord {
            kind: "adaptive_pass".into(),
            center_x: 12.0,
            center_y: -4.0,
            z_level: Some(-2.5),
            bucket_size_xy: 6.0,
            bucket_size_z: Some(0.5),
            elapsed_us: 3_200,
            pass_count: 1,
            step_count: 24,
            low_yield_exit_count: 1,
        });
        ctx.add_annotation(17, "Pass 1");
        let trace = recorder.finish();

        assert_eq!(trace.summary.span_count, 1);
        assert_eq!(trace.summary.hotspot_count, 1);
        assert_eq!(trace.annotations.len(), 1);

        let json = serde_json::to_string(&trace).expect("serialize trace");
        assert!(json.contains("\"core_generate\""));
        assert!(json.contains("\"adaptive_pass\""));
    }

    #[test]
    fn hotspot_aggregation_merges_nearby_samples() {
        let recorder = ToolpathDebugRecorder::new("Adaptive", "2D Rough");
        let ctx = recorder.root_context();
        ctx.record_hotspot(&HotspotRecord {
            kind: "adaptive_pass".into(),
            center_x: 10.0,
            center_y: 10.0,
            z_level: Some(-1.0),
            bucket_size_xy: 6.0,
            bucket_size_z: Some(0.5),
            elapsed_us: 1_000,
            pass_count: 1,
            step_count: 12,
            low_yield_exit_count: 0,
        });
        ctx.record_hotspot(&HotspotRecord {
            kind: "adaptive_pass".into(),
            center_x: 10.5,
            center_y: 9.5,
            z_level: Some(-0.9),
            bucket_size_xy: 6.0,
            bucket_size_z: Some(0.5),
            elapsed_us: 2_500,
            pass_count: 2,
            step_count: 18,
            low_yield_exit_count: 1,
        });

        let trace = recorder.finish();
        assert_eq!(trace.hotspots.len(), 1);
        assert_eq!(trace.hotspots[0].total_elapsed_us, 3_500);
        assert_eq!(trace.hotspots[0].pass_count, 3);
        assert_eq!(trace.hotspots[0].step_count, 30);
        assert_eq!(trace.hotspots[0].low_yield_exit_count, 1);
    }
}
