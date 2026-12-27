//! The 18 mm bulk rough of the first-ring sentries (cut safety rows 5l and
//! 43): a block with one row of rectangular pockets, the bit with or without
//! a centre core, and the replay of the emitted program in a fresh stock.
//!
//! Readers: `a_core_tool_cuts_its_wall_line_at_the_level_g_ringwedge` and
//! `a_contour_parallel_rough_of_a_core_tool_leaves_no_wedge_g_cpwedge`.

use std::sync::atomic::AtomicBool;

use rs_cam_core::compute::StockConfig;
use rs_cam_core::compute::catalog::OperationConfig;
use rs_cam_core::compute::config::{DressupEntryStyle, HeightMode, SegmentMergeParams};
use rs_cam_core::compute::operation_configs::{
    Adaptive3dConfig, Adaptive3dEntryStyle, ClearingStrategy, RegionOrdering,
};
use rs_cam_core::compute::tool_config::{
    CentreCutting, NonCentreCuttingGeometry, ToolConfig, ToolFact, ToolId, ToolType,
};
use rs_cam_core::dexel_stock::{StockCutDirection, TriDexelStock};
use rs_cam_core::geo::P3;
use rs_cam_core::machine::kinematics::MachineKinematics;
use rs_cam_core::mesh::TriangleMesh;
use rs_cam_core::session::{
    Command, ProjectSession, SetMachineArgs, SetPostConfigArgs, SimulationOptions,
    SimulationResolution,
};
use rs_cam_core::toolpath::Toolpath;

/// The block round the pocket on each side (mm).
pub const MARGIN: f64 = 30.0;
/// The stock top and the pocket floor (mm): four levels of [`DEPTH_PER_PASS`].
pub const STOCK_TOP_Z: f64 = 24.75;
pub const FLOOR_Z: f64 = 8.25;
pub const DEPTH_PER_PASS: f64 = 4.125;

/// The core and the blade protrusion of the 18 mm bit (mm), as the
/// `k5_centrecut` sentry.
pub const CORE_MM: f64 = 8.0;
pub const PROTRUSION_MM: f64 = 1.0;

/// The block between two pockets of a row (mm).
pub const WEB_MM: f64 = 40.0;

/// The cell of the replay and of the simulation (mm): the resolution of the
/// project of the operation.
pub const CELL_MM: f64 = 0.2;

/// The 18 mm bit of the `k5_centrecut` sentry, with or without a core.
pub fn bulk_18(centre: bool) -> ToolConfig {
    let basis = "bare number before K3 (2026-11)";
    let mut tool = ToolConfig::test_default(ToolId::from_raw(0), ToolType::EndMill);
    tool.name = "18 mm 2F".to_owned();
    tool.diameter = 18.0;
    tool.set_cutting_length(ToolFact::estimated(20.0, basis));
    tool.set_shank_diameter(ToolFact::estimated(6.0, basis));
    tool.set_stickout(ToolFact::estimated(25.0, basis));
    tool.set_flute_count(ToolFact::estimated(2, basis));
    tool.set_centre_cutting(ToolFact::Stated(if centre {
        CentreCutting::Yes
    } else {
        CentreCutting::No(NonCentreCuttingGeometry {
            centre_core_diameter_mm: CORE_MM,
            blade_protrusion_mm: PROTRUSION_MM,
        })
    }));
    tool
}

/// A row of rectangular pockets along X, [`MARGIN`] from the edges of the
/// block and [`WEB_MM`] apart.
#[derive(Clone, Copy)]
pub struct Pockets {
    /// The size of each pocket in X (mm).
    pub widths: &'static [f64],
    /// The size of the pockets in Y (mm).
    pub depth: f64,
}

impl Pockets {
    /// The size of the block in X and Y (mm).
    pub fn block(self) -> (f64, f64) {
        let webs = self.widths.len().saturating_sub(1) as f64 * WEB_MM;
        (
            self.widths.iter().sum::<f64>() + webs + 2.0 * MARGIN,
            self.depth + 2.0 * MARGIN,
        )
    }

    /// The pockets as `[x0, y0, x1, y1]`.
    pub fn rects(self) -> Vec<[f64; 4]> {
        let mut x0 = MARGIN;
        self.widths
            .iter()
            .map(|w| {
                let rect = [x0, MARGIN, x0 + w, MARGIN + self.depth];
                x0 += w + WEB_MM;
                rect
            })
            .collect()
    }

