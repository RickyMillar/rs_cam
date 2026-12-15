//! The viewport camera as GUI view state (design A, commit C2).
//!
//! `CameraState` holds the `OrbitCamera`. The field is private, so every
//! pose write goes through a method here. The compiler holds that rule. The
//! camera math stays in `render::camera`; this wrapper adds no arithmetic.
//!
//! F096: the camera is view state. It is not a `Command`, it does not write
//! the session, and it does not stale a result. The project file and the
//! setup sheet do not hold it.

use nalgebra::Point3;
use rs_cam_core::geo::BoundingBox3;

use super::AppState;
use super::selection::Selection;
use crate::render::camera::{
    CameraPose, DISTANCE_RANGE, FitFrame, OrbitCamera, PITCH_LIMIT, ProjectionMode, ViewPreset,
};

/// How a pose write lands (design A, C4).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum CameraWrite {
    /// At once: every MCP write, the fit after a load or an import.
    Instant,
    /// Over `duration` seconds from the clock time `now` (egui
    /// `input.time`): the key presets, Reset View, the orientation preview
    /// and the GUI "Show me". The app passes `ui::tokens::MOTION_SLOW`.
    Eased { now: f64, duration: f64 },
}

/// An eased move from one pose to another (design A §3, the page `tween`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CameraMotion {
    from: CameraPose,
    to: CameraPose,
    /// The shortest arc from `from.yaw` to `to.yaw`.
    yaw_step: f32,
    started: f64,
    duration: f64,
}

impl CameraMotion {
    /// A move from `from` to `to` that starts at `now` and lasts `duration`
    /// seconds. The yaw turns the short way:
    /// `atan2(sin(to.yaw - from.yaw), cos(to.yaw - from.yaw))`.
    pub fn new(from: CameraPose, to: CameraPose, now: f64, duration: f64) -> Self {
        let delta = to.yaw - from.yaw;
        Self {
            from,
            to,
            yaw_step: delta.sin().atan2(delta.cos()),
            started: now,
            duration,
        }
    }

    /// The part of the move done at `now`, in [0, 1]. A move with no
    /// duration is done.
    pub fn progress(&self, now: f64) -> f32 {
        if self.duration <= 0.0 {
            return 1.0;
        }
        ((now - self.started) / self.duration).clamp(0.0, 1.0) as f32
    }

    /// The pose at `now`: target, distance and pitch linear in the eased
    /// progress, the yaw along the short arc. At the end it gives `to`
    /// itself, so the end pose equals an instant write bit for bit.
    pub fn sample(&self, now: f64) -> CameraPose {
        let t = self.progress(now);
        if t >= 1.0 {
            return self.to;
        }
        let s = ease_in_out_cubic(t);
        let (a, b) = (self.from, self.to);
        CameraPose {
            target: a.target + (b.target - a.target) * s,
            distance: a.distance + (b.distance - a.distance) * s,
            yaw: a.yaw + self.yaw_step * s,
            pitch: a.pitch + (b.pitch - a.pitch) * s,
        }
    }

    /// The pose the move ends at.
    pub fn to(&self) -> CameraPose {
        self.to
    }
}

/// The ease-in-out cubic of the page `tween`: slow at both ends.
pub fn ease_in_out_cubic(t: f32) -> f32 {
    if t < 0.5 {
        4.0 * t * t * t
    } else {
        1.0 - (-2.0 * t + 2.0).powi(3) / 2.0
    }
}

/// The viewport camera. Read it with [`CameraState::pose`]; write it with
/// the other methods.
#[derive(Debug, Clone, Default)]
pub struct CameraState {
    pose: OrbitCamera,
    /// The eased move that runs, if any (C4).
    motion: Option<CameraMotion>,
    /// The free rect of the viewport (F20): the area that the dock band
    /// does not cover, where a fit frames the work. `app/viewport.rs`
    /// derives it each frame ([`free_frame`]); no operator control writes
    /// it. `FitFrame::FULL` until the first frame.
    free: FitFrame,
    /// True once the first-result rule ran since the last load or import
    /// ([`frame_first_result`]). [`frame_new_work`] clears it. It is camera
    /// state, not a viewport flag: a `bool` of `ViewportState` is an
    /// overlay with a registry row (`overlays_registry`).
    first_result_framed: bool,
}

