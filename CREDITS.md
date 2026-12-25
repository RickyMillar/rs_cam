# Credits

This file records the primary algorithmic inspirations, bundled data sources, direct dependencies, and runtime assets used by `rs_cam`.

It is not a substitute for `Cargo.lock`, crate licenses, or third-party NOTICE files. It is the human-readable provenance map for the repo.

## Algorithm lineage

### OpenCAMLib

`rs_cam` explicitly follows OpenCAMLib for a large part of its cutter/surface-contact model:

- trait-style cutter abstraction and drop-cutter contact structure
- flat, ball, bull, V-bit, and tapered-ball cutter geometry
- push-cutter and waterline concepts
- several edge-contact formulas referenced in code comments and research notes

Repo references:

- `crates/rs_cam_core/src/tool/mod.rs`
- `crates/rs_cam_core/src/tool/vbit.rs`
- `crates/rs_cam_core/src/tool/bullnose.rs`
- `research/04_open_source_reference.md`
- `research/archive/raw_opencamlib_math.md`

Primary upstream:

- OpenCAMLib: <https://github.com/aewallin/opencamlib>
- Anders Wallin CAM notes: <https://www.anderswallin.net/cam/>

### Freesteel / libactp / Adaptive2d / FreeCAD CAM

Adaptive clearing in `rs_cam` is explicitly documented as Freesteel/Adaptive2d-inspired. The repo also draws workflow and dressup ideas from FreeCAD CAM.

Repo references:

- `crates/rs_cam_core/src/adaptive/mod.rs`
- `research/02_algorithms.md`
- `research/04_open_source_reference.md`

Primary upstream:

- libactp / Adaptive2d: <https://github.com/Heeks/libactp-old>
- FreeCAD CAM: <https://github.com/FreeCAD/FreeCAD>

### Clipper2, `geo` / `i_overlay`, and CavalierContours

The 2D pocket/profile layer depends on robust polygon booleans and offsets. The repo research and code reference:

- Clipper/Clipper2-style offset and boolean workflows
- `geo` with `i_overlay` under the hood for polygon operations
- `cavalier_contours` for arc-preserving offsets

Repo references:

- `research/04_open_source_reference.md`
- `research/05_rust_ecosystem.md`
- `Cargo.toml`

Primary upstream:

- Clipper2: <https://github.com/AngusJohnson/Clipper2>
- CavalierContours: <https://github.com/jbuckmccready/CavalierContours>

### Kiri:Moto

`rs_cam` research cites Kiri:Moto as a strong reference for heightmap-based CAM and rasterized tool footprints, particularly for simulation and heightmap-oriented roughing ideas.

Repo references:

- `research/04_open_source_reference.md`
- `research/07_blue_sky.md`

Primary upstream:

- Kiri:Moto: <https://github.com/GridSpace/grid-apps>

### Direction-field and conformal-spiral finishing research

The following papers are recorded as **research references only** for the
`planning/conformal_finish_2026-08-28/` feasibility programme. They do not yet
supply a shipped algorithm, parameter, implementation, or product claim.

- Qiang Zou, Charlie C. L. Wang & Hsi-Yung Feng, *Length-optimal tool path
  planning for freeform surfaces with preferred feed directions* (2020),
  arXiv:2009.02660, <https://arxiv.org/abs/2009.02660> (full text of v1 read
  2026-08-29; the abs page lists no journal reference — do not cite a
  published version from memory). Iso-level tool paths from a single Poisson
  solve (Eqs. 14–15, cotangent-Laplacian FEM): confirmed against the full
  text, with the caveat that the global optimality attaches to the surrogate
  vector-field fit, not the stated alignment+scallop bicriteria objective,
  and the paper does not compute the preferred-direction field it consumes.
  Full extraction with all 14 implementation gaps:
  `planning/conformal_finish_2026-08-28/paper_2009.02660_extraction.md`. Any
  repo adaptation must be attributed at the implementation site; the
  planned t₁ (max-curvature) feed-direction field is repo-authored, not the
  paper's.
- Changqing Shen, BingZhou Xu, Xiaojian Zhang, Sijie Yan & Han Ding,
  *Conformal Slit Mapping Based Spiral Tool Trajectory Planning for Ball-end
  Milling on Complex Freeform Surfaces* (2025), arXiv:2504.06310,
  <https://arxiv.org/abs/2504.06310> (full text of v2 read 2026-08-29; no
  journal reference on the abs page). The conformal slit map itself is NOT
  constructed in this paper — it is consumed from M. M. S. Nasser,
  J. Sci. Comput. 78 (2019) 582–606, Yunus/Murid/Nasser, Proc. R. Soc. A 470
  (2014), and Shen et al., Int. J. Robot. Res. 43 (2024) 2183–2203 (DOI
  10.1177/02783649241251385), with mesh flattening by Sawhney & Crane's
  Boundary First Flattening. Those become attribution-required sources in
  their own right if the hole/island phases are implemented. Full extraction
  with all 15 gaps (including the dimensionally inconsistent printed scallop
  formula and absent gouge handling):
  `planning/conformal_finish_2026-08-28/paper_2504.06310_extraction.md`.
  Not evidence that rs_cam can yet make the paper's performance or quality
  claims.
