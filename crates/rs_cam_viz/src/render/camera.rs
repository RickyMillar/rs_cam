use nalgebra::{Matrix4, Point3, Vector3};

/// View preset orientations: the six faces of the view cube and the
/// isometric view.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ViewPreset {
    Top,
    Bottom,
    Front,
    Back,
    Right,
    Left,
    Isometric,
}

impl ViewPreset {
    /// Every preset, in echo order.
    pub const ALL: [Self; 7] = [
        Self::Top,
        Self::Bottom,
        Self::Front,
        Self::Back,
        Self::Right,
        Self::Left,
        Self::Isometric,
    ];
}

/// Camera projection mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProjectionMode {
    Perspective,
    Orthographic,
}

/// The largest pitch magnitude. The camera never looks straight down the Z
/// axis, so the view matrix keeps a defined up vector.
pub const PITCH_LIMIT: f32 = std::f32::consts::FRAC_PI_2 - 0.01;

/// The range that holds the orbit distance.
pub const DISTANCE_RANGE: (f32, f32) = (0.1, 50_000.0);

/// The orbit angle for one pixel of drag.
pub const ORBIT_RAD_PER_PX: f32 = 0.005;

/// The zoom rate for one unit of wheel scroll: `k = exp(-scroll * ZOOM_PER_WHEEL)`.
pub const ZOOM_PER_WHEEL: f32 = 0.001;

/// The yaw that looks at the front of the stock: the eye on -Y, +X to the
/// right of the screen (the Z-up CAD convention, design A Q1).
pub const YAW_FRONT: f32 = -std::f32::consts::FRAC_PI_2;

/// The yaw that looks at the right side: the eye on +X, +Y to the right of
/// the screen.
pub const YAW_RIGHT: f32 = 0.0;

/// The yaw that looks at the back: the eye on +Y, -X to the right.
pub const YAW_BACK: f32 = std::f32::consts::FRAC_PI_2;

/// The yaw that looks at the left side: the eye on -X, -Y to the right.
pub const YAW_LEFT: f32 = std::f32::consts::PI;

/// The yaw of the isometric preset: the mean of [`YAW_FRONT`] and
/// [`YAW_RIGHT`], so the eye sits front-right (+X, -Y).
pub const YAW_ISO: f32 = (YAW_FRONT + YAW_RIGHT) / 2.0;

/// The part of the camera state that a navigation gesture writes.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CameraPose {
    pub target: Point3<f32>,
    pub distance: f32,
    pub yaw: f32,
    pub pitch: f32,
}

/// The part of the viewport that a fit frames into (F20): the aspect of the
/// whole viewport and the free rect, the area that no dock covers.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FitFrame {
    /// The width over the height of the whole viewport.
    pub aspect: f32,
    /// The free rect in 0..1 units of the viewport: x to the right, y down.
    pub free: egui::Rect,
}

impl FitFrame {
    /// The frame where no viewport is known (an MCP call before the first
    /// frame): the whole viewport, aspect 1. A fit at aspect 1 holds the box
    /// in every viewport that is at least as wide as it is high, because a
    /// wider viewport only adds width.
    pub const FULL: Self = Self {
        aspect: 1.0,
        free: egui::Rect {
            min: egui::Pos2 { x: 0.0, y: 0.0 },
            max: egui::Pos2 { x: 1.0, y: 1.0 },
        },
    };

    /// The frame of the viewport rect `viewport` with the free rect `free`,
    /// both in points. A viewport or a free rect under one point in a
    /// direction gives the whole viewport.
    pub fn of(viewport: egui::Rect, free: egui::Rect) -> Self {
        let free = free.intersect(viewport);
        if viewport.width() < 1.0 || viewport.height() < 1.0 {
            return Self::FULL;
        }
        let aspect = viewport.width() / viewport.height();
        if free.width() < 1.0 || free.height() < 1.0 {
            return Self {
                aspect,
                ..Self::FULL
            };
        }
        let unit = |p: egui::Pos2| {
            egui::pos2(
                (p.x - viewport.min.x) / viewport.width(),
                (p.y - viewport.min.y) / viewport.height(),
            )
        };
        Self {
            aspect,
            free: egui::Rect::from_min_max(unit(free.min), unit(free.max)),
        }
    }
}