impl CameraState {
    /// The free rect that a fit frames into (F20).
    pub fn free_frame(&self) -> FitFrame {
        self.free
    }

    /// Write the free rect of this frame. The viewport calls it each frame.
    pub fn set_free_frame(&mut self, frame: FitFrame) {
        self.free = frame;
    }

    /// True once the first-result rule ran since the last load or import.
    pub fn first_result_framed(&self) -> bool {
        self.first_result_framed
    }

    /// The camera: the one read door (view-projection, eye, projection to
    /// the screen, the pick ray).
    pub fn pose(&self) -> &OrbitCamera {
        &self.pose
    }

    /// Write a pose. Every pose write ends here. `OrbitCamera::set_pose`
    /// clamps the pitch and the distance.
    ///
    /// An `Instant` write lands now and drops a running move. An `Eased`
    /// write starts a move from the present (sampled) pose, so a second
    /// write during a move does not jump.
    pub fn set_pose(&mut self, to: CameraPose, how: CameraWrite) {
        match how {
            CameraWrite::Eased { now, duration } if duration > 0.0 => {
                let from = self.motion.map_or(self.pose.pose(), |m| m.sample(now));
                // The end pose is clamped as an instant write clamps it.
                let mut end = self.pose;
                end.set_pose(to);
                self.pose.set_pose(from);
                self.motion = Some(CameraMotion::new(from, end.pose(), now, duration));
            }
            CameraWrite::Eased { .. } | CameraWrite::Instant => {
                self.motion = None;
                self.pose.set_pose(to);
            }
        }
    }

    /// Turn the camera to a view preset. The target and the distance do not
    /// change.
    pub fn preset(&mut self, p: ViewPreset, how: CameraWrite) {
        self.set_pose(self.end_pose().preset_pose(p), how);
    }

    /// Turn the camera to `yaw` and `pitch`. The target and the distance do
    /// not change.
    pub fn orientation(&mut self, yaw: f32, pitch: f32, how: CameraWrite) {
        self.set_pose(
            CameraPose {
                yaw,
                pitch,
                ..self.end_pose().pose()
            },
            how,
        );
    }

    /// Frame the box `min`..`max` in the free rect of `frame`
    /// (`OrbitCamera::frame_pose`).
    pub fn frame(&mut self, min: [f32; 3], max: [f32; 3], frame: FitFrame, how: CameraWrite) {
        self.set_pose(self.end_pose().frame_pose(min, max, frame), how);
    }

    /// The camera a running move ends at, else the present camera. A
    /// preset or a fit during a move keeps the target of the move.
    fn end_pose(&self) -> OrbitCamera {
        let mut camera = self.pose;
        if let Some(motion) = self.motion {
            camera.set_pose(motion.to());
        }
        camera
    }

    /// True while an eased move runs.
    pub fn is_moving(&self) -> bool {
        self.motion.is_some()
    }

    /// Write the pose of the running move at `now`. True while the move
    /// runs; at its end it writes the end pose, drops the move and gives
    /// false. With no move it gives false. The frame reads the answer to
    /// ask for the next frame (G-LV.1).
    pub fn advance(&mut self, now: f64) -> bool {
        let Some(motion) = self.motion else {
            return false;
        };
        if motion.progress(now) >= 1.0 {
            self.pose.set_pose(motion.to());
            self.motion = None;
            false
        } else {
            self.pose.set_pose(motion.sample(now));
            true
        }
    }

    /// End a running move at once on its end pose (an MCP screenshot).
    pub fn finish(&mut self) {
        if let Some(motion) = self.motion.take() {
            self.pose.set_pose(motion.to());
        }
    }

    /// Set the projection mode. It drops a running move.
    pub fn set_projection(&mut self, mode: ProjectionMode) {
        self.motion = None;
        self.pose.projection = mode;
    }

    /// Toggle between the perspective and the orthographic projection. It
    /// drops a running move.
    pub fn toggle_projection(&mut self) {
        self.motion = None;
        self.pose.toggle_projection();
    }

    /// Orbit about `pivot` by a drag of `(dx, dy)` pixels. It drops a
    /// running move and starts from the sampled pose.
    pub fn orbit_about(&mut self, pivot: Point3<f32>, dx: f32, dy: f32) {
        let mut next = self.pose;
        next.orbit_about(pivot, dx, dy);
        self.set_pose(next.pose(), CameraWrite::Instant);
    }