- **F2 reading set** (full texts read 2026-08-29, extractions in
  `planning/conformal_finish_2026-08-28/`, gate status in
  `reading_set_gate_status.md`): Changqing Shen et al., *Spiral complete
  coverage path planning based on conformal slit mapping in multi-connected
  domains*, IJRR 43 (2024) 2183–2203, read as its preprint arXiv:2309.10655v2
  — Appendix A carries the slit-map construction (σ(t) blend A-11, boundary
  assembly A-1…A-14, Neumann-kernel equation and Nyström discretisation);
  Mohamed M. S. Nasser, *Fast solution of boundary integral equations with
  the generalized Neumann kernel*, ETNA 44 (2015) 189–229, read as
  arXiv:1308.5351v5 — the solver Shen 2024 defers to, including the
  singularity-subtracted discretisation an implementation must prefer over
  Shen's raw A-31; A. A. M. Yunus, A. H. M. Murid & M. M. S. Nasser,
  Proc. R. Soc. A 470 (2014) 20130514 — corroboration (different domain
  class/kernel; not the pipeline's solver). Nasser 2019 (J. Sci. Comput. 78)
  — cited as [11] by arXiv:2504.06310 — remains ABSTRACT-ONLY (paywalled, no
  OA copy); it is the preimage/radial-slit problem, is never cited by
  Shen 2024, and is not needed by the pipeline. Research references only;
  any implementation must attribute at the implementation site.

**Implementation sites (Phase F2.1, 2026-08-30).** The research module
`crates/rs_cam_core/src/finish/conformal_spiral.rs` — unshipped, no production
caller — implements two source-derived pieces and attributes both at their
own definitions:

- **arXiv:2504.06310 (Shen et al. 2025)**: coverage-driven ring spacing
  (Eqs. 1–4, binary search against a sampled 3D coverage check) and
  log-rectangle bridging (Eqs. 7–9), including the near-centre bridge rule and
  the numeric constants π/10, R ≤ 0.3, 8π/5 and π/50 of its Pseudocode A-2,
  which are carried as named constants and parameters rather than inlined. Its
  printed scallop formula (Eq. 13) is **not** used — it is dimensionally
  inconsistent as printed, and scallop arithmetic comes from the repo's own
  `scallop_math`.
- **arXiv:2309.10655v2 (Shen et al. 2024)**: **Equation A-11 with A-12 only**
  — the blend `σ(t)`, reproduced verbatim as `conformal_spiral::blend_sigma`.
  Nothing else from that paper's Appendix A is implemented; the slit-map
  front-end (A-14, the Neumann kernel, the Nyström discretisation) remains
  unimplemented and is what the hole/island phases would need.

- **Michael S. Floater, *Mean value coordinates*, Computer Aided Geometric
  Design 20(1):19–27 (2003)** — the interior weights of that module's disk
  flattening are Floater's mean-value weights,
  `w_ij = (tan(δ_ij/2) + tan(γ_ij/2)) / ‖v_i − v_j‖`, implemented at
  `conformal_spiral::mean_value_weights`. The embedding guarantee they buy is
  **W. T. Tutte, *How to draw a graph*, Proc. London Math. Soc. 13:743–767
  (1963)**: positive weights plus a convex boundary map give a fold-free
  embedding. Adopted 2026-08-30 after the F2.1 evidence run measured 298
  flipped triangles of 9107 under the cotangent Laplacian this replaced;
  neither the choice of these weights over cotangent, nor the Gauss–Seidel
  solver, nor any surrounding machinery is attributable to Floater or Tutte.

Everything else in that module is repo-authored and labelled `[REPO]` at its
site: the substitution of a plain disk flattening for the papers' BFF + slit
map (valid only in the simply-connected case), the arc-length boundary
correspondence, the surface sampling scheme, the spiral's angular bookkeeping,
and every reported metric. No performance or quality claim of either paper is
reproduced or endorsed by that code.

### Tri-dexel volumetric simulation

The stock simulation in `rs_cam` uses a tri-dexel approach: three orthogonal grids of ray segment lists that represent material presence along the Z, X, and Y axes. This is the industry-standard technique for 3-axis CNC simulation, used by commercial engines including ModuleWorks (Mastercam, Siemens NX) and MecSoft (RhinoCAM, VisualCAD/CAM).

The implementation uses `SmallVec<[DexelSegment; 1]>` for allocation-free single-segment fast paths and supports all six cardinal cut directions for multi-setup machining.

Repo references:

- `crates/rs_cam_core/src/stock/dexel.rs` — core segment, ray, and grid primitives
- `crates/rs_cam_core/src/dexel_stock/mod.rs` — volumetric stock representation with tool stamping
- `crates/rs_cam_core/src/stock/dexel_mesh.rs` — mesh extraction for viewport rendering
- `architecture/TRI_DEXEL_SIMULATION.md` — design rationale and implementation plan

Industry references:

- ModuleWorks tri-dexel simulation: <https://www.moduleworks.com/>
- MecSoft GPU tri-dexel: <https://mecsoft.com/>

### Other named algorithm references in the repo

The repo text or code explicitly references these algorithm families or techniques:

- drop-cutter
- push-cutter
- waterline fiber/weave contour extraction
- Douglas-Peucker simplification
- nearest-neighbor plus 2-opt TSP ordering
- radial chip thinning
- constant-scallop-height formulas. The chord of a ball tip,
  `stepover = 2 * sqrt(2*R*h - h^2)`, is printed in
  `research/02_algorithms.md` section 8 and follows from the circle
  `(s/2)^2 + (R - h)^2 = R^2`. Feeds contract P10 (ruling D8) uses it as the
  tool rule of a finish stepover and a Z step on a ball or tapered-ball
  tool (`compute::geometry_default::ToolRule::ScallopChordElse`, through
  `finish::scallop_math::stepover_from_scallop_flat`)
- marching-squares-style contour extraction
- Kasa least-squares circle fitting for arc fitting
- join (merge) tree of sublevel sets by union-find over sorted cells
  (Carr, Snoeyink & Axen 2003) with h-minima / dynamics simplification
  (Grimaud 1992; Soille 2003), for pocket detection on a tool-CL grid
- flat-region faces of a mesh (geometry selection P4.7): the flat
  triangles at one plane Z merged with one polygon union. The method and
  the 0.01 mm height band come from the basis staff fork
  (`refs/remotes/basis/feature-web-server`,
  `crates/rs_cam_server/src/face_region.rs`, `region`,
  `HEIGHT_TOLERANCE_MM`), as is the stepped test mesh
- the run book (`export::runbook`): the civil-from-days date algorithm of
  Howard Hinnant's `date` library (public domain) for the export date, the
  ear-clipping triangulation of the `geo` crate (`TriangulateEarcut`, an
  existing dependency) for the clamp prism caps, and base64 per RFC 4648
  for the image data URIs

Key repo references:

- `crates/rs_cam_core/src/surface/dropcutter.rs`
- `crates/rs_cam_core/src/ops/waterline.rs`
- `crates/rs_cam_core/src/toolpath.rs`
- `crates/rs_cam_core/src/dressup/tsp.rs`
- `crates/rs_cam_core/src/finish/scallop_math.rs`
- `crates/rs_cam_core/src/dressup/arcfit.rs`
- `crates/rs_cam_core/src/geometry/contour_extract.rs`
- `crates/rs_cam_core/src/surface/merge_tree.rs`
- `crates/rs_cam_core/src/selection/flat_regions.rs`

### Viewport ID pass and selection outline

The viewport selection outline (design D §4, 2026-10-29) draws an `R32Uint`
ID pass (model slot and face id per pixel) and an edge test on the ID and
its depth. The one-pixel readback ring for a later visible-only pick
follows the idea of two sources. No code is copied from either:

- rerun `re_renderer`: the GPU readback belt and the picking layer
  (MIT or Apache-2.0): <https://github.com/rerun-io/rerun>
- WebGPU Fundamentals, "GPU picking": <https://webgpufundamentals.org/>

Repo reference:

- `crates/rs_cam_viz/src/render/outline.rs`

## Data sources and formulas

### Vendor LUT source manifest

Vendor-seeded feeds/speeds observations are tracked in:

- `crates/rs_cam_core/data/vendor_lut/source_manifest.json`

Visible sources recorded there include:

- Amana feed and chipload charts
- Onsrud cutting-data recommendations
- Harvey speed/feed references and MAP
- Whiteside router-bit product/category pages
- Sandvik Coromant milling formulas
- GARR chip-thinning reference
- Autodesk Fusion adaptive reference help

The manifest includes URLs, titles, coverage notes, and access dates.

Stored chart text (feeds matrix ruling R5, 2026-09-23). A vendor URL is not a
stable source: the same URL has returned a different sheet on different
fetches. For each PDF that R5 transcribes from, the repository stores the
`pdftotext -layout` text under `crates/rs_cam_core/data/vendor_lut/sources/`,
and the manifest records `stored_text`, the full `pdf_sha256` of the PDF and
`stored_on`. The PDF binaries are not stored. The stored sources are:

- Amana *Spiral Ball Nose Speed Chart v7* —
  <https://www.amanatool.com/pub/media/productattachments/Spiral-Ball-Nose-Speed-Chart-v7.pdf>
- Amana *Solid Carbide Spektra Spiral Plunge 2/3 Flute Chart v24* —
  <https://www.amanatool.com/pub/media/productattachments/Solid-Carbide-Spektra-Spiral-Plunge-2-3-Flute-v24.pdf>
- Amana *ZrN 2D/3D Carving Feed and Chip Load Chart* —
  <https://www.amanatool.com/pub/media/productattachments/ZrN-3D-Profiling-Feed-Chip-Load-Chart.pdf>
- LMT Onsrud *Hard Wood*, *Soft Wood*, *MDF*, *Hard Plywood* and *Soft Plywood
  Cutting Data Recommendations* — `https://www.onsrud.com/images/<sheet>.pdf`

All were accessed 2026-09-23. Rows transcribed from them on that date:

- Amana ball v7: the printed 1/8 in and 1/4 in Hardwood, Softwood and MDF rows
  (`amana-ball-*-v7`, exact, grade a, pocket and adaptive, 1 x D).
- Amana Spektra v24: the printed 2 and 3 flute rows at 1/8 in, 6 mm and 1/4 in
  (`amana-flat-*-spektra` at those diameters). The chart prints one
  Wood/Plywood column; the softwood, hardwood and plywood rows that apply it
  are derived, grade b. The MDF/Laminate rows are exact, grade a.
- Onsrud 77-100 tapered ball, 1/8 in and 1/4 in, from the Hard Wood, Soft Wood,
  MDF and Hard Plywood sheets (`onsrud_tapered_ball.json`). The Soft Plywood
  sheet prints no 77-100 row.
- Onsrud Hard Plywood and Soft Plywood flat-end series (`onsrud_plywood.json`).
- Added 2026-12-24 (cut safety row 15): the Onsrud 52-200 plain upcut spiral
  rows of the Hard Wood, Soft Wood, MDF, Hard Plywood and Soft Plywood sheets
  (`onsrud_spiral_52.json`, 84 rows). The bit types and the flute counts of the
  52 and 60 series come from the PCT-19 catalogue
  (`sources/onsrud_pct19_catalog.txt`, pages 38, 49, 52 to 55 and 57).

Added 2026-09-24 (extrapolation A3 step 4, G3):

- Amana *2 Flute Solid Carbide Spiral Plunge with Corner Radius Router Bit*
  speed chart (tools 46460 and 46462), the Toolstoday product attachment —
  <https://toolstoday.com/content/ProductFile/Attachments/Solid-Carbide-Spiral-Plunge-w-Corner-Radius.pdf>.
  The printed 1/4 in and 1/2 in Soft Wood, Hard Wood and MDF rows
  (`amana_corner_radius.json`, `amana-bull-*-cr`, exact, grade a) are bull-nose
  rows, one row per printed cell under pocket / roughing. The chart prints no
  operation, no pass role and no plywood column. The corner radius and "up-cut"
  come from the Toolstoday product pages, which are not stored; the rows mark
  them as derived.

Onsrud 37-series V-bit rows (`onsrud_vbit_37.json`, trace / finish, exact,
grade a), transcribed from the stored sheet text. The flute counts and the
included angles come from the LMT Onsrud *Production Cutting Tools Catalog
PCT-19* —
<https://onsrud.com/images/LMT%20Onsrud%20Product%20Cutting%20Tools%20Catalog%20PCT-19.pdf>
(stored excerpt `sources/onsrud_pct19_catalog.txt`, pages 20-22 and 119):

- Added 2026-09-24 (extrapolation P2, G2): the MDF, Hard Plywood, Soft Plywood
  and Laminated Chipboard rows (40 rows).
- Added 2026-10-01 (operator: "yes to loading the rows"): the 37-50 and 37-60
  rows of the *Soft Wood* and *Hard Wood* sheets (90°, 2 flutes; 14 rows). They
  were parked at P2. `planning/extrapolation_2026-09-24/scripts/check_onsrud_vbit_37.py`
  asserts each value of the 54 rows against the stored text.

Straight-flute rows (feeds contract P24a, 2026-11-10; grade b, pocket /
roughing; only a tool with the cut direction `straight` reads them):

- Onsrud 48-000 "Carbide Tipped Straight" (`onsrud_straight_48.json`, 30
  rows), transcribed by script from the stored text of the *Hard Wood*, *MDF*,
  *Hard Plywood* and *Soft Plywood* sheets, 1/4 in to 1 in. The series name is
  on pages 35 and 36 of the PCT-19 catalog (stored excerpt
  `sources/onsrud_pct19_catalog.txt`). The MDF 7/8 in and 1 in cells are not
  loaded: their columns do not read safely in the stored text. The *Soft Wood*
  sheet prints no 48-000 row.
- Freud "Carbide Tipped Straight and Profile Bits" (`freud_straight.json`, 23
  rows), the second table of the Freud 2017 CNC sheet named below (stored text
  `sources/freud_router_bit_feed_and_speed_for_cnc_20170822.txt`). The 1/8 in
  Solid Surface / Plywood cell is not loaded: it prints `003"-005"` with no
  decimal point.

Retired 2026-10-01: the six `amana-vbit-*` rows that cited the Amana *Insert
V-Groove Speed Chart v16*. No number in them is on that chart (finding G5 D1,
`planning/extrapolation_2026-09-24/fetch/G5/lut_discrepancies.md`). The chart
prints one chip load per cell for 1- and 2-flute insert tools, with no
diameter. With the rows gone, the V-bit soft/hard cap is 1.00, the ratio that
every remaining printed V-bit pair shows (it was 1.42, from those rows).

Rows that cite a chart but are not printed on it are kept with
`row_kind: derived`, `evidence_grade: c` and a `notes` field that names the
nearest printed line and the reduction or origin: the reduced Amana ball rows
at 3.175 mm and 6 mm, the Amana tapered-ball rows (the cited ZrN chart has no
tapered section), the two remaining `onsrud-bull-*` rows, plywood and aluminum
(no Onsrud sheet prints a bull or corner-radius series; they were derived from
Amana flat-end seed rows at about x0.85; the softwood and hardwood rows were
deleted on 2026-09-24, when the printed Amana corner-radius rows replaced
them) and the fourteen `amana_flat_end.json` rows that cite Spektra v24.

### Chipload column convention and scaling laws

The vendor `chipload_*_mm_tooth` columns in
`crates/rs_cam_core/data/vendor_lut/observations/` are **linear advance per
tooth** — `feed_rate ÷ (spindle_rpm × cutting_edges)` — not chip thickness.
Verified 2026-08-04 against the publishers' own definitions (see
`planning/review_2026-08-04/CHIPLOAD_LITERATURE_VERDICT.md` for verbatim
quotations, access dates and the per-family confidence table):