    /// The block with the pockets, with vertical walls.
    pub fn mesh(self) -> TriangleMesh {
        let (x, y) = self.block();
        let (y0, y1) = (MARGIN, MARGIN + self.depth);
        let (top, floor) = (STOCK_TOP_Z, FLOOR_Z);
        let rects = self.rects();
        let mut vertices = Vec::new();
        let mut triangles = Vec::new();
        let mut quad = |q: [[f64; 3]; 4]| {
            let k = vertices.len() as u32;
            vertices.extend(q.map(|[x, y, z]| P3::new(x, y, z)));
            triangles.push([k, k + 1, k + 2]);
            triangles.push([k, k + 2, k + 3]);
        };
        let mut flat = |[ax, ay, bx, by]: [f64; 4], z: f64| {
            quad([[ax, ay, z], [bx, ay, z], [bx, by, z], [ax, by, z]]);
        };
        for rect in &rects {
            flat(*rect, floor);
        }
        flat([0.0, 0.0, x, y0], top);
        flat([0.0, y1, x, y], top);
        let mut from = 0.0;
        for [x0, _, x1, _] in &rects {
            flat([from, y0, *x0, y1], top);
            from = *x1;
        }
        flat([from, y0, x, y1], top);
        let mut wall = |a: [f64; 2], b: [f64; 2], low: f64| {
            quad([
                [a[0], a[1], top],
                [b[0], b[1], top],
                [b[0], b[1], low],
                [a[0], a[1], low],
            ]);
        };
        for [x0, y0, x1, y1] in rects {
            wall([x0, y0], [x1, y0], floor);
            wall([x1, y0], [x1, y1], floor);
            wall([x1, y1], [x0, y1], floor);
            wall([x0, y1], [x0, y0], floor);
        }
        wall([x, 0.0], [0.0, 0.0], 0.0);
        wall([x, y], [x, 0.0], 0.0);
        wall([0.0, y], [x, y], 0.0);
        wall([0.0, 0.0], [0.0, y], 0.0);
        quad([[0.0, 0.0, 0.0], [0.0, y, 0.0], [x, y, 0.0], [x, 0.0, 0.0]]);
        TriangleMesh::from_raw(vertices, triangles)
    }
}

/// Operation 1 of the project of the design ("Back bulk rough 18 mm").
pub fn op01(
    entry_style: Adaptive3dEntryStyle,
    clearing_strategy: ClearingStrategy,
) -> Adaptive3dConfig {
    Adaptive3dConfig {
        stepover: Some(5.5),
        depth_per_pass: Some(DEPTH_PER_PASS),
        stock_to_leave_axial: 0.0,
        feed_rate: Some(3999.0),
        plunge_rate: Some(2162.0),
        ramp_feed_rate: Some(3769.0),
        tolerance: 0.1,
        min_cutting_radius: 0.0,
        entry_style,
        ramp_angle_deg: rs_cam_core::feeds::entry_rule::EntryAngle::Stated(3.0),
        helix_radius_factor: 0.3,
        helix_pitch: 2.0,
        entry_clearance_mm: 0.5,
        detect_flat_areas: false,
        region_ordering: RegionOrdering::Global,
        clearing_strategy,
        trochoid_cap_mult: 1.6,
        spindle_rpm: Some(18_000),
        min_region_cut_length_mm: 15.0,
        stay_down_clearance_mm: 0.5,
        ..Adaptive3dConfig::default()
    }
}

/// The kinematics of the machine of the project (its `[job.machine.kinematics]`).
pub fn kinematics() -> MachineKinematics {
    MachineKinematics {
        acceleration_mm_s2: (700.0 + 700.0 + 320.0) / 3.0,
        acceleration_xyz_mm_s2: Some([700.0, 700.0, 320.0]),
        max_rate_xyz_mm_min: Some([10_000.0, 10_000.0, 1500.0]),
        junction_deviation_mm: 0.035,
        ..MachineKinematics::default()
    }
}

/// `op` on `pockets`, generated and simulated.
pub fn cut(pockets: Pockets, centre_cutting: bool, op: Adaptive3dConfig) -> ProjectSession {
    let (x, y) = pockets.block();
    let mut session = super::session::single_op_session_with(
        StockConfig {
            x,
            y,
            z: Some(STOCK_TOP_Z),
            origin_x: 0.0,
            origin_y: 0.0,
            origin_z: 0.0,
            auto_from_model: false,
            ..StockConfig::default()
        },
        bulk_18(centre_cutting),
        super::session::mesh_model(pockets.mesh(), "pockets"),
        "Back bulk rough 18 mm",
        OperationConfig::Adaptive3d(op),
        |tc| {
            tc.heights.bottom_z = HeightMode::Manual(FLOOR_Z);
            tc.dressups.entry_style = DressupEntryStyle::None;
            tc.dressups.arc_fitting = None;
            tc.dressups.segment_merge = Some(SegmentMergeParams { tolerance: 0.05 });
            tc.dressups.link_moves = None;
            tc.dressups.feed_optimization = false;
            tc.dressups.optimize_rapid_order = true;
        },
    );
    let mut machine = session.machine().clone();
    machine.kinematics = Some(kinematics());
    let _ = session
        .apply(Command::SetMachine(SetMachineArgs {
            machine: Box::new(machine),
        }))
        .expect("the machine applies");
    let mut post = session.post_config().clone();
    post.safe_z = 31.0;
    let _ = session
        .apply(Command::SetPostConfig(SetPostConfigArgs {
            post: Box::new(post),
        }))
        .expect("the post applies");
    super::session::generate(&mut session, 0);
    let opts = SimulationOptions {
        resolution: SimulationResolution::Fixed(CELL_MM),
        adaptive_feed_modulation: false,
        ..SimulationOptions::default()
    };
    session
        .run_simulation(
            &opts,
            &AtomicBool::new(false),
            &rs_cam_core::budget::MemoryRoom::UNLIMITED,
        )
        .expect("the simulation runs");
    session
}

/// A fresh block of `pockets` after `toolpath`, at [`CELL_MM`].
pub fn replay(pockets: Pockets, centre_cutting: bool, toolpath: &Toolpath) -> TriDexelStock {
    let (x, y) = pockets.block();
    let cutter =
        rs_cam_core::compute::cutter::build_cutter(&bulk_18(centre_cutting)).expect("a valid tool");
    let mut stock = TriDexelStock::from_stock(0.0, 0.0, x, y, 0.0, STOCK_TOP_Z, CELL_MM);
    stock.simulate_toolpath(toolpath, &cutter, StockCutDirection::FromTop);
    stock
}
