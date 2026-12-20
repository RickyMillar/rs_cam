//! TEMPORARY instrument of the tier-3 starved-middle diagnosis (2026-12-21).
//! Copy it into `crates/rs_cam_core/tests/`, run it, delete it. It is not a
//! gate. Report: `planning/territory_finish_2026-12-20/tier3_starved_middle_2026-12-21.md`.
//!
//! Env: `TIER3_PROJECT` (a variant TOML), `TIER3_OPS` (the fine tier op ids,
//! comma separated), `TIER3_OUT` (output dir).
//!
//! It writes, in the setup frame of the ops:
//! - `map.json`: the tier map grid, the label area per tier, and per fine tier
//!   the island report (`TierCapReport`, owned and machining areas);
//! - `labels.u8`: the raw tier label of each cell (row-major, `NO_TIER` = 255);
//! - `owned_<k>.u8`: the owned mask of fine tier k;
//! - `op_<id>.json`: per region of the op boundary (the door
//!   `planned_tier_boundary_polys`): the polygon, its area, the ring count,
//!   the cascade metrics, and the count of `G-RINGCAP` and panic warnings that
//!   `generate_scallop_rings` gave for that region alone;
//! - `rings_<id>.f32`: rows of (region, ring, x, y, kept) of every lifted ring.

#![expect(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::print_stderr,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_precision_loss,
    reason = "temporary test instrument"
)]

use std::io::Write as _;
use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex};

use rs_cam_core::compute::catalog::OperationConfig;
use rs_cam_core::compute::config::BoundarySource;
use rs_cam_core::finish::scallop::{generate_scallop_rings, scallop_generation_resolution};
use rs_cam_core::interrupt::NeverCancel;
use rs_cam_core::polygon::Polygon2;
use rs_cam_core::session::ProjectSession;
use rs_cam_core::session::multitool::MultitoolPlanSpec;
use rs_cam_core::tool::MillingCutter;

#[derive(Clone)]
struct Buf(Arc<Mutex<Vec<u8>>>);