- **LMT Onsrud**, *Hard Wood* / *Soft Wood Cutting Data Recommendations* —
  <https://www.onsrud.com/images/Hard%20Wood.pdf>,
  <https://www.onsrud.com/images/Soft%20Wood.pdf> (accessed 2026-08-04).
  Column: "Recommended Chip Load per Tooth by Cutting Diameter". Prints
  "Chip Load = Feed Rate / (RPM x # of cutting edges)". The *MDF*, *Hard
  Plywood* and *Soft Plywood* sheets (text stored 2026-09-23) print the same
  column heading and the same formula.
- **Freud**, *Router Bit Feed Rates and Speeds for CNC* (2017-08-22) —
  <https://www.freudtools.com/public/assets/freud/downloadables/freudtools-router-bit-feed-and-speed-for-cnc-20170822.pdf>
  (accessed 2026-08-04). Prints the same identity plus a worked example.
- **Amana Tool**, *ZrN 2D/3D Carving Feed and Chip Load Chart* and siblings —
  column "Chip Load Per Tooth (Based on 18,000 RPM)"; prints
  "To find Chip Load = IPM / (RPM x # of Flutes)". The charts publish IPM and
  chip load side by side at fixed RPM, so the identity is self-verifying to the
  chart's printed precision. Retrieved 2026-08-04 via the ToolsToday mirror
  <https://toolstoday.com/content/ProductFile/Attachments/ZrN-3D-Profiling-Feed-Chip-Load-Chart.pdf>
  (amanatool.com returns HTTP 403 to automated fetch).
- **Garr Tool**, *Chip Thinning* —
  <https://www.garrtool.com/knowledge-base/chip-thinning/> (accessed 2026-08-04).
  Establishes that the published chip load is the **programmed** feed per tooth
  and equals the maximum chip thickness only at radial engagement >= 50 % of
  diameter.

The axial derate applied by `feeds::geometry::doc_derating_scale`
(1.00 / 0.75 / 0.50 at DOC = 1 / 2 / 3 x D) is published at three points by the
three wood vendors above. Onsrud prints "1 x D Use recommended chip load / 2 x D
Reduce chip load by 25% / 3 x D Reduce chip load by 50%". Freud prints "reduce
the Chip Load by at least 25%" and "at least 50%". Amana prints "Reduce feed rate
by 25%" and "by 50%", which is the same rule at the chart's fixed RPM. The linear
interpolation between the three points is this crate's own. Above 3 x D no vendor
prints a factor; the crate holds 0.50 there and raises a Caution. Since feeds
contract P11b and P11b2 (2026-11-05, chip first) the scale de-rates no chip
and no band (not Suggest, not the post-simulation chipload gate, not the feed
modulator); Suggest draws the table as the envelope limit
"vendor depth ceiling (width not printed)" at the operator's peak chip
(`feeds::geometry::vendor_depth_table_ceiling_ratio`, the inverse of the scale
on its printed span), and the feed and the shown band no longer take it.

Suggest applies Garr's chip thinning as a model (feeds contract P11b, operator
ruling D11, 2026-11-04): the feed is sized so that the peak chip
`fz sin(psi)` (`cos psi = 1 - ae / r`) is the band chip below a radial
engagement of 50 %, and `fz` is the band chip at or above it
(`feeds::geometry::peak_chip_thinning_lift`). The Garr page above is the
source of the law; the wood charts print no radial condition (the next
paragraph), so the lift is a model matched to Garr's printed rule, not a
correction read from a wood chart. A finish pass keeps the band chip (Garr's
finish row, 2.5 % D, prints a low chip; P11 step 0 claim C13). Since P11b2 the
post-simulation chipload gate and the feed modulator read the same law: the
gate judges the peak chip at each sample's measured arc, and the modulator
caps the peak chip at the band at each move's modelled engagement.

