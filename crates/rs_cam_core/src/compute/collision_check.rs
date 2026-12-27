//! Core collision checking wrapper -- runs holder/shank collision detection
//! against the workpiece mesh and the setup's obstacles (K1), without any
//! GUI dependencies.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use crate::compute::obstacle::{JoinStart, ObstacleSet};
use crate::interrupt::Cancelled;
use crate::mesh::{SpatialIndex, TriangleMesh};
use crate::stock::collision::{CollisionReport, check_collisions_interpolated_with_cancel};
use crate::tool::ToolDefinition;
use crate::toolpath::Toolpath;

/// Request for a holder/shank collision check.
pub struct CollisionCheckRequest<'a> {
    pub toolpath: &'a Toolpath,
    pub tool: ToolDefinition,
    /// The workpiece. `None` for a toolpath that binds no mesh — a 2D
    /// operation. The mesh half of the check is then skipped and the
    /// fixture half below still runs, because a holder can crash a clamp
    /// over a drawing as easily as over a model (CMP-14 follow-up).
    pub mesh: Option<&'a TriangleMesh>,
    /// K1: the setup's obstacles, in the toolpath's frame. The check runs
    /// the one obstacle kernel the simulation runs
    /// ([`crate::compute::obstacle::ObstacleToolView::check_toolpath`]):
    /// every move class, the cutter included. Empty when the setup has no
    /// enabled obstacle.
    pub obstacles: Arc<ObstacleSet>,
    /// K1: where the tool is before the first move, for the obstacle check
    /// of the join from the previous toolpath of the setup
    /// ([`crate::compute::obstacle::JoinStart`]). The session door
    /// `ProjectSession::obstacle_join_for_toolpath` gives it.
    pub join: JoinStart,
    /// A spatial index the caller already built over `mesh`. `None` makes
    /// this call build its own, and a `None` `mesh` ignores it.
    ///
    /// CMP-24: a sweep over N toolpaths that read ONE mesh used to build
    /// the same index N times, because the only entry point built one per
    /// call. A caller that holds the index passes it here and the build
    /// happens once per distinct mesh. Two setups of one model read two
    /// meshes when their frames differ. The index MUST describe `mesh`;
    /// an index over another mesh reports collisions against that other
    /// geometry.
    pub index: Option<&'a SpatialIndex>,
    /// H1: the machine head and the shoe position of this toolpath
    /// (`ProjectSession::head_fit_for_toolpath`).
    pub head: crate::machine::head::HeadFit,
    /// H1: the fresh stock box of the setup, in the toolpath's frame, for
    /// the shoe parts and the shelf floor. `None` reads no stock.
    pub stock: Option<crate::geo::BoundingBox3>,
}

/// Result of a collision check.
pub struct CollisionCheckResult {
    pub collision_report: CollisionReport,
}

/// Error type for collision check failures.
#[derive(Debug, Clone)]
pub enum CollisionCheckError {
    /// The check was cancelled via the cancel flag.
    Cancelled,
    /// K1: the obstacles could not be grown for this tool.
    Obstacles(String),
}

impl std::fmt::Display for CollisionCheckError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Cancelled => f.write_str("Collision check cancelled"),
            Self::Obstacles(text) => f.write_str(text),
        }
    }
}

impl std::error::Error for CollisionCheckError {}

impl From<Cancelled> for CollisionCheckError {
    fn from(_: Cancelled) -> Self {
        Self::Cancelled
    }
}

/// Run a holder/shank collision check for a toolpath.
///
/// Builds a spatial index for the mesh, mounts the tool body from
/// the tool definition, and checks each cutting move for collisions with
/// 1mm interpolation along moves.
///
/// The two halves are independent. The mesh half needs a mesh; the fixture
/// half does not, so a toolpath with no mesh is still tested against the
/// setup's fixtures (CMP-14 follow-up).
///
/// CMP-24: the result carries the report and nothing else. It used to
/// flatten every `CollisionEvent::position` into `Vec<[f32; 3]>` — a
/// render type in the core model, read by the viewport, the GPU upload and
/// the picker alone. The viz upload path owns that conversion for every
/// other marker it draws; it owns this one too.
pub fn run_collision_check(
    request: &CollisionCheckRequest<'_>,
    cancel: &AtomicBool,
) -> Result<CollisionCheckResult, CollisionCheckError> {
    let mounted = request.tool.mounted(&request.head);
    let cancel_check = || cancel.load(Ordering::SeqCst);

    let mut report = match request.mesh {
        Some(mesh) => {
            let owned_index;
            let index = match request.index {
                Some(prebuilt) => prebuilt,
                None => {
                    owned_index = SpatialIndex::build_auto(mesh);
                    &owned_index
                }
            };
            check_collisions_interpolated_with_cancel(
                request.toolpath,
                &mounted,
                mesh,
                index,
                1.0,
                &cancel_check,
            )
            .map_err(|_cancelled| CollisionCheckError::Cancelled)?
        }
        // No workpiece, so no workpiece collision and no stickout the
        // workpiece demands. A fixture hit below raises no stickout
        // remedy either: a longer tool does not clear a clamp.
        None => CollisionReport {
            collisions: Vec::new(),
            min_safe_stickout: mounted.body().holder_face_mm(),
        },
    };

    // K1: the obstacle half, the same kernel the simulation runs. An
    // obstacle hit raises no stickout remedy: a longer tool does not clear
    // a clamp.
    // H1: the view also holds the shoe parts against the stock box and the
    // shelf floor, so it can have entries with no obstacle.
    let view = request
        .obstacles
        .for_tool(&mounted, request.stock.as_ref())
        .map_err(|e| CollisionCheckError::Obstacles(e.to_string()))?;
    if !view.is_empty() {
        if cancel_check() {
            return Err(CollisionCheckError::Cancelled);
        }
        report
            .collisions
            .extend(view.check_toolpath(request.toolpath, request.join));
    }

    Ok(CollisionCheckResult {
        collision_report: report,
    })
}