impl std::io::Write for Buf {
    fn write(&mut self, b: &[u8]) -> std::io::Result<usize> {
        self.0.lock().unwrap().extend_from_slice(b);
        Ok(b.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

fn poly_json(p: &Polygon2) -> serde_json::Value {
    let ring = |r: &[rs_cam_core::geo::P2]| r.iter().map(|q| [q.x, q.y]).collect::<Vec<_>>();
    serde_json::json!({
        "exterior": ring(&p.exterior),
        "holes": p.holes.iter().map(|h| ring(h)).collect::<Vec<_>>(),
        "area_mm2": p.area(),
    })
}

#[test]
#[ignore = "evidence: reads a variant project named by TIER3_PROJECT"]
fn tier3_regions_and_rings() {
    let project = PathBuf::from(std::env::var("TIER3_PROJECT").expect("project"));
    let ops: Vec<usize> = std::env::var("TIER3_OPS")
        .expect("ops")
        .split(',')
        .map(|s| s.trim().parse().expect("an id"))
        .collect();
    let out = PathBuf::from(std::env::var("TIER3_OUT").expect("out"));
    std::fs::create_dir_all(&out).expect("out dir");
    let session = ProjectSession::load(&project).expect("load");
    let cancel = AtomicBool::new(false);

    // The tier map and the islands, from the boundary of the first fine op.
    let first = rs_cam_core::ids::ToolpathId::from_raw(ops[0]);
    let (_, tc) = session.find_toolpath_config_by_id(first).expect("op");
    let BoundarySource::PlannedTierRegions {
        ref tool_ids,
        cell_mm,
        tolerance_mm,
        margin_mm,
        treatment,
        islands,
        ..
    } = tc.boundary.source
    else {
        panic!("a planned tier boundary");
    };
    let spec = MultitoolPlanSpec {
        setup_index: session.setup_of_toolpath_id(first).expect("setup"),
        model_id: tc.model_id,
        tool_ids: tool_ids.clone(),
        cell_mm,
        tolerance_mm,
        margin_mm,
        treatment,
        islands,
        ..MultitoolPlanSpec::default()
    };
    let preview = session.preview_multitool_plan(&spec, &cancel).expect("preview");
    let map = &preview.map;
    let cell_area = map.grid.cell_mm * map.grid.cell_mm;
    let mut label_area = vec![0.0_f64; map.tier_count];
    let mut no_tier = 0.0_f64;
    for &l in &map.labels {
        match label_area.get_mut(usize::from(l)) {
            Some(a) => *a += cell_area,
            None => no_tier += cell_area,
        }
    }
    std::fs::write(out.join("labels.u8"), &map.labels).expect("labels");
    let mut tiers = Vec::new();
    for set in &preview.islands.per_tier {
        let mask: Vec<u8> = set.owned_mask.iter().map(|&b| u8::from(b)).collect();
        std::fs::write(out.join(format!("owned_{}.u8", set.tier)), mask).expect("owned");
        let c = &set.cap;
        tiers.push(serde_json::json!({
            "tier": set.tier,
            "raw_island_count": set.raw_island_count,
            "islands": set.islands,
            "owned_area_mm2": set.owned_area_mm2,
            "machining_area_mm2": set.machining_area_mm2,
            "owned_cells": set.owned_cells,
            "close_radius_mm": set.close_radius_mm,
            "min_region_area_mm2": set.min_region_area_mm2,
            "overlap_mm": set.overlap_mm,
            "cap": {
                "islands_after_close": c.islands_after_close,
                "islands_after_min_area": c.islands_after_min_area,
                "kept": c.kept,
                "cap": c.cap,
                "close_raises": c.close_raises,
                "first_close_radius_mm": c.first_close_radius_mm,
                "final_close_radius_mm": c.final_close_radius_mm,
                "dropped_area_mm2": c.dropped_area_mm2,
            },
            "machining": set.machining.as_slice().iter().map(poly_json).collect::<Vec<_>>(),
        }));
    }
    let header = serde_json::json!({
        "project": project,
        "grid": {"nx": map.grid.nx, "ny": map.grid.ny, "origin_x": map.grid.origin_x,
                 "origin_y": map.grid.origin_y, "cell_mm": map.grid.cell_mm},
        "tier_count": map.tier_count,
        "tolerance_mm": map.tolerance_mm,
        "tool_names": preview.tool_names,
        "cusp_radii_mm": preview.cusp_radii_mm,
        "label_area_mm2": label_area,
        "no_tier_area_mm2": no_tier,
        "islands_params": {
            "coarseness": islands.coarseness, "overlap_mm": islands.overlap_mm,
            "max_regions_per_tier": islands.max_regions_per_tier,
            "rim_erosion_mm": islands.rim_erosion_mm,
            "fill_holes_below_mm2": islands.fill_holes_below_mm2,
            "max_close_raises": islands.max_close_raises,
        },
        "tiers": tiers,
    });
    std::fs::write(
        out.join("map.json"),
        serde_json::to_string_pretty(&header).expect("json"),
    )
    .expect("map");
    eprintln!("map written: {} x {}", map.grid.nx, map.grid.ny);

    // The ring cascade of every region of every fine op, one region at a time.
    for &op in &ops {
        let id = rs_cam_core::ids::ToolpathId::from_raw(op);
        let polys = session
            .planned_tier_boundary_polys(id, &cancel)
            .expect("resolve")
            .expect("a planned boundary");
        let (_, tc) = session.find_toolpath_config_by_id(id).expect("op");
        let OperationConfig::Scallop(cfg) = &tc.operation else {
            panic!("a scallop op");
        };
        let setup = session.setup_context_of_toolpath(id);
        let model = session
            .models()
            .iter()
            .find(|m| m.id == tc.model_id)
            .expect("model");
        let mut mesh = model.mesh.clone().expect("mesh");
        let info = session.setup_transform_info(setup.face_up, setup.z_rotation);
        if info.needs_transform() {
            mesh = rs_cam_core::maps::geom_cache::cached_transform(&mesh, &info);
        }
        let index = rs_cam_core::maps::geom_cache::cached_auto_index(&mesh);
        let tool = session
            .tools()
            .iter()
            .find(|t| Some(t.id) == tc.tool_id)
            .expect("tool");
        let cutter = rs_cam_core::compute::cutter::build_cutter(tool).expect("cutter");
        let resolution = scallop_generation_resolution(&cutter, cfg.tolerance);
        let surface = rs_cam_core::maps::finish_surface_cache::cached_finish_surface(
            &mesh,
            &index,
            &cutter,
            resolution,
            &NeverCancel,
        )
        .expect("surface");
        let cusp_r = cutter.cusp_radius_mm();
        let tool_radius = cutter.envelope_radius_mm();
        let bbox = &mesh.bbox;
        let ext = ((bbox.max.x + tool_radius) - (bbox.min.x - tool_radius))
            .max((bbox.max.y + tool_radius) - (bbox.min.y - tool_radius));
        let flat = rs_cam_core::finish::scallop_math::stepover_from_scallop_flat(
            cusp_r,
            cfg.scallop_height,
        )
        .max(cusp_r * 0.05);
        let max_rings = ((ext / flat) * 0.5).ceil() as usize + 10;
        let mut rows: Vec<f32> = Vec::new();
        let mut per_region = Vec::new();
        for (r, region) in polys.iter().enumerate() {
            let buf = Buf(Arc::new(Mutex::new(Vec::new())));
            let writer = buf.clone();
            let sub = tracing_subscriber::fmt()
                .with_env_filter("rs_cam_core::polygon=warn,rs_cam_core::finish=warn")
                .with_ansi(false)
                .with_writer(move || writer.clone())
                .finish();
            let run = tracing::subscriber::with_default(sub, || {
                generate_scallop_rings(
                    region,
                    &mesh,
                    &index,
                    &cutter,
                    &surface.slope_map,
                    &surface.heightmap,
                    cusp_r,
                    cfg.scallop_height,
                    cfg.stock_to_leave,
                    bbox.min.z,
                    max_rings,
                    cfg.tolerance,
                )
            });
            let log = String::from_utf8_lossy(&buf.0.lock().unwrap()).into_owned();
            let ringcap = log.lines().filter(|l| l.contains("G-RINGCAP")).count();
            let inverted = log
                .lines()
                .filter(|l| l.contains("inverted or grown"))
                .count();
            let panics = log.lines().filter(|l| l.contains("panicked")).count();
            let mut warn_areas = Vec::new();
            for l in log.lines().filter(|l| l.contains("G-RINGCAP")) {
                warn_areas.push(l.chars().take(400).collect::<String>());
            }
            let entry = match run {
                Ok((rings, m)) => {
                    for (k, ring) in rings.iter().enumerate() {
                        for (p, kept) in ring {
                            rows.extend_from_slice(&[
                                r as f32,
                                k as f32,
                                p.x as f32,
                                p.y as f32,
                                f32::from(u8::from(*kept)),
                            ]);
                        }
                    }
                    serde_json::json!({
                        "region": r, "polygon": poly_json(region), "rings": rings.len(),
                        "seed_rings": m.seed_rings, "untouched_mm2": m.untouched_mm2,
                        "standing_mm2": m.standing_mm2, "capped_chords": m.capped_chords,
                        "ringcap_warns": ringcap, "inverted_warns": inverted, "panic_warns": panics,
                        "warn_lines": warn_areas,
                    })
                }
                Err(e) => serde_json::json!({
                    "region": r, "polygon": poly_json(region), "refused": format!("{e:?}"),
                    "ringcap_warns": ringcap, "inverted_warns": inverted, "panic_warns": panics,
                    "warn_lines": warn_areas,
                }),
            };
            per_region.push(entry);
        }
        let mut f = std::fs::File::create(out.join(format!("rings_{op}.f32"))).expect("rings");
        let bytes: Vec<u8> = rows.iter().flat_map(|v| v.to_le_bytes()).collect();
        f.write_all(&bytes).expect("write rings");
        let doc = serde_json::json!({
            "op": op, "name": tc.name, "tool": tool.name, "cusp_r": cusp_r,
            "scallop_height": cfg.scallop_height, "flat_stepover": flat, "max_rings": max_rings,
            "regions": per_region,
        });
        std::fs::write(
            out.join(format!("op_{op}.json")),
            serde_json::to_string_pretty(&doc).expect("json"),
        )
        .expect("op json");
        eprintln!("op {op}: {} regions", polys.len());
    }
}