No wood source in the shipped LUT publishes a **radial** engagement condition
for its chipload column; the `ae_min_mm` / `ae_max_mm` values on wood rows are
repo-authored application windows (their `ae_rule` strings say so — "scallop
driven", "10% to 30%D", "width-at-depth") and carry no vendor authority. The
post-simulation chipload gate consumed them until 2026-08-06 and no longer does.

Scaling exponents in `feeds::vendor_lookup` and `machine::ChipLoadFormula` are
**regressions over those same vendor charts, derived by this repo**, not
vendor-published constants. No vendor publishes an exponent, and as far as
`CHIPLOAD_LITERATURE_VERDICT.md` §4 could establish no primary source gives a
chipload–diameter exponent at all. Adopted 2026-08-06 (operator ruling), the LUT
path taking the formula path's values so only one implementation moves:

- diameter, `chipload ∝ D^0.61` — **derived here.** Per-family fitted exponents
  span 0.23–1.25 (Onsrud, 50 series-fits over its own Hard Wood / Soft Wood
  charts, median 0.37; Amana Spektra over a 16x diameter span, 0.586–0.619;
  Freud 1.05–1.25); row-count-weighted central estimate 0.52, unweighted
  cross-family median 0.40. 0.61 is chosen because it is already
  `machine::ChipLoadFormula::default().p`, because it is what the widest-span
  series measures, and because it sits inside the physical bracket `[0, 1]` set
  by the deflection-limited and strength-limited ends. Fits are grouped by
  (source, subfamily, material family, flute count, pass role) — an ungrouped
  Onsrud fit returns a *negative* exponent purely because its 60-000 and 60-200
  series differ by 3x at the same diameter.
- hardness, `chipload ∝ Janka^-0.5` — **derived here, bracketed by a primary
  source.** USDA Forest Service, *Wood Handbook — Wood as an Engineering
  Material*, GTR-190 (2010) Ch. 5 Table 5–11a gives side hardness ∝ G^1.49
  (softwoods) / G^2.09 (hardwoods) against compression- and shear-parallel ∝
  G^0.85–1.13; constant force per tooth implies `Janka^-0.48 … -0.67`, and 0.5
  is the conservative edge of that bracket.
  <https://www.precisebits.com/PDF/USFS_mechanical_properties_of_wood.pdf>
  (accessed 2026-08-04; the URL the LUT manifest already carries as
  `fpl_ch5_2010`). The vendors' own charts derate **less** than this — 125
  matched Onsrud hardwood/softwood cell pairs give a geometric-mean ratio of
  0.930, implying an exponent ≈ 0.08, and four V-groove families publish the
  same chipload for both woods (exponent 0) — so 0.5 is deliberately
  conservative for cross-material row transfer, which is what this exponent is
  used for.

Neither exponent is a physical constant and neither should be cited as one.
Their measured cost across the shipped LUT (11 712 query/row pairs) is in
`planning/review_2026-08-04/LAW_MAGNITUDE_TABLES.md`, and the harness that
produced it is `crates/rs_cam_core/tests/law_magnitude_measurement.rs`.

### One force line per material (ruling B6, 2026-09-25)

`crates/rs_cam_core/src/material/force_line.rs` holds the one cutting-force
line every consumer reads (`Material::force_line`): the deflection force, the
power model, the cut efficiency and the deflection predictor. It replaced the
scalar `Kc`, the woodresearch.sk anchor and the 2.0 grain factor. Plan:
`planning/extrapolation_2026-09-24/B6_PLAN.md`; fetched rows:
`planning/extrapolation_2026-09-24/fetch/G7/`.

- **Solid wood: Curti 2021.** Curti R., Marcon B., Denaud L., Togni M.,
  Furferi R., Goli G., "Generalized cutting force model for peripheral milling
  of wood, based on the effect of density, uncut chip cross section, grain
  orientation and tool helix angle", *Eur. J. Wood Wood Prod.* 2021,
  doi:10.1007/s00107-021-01667-5.
  Table 5, helix 0: the eight printed quadratics in grain angle for `Ks/ρ` and
  `Int/ρ`, up- and down-milling. The engine takes the upper envelope per term
  (derived: 0.0768333 and 0.0060333, both from down-milling) and multiplies by
  ρ. Valid range as printed: ρ 287-1080 kg/m³, mean chip 0.04-0.10 mm, rake
  25°. Source id `g7_curti2021_generalized_wood_model`.
- **MDF: Goli 2018.** Goli G., Curti R., Marcon B., Scippa A., Campatelli G.,
  Furferi R., Denaud L., "Specific Cutting Forces of Isotropic and Orthotropic
  Engineered Wood Products by Round Shape Machining", *Materials*
  11(12):2575, 2018, doi:10.3390/ma11122575 (PMC6315737). Table 3, MDF,
  up-milling: Ks 31.44 N/mm² (SD 2.68), Int 3.36 N/mm (SD 0.27), mean chip
  0.041-0.091 mm. Source id `g7_goli2018_round_shape_ks`.
- **Density basis: Forest Products Laboratory, Wood Handbook: Wood as an
  Engineering Material, FPL-GTR-190 (2010).** Chapter 5 Table 5-3a
  SG at 12 % MC ("based on weight when ovendry and volume at 12% moisture
  content"), so ρ = SG × 1000 × 1.12 (source id `fpl_ch5_2010`). For the
  species with no Table 5-3a row (radiata pine, jarrah, ipe), Chapter 5 Table
  5-5a prints the basic SG `Gb` on the "Green" line (source id
  `g7_fpl_gtr190_ch5_table5_5a`), and Chapter 4 Eq. (4-11), `G12 = Gb / [1 −
  0.265 Gb (1 − 12/MCfs)]` with MCfs 30 %, converts it to the 12 % MC basis
  (source id `g7_fpl_gtr190_ch4_sg_conversion`). Radiata pine 504.1 kg/m³,
  jarrah 839.9 kg/m³; ipe 1207.0 kg/m³ is above the Curti range and refuses.

Retired from the force model by ruling B6: the woodresearch.sk 2019 anchor
(`Fc1z = 49.95·h_m + 5.30`, below) and the Pałubicki 2021 particleboard value
(doi:10.3390/ma14092208, a total kc at 40-60 m/s, a different quantity). The
Yang 2022 HDPE figure (doi:10.3390/polym14010189) is a yield stress, not a
cutting force, so HDPE has no line either. The historical entries below stay
as the record of what the engine read before B6.

P20d (2026-11-08): the power model reads the line on the true engaged
section (`feeds/section.rs`), derived by geometry: the rectangle `ap x ae`
of a side cut, the V groove of a cone (`A = h^2 tan a` for a slot, edge
length `h / cos a` per flank) and the axial circle `pi D^2 / 4` of a flat
end mill plunge. No repo source measures a flat end mill plunging in solid
wood, so the axial figure is advisory. The one drilling-torque text in the
repo, an MDF study with a D 10 mm carbide drill (Materials 2019,
`planning/extrapolation_2026-09-24/fetch/G8/sources/materials_2019_mdf_drill_edge_radius.txt`,
Table 3 and eq. 6), is a cross-check only: the model reads 0.78-0.93 of its
printed torque at f 0.10-0.20 mm/rev (`planning/feeds_contract_2026-11-03/phases/P20.md`, P20d).

### Feed-aware lateral cutting-force model (deflection)

`crates/rs_cam_core/src/feeds/force.rs` (the canonical force the tip-deflection
gate, Suggest predictor and axial-DOC envelope consume; since P11a
`feeds/engagement.rs`)
replaced the feed-blind `F = Kc · ap · ae` with the feed-aware affine model
`F_lat = ap · (Ks · fz·sin θ_peak + F_edge)`, `cos ψ = 1 − ae/r`. Sources
(deep-research verification 2026-06-18, see
`planning/UNIFIED_LOAD_MODEL_2026-06-18.md` §11):

- **Wood affine coefficients (primary anchor; RETIRED by ruling B6,
  2026-09-25 — see the section above):** woodresearch.sk 2019, vol. 64
  no. 5, art. 12 — quasi-orthogonal CNC wood milling, `Fc1z = 49.95·h_m + 5.30`
  (conventional), R² ≈ 0.99; `h_m = fz·sin(ψ/2)`, `cos ψ = 1 − e/r`. These were
  the literature-absolute `Ks`/`F_edge` values, attached to `GenericHardwood`
  and scaled per-material by Kc.
- **Mechanistic milling force (chip-thickness + arc):** ScienceDirect
  `S100093611300054X` (`h = fz·sin θ`, KT/KR/KA per element integrated over the
  engaged arc) and `S2666496825000482` (coefficients as power functions of
  instantaneous chip thickness).
- **MDF / feed-per-tooth dominance:** MDPI *Coatings* `2079-6412/14/9/1085`.
- **Affine intercept = edge/fracture-toughness term:** Springer *Eur. J. Wood
  Prod.* `s00107-021-01667-5` (Curti 2021; since ruling B6 also the source of
  the solid-wood line itself).
- **Kienzle size-effect reference (not used for the final form — wood `mc`
  unconfirmed):** Machining Doctor specific-cutting-force chart / Kc glossary;
  ctemag "Understanding tangential cutting force when milling" (radial WOC via
  engaged-tooth count).

Magnitude is anchored to a single quasi-orthogonal study, so it is documented
in-code as "approximate / verify on a test cut."

Feeds contract P11a (decision L5, 2026-11-05) replaced the one-tooth peak
form above with the engaged-edge sum of the same mechanistic model
(`S100093611300054X`: the force per element at `h = fz·sin θ`, integrated over
the engaged arc). `feeds::engagement::Engagement::edge_force` sums
`dF = Ks·h + F_edge` over the engaged edge with the helix lag
`lag(z) = z·tan(helix)/r` (the formula of `tool::helix_lag_rad`, which the
flutes-in-cut count also reads). The integral over `z` is exact; the rotation
is sampled. It gives the mean (power) and the peak resultant (deflection). The
radial force ratio `K_r` has no printed wood source in the repo, so the element
force is tangential only (`K_r = 0`). The reference model and its vendor test:
`planning/feeds_contract_2026-11-03/research_p11_step0/model.py`.

2026-05-29 ingest added three Amana charts as bundled runtime rows
(`amana_vgroove_engraving.json`, `amana_compression.json`): the AMS-159
V-Groove chart, the Spektra 15/30/45/120° Engraving chart, and the
Solid-Carbide Compression Spiral chart. Only wood-family rows are bundled;
plastics/aluminum rows from the same charts (plus Onsrud, Harvey/Helical/Garr,
and the Kc/hardness research sources) are collected, cited, and staged under
`planning/data_ingest_2026-05-29/` but NOT yet bundled — they await a
`Material`-enum extension. See `planning/feeds_data_ingest_consolidation_2026-05-29.md`.

2026-05-30 Phase 1 ingest promoted the staged non-wood rows now that the
`Material::Plastic { family }` per-family Kc, the new `Material::Aluminum
{ alloy }` variant, and `Vendor::Helical` have landed. Six new bundled
runtime files: `amana_plastic_oflute.json`, `amana_zrn_aluminum.json`,
`amana_vgroove_aluminum_acrylic.json`, `onsrud_plastic.json`,
`whiteside_rpm_assorted.json`, `helical_aluminum.json`, plus the
acrylic compression-spiral row appended to `amana_compression.json` (26
new rows total; bundled count 85 → 111). Source manifest entries added
for all nine new `source_id`s. See `planning/feeds_data_ingest_consolidation_2026-05-30.md`.
The Garr aluminum staged rows remain deferred (per-series flute-count
split + pass_role repair still pending) and are tracked in the
Phase 3 backlog.

2026-05-31 Phase 4 bulk LUT row promotion landed 117 new bundled rows
across five files (bundled count 111 → 228), all from the Phase 3
agent-fleet staging:

- `amana_long_tail.json` (37 rows) — Spektra Spiral Plunge + ZrN 3D
  Profiling v8 extensions to the existing Amana coverage
- `onsrud_ocr.json` (47 rows) — OCR-extracted Hard Wood / Soft Wood /
  MDF cutting-data PDFs
- `whiteside_fusion360.json` (13 rows) — Whiteside Fusion 360 tool
  library (2019-10-23 community export)
- `freud_solid_carbide.json` (10 rows) — Freud Solid Carbide router-bit
  chart, 1/8"–3/8" subset (hobby spindle envelope)
- `idcwoodcraft_millmage.json` (10 rows) — Community Millmage CSV,
  Grade C cross-vendor sanity data

Seven new `source_id` entries added to `source_manifest.json`. Freud
1/2" rows (chiploads 0.46–0.69 mm/tooth, calibrated for industrial
10–15 kW CNC spindles) are split into
`crates/rs_cam_core/data/vendor_lut/industrial_only/freud_solid_carbide_industrial.json`
and are intentionally NOT loaded by `embedded()` — the sibling
directory makes the hobby/industrial boundary explicit at the path
layer. See `planning/feeds_data_ingest_phase4_2026-05-31.md`.

2026-05-31 Phase B (completion plan) closed the Garr aluminum
deferral with a per-series flute split. The Garr Aluminum Milling
Guide PDF (`TECH_MILLING_ALUMINUM.pdf`) presents one chipload triplet
shared across each page's series. Promoted as
`crates/rs_cam_core/data/vendor_lut/observations/garr_aluminum.json`
(11 rows total, bundled count 228 → 239):

- Low-Range page (3 chart entries × 3 series): 242M (2-flute), 842M
  (2-flute), A3 (3-flute) end mills, slotting + profiling at 3 mm and
  6 mm = 9 rows
- High-Range page (A3 only, 3-flute): HEM profiling + finishing at
  6 mm = 2 rows

Two `source_id` entries added (`garr_milling_aluminum_low_range`,
`garr_milling_aluminum_high_range`) to `source_manifest.json`.
Mid-Range (142M/143M) rows and General-Purpose rows are NOT promoted
in this round — neither had pre-authorized flute counts (D4 of the
completion plan locked only the Low-Range trio and A3) and GP
plastics has no `MaterialFamily` enum mapping. See
`planning/feeds_data_ingest_phaseB_2026-05-31.md`.

2026-06-01 Phase 4 (verifier-gated promotion) added 8 net-new rows
to the vendor LUT after the Phase 4 plan's verifier agent confirmed
all candidate rows against their source URLs (14/14 CONFIRMED, 0
MISMATCH — see
`planning/data_ingest_2026-05-30/verification_report_2026-06-01.md`):

- **4 Garr aluminum** completing the Mid-Range and General-Purpose
  deferral from Phase B — 142M slot+profile at 6 mm (CPT 0.090–0.150
  mm/tooth), GP aluminum slot at 3 mm and 6 mm (CPT 0.015–0.051
  mm/tooth). Two new `source_id` entries
  (`garr_milling_aluminum_mid_range`, `garr_general_purpose_milling`)
  added to `source_manifest.json`. Appended to
  `crates/rs_cam_core/data/vendor_lut/observations/garr_aluminum.json`
  (now 15 rows total).
- **4 Freud 1/2-inch solid carbide** — the Freud "Router Bit Feed
  and Speed for CNC" 2017-08-22 PDF row for 1/2-inch bits across
  hardwood, softwood, MDF/particle, and plywood-hardwood. The
  validator initially flagged the chiploads (0.46–0.69 mm/tooth) as
  suspicious; the verifier confirmed they are correct Freud
  publishing values at the 1xD-DOC reference condition (the 25%/50%
  derate rule for deeper DOC is captured in `ap_rule`). Appended to
  `crates/rs_cam_core/data/vendor_lut/observations/freud_solid_carbide.json`
  (now 14 rows total). No new `source_id` — reuses the existing
  `freud_router_bit_feed_and_speed_for_cnc_20170822` entry.

Bundled count: **239 → 247**. The Phase 4 plan's other deferrals
(15 Amana v-bits and 1 Onsrud polycarbonate article — both missing
`diameter_mm`; 1 Garr fiberglass/G10 — invalid `material_family`)
remain in staging with documented follow-up paths in their
respective `_gaps.md` files. The verifier audit confirmed each
deferred row's data matches its source — the blocker is purely
schema (Phase 5 work). See
`planning/feeds_data_ingest_consolidation_2026-06-01.md`.

2026-06-01 Phase 5 Step 5.2 (V-bit schema relaxation) promoted 4
net-new vendor LUT rows after relaxing `VendorObservation::
diameter_mm` from `f64` to `Option<f64>` (`crates/rs_cam_core/src/
feeds/vendor_lut.rs`). The matcher's `passes_must_match`,
`score_observation`, and `diameter_scale_factor` paths now skip
diameter scoring / scaling when the row has no anchor diameter —
v-bit charts (angle-driven) and diameter-window articles can be
matched honestly. Promoted rows:

- 3 Amana Spektra engrave rows (30°/30°/45° softwood-hardwood) from
  `amana_spektra_engraving_v4` (no new source — same PDF as the
  Spektra 15°/120° rows already bundled).
- 1 Onsrud polycarbonate article window row from
  `onsrud_routing_polycarbonate_article` (new source_id added to
  `source_manifest.json`; 0.1016–0.3048 mm/tooth across the upcut
  O-flute polycarbonate-routing line, no per-diameter anchor).

The other 11 staged v-bit rows (Amana AMS-159 v-groove series at
18°/30°/45°/60°/90° in softwood/hardwood/acrylic/aluminum) were
already present in the live LUT under the `amana-vgroove-*` naming
with a synthetic `diameter_mm = 6.35`; they were not re-promoted
under the `amana-vbit-*` naming to avoid LUT duplication. Bundled
count: **247 → 251**. See
`planning/phase_5_schema_unlock_2026-06-01.md` and the consolidation
report once Step 5.5 lands.

2026-06-01 Phase 5 Step 5.3 (Fiberglass material class) added
`MaterialFamily::Fiberglass` to
`crates/rs_cam_core/src/feeds/vendor_lut.rs` and the matching
`Material::Fiberglass { grade: FiberglassGrade }` lifecycle to
`crates/rs_cam_core/src/material/mod.rs` (`FiberglassGrade::{G10Fr4,
Generic}`). Composites are abrasive + fiber-reinforced — their
cutting class doesn't map onto polymers or metals, so the LUT
matcher assigns Fiberglass its own `material_category` (3) and
never extrapolates a fiberglass query onto plastic/aluminum rows.

`Material::Fiberglass::kc_n_per_mm2()` returns `None` (refuse-first;
no fetched primary measurement available — G10/FR4 machining
handbook quotes range 100–150 N/mm² but none are workshop-fidelity
peripheral-milling measurements). Other accessors carry conservative
carbide-tool placeholders pending bench validation:
`feed_scale_factor=1.3`, `base_cutting_speed_m_min=120`,
`drill_chip_welding_threshold_dtd=3.0`, `drill_per_peck_max_dtd=1.0`,
`drill_plunge_feed_envelope_per_mm=(40, 200)`.

One vendor row promoted (the previously schema-blocked
`garr-gp-fiberglass-6000-2f-flat`) — Garr GP composite (non-ISO)
6 mm 2-flute, CPT 0.030–0.051 mm/tooth at 4180–8350 RPM, SMM
79–157 m/min. Garr's chart collapses Fiberglass + Plastics + G10
onto one row; we promote only the high-confidence fiberglass
interpretation. Bundled count: **251 → 252**.

GUI catalog: `G10 / FR-4` and `Fiberglass (Generic)` entries appear
under a new `MaterialCategory::Composite` group in the hierarchical
material picker. See
`planning/phase_5_schema_unlock_2026-06-01.md` Step 5.3.

2026-06-01 Phase 5 Step 5.4 (per-species wood Kc from FPL Ch.5)
pinned `Material::SolidWood::kc_n_per_mm2()` per-species values to
FPL-GTR-190 Ch.5 Table 5-3a shear-parallel-to-grain (12% MC) rows,
closing the folklore-Kc TODO that had carried since Phase 2B.

Per-species Kc shifts (folklore → FPL-cited): GenericSoftwood
6.0 → 6.5; LongleafPine 7.0 → 10.4; GenericHardwood 14.0 → 13.0;
HardMaple 15.0 → 16.0; Walnut 12.0 → 9.5; Birch 13.0; WhiteOak
13.8. Three species (RadiataPine, Jarrah, Ipe) are not in FPL
Ch.5; folklore values retained with TODO markers pointing at
CSIRO / EMBRAPA / IPT as future sources.

Values stay in the FPL shear-parallel regime (6–28 N/mm²) — a true
peripheral-milling Kc would multiply by a 3–5× edge-radius size-
effect factor, but that requires a coordinated anisotropy retune
(analog to Phase 2B sheet goods) and bench validation, both Phase
6+ scope. What Step 5.4 buys: every value ties back to a specific
FPL row with verbatim quote, citation chain ends at
`source_manifest.json::fpl_ch5_2010` (added Phase E). Derivation
table + per-case smoke deflection shifts (±7-8%, all stay Within)
in `planning/data_ingest_2026-05-30/wood_kc_derivation.md` and
the new baseline notes
`planning/toolpath_acceptance/baselines/2026-06-04_notes.md`.

Bundled vendor LUT count unchanged (252); the change is purely on
the material-side Kc accessor.

2026-05-31 Phase C (completion plan) added 5 new
`AluminumAlloy` variants to `crates/rs_cam_core/src/material/mod.rs`,
extending aluminum coverage from 2 alloys (6061-T6, 7075-T6) to 7:

- `Alloy2024T3` — Brinell 120, ASM matweb verbatim
- `Alloy5052H32` — Brinell 60, ASM matweb verbatim
- `Alloy3003H14` — Brinell 42, MakeItFrom (ASM not hosted for 3003)
- `Alloy1100O` — Brinell 23, MakeItFrom (ASM not hosted for 1100)
- `Alloy7050T7651` — Brinell 147, ASM matweb (calc); Kaiser Aluminum
  mill datasheet reports 150 on the same alloy/temper (cross-cited)

All values read verbatim from a fetched datasheet — see
`planning/data_ingest_2026-05-30/hardness_extra.md` H.2 for the
per-alloy verbatim quotes. Kc remains the shared VDI 3323 group-22
Kienzle pair across all alloys (vendor sources don't differentiate
Kc by alloy at our fidelity). Five new `literature_parity` sentries
pin each Brinell value to its citation. See
`planning/feeds_data_ingest_phaseC_2026-05-31.md`.

2026-05-31 Phase D (completion plan) added 6 new `PlasticFamily`
variants and a new `PlasticHardness::RockwellR` scale variant to
`crates/rs_cam_core/src/material/mod.rs`, extending plastic coverage
from 5 families (Generic / Acrylic / HDPE / Delrin / Polycarbonate)
to 11:

- `UhmwPe` — Shore D 66 (ASTM D2240), Mitsubishi TIVAR 1000
- `Polypropylene` — Shore D 70 (ASTM D2240 + ISO 868), SIMONA PP-H +
  Direct Plastics PP-H two-source corroborated
- `Nylon66` — Shore D 85 (ASTM D2240), Mitsubishi Nylatron GS
  (MoS2-filled cast machinable grade; also reports Rockwell M 85 /
  Rockwell R 115 on the same datasheet)
- `Abs` — Rockwell R 105 (MakeItFrom range 100-110 midpoint), ASTM
  D785 implied
- `Petg` — Rockwell R 115 (ASTM D-785), Plaskolite VIVAK Sheet
- `RigidPvc` — Shore D 74 (scale-only, ASTM D2240 implicit),
  Interstate Advanced Materials Type 1 sheet (D-1784 class 12454-B)

All values read verbatim from a fetched datasheet — see
`planning/data_ingest_2026-05-30/hardness_extra.md` H.1 for
per-grade verbatim quotes and caveats. None of the new families
have a fetched milling-regime Kc, so all six return
`kc_n_per_mm2() = None` per the refusal-first contract; the
`literature_parity::plastics_without_primary_source_refuse_kc`
sentry now exercises all 10 None families. Six new
`literature_parity` sentries pin each new hardness value to its
citation. See `planning/feeds_data_ingest_phaseD_2026-05-31.md`.

2026-05-31 Phase E (completion plan) added a parametric
`Material::SolidWoodByJanka { janka_lbf, label, source_id }` variant
plus a curated `WOOD_SPECIES_LIBRARY` const (132 entries) covering
wood species beyond the 10 first-class `WoodSpecies` enum variants:

- 98 entries from USDA Forest Service, *Wood Handbook — Wood as an
  Engineering Material* (GTR FPL-GTR-190, 2010), Chapter 5
  "Mechanical Properties of Wood", Table 5-3a. Side hardness
  converted from the published Newton values to lbf via
  `lbf = N / 4.448`.
- 34 entries from The Wood Database (https://www.wood-database.com/)
  per-species Janka pages, used as fill-in for species FPL doesn't
  cover (typically tropical / specialty woods). FPL precedence
  when both sources list the same common name.

Two `source_id` entries added to `source_manifest.json`
(`fpl_ch5_2010`, `wood_database_2026-05-30`). The library is wired
through a shared `janka_to_kc_n_per_mm2(janka_lbf)` fallback helper
calibrated on `[200, 4000]` lbf — outside the band the helper
refuses and the parametric variant's Kc gate refuses cleanly. The
first-class `WoodSpecies` enum variants keep their hand-tuned per-
species Kc constants (no behavior change). New literature_parity
sentries pin the helper's output to the LongleafPine enum anchor
within ±30 % folklore tolerance and to the calibrated-band
refusal contract. See `planning/feeds_data_ingest_phaseE_2026-05-31.md`.

### Acceptance benchmark seed sources

`planning/SUGGEST_SIM_OPTIMIZE_ACCEPTANCE.md` and the seed matrix in
`planning/toolpath_acceptance/` add benchmark/acceptance targets from the
bundled vendor LUT plus these external reference and community sources:

- Cutter Shop chip-load chart: <https://cutter-shop.com/chip-load-chart/>
- IDC Woodcraft chipload calculator/chart: <https://idcwoodcraft.com/pages/chipload-calculator>
- Carbide3D community feeds/speeds discussion: <https://community.carbide3d.com/t/feeds-and-speeds-guide/17048>
- CutViewer ball-nose stepover/cusp calculator: <https://cutviewer.com/tools/stepover-calculator/>
- CNC Cookbook deep-hole drilling reference: <https://www.cnccookbook.com/deep-hole-drilling/>

These sources are used as acceptance and sweep-planning benchmarks, not as
new bundled runtime LUT data.

### Material-property and force-model references

The integrated feeds/material stack also depends on direct material and formula sources captured during development. The source set currently includes:

- USDA Forest Products Laboratory Wood Handbook
- USDA FPL maple species technical sheet
- Riga Wood plywood handbook
- Roseburg Medite MDF technical data
- Timber Products Ampine particleboard technical data
- DPI hardboard specifications
- Composite Panel Association standards index
- Sandvik Coromant milling-formula guidance

Those sources underpin material hardness anchors, sheet-good ordering, and conservative cutting-force assumptions used by the current integrated model.

### Drill-subsystem provenance (corrected 2026-08-04, ruling B5 2026-09-24, P20a 2026-11-08)

The drilling stack — the three drill gates (chip welding, peck adequacy,
plunge feed), the drill RPM tiers, and the drill chipload multiplier — was
audited against its own citations on 2026-08-04
(`planning/review_2026-08-04/DRILL_GATE_EVIDENCE_AUDIT.md`). No drill number
was moved; several citations did not survive. Recorded here so the lineage is
honest rather than implied:

Retrieved and verified (2026-08-04):

- Onsrud drill cutting data: <https://www.onsrud.com/images/Drill.pdf> —
  chip load per tooth by cutting diameter, series 72-000 Wood
  (0.009–0.017 in/tooth, Ø3–8 mm) plus plastic and composite series;
  gang drills footnoted at 4,500 RPM / 150 IPM; RPM and feedrate formulas.
  It contains **no** peck, hole-depth or depth-to-diameter guidance.
  (Supersedes a dead `files/pdf/drill_chart.pdf` link whose registry note
  claimed "drill IPR / peck guidance".)
- Onsrud hardwood / softwood / plywood / plastic cutting data:
  <https://www.onsrud.com/images/Hard%20Wood.pdf>,
  `Soft%20Wood.pdf`, `Hard%20Plywood.pdf`, `Hard%20Plastic.pdf`.
- USDA FPL Wood Handbook FPL-GTR-282 (2021):
  <https://research.fs.usda.gov/treesearch/62200> (the `fs.fed.us` host was
  retired). Used for Janka / density / material properties only — the
  handbook has **no drilling content** in either the 2021 (GTR-282) or 2010
  (GTR-190) edition, and previous citations of a "§3.7" or a "Ch.19
  drilling" section were unsupported. GTR-190 Ch.19 is *Specialty
  Treatments*.
- CNC Cookbook deep-hole drilling reference (already listed above under
  acceptance benchmark seed sources) is the closest retrievable statement of
  the **total-hole** regime at which pecking becomes necessary
  ("5 diameters deep without issue; 5 to 7 diameters use peck drilling").
  It is written for metal twist drills and carries no material banding.

Declared repo-authored / unsourced (values held, not moved):

- Per-peck maximum depth-to-diameter bands (`drill_per_peck_max_dtd`:
  6 / 5 / 4 by Janka; plywood 1.5; plastic 1.0). No primary source stating a
  per-peck D/d limit for wood was located. The "3–8×D" figure previously
  cited is a total-hole regime number, not a per-peck ceiling.
- Chip-welding thresholds (`drill_chip_welding_threshold_dtd`: 8 / 6 / 5;
  plywood 5; plastic 4; aluminum 3; foam 12).
- Plunge-feed envelope floors (`drill_plunge_feed_envelope_per_mm`: wood
  50, plywood and sheet goods 40 mm/min per mm Ø). The band previously cited
  to Onsrud/Vectric was the literature matrix's own cell, which had been
  fitted to this code's output; it does not overlap the retrieved Onsrud
  chart at any diameter. The wood ceilings are sourced since ruling B5
  (below).
- Drill RPM tiers (8–14k / 6–10k / 4–8k by diameter,
  `drill_rpm_envelope_for_diameter`). **Removed 2026-11-08 (feeds contract
  P20a).** No source prints them, and the Amana Spektra chart that the G6
  claim reads prints 18,000 RPM for the same tool. A G6-claimed plunge now
  ships the chart RPM, clamped only to the machine spindle range.
- Peck depth: no vendor prints a per-peck depth (the G6 search found none).
  Suggest writes half the per-peck maximum above.

Ruling B5 (G6 drill, 2026-09-24; `planning/extrapolation_2026-09-24/B5_PLAN.md`):

- **The 2.5 drill multiplier is deleted.** `DRILL_CHIPLOAD_MULTIPLIER` was
  unsourced; its former justification was arithmetically false. Against the
  Onsrud chart above the implied factor is ~5, but that row is a fixed-RPM
  gang-drill datum and is not usable as a recalibration target. The drill
  formula chipload is now the milling formula, a preview only.
- **The flat end mill plunge claim.** Amana, *Solid Carbide Spektra Spiral
  Plunge 2/3 Flute Chart v24*
  (<https://www.amanatool.com/pub/media/productattachments/Solid-Carbide-Spektra-Spiral-Plunge-2-3-Flute-v24.pdf>,
  retrieved 2026-09-24) prints "Ramp Down" = Feed Rate IPM / # of flutes at
  its 18,000 RPM. The feed rate is RPM x side chip x Z, so the axial advance
  per tooth is the side chip / Z. `feeds::extrapolation::drill` reads the
  tool's own side row (`amana_flat_end.json`) and divides by Z, for a 2- or
  3-flute flat end mill at 3.175–6.0 mm, where the 8 verified Ramp Down
  cells sit (`fetch/G6/verified_rows.json`). The chip is held per tooth.
  Until P20a (2026-11-08) an engine RPM cap (14,000 at D ≤ 6 mm) replaced
  the chart's 18,000; P20a removed it, so the chart RPM ships and the feed
  at the printed chip is the printed Ramp Down. "Ramp Down" is read as a
  straight plunge; Amana does not print the word "plunge". Softwood and
  hardwood read the "Wood/Plywood" column as derived grade b (R5).
- **The plunge envelope ceilings** are the largest printed Ramp Down per mm
  Ø inside the claim range (3.0–12.7 mm): the 3 mm row, 2 flutes
  (`crates/rs_cam_core/data/vendor_lut/sources/amana_spektra_spiral_plunge_v24.txt`).
  Wood and plywood 72.5 in/min x 25.4 / 3.0 mm = 613.83, MDF and sheet
  goods 90 in/min x 25.4 / 3.0 mm = 762 mm/min per mm. B5 read the 1/8 in
  row (580 and 720) and missed the 3 mm row; P20a (2026-11-08) re-derived
  them. The printed figure per mm falls with the diameter (381
  Wood/Plywood and 455 MDF at 6 mm), so at 6 mm the ceiling is about 1.6x
  the printed figure.
- **Every other drill cell refuses**, in every material (ball, tapered
  ball, V-bit, bull nose; a flat end mill outside the claim; plastics and
  aluminium). The one printed bull plunge (PreciseBits fret plane) is a feed
  with no RPM for one 3-flute tool.
- **Real wood drills are out of scope.** Onsrud 72-000, Leitz and CMT print
  19 wood drill rows (0.13–0.50 mm per lip), but they need a drill
  `ToolFamily` first, and they must never serve an end mill plunge.
- `vectric_drill_default` (literature-matrix registry): Vectric publishes a
  documentation portal, not a retrievable drill-defaults table. The row is
  community-tier and represents community CAM practice, not a cited document.

### Milling plunge and entry claims (G10, rulings Q4 and Q5, 2026-09-25)

`feeds::extrapolation::PLUNGE_RULES` gives the milling plunge as a printed
fraction of the side feed (flat end mill feed / Z, ball and tapered ball
0.50, 60° V-bit 1/3). The statement ids and the source records are in
`planning/extrapolation_2026-09-24/fetch/G10/statements.json` and
`sources.json`; each stored text below is under
`planning/extrapolation_2026-09-24/fetch/G10/sources/`. Retrieved
2026-09-25.

- Sienci Labs *Feeds & Speeds chart, metric* (`FeedsSpeedsMetric.pdf`) —
  <https://raw.githubusercontent.com/Sienci-Labs/Resources/main/_downloads/FeedsSpeedsMetric.pdf>
  (`sienci_feeds_speeds_metric.txt`). Feed and plunge per tool: flat, ball,
  tapered ball and V-bit rows.
- IDC Woodcraft *CNC Router Bit Feeds & Speeds, Imperial & Metric* —
  <https://community.carbide3d.com/uploads/short-url/fwPIYiWQNjUx8eEwsA7qmYiLMxv.pdf>
  (`wood_idc_feeds_speeds.txt`). A plunge column next to the feed for
  down-cut, up-cut, ball, V-bit and tapered ball bits.
- Carbide 3D *Shapeoko 3 Feeds & Speeds chart, .25 in* (`S3_feeds_250.pdf`,
  Wayback copy) —
  <https://web.archive.org/web/20211118030340/https://docs.carbide3d.com/support/supportfiles/S3_feeds_250.pdf>
  (`carbide3d_s3_feeds_250.txt`). Feed and plunge per material.
- The Amana ball nose v7 and corner-radius charts listed under the vendor
  LUT manifest above print the rule "To find Ramp Down: Feed Rate IPM / # of
  flutes" (stored again as `wood_amana_ball_nose_v7.txt` and
  `wood_amana_corner_radius_plunge.txt`). The ball rule uses it; the bull
  nose names it as the nearest printed figure and keeps the repo rule.

