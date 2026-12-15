# Stage 6 P1 report: the eye component and the wider glyph scan

Date: 2026-12-15. Design: `STAGE6_DESIGN.md` §2.2 (first bullet), §3 step 1. No commit.

## What I built

- `src/ui/components/eye.rs` (new). The API:
  - `pub fn eye(ui: &mut egui::Ui, id: &str, shown: bool, hover: &str) -> egui::Response`
  - `pub fn eye_dim(ui: &mut egui::Ui, id: &str, hover: &str) -> egui::Response` ("may draw, does not draw now")
  - The faces: shown = `tokens::EYE_SHOWN` in `TEXT_BODY`; dim = `EYE_SHOWN` in `TEXT_FAINT`; hidden = `tokens::EYE_HIDDEN` in `TEXT_FAINT`.
  - The button is frameless, `ROW_DENSE` square (the shape of `toolpath_panel.rs` `draw_eye` today).
  - The eye records `WidgetKind::Button` through `automation::record` under the WHOLE id that the caller gives (for example `rail.setup.models.eye`). The labels: "Shown", "Hidden", "Shown, not drawn now".
  - The eye sends no event. The caller acts on `clicked()`.
- `components/mod.rs`: `pub mod eye;` and `pub use eye::{eye, eye_dim};`.
- `tokens.rs`: `EYE_SHOWN = "\u{1F441}"`, `EYE_HIDDEN = "\u{2298}"`. I copied the values from `setup_panel.rs:194/196`. The old constants stay for P2.
- `glyph_tests.rs`: `sources()` walks all of `src/ui/`. The test asserts that the scan reads `tokens.rs`, `registry.rs`, `viewport_overlay.rs` and `setup_panel.rs` (non-vacuity anchor).
- `components/CLAUDE.md`: the line for `eye.rs`; the `glyph_tests.rs` line says "under `ui/`". I shortened three phrases to stay in the limit: 3,992 characters.

## Where the code differs from the design

- The design gives the harness test a place "in the component's own tests". It is `eye::tests::the_eye_paints_three_faces_and_records_its_id_e6` (in `--lib`). No extra file.

## Glyph scan hits

None. The wider scan is green: each non-ASCII character in a string literal under `src/ui/` paints in the Proportional, `inter_medium` and `inter_semibold` families. `U+1F441` and `U+2298` paint too.

The "Toolpath * Plan multi-tool finishing" text: the source holds `\u{25B8}` (registry.rs:1386). The scan finds that U+25B8 paints in each of the three families. Each family (also Monospace) has `noto_symbols` and `noto_symbols2` at its tail (tokens.rs `apply_fonts`). So the `*` is not a missing glyph in the loaded fonts. I did not find the capture that shows the `*`. I changed no literal. The allow-list of the test is unchanged (it has none).

## Injections

1. Dim face in `TEXT_BODY` -> red: "the dim eye paints as the shown eye".
2. Hidden face with `EYE_SHOWN` -> red: `assert_eq!(hidden.0, EYE_HIDDEN)`.
3. No `automation::record` call -> red: "t.shown is not recorded".
4. Design §4 injection 6 (`"\u{22EF}"` in `ui/overlays/`): I put the literal in a temporary file `src/ui/overlays/zz_glyph_injection.rs` (not in the module tree; the scan reads files by directory). Red: `U+22EF '⋯' (Proportional) in .../overlays/zz_glyph_injection.rs` (also the two named families). I deleted the file. I did not edit `viewport_overlay.rs` (not my file).

Each injected file was restored with `command cp -f` from a copy outside the repository; `cmp` confirmed it.

## Gates

- `test -p rs_cam_viz -q --lib` (timeout 300, one run, no hang): `test result: ok. 746 passed; 0 failed; 2 ignored`. This run was before a test-only lint edit in `eye.rs`. After that edit: `-- eye::tests glyph_tests`: `test result: ok. 3 passed; 0 failed`.
- `--test panels_read_the_token_module_up1`: `test result: ok. 10 passed; 0 failed`.
- `--test ui_string_hygiene`: `test result: ok. 2 passed; 0 failed`.
- `--test component_contracts_up2`: `test result: FAILED. 26 passed; 1 failed`. The failure: `the_raw_drag_value_allowance_is_not_vacuous_ui10`: "ui/properties/model_sim_panels.rs is allowed 1 raw DragValue sites and holds 0". That file is clean in the tree (last commit `d1ad8962a`); my change does not touch it or the test. I think HEAD has this red. The lead must confirm on the baseline.
- `clippy -p rs_cam_viz --all-targets -- -D warnings`: clean.
- `rustfmt --edition 2024 --check` on `eye.rs`, `mod.rs`, `glyph_tests.rs`, `tokens.rs`: clean.

## Breaks

None. No caller changes; `MODEL_EYE_SHOWN` / `MODEL_EYE_HIDDEN` stay until P2.

## Open points

- `component_contracts_up2` red at `the_raw_drag_value_allowance_is_not_vacuous_ui10` (see Gates). Not in P1 scope.
- The source of the `*` in "Toolpath * Plan…" is not found. P7 rewords the text anyway.
- P2: the source scan of `every_object_has_one_eye_e6` expects `\u{1F441}` only in `tokens.rs`. Today `setup_panel.rs`, `toolpath_panel.rs` and `toolpath_row_controls.rs` also hold it; P2 deletes them.