impl Default for FitFrame {
    fn default() -> Self {
        Self::FULL
    }
}

/// The eye and the three unit axes of the view, in world space. They are
/// the same axes that `OrbitCamera::view_matrix` uses.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CameraBasis {
    pub eye: Point3<f32>,
    /// The unit vector from the eye to the target.
    pub forward: Vector3<f32>,
    /// The unit vector to the right of the screen.
    pub right: Vector3<f32>,
    /// The unit vector to the top of the screen.
    pub up: Vector3<f32>,
}

/// Orbit camera for the 3D viewport.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct OrbitCamera {
    pub target: Point3<f32>,
    pub distance: f32,
    pub yaw: f32,
    pub pitch: f32,
    pub fov: f32,
    pub near: f32,
    pub far: f32,
    pub projection: ProjectionMode,
}

impl OrbitCamera {
    pub fn new() -> Self {
        Self {
            target: Point3::new(0.0, 0.0, 0.0),
            distance: 200.0,
            yaw: std::f32::consts::FRAC_PI_4,
            pitch: std::f32::consts::FRAC_PI_6,
            fov: 45.0_f32.to_radians(),
            near: 0.1,
            far: 10000.0,
            projection: ProjectionMode::Perspective,
        }
    }

    /// Toggle between perspective and orthographic projection.
    pub fn toggle_projection(&mut self) {
        self.projection = match self.projection {
            ProjectionMode::Perspective => ProjectionMode::Orthographic,
            ProjectionMode::Orthographic => ProjectionMode::Perspective,
        };
    }

    /// Camera position in world space.
    pub fn eye(&self) -> Point3<f32> {
        let x = self.distance * self.pitch.cos() * self.yaw.cos();
        let y = self.distance * self.pitch.cos() * self.yaw.sin();
        let z = self.distance * self.pitch.sin();
        self.target + Vector3::new(x, y, z)
    }

    /// View matrix (world -> camera).
    pub fn view_matrix(&self) -> Matrix4<f32> {
        let eye = self.eye();
        let up = Vector3::new(0.0, 0.0, 1.0);
        Matrix4::look_at_rh(&eye, &self.target, &up)
    }

    /// Projection matrix (camera -> clip).
    pub fn projection_matrix(&self, aspect: f32) -> Matrix4<f32> {
        match self.projection {
            ProjectionMode::Perspective => {
                Matrix4::new_perspective(aspect, self.fov, self.near, self.far)
            }
            ProjectionMode::Orthographic => {
                // Match the perspective frustum's visible half-height at the
                // orbit target so toggling feels like a "flatten" rather than
                // a jump. Near/far must allow content on both sides of the
                // target since the origin is clamped by the orbit distance.
                let half_h = self.distance * (self.fov * 0.5).tan();
                let half_w = half_h * aspect;
                Matrix4::new_orthographic(-half_w, half_w, -half_h, half_h, -self.far, self.far)
            }
        }
    }