The tip cap (150 mm/min per mm of tip) and the material plunge base are
named repo rules with no stored source; the card says so.

### The hobby force budget (feeds contract P13c, ruling O1, 2026-11-05)

`feeds::force_budget::HOBBY_SLOT_POINTS` reads six printed full-slot cuts
of two hobby-router charts and `hobby_budget` takes the largest peak
engaged-edge force of them (the force model `feeds::engagement`, the repo
default 30 degree helix, the Curti 2021 and Goli 2018 force lines) as the
force budget of a hobby machine. The roughing depth of the Pocket and
Profile families is the depth where the cut meets that force. The rows,
stored under `planning/extrapolation_2026-09-24/fetch/G10/sources/`:

- Sienci Labs *Feeds & Speeds chart, metric* (`sienci_feeds_speeds_metric.txt`,
  source above): 1/4" Flat End Mill UC, "Stepdown - Slotting", line 79
  (Softwood, Soft Plywood, MDF: 2740 mm/min, 5.4 mm, 12000 rpm; read on the
  softwood and on the MDF line; the MDF reading sets the budget, 35.3 N) and
  line 170 (Hardwood, Hard Plywood: 2740 mm/min, 2.5 mm, 12000 rpm). The
  chart prints no flute count; 2 flutes are assumed.