#[cfg(test)]
#[expect(
    clippy::unwrap_used,
    reason = "test code: a panic is how a test reports a failure"
)]
mod tests {
    use super::*;
    use crate::geo::P3;
    use crate::mesh::make_test_hemisphere;

    #[test]
    fn collision_check_no_collision() {
        let mesh = make_test_hemisphere(20.0, 16);
        let mut tp = Toolpath::new();
        tp.rapid_to(P3::new(0.0, 0.0, 50.0));
        tp.feed_to(P3::new(10.0, 0.0, 50.0), 1000.0);

        let tool = ToolDefinition::new(
            Box::new(crate::tool::FlatEndmill::new(6.0, 25.0)),
            6.0,
            45.0,
            2,
            crate::compute::tool_config::ToolMaterial::Carbide,
        );

        let req = CollisionCheckRequest {
            head: Default::default(),
            stock: None,
            toolpath: &tp,
            tool,
            mesh: Some(&mesh),
            obstacles: Arc::default(),
            join: JoinStart::Unknown,
            index: None,
        };
        let cancel = AtomicBool::new(false);
        let result = run_collision_check(&req, &cancel).unwrap();
        assert!(result.collision_report.is_clear());
    }

    /// CMP-24: a caller that already holds the index gets the same answer
    /// as one that makes the wrapper build its own.
    #[test]
    fn a_prebuilt_index_gives_the_same_answer() {
        let mesh = make_test_hemisphere(20.0, 16);
        let mut tp = Toolpath::new();
        tp.rapid_to(P3::new(0.0, 0.0, 50.0));
        tp.feed_to(P3::new(10.0, 0.0, 0.0), 1000.0);

        let tool = || {
            ToolDefinition::new(
                Box::new(crate::tool::FlatEndmill::new(6.0, 25.0)),
                6.0,
                45.0,
                2,
                crate::compute::tool_config::ToolMaterial::Carbide,
            )
        };
        let cancel = AtomicBool::new(false);

        let built_here = run_collision_check(
            &CollisionCheckRequest {
                head: Default::default(),
                stock: None,
                toolpath: &tp,
                tool: tool(),
                mesh: Some(&mesh),
                obstacles: Arc::default(),
                join: JoinStart::Unknown,
                index: None,
            },
            &cancel,
        )
        .unwrap();

        let index = SpatialIndex::build_auto(&mesh);
        let handed_in = run_collision_check(
            &CollisionCheckRequest {
                head: Default::default(),
                stock: None,
                toolpath: &tp,
                tool: tool(),
                mesh: Some(&mesh),
                obstacles: Arc::default(),
                join: JoinStart::Unknown,
                index: Some(&index),
            },
            &cancel,
        )
        .unwrap();

        assert_eq!(
            built_here.collision_report.collisions.len(),
            handed_in.collision_report.collisions.len()
        );
    }

    #[test]
    fn collision_check_cancel() {
        let mesh = make_test_hemisphere(20.0, 16);
        let mut tp = Toolpath::new();
        tp.rapid_to(P3::new(0.0, 0.0, 50.0));
        tp.feed_to(P3::new(10.0, 0.0, 0.0), 1000.0);

        let tool = ToolDefinition::new(
            Box::new(crate::tool::FlatEndmill::new(6.0, 25.0)),
            6.0,
            45.0,
            2,
            crate::compute::tool_config::ToolMaterial::Carbide,
        );

        let req = CollisionCheckRequest {
            head: Default::default(),
            stock: None,
            toolpath: &tp,
            tool,
            mesh: Some(&mesh),
            obstacles: Arc::default(),
            join: JoinStart::Unknown,
            index: None,
        };
        let cancel = AtomicBool::new(true);
        let result = run_collision_check(&req, &cancel);
        assert!(result.is_err());
    }
}