    /// Zoom by the distance ratio `k` toward `point`. It drops a running
    /// move.
    pub fn zoom_toward(&mut self, point: Point3<f32>, k: f32) {
        let mut next = self.pose;
        next.zoom_toward(point, k);
        self.set_pose(next.pose(), CameraWrite::Instant);
    }

    /// Pan by a drag of `(dx, dy)` pixels in a viewport `vh` pixels high. It
    /// drops a running move.
    pub fn pan_pixels(&mut self, dx: f32, dy: f32, vh: f32, grab_depth: Option<f32>) {
        let mut next = self.pose;
        next.pan_pixels(dx, dy, vh, grab_depth);
        self.set_pose(next.pose(), CameraWrite::Instant);
    }
}

/// The yaw and the pitch of the orientation preview of `face` (the
/// `PreviewOrientation` command). The side views read the same yaw table as
/// the view presets (`render::camera::YAW_*`), so `FaceUp::Front` and
/// `ViewPreset::Front` give one view. Top and Bottom keep `yaw_now`.
pub fn face_up_orientation(face: super::job::FaceUp, yaw_now: f32) -> (f32, f32) {
    use super::job::FaceUp;
    use crate::render::camera::{YAW_BACK, YAW_FRONT, YAW_LEFT, YAW_RIGHT};
    match face {
        FaceUp::Top => (yaw_now, PITCH_LIMIT),
        FaceUp::Bottom => (yaw_now, -PITCH_LIMIT),
        FaceUp::Front => (YAW_FRONT, 0.0),
        FaceUp::Back => (YAW_BACK, 0.0),
        FaceUp::Right => (YAW_RIGHT, 0.0),
        FaceUp::Left => (YAW_LEFT, 0.0),
    }
}

/// The bounding box of the first model that has one. MCP `fit: model`
/// refuses without it.
fn first_model_bbox(session: &rs_cam_core::session::ProjectSession) -> Option<BoundingBox3> {
    session
        .models()
        .iter()
        .find_map(rs_cam_core::session::LoadedModel::bbox)
}

/// The work box (F20): the stock box united with the box of every visible
/// model, in the display frame of the active setup
/// (`pin_view::active_display_setup`), where the viewport draws them. The
/// stock box is the drawn one (`gpu_upload::reference::upload_stock`); a
/// model box takes its eight corners through the setup transform, as the
/// mesh upload moves the mesh.
pub fn work_box(state: &AppState) -> BoundingBox3 {
    let session = state.session();
    let stock = session.stock_config();
    let frame = super::pin_view::active_display_setup(session, state.focus()).map(|(f, _)| f);
    let mut work = match frame.as_ref() {
        Some(setup) => {
            let (w, d, h) = setup.effective_stock(stock);
            BoundingBox3 {
                min: rs_cam_core::geo::P3::new(0.0, 0.0, 0.0),
                max: rs_cam_core::geo::P3::new(w, d, h),
            }
        }
        None => stock.bbox(),
    };
    let visibility = &state.overlays.model_visibility;
    for model in session.models() {
        if !visibility.is_visible(model.id) {
            continue;
        }
        let Some(bbox) = model.bbox() else {
            continue;
        };
        for corner in box_corners(&bbox) {
            let p = frame
                .as_ref()
                .map_or(corner, |setup| setup.transform_point(corner, stock));
            work.expand_to(p);
        }
    }
    work
}

/// The eight corners of `bbox`.
fn box_corners(bbox: &BoundingBox3) -> [rs_cam_core::geo::P3; 8] {
    let (a, b) = (bbox.min, bbox.max);
    [
        rs_cam_core::geo::P3::new(a.x, a.y, a.z),
        rs_cam_core::geo::P3::new(b.x, a.y, a.z),
        rs_cam_core::geo::P3::new(a.x, b.y, a.z),
        rs_cam_core::geo::P3::new(b.x, b.y, a.z),
        rs_cam_core::geo::P3::new(a.x, a.y, b.z),
        rs_cam_core::geo::P3::new(b.x, a.y, b.z),
        rs_cam_core::geo::P3::new(a.x, b.y, b.z),
        rs_cam_core::geo::P3::new(b.x, b.y, b.z),
    ]
}