- Carbide 3D *Shapeoko 3 Feeds & Speeds chart, .25 in*
  (`carbide3d_s3_feeds_250.txt`, source above): Pine (line 63), Mahogany
  (line 64) and MDF (line 66), DOC, RPM and feed (ipm). The tool and the
  engagement ("3 flute .25\" endmill, 100% engagement") are in the
  Carbide 3D community post stored as
  `planning/extrapolation_2026-09-24/fetch/G9/sources/community_2402_post1_announcement.txt`.

The corner-coverage width bound `(1 + 1/sqrt 2) r` is derived from the
offset geometry in the code (`corner_coverage_width_factor`) and checked by
sampling in the step 0 research (`research_p13_step0/force_width.py`).

### Hobby frame stiffness reference (feeds contract, 2026-11-06)

Sienci Labs' printed deflection tests are stored as a cited reference for
hobby-frame stiffness. No code reads them yet. Each stored text below is under
`planning/feeds_contract_2026-11-03/research_sienci_stiffness/sources/`; the
rows are in `stiffness_table.csv` and the findings in `FINDINGS.md` of that
folder. Retrieved 2026-11-06.

- Sienci Labs *Stiffness and Deflection Testing on the LongMill MK2*
  (report "Stiffness Rating with Commentary", PDF) —
  <https://sienci.com/wp-content/uploads/2022/09/Stiffness-Rating-with-Commentary.pdf>
  (`sienci_stiffness_rating_with_commentary.txt`). The dial-gauge protocol
  (0.001 in indicator, 10 N on an inverted 0.25 in end mill) and the MK2
  12x30 / 30x30 / 48x30 X and Y deflection at 10 N and at a load labelled
  "25N" (Sienci corrected it to 50 N, below). An earlier draft of the same
  report is stored as `sienci_stiffness_rating_google_docs_draft.txt` —
  <https://sienci.com/wp-content/uploads/2022/09/Stiffness-Rating-deflection-testing-Google-Docs.pdf>.