    /// Combined view-projection matrix.
    #[expect(
        clippy::indexing_slicing,
        reason = "nalgebra 4x4 matrix slice is always 16 elements"
    )]
    pub fn view_proj(&self, aspect: f32) -> [[f32; 4]; 4] {
        let vp = self.projection_matrix(aspect) * self.view_matrix();
        let s = vp.as_slice();
        [
            [s[0], s[1], s[2], s[3]],
            [s[4], s[5], s[6], s[7]],
            [s[8], s[9], s[10], s[11]],
            [s[12], s[13], s[14], s[15]],
        ]
    }

    /// The navigation pose: target, distance, yaw and pitch.
    pub fn pose(&self) -> CameraPose {
        CameraPose {
            target: self.target,
            distance: self.distance,
            yaw: self.yaw,
            pitch: self.pitch,
        }
    }

    /// Write a pose. The function clamps the pitch to `PITCH_LIMIT` and the
    /// distance to `DISTANCE_RANGE`.
    pub fn set_pose(&mut self, pose: CameraPose) {
        self.target = pose.target;
        self.distance = pose.distance.clamp(DISTANCE_RANGE.0, DISTANCE_RANGE.1);
        self.yaw = pose.yaw;
        self.pitch = pose.pitch.clamp(-PITCH_LIMIT, PITCH_LIMIT);
    }

    /// The eye and the view axes. `right` and `up` are the axes of
    /// `Matrix4::look_at_rh` with the world Z axis as up.
    pub fn basis(&self) -> CameraBasis {
        let (sy, cy) = self.yaw.sin_cos();
        let (sp, cp) = self.pitch.sin_cos();
        // The eye sits at `target - forward * distance` (see `eye`).
        let forward = Vector3::new(-cp * cy, -cp * sy, -sp);
        let right = Vector3::new(-sy, cy, 0.0);
        let up = right.cross(&forward);
        CameraBasis {
            eye: self.eye(),
            forward,
            right,
            up,
        }
    }

    /// The point on the ray through the pixel `(sx, sy)` in the plane through
    /// `target` normal to `forward`. `vw` and `vh` are the viewport size in
    /// pixels. The function gives `None` when the ray is parallel to the plane.
    pub fn point_at_target_depth(&self, sx: f32, sy: f32, vw: f32, vh: f32) -> Option<Point3<f32>> {
        if vw <= 0.0 || vh <= 0.0 {
            return None;
        }
        let (origin, dir) = self.unproject_ray(sx, sy, vw / vh, vw, vh)?;
        let forward = self.basis().forward;
        let denom = dir.dot(&forward);
        if denom.abs() < 1e-6 {
            return None;
        }
        let t = (self.target - origin).dot(&forward) / denom;
        Some(origin + dir * t)
    }

    /// The world size of one pixel at the camera depth `depth`. `vh` is the
    /// viewport height in pixels. The orthographic projection ignores
    /// `depth` and uses the half-height of `projection_matrix`.
    pub fn world_per_pixel(&self, depth: f32, vh: f32) -> f32 {
        let tan_half = (self.fov * 0.5).tan();
        match self.projection {
            ProjectionMode::Perspective => 2.0 * depth * tan_half / vh,
            ProjectionMode::Orthographic => {
                let half_h = self.distance * tan_half;
                2.0 * half_h / vh
            }
        }
    }

    /// Orbit about the world point `pivot` by a drag of `(dx, dy)` pixels.
    /// The pivot keeps its camera-space coordinates, so it keeps its pixel in
    /// both projections. The distance does not change. With
    /// `pivot = target` this is the plain turntable orbit.
    pub fn orbit_about(&mut self, pivot: Point3<f32>, dx: f32, dy: f32) {
        let old = self.basis();
        let rel = pivot - old.eye;
        let q = Vector3::new(rel.dot(&old.right), rel.dot(&old.up), rel.dot(&old.forward));
        self.yaw -= dx * ORBIT_RAD_PER_PX;
        self.pitch = (self.pitch + dy * ORBIT_RAD_PER_PX).clamp(-PITCH_LIMIT, PITCH_LIMIT);
        let new = self.basis();
        let eye = pivot - (new.right * q.x + new.up * q.y + new.forward * q.z);
        self.target = eye + new.forward * self.distance;
    }

    /// Zoom by the distance ratio `k` toward the world point `point`. The
    /// move is a homothety about `point` with the clamped ratio, so `point`
    /// keeps its pixel in both projections.
    pub fn zoom_toward(&mut self, point: Point3<f32>, k: f32) {
        let d = self.distance;
        let d_new = (k * d).clamp(DISTANCE_RANGE.0, DISTANCE_RANGE.1);
        let kk = d_new / d;
        self.target += (point - self.target) * (1.0 - kk);
        self.distance = d_new;
    }

    /// Pan by a drag of `(dx, dy)` pixels in a viewport `vh` pixels high.
    /// A point at the camera depth `grab_depth` (default: the target depth)
    /// moves by the same `(dx, dy)` pixels.
    pub fn pan_pixels(&mut self, dx: f32, dy: f32, vh: f32, grab_depth: Option<f32>) {
        if vh <= 0.0 {
            return;
        }
        let s = self.world_per_pixel(grab_depth.unwrap_or(self.distance), vh);
        let b = self.basis();
        self.target += b.right * (-dx * s) + b.up * (dy * s);
    }

    /// The pose of a view preset. The target and the distance do not change.
    ///
    /// Top looks down with the Front yaw, so +X is to the right and +Y up on
    /// the screen (the Z-up CAD convention); Bottom looks up with the same
    /// yaw. Back and Left take [`YAW_BACK`] and [`YAW_LEFT`] of the one yaw
    /// table. Isometric takes the yaw
    /// [`YAW_ISO`], the mean of the Front and Right yaws (the eye front-right
    /// and above), and keeps the pitch pi/6.
    pub fn preset_pose(&self, preset: ViewPreset) -> CameraPose {
        let (yaw, pitch) = match preset {
            ViewPreset::Top => (YAW_FRONT, PITCH_LIMIT),
            ViewPreset::Bottom => (YAW_FRONT, -PITCH_LIMIT),
            ViewPreset::Front => (YAW_FRONT, 0.0),
            ViewPreset::Back => (YAW_BACK, 0.0),
            ViewPreset::Right => (YAW_RIGHT, 0.0),
            ViewPreset::Left => (YAW_LEFT, 0.0),
            ViewPreset::Isometric => (YAW_ISO, std::f32::consts::FRAC_PI_6),
        };
        CameraPose {
            yaw,
            pitch,
            ..self.pose()
        }
    }

    /// The pose that frames the box `min`..`max` inside the free rect of
    /// `frame` (F20). The yaw and the pitch do not change.
    ///
    /// The box is held by its bounding sphere: the centre `c` and the radius
    /// `r = |max - min| / 2`. Let `t = tan(fov / 2)`. In the tangent plane
    /// (one unit in front of the eye) the full viewport spans `±t·aspect`
    /// across and `±t` up. The free rect, in 0..1 units with y down, has the
    /// half extents `hx = fw·t·aspect`, `hy = fh·t` and its centre at
    /// `tx = (x0 + x1 - 1)·t·aspect`, `ty = (1 - y0 - y1)·t`.
    ///
    /// - Perspective: the sphere centre sits on the ray through the free
    ///   centre at the depth `d`. A side plane of the free frustum at the
    ///   tangent `s` lies `d·h / sqrt(1 + s²)` from the centre, with
    ///   `s = |tc| + h` the far side. The sphere fits when that is at least
    ///   `r`: `d = r·sqrt(1 + (|tc| + h)²) / h`, the larger of the two
    ///   axes. With a centred free rect this is `r / sin(atan(h))`: the
    ///   radius over the sine of the limiting half angle.
    /// - Orthographic: `projection_matrix` shows `±d·t·aspect` by `±d·t`,
    ///   so the free rect shows `±d·hx` by `±d·hy` about `d·(tx, ty)`. The
    ///   sphere fits when `d = r / min(hx, hy)`.
    ///
    /// In both, the target is `c - d·(tx·right + ty·up)` at the distance
    /// `d`, so `c` falls on the centre of the free rect.
    pub fn frame_pose(&self, min: [f32; 3], max: [f32; 3], frame: FitFrame) -> CameraPose {
        let centre = Point3::new(
            (min[0] + max[0]) * 0.5,
            (min[1] + max[1]) * 0.5,
            (min[2] + max[2]) * 0.5,
        );
        let radius = Vector3::new(max[0] - min[0], max[1] - min[1], max[2] - min[2]).norm() * 0.5;
        let t = (self.fov * 0.5).tan();
        let tan_x = t * frame.aspect;
        let free = frame.free;
        let hx = free.width() * tan_x;
        let hy = free.height() * t;
        let tx = (free.min.x + free.max.x - 1.0) * tan_x;
        let ty = (1.0 - free.min.y - free.max.y) * t;
        let distance = match self.projection {
            ProjectionMode::Perspective => {
                let axis = |tc: f32, h: f32| radius * (1.0 + (tc.abs() + h).powi(2)).sqrt() / h;
                axis(tx, hx).max(axis(ty, hy))
            }
            ProjectionMode::Orthographic => radius / hx.min(hy),
        };
        let basis = self.basis();
        CameraPose {
            target: centre - (basis.right * tx + basis.up * ty) * distance,
            distance,
            ..self.pose()
        }
    }

    /// Project a world-space point to screen coordinates (in pixels).
    /// Returns None if the point is behind the camera.
    pub fn project_to_screen(
        &self,
        world: [f32; 3],
        aspect: f32,
        viewport_w: f32,
        viewport_h: f32,
    ) -> Option<[f32; 2]> {
        let vp = self.projection_matrix(aspect) * self.view_matrix();
        let p = nalgebra::Vector4::new(world[0], world[1], world[2], 1.0);
        let clip = vp * p;
        if clip.w <= 0.0 {
            return None; // behind camera
        }
        let ndc_x = clip.x / clip.w;
        let ndc_y = clip.y / clip.w;
        let screen_x = (ndc_x + 1.0) * 0.5 * viewport_w;
        let screen_y = (1.0 - ndc_y) * 0.5 * viewport_h; // flip Y for screen coords
        Some([screen_x, screen_y])
    }

    /// Cast a ray from screen pixel coordinates into world space.
    /// Returns `(origin, direction)` where origin is on the near plane
    /// and direction is a normalized world-space vector.
    pub fn unproject_ray(
        &self,
        screen_x: f32,
        screen_y: f32,
        aspect: f32,
        viewport_w: f32,
        viewport_h: f32,
    ) -> Option<(Point3<f32>, Vector3<f32>)> {
        let vp = self.projection_matrix(aspect) * self.view_matrix();
        let inv_vp = vp.try_inverse()?;

        // Screen pixels → NDC (same convention as project_to_screen)
        let ndc_x = (screen_x / viewport_w) * 2.0 - 1.0;
        let ndc_y = 1.0 - (screen_y / viewport_h) * 2.0;

        // Unproject near and far plane points
        let near_clip = nalgebra::Vector4::new(ndc_x, ndc_y, -1.0, 1.0);
        let far_clip = nalgebra::Vector4::new(ndc_x, ndc_y, 1.0, 1.0);

        let near_world = inv_vp * near_clip;
        let far_world = inv_vp * far_clip;

        if near_world.w.abs() < 1e-10 || far_world.w.abs() < 1e-10 {
            return None;
        }

        let near_pt = Point3::new(
            near_world.x / near_world.w,
            near_world.y / near_world.w,
            near_world.z / near_world.w,
        );
        let far_pt = Point3::new(
            far_world.x / far_world.w,
            far_world.y / far_world.w,
            far_world.z / far_world.w,
        );

        let dir = (far_pt - near_pt).normalize();
        Some((near_pt, dir))
    }
}