/// THE fit (F20): frame the work box ([`work_box`]) in the free rect of
/// the viewport ([`CameraState::free_frame`]). Reset View, a rescale and
/// [`frame_new_work`] call it; MCP `fit: model` frames the same box.
pub fn frame_work(state: &mut AppState, how: CameraWrite) {
    let (min, max) = bbox_corners(&work_box(state));
    let frame = state.camera.free_frame();
    state.camera.frame(min, max, frame, how);
}

/// A load, an import or a new project: frame the work ([`frame_work`]) and
/// arm the first-result rule again ([`frame_first_result`]).
pub fn frame_new_work(state: &mut AppState, how: CameraWrite) {
    state.camera.first_result_framed = false;
    frame_work(state, how);
}

/// The first-result rule (F20, ruling O3). The first frame after a load or
/// an import that holds a toolpath result reads the result boxes once. When
/// a box is not inside the free rect at the present camera, it frames the
/// work ([`frame_work`]). Either way the rule is then spent: a later result
/// never moves the camera, so the frame never fights the operator. Returns
/// true when the camera moved.
pub fn frame_first_result(state: &mut AppState, how: CameraWrite) -> bool {
    if state.camera.first_result_framed {
        return false;
    }
    let Some(results) = result_box(state) else {
        return false;
    };
    state.camera.first_result_framed = true;
    if box_in_frame(state.camera.pose(), &results, state.camera.free_frame()) {
        return false;
    }
    frame_work(state, how);
    true
}

/// The union of the boxes of every toolpath result, in the display frame
/// (`SetupFrame::emission_to_display_shift`, the shift the toolpath upload
/// adds). `None` with no result.
fn result_box(state: &AppState) -> Option<BoundingBox3> {
    let session = state.session();
    let stock = session.stock_config();
    let mut out: Option<BoundingBox3> = None;
    for (index, tc) in session.toolpath_configs().iter().enumerate() {
        let Some(result) = session.result_at(index) else {
            continue;
        };
        let toolpath = result.toolpath();
        if toolpath.moves.is_empty() {
            continue;
        }
        let shift = super::display_frame::toolpath_setup_frame(session, tc.id)
            .map_or(rs_cam_core::geo::P3::new(0.0, 0.0, 0.0), |frame| {
                frame.emission_to_display_shift(stock)
            });
        let (lo, hi) = toolpath.bounding_box();
        for p in [lo, hi] {
            let p = rs_cam_core::geo::P3::new(p[0] + shift.x, p[1] + shift.y, p[2] + shift.z);
            match out.as_mut() {
                Some(bbox) => bbox.expand_to(p),
                None => out = Some(BoundingBox3 { min: p, max: p }),
            }
        }
    }
    out
}

/// True when every corner of `bbox` projects inside the free rect of
/// `frame` at the camera `camera`.
pub fn box_in_frame(camera: &OrbitCamera, bbox: &BoundingBox3, frame: FitFrame) -> bool {
    box_corners(bbox).into_iter().all(|p| {
        camera
            .project_to_screen([p.x as f32, p.y as f32, p.z as f32], frame.aspect, 1.0, 1.0)
            .is_some_and(|[x, y]| frame.free.contains(egui::pos2(x, y)))
    })
}

/// The free rect of the viewport `viewport` for this frame (F20): the
/// viewport minus the band from the top of the dock (the target line and
/// the bar) or of the legend line, whichever is higher, down to the bottom.
/// It reads the area rects of the two that drew (the dock and the legend
/// draw before this). The Simulation timeline is a bottom panel, so
/// `viewport` already ends above it. No area: the whole viewport.
pub fn free_frame(ctx: &egui::Context, viewport: egui::Rect) -> FitFrame {
    let band_top = [
        crate::ui::viewport_overlay::DOCK_AREA_ID,
        crate::ui::overlays::legend_rail::LEGEND_AREA_ID,
    ]
    .into_iter()
    .filter_map(|id| {
        // egui keeps the rect of an area that no longer draws (a legend
        // with no chip); only an area drawn this frame or the last counts.
        let id = egui::Id::new(id);
        ctx.memory(|m| {
            m.areas()
                .is_visible(&egui::LayerId::new(egui::Order::Middle, id))
                .then(|| m.area_rect(id))
                .flatten()
        })
    })
    .filter(|rect| rect.intersects(viewport))
    .map(|rect| rect.min.y)
    .fold(viewport.max.y, f32::min);
    let free = egui::Rect::from_min_max(viewport.min, egui::pos2(viewport.max.x, band_top));
    FitFrame::of(viewport, free)
}