- Sienci Labs blog *Stiffness and Deflection Testing on the LongMill MK2*
  (2022, edited 2026-03-18) —
  <https://sienci.com/2022/09/09/stiffness-and-deflection-testing-on-the-longmill-mk2/>
  (`sienci_blog_mk2_stiffness_2022.txt`). The same tables, with the second
  load corrected from 25 N to 50 N.
- Sienci Labs raw data *MK2-Deflection-Testing.xlsx* —
  <https://sienci.com/wp-content/uploads/2022/09/MK2-Deflection-Testing.xlsx>
  (`sienci_mk2_deflection_testing_xlsx.txt`). The per-run readings at 10 N
  and 50 N, and a load-linearity sheet to 150 N.
- Sienci Labs blog *Rigidity Testing on the LongMill MK3* (2026-03-30) —
  <https://sienci.com/2026/03/30/rigidity-testing-on-the-longmill-mk3/>
  (`sienci_blog_mk3_rigidity_2026.txt`). LongMill MK3 48x30 and AltMill 4x4
  deflection per direction at 25, 50, 75 and 100 N.
- Third party, linked from the Sienci report: Carbide 3D community forum,
  *Backlash, Deflection and Vibration* (user LiamN, Shapeoko XXL with HDZ,
  50 N) — <https://community.carbide3d.com/t/backlash-deflection-and-vibration/28669>
  (`thirdparty_carbide3d_forum_28669_backlash_deflection.txt`). Context
  only; no number from it is in the table.

### ER collet nut tightening torque (run book, 2026-11-24)

The run book prints the nut torque of each tool from the machine collet
(`crates/rs_cam_core/src/machine/collet.rs`). The trigger is the collet
slip of 2026-11-23 (`planning/research_2026-11-24/COLLET_GRIP.md`).

- **PreciseBits (Think & Tinker Ltd.), "ER Collet Torque Chart"**,
  <https://www.precisebits.com/reference/ertorque>, fetched 2026-11-24.
  The repo copy, one table row per line, is
  `crates/rs_cam_core/data/collet/precisebits_er_collet_torque_chart.txt`.
  It gives every nut torque row (Nm) for ER11 to ER32, by nut (standard,
  hex and UM in one row; mini) and shank range. Each row in
  `NUT_TORQUE_ROWS` keeps its printed line, and a test finds that line in
  the file.
- **REGO-FIX, ER Technical Information, Edition 9/2009, p. 14.03**,
  <https://www.productivity.com/wp-content/uploads/2015/05/Rego-Fix-Technical-Information-Catalog-Section.pdf>,
  fetched 2026-11-24. The repo copy is the `pdftotext -layout` text of
  pp. 14.03-14.04,
  `crates/rs_cam_core/data/collet/rego_fix_er_technical_information_2009_p14_03.txt`.
  The repo reads only the rule "The maximum torque must not be more than
  25% above the recommended tightening torque" (`MAX_OVER_RECOMMENDED`).
  It does not read the REGO-FIX torque rows: they print "ft-lbs", and a
  forum thread reports unit errors in them (COLLET_GRIP.md, source S6).
- The lever caution reads the ratio cutter diameter / shank diameter
  (math: the cut acts at the cutter radius, the grip at the shank radius).
  The threshold 2 is the lead's stated rule, not a measured limit.

### Chip bulking and groove-depth context (rubbing gate, 2026-11-24)

The rubbing gate (`crates/rs_cam_core/src/tool_load/rubbing.rs`) reports the
chip ejection rate of a groove as the solid removal rate times a chip bulking
factor `B`, and shows two printed groove-depth rules as context. The trigger
is the packed V-bit channels of 2026-11-23
(`planning/research_2026-11-24/CHIP_EVACUATION.md`, sources S1, S2, S6, S7).
Each constant is a `FormulaConstant::cited` row of `feeds::formula_constants`
with the text that the note prints; no constant gates or moves a feed.

- **Bariska, M. et al. (2016), BioResources 11(4) 9811-9822, pp. 9815,
  9819.** Free oak sawdust is about 6 x the solid volume
  (`BULKING_FREE_OAK`); at the maximal permissible gullet filling about 2 x
  (`BULKING_COMPACTED_OAK`). The gate prints the ejection rate at both.