impl Default for OrbitCamera {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
#[expect(
    clippy::expect_used,
    reason = "test code: a panic is how a test reports a failure"
)]
mod tests {
    use super::*;

    #[test]
    fn unproject_round_trip() {
        let cam = OrbitCamera::new();
        let aspect = 16.0 / 9.0;
        let vw = 1920.0;
        let vh = 1080.0;
        let world = [10.0f32, 5.0, 3.0];

        let screen = cam
            .project_to_screen(world, aspect, vw, vh)
            .expect("point should be in front of camera");

        let (origin, dir) = cam
            .unproject_ray(screen[0], screen[1], aspect, vw, vh)
            .expect("should produce a ray");

        // The ray should pass near the original world point.
        // Closest point on ray to world: project world onto ray.
        let w = Point3::new(world[0], world[1], world[2]);
        let ow = w - origin;
        let t = ow.dot(&dir);
        let closest = origin + dir * t;
        let error = (closest - w).norm();
        assert!(
            error < 0.1,
            "Ray should pass near original point, error = {error}"
        );
    }

    /// F20: the framing distance against a hand-computed case. The box is
    /// 40 × 40 × 20 mm, so its diagonal is sqrt(1600 + 1600 + 400) = 60 and
    /// the sphere radius is 30. The fov is 45°, so t = tan(π/8) = √2 − 1 and
    /// sin(π/8) = sqrt(2 − √2) / 2.
    #[test]
    fn frame_pose_matches_the_hand_computed_distance_f20() {
        let (min, max) = ([0.0, 0.0, 0.0], [40.0, 40.0, 20.0]);
        let centre = Point3::new(20.0_f32, 20.0, 10.0);
        let root2 = 2.0_f64.sqrt();
        let t = root2 - 1.0;
        let sin_half = (2.0 - root2).sqrt() / 2.0;
        let close = |got: f32, want: f64, what: &str| {
            assert!(
                (f64::from(got) - want).abs() < 1e-3,
                "{what}: got {got}, want {want}"
            );
        };

        // The whole viewport at aspect 1: d = r / sin(π/8), the target at
        // the centre.
        let cam = OrbitCamera::new();
        let pose = cam.frame_pose(min, max, FitFrame::FULL);
        close(pose.distance, 30.0 / sin_half, "FULL perspective");
        assert!((pose.target - centre).norm() < 1e-4, "{:?}", pose.target);

        // Aspect 2, the lower 0.2 band taken: hy = 0.8 t, ty = 0.2 t, so the
        // far side is at t and d = r·sqrt(1 + t²) / (0.8 t) =
        // r / (0.8 sin(π/8)). The width (hx = 2 t, tx = 0) needs less.
        let frame = FitFrame {
            aspect: 2.0,
            free: egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 0.8)),
        };
        let pose = cam.frame_pose(min, max, frame);
        let d = 30.0 / (0.8 * sin_half);
        close(pose.distance, d, "banded perspective");
        // The target sits d · 0.2 t below the centre on the screen axis.
        let mut framed = cam;
        framed.set_pose(pose);
        let up = framed.basis().up;
        let shift = centre - pose.target;
        close(shift.dot(&up), d * 0.2 * t, "the shift along up");
        assert!(shift.cross(&up).norm() < 1e-3, "the shift is along up only");
        // The box centre projects onto the free centre (0.5, 0.4).
        let at = framed
            .project_to_screen([20.0, 20.0, 10.0], 2.0, 1.0, 1.0)
            .expect("the centre is in front of the eye");
        assert!(
            (at[0] - 0.5).abs() < 1e-4 && (at[1] - 0.4).abs() < 1e-4,
            "the centre lands at {at:?}"
        );

        // Orthographic: d = r / min(hx, hy) = 30 / (0.8 t).
        let mut ortho = OrbitCamera::new();
        ortho.projection = ProjectionMode::Orthographic;
        let pose = ortho.frame_pose(min, max, frame);
        close(pose.distance, 30.0 / (0.8 * t), "banded orthographic");
    }

    #[test]
    fn unproject_round_trip_orthographic() {
        let mut cam = OrbitCamera::new();
        cam.projection = ProjectionMode::Orthographic;
        let aspect = 16.0 / 9.0;
        let vw = 1920.0;
        let vh = 1080.0;
        let world = [10.0f32, 5.0, 3.0];

        let screen = cam
            .project_to_screen(world, aspect, vw, vh)
            .expect("point should be in the view box");

        let (origin, dir) = cam
            .unproject_ray(screen[0], screen[1], aspect, vw, vh)
            .expect("should produce a ray");

        // The orthographic ray is parallel to the view axis and must pass
        // near the original point.
        let w = Point3::new(world[0], world[1], world[2]);
        let ow = w - origin;
        let t = ow.dot(&dir);
        let closest = origin + dir * t;
        let error = (closest - w).norm();
        assert!(
            error < 0.1,
            "Ray should pass near original point, error = {error}"
        );
        let along = dir.dot(&cam.basis().forward);
        assert!(
            (along - 1.0).abs() < 1e-4,
            "the orthographic ray must follow the view axis, dot = {along}"
        );
    }
}