/// The F key and the "Fit selection" button (A C6, CAM-6): frame the picked
/// items of the selected toolpath ([`selection_fit_bounds`]) in the free
/// rect; with no such items, the Reset View route ([`frame_work`]) (design
/// A Q6). MCP `fit: selection` refuses instead.
pub fn fit_selection(state: &mut AppState, how: CameraWrite) {
    match selection_fit_bounds(state) {
        Some(bbox) => {
            let (min, max) = bbox_corners(&bbox);
            let frame = state.camera.free_frame();
            state.camera.frame(min, max, frame, how);
        }
        None => frame_work(state, how),
    }
}

/// The corners of a core box as the `f32` arrays that the camera takes.
pub fn bbox_corners(bbox: &rs_cam_core::geo::BoundingBox3) -> ([f32; 3], [f32; 3]) {
    (
        [bbox.min.x as f32, bbox.min.y as f32, bbox.min.z as f32],
        [bbox.max.x as f32, bbox.max.y as f32, bbox.max.z as f32],
    )
}

// ── The MCP camera door (design A, C5) ─────────────────────────────────

/// What `set_ui_view camera.fit` frames.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FitTarget {
    /// The work box: the Reset View rule ([`work_box`]). It needs a
    /// model.
    Model,
    /// The picked items of the selected toolpath ([`selection_fit_bounds`]).
    Selection,
}

/// A pose patch in radians. An omitted field keeps its value.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct PosePatch {
    pub target: Option<Point3<f32>>,
    pub distance: Option<f32>,
    pub yaw: Option<f32>,
    pub pitch: Option<f32>,
}

/// The camera part of a `set_ui_view` call, in crate types.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct CameraRequest {
    pub preset: Option<ViewPreset>,
    pub projection: Option<ProjectionMode>,
    pub fit: Option<FitTarget>,
    pub pose: PosePatch,
}

/// The camera after a call: what the `set_ui_view` reply and `get_ui_view`
/// echo.
#[derive(Debug, Clone, Copy)]
pub struct CameraEcho {
    pub pose: CameraPose,
    pub projection: ProjectionMode,
    /// The vertical field of view, radians.
    pub fov: f32,
    /// The preset whose yaw and pitch the pose holds exactly, if any.
    pub view_preset: Option<ViewPreset>,
    /// The box that this call framed, if it framed one.
    pub framed: Option<BoundingBox3>,
}

/// The camera of `state` as an echo, with no framed box.
pub fn camera_echo(state: &AppState) -> CameraEcho {
    let camera = state.camera.pose();
    let pose = camera.pose();
    let view_preset = ViewPreset::ALL.into_iter().find(|p| {
        let preset = camera.preset_pose(*p);
        preset.yaw == pose.yaw && preset.pitch == pose.pitch
    });
    CameraEcho {
        pose,
        projection: camera.projection,
        fov: camera.fov,
        view_preset,
        framed: None,
    }
}

/// The box that `fit: selection` frames: the picked items of the
/// toolpath that `focus` names, through the "Show me" bounds routine
/// (`display_frame::selection_frame_bounds`). `None` with no toolpath focus or no
/// picked item.
fn selection_fit_bounds_for(state: &AppState, focus: &Selection) -> Option<BoundingBox3> {
    let Selection::Toolpath(id) = *focus else {
        return None;
    };
    let session = state.session();
    let (_, tc) = session.find_toolpath_config_by_id(id)?;
    let target = super::selection_highlight::highlight_target(tc);
    let report = session.selection_status(tc, target).ok()?;
    if report.selected.is_empty() {
        return None;
    }
    crate::state::display_frame::selection_frame_bounds(session, id, &report.selected)
}

/// The box that `fit: selection` frames for the present focus.
pub fn selection_fit_bounds(state: &AppState) -> Option<BoundingBox3> {
    selection_fit_bounds_for(state, state.focus())
}