- **Matsumura, Y. et al. (2004), "Bulking factor of sawdust in band sawing",
  Wood Industry 59(12) 591-594 (abstract).** Bulking factor 3.1 to 5.2 by
  species and conditions (`BULKING_LOOSE_LOW`, `BULKING_LOOSE_HIGH`); the row
  text names the range.
- **Amana Tool, "2 Flute Solid Carbide V-Groove Engraving 15°, 60° & 90°"
  speed chart.** Depth 1 x tool diameter with no derate; 2 x D takes -25 %
  feed, 3 x D -50 % (`AMANA_VGROOVE_DEPTH_D`). Context only.
- **Sandvik Coromant, "Groove or slot milling".** Axial depth "around 70% of
  the edge length" (`SANDVIK_SLOT_EDGE_SHARE`). Context only.
- The rubbing floor itself (`feeds::RUBBING_FLOOR_MM_TOOTH`, 0.025 mm/tooth)
  is a repo rule with no primary source; the gate says so in every row.

### Literature-matrix source registry refresh (2026-08-13)

`crates/rs_cam_core/tests/literature_matrix/sources.toml` was refreshed under
`.claude/skills/refresh-lit-matrix/SKILL.md`. All 23 distinct citation URLs
across its 32 rows were fetched individually and the *content served* was
read, not just the status code. Full record:
`planning/review_2026-08-08/LIT_MATRIX_REFRESH_S2.md`.

Newly cited primary documents, retrieved and read in full on 2026-08-13:

- **Freud**, *Router Bit Feed Rates and Speeds for CNC* (2017-08-22) —
  <https://www.freudtools.com/public/assets/freud/downloadables/freudtools-router-bit-feed-and-speed-for-cnc-20170822.pdf>.
  Already the provenance of the bundled `freud_solid_carbide.json` LUT rows;
  now also a literature-matrix source (`freud_router_cnc`). Its 1/8 in
  hardwood solid-carbide row is `.002"-.005"` = 0.0508-0.1270 mm/tooth.
- **DAPRA Corporation**, *Radial Chip Thinning — How to Max Out Your Milling
  Tool Feed Rate* — <https://www.dapra.com/articles/radial-chip-thinning>.
  The `dapra_rctf` row was named for DAPRA but cited a dead Kennametal URL;
  it now cites its own publisher. The stored closed form
  `RCTF = D / (2*sqrt(ae*(D-ae)))` is algebraically identical to DAPRA's
  published `1/sqrt(1-(1-2*ae/D)^2)` and reproduces DAPRA's printed
  multiplier chart to within 2 %.
- **Shapeoko CNC A to Z**, *Feeds & speeds* —
  <https://shapeokoenthusiasts.gitbook.io/shapeoko-cnc-a-to-z/feeds-and-speeds-basics>.
  Successor to the retired `wiki.shapeoko.com`, whose host no longer accepts
  connections; 145 matrix cells cite this row. Publishes chipload by endmill
  diameter, depth-of-cut guidance, and "30% to 40% of the feedrate for woods"
  for plunge.
- **Cutter Shop Limited (UK)**, *Chip Load Chart* —
  <https://cutter-shop.com/chip-load-chart/>. Same publisher as the previous
  `thecuttershop.com` citation, whose domain is now NXDOMAIN.

Corrections recorded rather than papered over:

- **Whiteside Machine Co. publishes no feeds/speeds, RPM, or chipload chart**
  in any of its own downloadable documents. Its 2024 Master eCatalog
  (11.4 MB), CNC brochure and Fine Woodworking reprint were downloaded and
  text-extracted: zero occurrences of "RPM" in any of the three, and the one
  "chip load" hit in the catalogue is about saw blades. The only retrievable
  Whiteside cutting guidance is a per-product-page `Recommended RPM` string.
  Both Whiteside rows were re-tiered off `gold` accordingly.
- **Kennametal's calculators publish no static tables** — the engineering-
  calculators pages are interactive only. Both Kennametal rows re-tiered off
  `gold` to `engineering`, matching the existing Sandvik precedent.
- **The Onsrud *Hard Wood* chart contains no `1.5-4.5x D` depth-of-cut rule.**
  A full-text read returns zero occurrences. What it prints is a chip-load
  reduction keyed to depth of cut ("1 x D use recommended chip load, 2 x D
  reduce by 25%, 3 x D reduce by 50%") — a rule about chip load, not about
  cut depth. The `onsrud_doc_rule` row's name is corrected; the 54 cells
  citing it are ledgered, not re-derived.
- **The USDA FPL Wood Handbook was removed from the Ipe cell's chipload
  band.** It has no machining chapter in either the 2021 (GTR-282) or 2010
  (GTR-190) edition — the same finding that removed it from every drill cell
  in the 2026-08-04 audit.

### Formula provenance

The feeds/speeds implementation in `rs_cam_core` uses:

- vendor-published chipload and RPM guidance when a LUT match exists
- an integrated fallback chipload model based on diameter and material hardness
- Sandvik and GARR references for power and chip-thinning validation

The relevant implementation and provenance entry points are:

- `crates/rs_cam_core/src/feeds/mod.rs`
- `crates/rs_cam_core/src/feeds/vendor_lut.rs`
- `crates/rs_cam_core/data/vendor_lut/source_manifest.json`

### SVG import units (operator ruling O-2, 2026-10-20)

The SVG door (`crates/rs_cam_core/src/io/svg_input.rs`) maps a file to mm
with these published rules:

- W3C, "CSS Values and Units Module Level 3", section "Absolute lengths":
  1 in = 96 px = 2.54 cm = 25.4 mm, 1 pt = 1/72 in, 1 pc = 1/6 in. So
  1 px = 25.4 / 96 mm (`svg_input::MM_PER_PX`).
- W3C, "Scalable Vector Graphics (SVG) 1.1", section 7 "Coordinate Systems,
  Transformations and Units": a length with no unit is in user units (px
  on the root); the `viewBox` and `preserveAspectRatio` attributes map
  user units onto the viewport.
- The `usvg` crate (0.47) resolves the root size and the group transforms
  (`Tree::size`, `Path::abs_transform`); the door repeats the root map in
  f64 by the same rules.

## Research and terminology sources

The repo also preserves longer-form research and terminology mapping here:

- `research/02_algorithms.md`
- `research/03_tool_geometry.md`
- `research/04_open_source_reference.md`
- `research/05_rust_ecosystem.md`
- `research/08_ux_terminology.md`
- `research/archive/raw_algorithms.md`
- `research/archive/raw_open_source.md`
- `research/archive/raw_opencamlib_math.md`
- `research/archive/raw_rust_ecosystem.md`

Autodesk Fusion documentation and terminology are used as comparative references in the research material and vendor-LUT manifest; they are not presented as original `rs_cam` documentation.

## Direct Rust dependencies

These are the direct workspace dependencies visible in the current manifests.

### Core and shared

- `nalgebra`
- `stl_io`
- `kiddo`
- `rayon`
- `thiserror`
- `tracing`
- `clap`
- `anyhow`
- `serde`
- `toml`
- `geo`
- `cavalier_contours`
- `usvg`
- `dxf`
- `criterion`

Manifest references:

- `Cargo.toml`
- `crates/rs_cam_core/Cargo.toml`
- `crates/rs_cam_cli/Cargo.toml`

### GUI and desktop runtime

- `eframe`
- `egui`
- `egui-wgpu`
- `rfd`
- `bytemuck`

Manifest reference:

- `crates/rs_cam_viz/Cargo.toml`

For the full transitive dependency graph, see `Cargo.lock`.

## Runtime assets and external services

The HTML visualization path loads `three.js` from jsDelivr:

- `crates/rs_cam_core/src/export/viz.rs`

Those viewer templates should be considered part of the third-party runtime surface when packaging or redistributing exported HTML.

### Fonts

The desktop GUI embeds five typefaces with `include_bytes!`, so they are
compiled into the `rs_cam_gui` binary and redistributed with it. All are
**SIL Open Font License 1.1**, which permits bundling and redistribution.
The licence text ships beside each family in
`crates/rs_cam_viz/assets/fonts/`.

| Family | Faces | Copyright | Licence file | Use |
|---|---|---|---|---|
| **Inter** | Regular, Medium, SemiBold | © 2016 The Inter Project Authors, https://github.com/rsms/inter | `assets/fonts/Inter-OFL.txt` | All prose, labels, headings and buttons. |
| **JetBrains Mono** | Regular, Medium | © 2020 The JetBrains Mono Project Authors, https://github.com/JetBrains/JetBrainsMono | `assets/fonts/JetBrainsMono-OFL.txt` | Every measured value, and every code and G-code string. |
| **Noto Sans Symbols** | Regular | Google, SIL OFL 1.1 | — | Fallback: geometric shapes, arrows, maths, checkmarks. |
| **Noto Sans Symbols 2** | Regular | Google, SIL OFL 1.1 | — | Fallback: braille, dingbats, extended symbols. |

Inter and JetBrains Mono arrived with the premium GUI pass (UP1,
2026-09-13); the two Noto symbol fonts predate it. `DESIGN_SPEC.md` §3.1
records why the pair was chosen. Under the OFL none of these faces may be
sold on its own, and a modified face must not use the reserved family name.

## Internal docs that should stay aligned with these credits

- `README.md`
- `FEATURE_CATALOG.md`
- `architecture/high_level_design.md`
- `crates/rs_cam_core/src/feeds/INTEGRATION.md`
- `crates/rs_cam_core/tests/literature_matrix/sources.toml` — citation registry for the feeds validation suite; freshness-reported and citation-audited

When new external datasets, formulas, or reference implementations are added, update this file and the relevant source manifests in the same change.