/// Check every field of `req` before any part of a call applies.
///
/// `focus` is the focus that the call leaves when the camera applies (a
/// `toolpath_index` in the same call moves it). `with_frame_items` is true
/// when the same call frames items: two framings in one call are refused.
pub fn check_camera_request(
    state: &AppState,
    req: &CameraRequest,
    focus: &Selection,
    with_frame_items: bool,
) -> Result<(), String> {
    let PosePatch {
        target,
        distance,
        yaw,
        pitch,
    } = req.pose;
    if let Some(t) = target
        && !(t.x.is_finite() && t.y.is_finite() && t.z.is_finite())
    {
        return Err("camera.pose.target must be three finite numbers".to_owned());
    }
    if let Some(d) = distance
        && !(d.is_finite() && (DISTANCE_RANGE.0..=DISTANCE_RANGE.1).contains(&d))
    {
        return Err(format!(
            "camera.pose.distance must be a finite number in [{}, {}] mm",
            DISTANCE_RANGE.0, DISTANCE_RANGE.1
        ));
    }
    if let Some(y) = yaw
        && !y.is_finite()
    {
        return Err("camera.pose.yaw_deg must be a finite number".to_owned());
    }
    if let Some(p) = pitch
        && !(p.is_finite() && p.abs() <= PITCH_LIMIT)
    {
        return Err(format!(
            "camera.pose.pitch_deg must be a finite number in [-{0:.3}, {0:.3}] degrees",
            f64::from(PITCH_LIMIT).to_degrees()
        ));
    }
    match req.fit {
        Some(_) if with_frame_items => {
            Err("camera.fit and frame_items both frame the camera; send one".to_owned())
        }
        Some(FitTarget::Model) if first_model_bbox(state.session()).is_none() => {
            Err("camera.fit model needs a model; the project has none".to_owned())
        }
        Some(FitTarget::Selection) if selection_fit_bounds_for(state, focus).is_none() => {
            Err("fit selection needs a selected toolpath with picked items".to_owned())
        }
        Some(FitTarget::Model | FitTarget::Selection) | None => Ok(()),
    }
}

/// The one door MCP uses to move the camera. It checks every field first
/// ([`check_camera_request`] with the present focus); a refusal changes
/// nothing. Then it applies in the order fit, preset, projection, pose.
/// Every write is instant.
pub fn apply_camera_request(
    state: &mut AppState,
    req: &CameraRequest,
) -> Result<CameraEcho, String> {
    let focus = state.focus().clone();
    check_camera_request(state, req, &focus, false)?;
    let framed = match req.fit {
        Some(FitTarget::Model) => Some(work_box(state)),
        Some(FitTarget::Selection) => selection_fit_bounds(state),
        None => None,
    };
    // Every MCP write is instant and drops a running GUI move.
    state.camera.finish();
    if let Some(bbox) = framed {
        let (min, max) = bbox_corners(&bbox);
        let frame = state.camera.free_frame();
        state.camera.frame(min, max, frame, CameraWrite::Instant);
    }
    if let Some(preset) = req.preset {
        state.camera.preset(preset, CameraWrite::Instant);
    }
    if let Some(mode) = req.projection {
        state.camera.set_projection(mode);
    }
    let PosePatch {
        target,
        distance,
        yaw,
        pitch,
    } = req.pose;
    let now = state.camera.pose().pose();
    state.camera.set_pose(
        CameraPose {
            target: target.unwrap_or(now.target),
            distance: distance.unwrap_or(now.distance),
            yaw: yaw.unwrap_or(now.yaw),
            pitch: pitch.unwrap_or(now.pitch),
        },
        CameraWrite::Instant,
    );
    Ok(CameraEcho {
        framed,
        ..camera_echo(state)
    })
}

/// The wire mirrors (`rs_cam_mcp`): an exhaustive `match` in each
/// direction (F166), and a full destructure of the camera object (F118).
/// Degrees on the wire, radians here (A-Q5).
#[cfg(feature = "mcp")]
mod wire {
    use super::{CameraRequest, FitTarget, PosePatch, ProjectionMode, ViewPreset};
    use nalgebra::Point3;
    use rs_cam_mcp::server::{
        CameraParam, CameraPoseParam, FitParam, ProjectionParam, ViewPresetParam,
    };

    impl From<ViewPresetParam> for ViewPreset {
        fn from(p: ViewPresetParam) -> Self {
            match p {
                ViewPresetParam::Top => Self::Top,
                ViewPresetParam::Bottom => Self::Bottom,
                ViewPresetParam::Front => Self::Front,
                ViewPresetParam::Back => Self::Back,
                ViewPresetParam::Right => Self::Right,
                ViewPresetParam::Left => Self::Left,
                ViewPresetParam::Iso => Self::Isometric,
            }
        }
    }

    impl From<ViewPreset> for ViewPresetParam {
        fn from(p: ViewPreset) -> Self {
            match p {
                ViewPreset::Top => Self::Top,
                ViewPreset::Bottom => Self::Bottom,
                ViewPreset::Front => Self::Front,
                ViewPreset::Back => Self::Back,
                ViewPreset::Right => Self::Right,
                ViewPreset::Left => Self::Left,
                ViewPreset::Isometric => Self::Iso,
            }
        }
    }

    impl From<ProjectionParam> for ProjectionMode {
        fn from(p: ProjectionParam) -> Self {
            match p {
                ProjectionParam::Perspective => Self::Perspective,
                ProjectionParam::Orthographic => Self::Orthographic,
            }
        }
    }

    impl From<ProjectionMode> for ProjectionParam {
        fn from(p: ProjectionMode) -> Self {
            match p {
                ProjectionMode::Perspective => Self::Perspective,
                ProjectionMode::Orthographic => Self::Orthographic,
            }
        }
    }

    impl From<FitParam> for FitTarget {
        fn from(p: FitParam) -> Self {
            match p {
                FitParam::Model => Self::Model,
                FitParam::Selection => Self::Selection,
            }
        }
    }

    impl From<FitTarget> for FitParam {
        fn from(p: FitTarget) -> Self {
            match p {
                FitTarget::Model => Self::Model,
                FitTarget::Selection => Self::Selection,
            }
        }
    }

    impl From<CameraParam> for CameraRequest {
        fn from(param: CameraParam) -> Self {
            let CameraParam {
                preset,
                projection,
                fit,
                pose,
            } = param;
            let CameraPoseParam {
                target,
                distance,
                yaw_deg,
                pitch_deg,
            } = pose.unwrap_or_default();
            Self {
                preset: preset.map(Into::into),
                projection: projection.map(Into::into),
                fit: fit.map(Into::into),
                pose: PosePatch {
                    target: target.map(|[x, y, z]| Point3::new(x as f32, y as f32, z as f32)),
                    distance: distance.map(|d| d as f32),
                    yaw: yaw_deg.map(|d| d.to_radians() as f32),
                    pitch: pitch_deg.map(|d| d.to_radians() as f32),
                },
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cast(m: [[f32; 4]; 4]) -> [[u32; 4]; 4] {
        m.map(|row| row.map(f32::to_bits))
    }

    #[test]
    fn the_camera_state_has_one_write_door_c2() {
        // `set_pose` clamps the pitch and the distance.
        let mut state = CameraState::default();
        state.set_pose(
            CameraPose {
                target: Point3::new(1.0, 2.0, 3.0),
                distance: 0.0,
                yaw: 0.4,
                pitch: 3.0,
            },
            CameraWrite::Instant,
        );
        let p = state.pose().pose();
        assert_eq!(p.distance, crate::render::camera::DISTANCE_RANGE.0);
        assert_eq!(p.pitch, crate::render::camera::PITCH_LIMIT);

        // `preset` is `set_pose(preset_pose)`: the matrix is bitwise equal.
        for preset in ViewPreset::ALL {
            let mut state = CameraState::default();
            state.preset(preset, CameraWrite::Instant);
            let mut cam = OrbitCamera::new();
            cam.set_pose(cam.preset_pose(preset));
            assert_eq!(
                cast(state.pose().view_proj(16.0 / 9.0)),
                cast(cam.view_proj(16.0 / 9.0)),
                "{preset:?}"
            );
        }

        // `frame` is `set_pose(frame_pose)`.
        let (min, max) = ([-5.0, 2.0, -1.0], [40.0, 22.0, 9.5]);
        let mut state = CameraState::default();
        state.frame(min, max, FitFrame::FULL, CameraWrite::Instant);
        let mut cam = OrbitCamera::new();
        cam.set_pose(cam.frame_pose(min, max, FitFrame::FULL));
        assert_eq!(*state.pose(), cam);
        assert_eq!(
            cast(state.pose().view_proj(16.0 / 9.0)),
            cast(cam.view_proj(16.0 / 9.0))
        );
    }
}
