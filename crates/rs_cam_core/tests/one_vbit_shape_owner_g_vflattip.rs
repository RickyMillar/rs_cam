//! G-VFLATTIP scan (VBIT_FLAT_TIP, operator ruling 2026-12-11): one owner
//! of the V-bit shape.
//!
//! The three functions of `tool/vbit.rs` are the only formulas of the
//! V-bit shape: `vbit_cone_radius_at_height` (the width at a height),
//! `vbit_height_at_cone_radius` (the height at a radius) and
//! `vbit_flank_height`. Every reader reads through them. A copy of
//! `h * t` or `r / t` drops the flat tip face and cuts a different tool.
//!
//! The scan reads every product source of core (`src/`, comments removed,
//! the `#[cfg(test)]` modules and the `tests.rs` / `*_tests.rs` files
//! out). It finds each line where a tangent of a half angle is an operand
//! of a binary `*` or `/`. A tangent is:
//!
//! - an identifier `tan_half*`, `tan_a` or `tan_alpha`;
//! - a local that a `let` binds to a `.tan()` of a half angle or an
//!   included angle (`let t = half.tan();`);
//! - a `<half angle>.tan()` call.
//!
//! Each file outside `tool/vbit.rs` with such a line is a named door in
//! [`ALLOWED`], with its count and the reason it is not a V-bit width or
//! depth. A new line makes the test red.
//!
//! Limits of the scan (the owner functions stay the rule):
//!
//! 1. A formula split over two lines (`let w = h\n * tan_half;`) is not
//!    seen: the scan reads one line at a time.
//! 2. The scan reads core only. The viz crate holds one V-bit formula, the
//!    tool ghost `rs_cam_viz/src/render/sim_render.rs::draw_vbit`; it reads
//!    the door `vbit_flank_height`. The `alpha.tan()` in the same file
//!    (`draw_tapered_ball_nose`) is the tapered ball, not a V-bit. A viz scan
//!    belongs in `rs_cam_viz/tests` (open point of the report).
//! 3. A tangent local bound from an expression that names no half angle or
//!    included angle is not a tangent to the scan.
//!
//! Injection: a copy of `dist / tan_half` in `ops/vcarve.rs::depth_at`
//! makes the test red (`VBIT_FLAT_TIP_REPORT.md`).
//!
//! Run: `cargo test -p rs_cam_core -q --test one_vbit_shape_owner_g_vflattip`

#![expect(
    clippy::expect_used,
    clippy::indexing_slicing,
    reason = "test code: a panic is how a test reports a failure; the shared source scan indexes its own char buffer"
)]

#[path = "common/source_scan.rs"]
mod source_scan;

use std::collections::BTreeMap;
use std::path::Path;

/// The owner: every line of this file is allowed.
const OWNER: &str = "tool/vbit.rs";

/// The doors outside the owner, with the count of lines and the reason.
const ALLOWED: &[(&str, usize, &str)] = &[
    (
        "dexel_stock/mod.rs",
        1,
        "a drill point: the slope `1 / tan` of the drill tip cone, not a V-bit",
    ),
    (
        "feeds/section.rs",
        1,
        "an area integral of the cone section (`/ tan_a` of an integral), not a width or a depth",
    ),
    (
        "finish/conformal_spiral.rs",
        2,
        "a cotangent weight of a mesh angle (`half` is a local name), not a tool",
    ),
    (
        "ops/adaptive_shared.rs",
        3,
        "the setback of a corner blend from the half angle of the corner, not a tool",
    ),
    (
        "ops/drill_op.rs",
        1,
        "a drill point: the depth of the drill tip cone, not a V-bit",
    ),
    (
        "ops/inlay.rs",
        2,
        "the signed plug surface: the plateau inset and `start + x / t` with \
         `x = e - r_tip` (the owner clamps at the tip face; the plug needs the sign)",
    ),
    (
        "stock/radial_profile.rs",
        1,
        "the drop bound coefficient `c = 1 / t` of `DropModel::Sqrt`, not a width or a depth",
    ),
    (
        "tool/tapered_ball.rs",
        3,
        "the tapered ball cone, not a V-bit",
    ),
];

/// The identifiers that name a tangent in every file.
const TAN_NAMES: &[&str] = &["tan_a", "tan_alpha"];

fn is_ident(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_'
}

/// The text without the `#[cfg(test)]` top-level items: a module block
/// to its closing `}` at column 0, or one declaration line.
fn product_text(stripped: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut pending_test = false;
    let mut in_test_block = false;
    for line in stripped.lines() {
        if in_test_block {
            if line.starts_with('}') {
                in_test_block = false;
            }
            continue;
        }
        if line.starts_with("#[cfg(test)]") {
            pending_test = true;
            continue;
        }
        if pending_test {
            // Attributes and their continuation lines stay with the item.
            let item = line.starts_with("mod ")
                || line.starts_with("pub mod ")
                || line.starts_with("pub(crate) mod ")
                || line.starts_with("fn ")
                || line.starts_with("use ")
                || line.starts_with("impl ")
                || line.starts_with("struct ")
                || line.starts_with("const ")
                || line.starts_with("static ");
            if !item {
                continue;
            }
            pending_test = false;
            if !line.trim_end().ends_with(';') {
                in_test_block = !line.trim_end().ends_with('}');
            }
            continue;
        }
        out.push(line.to_owned());
    }
    out
}

/// Whether `name` occurs in `line` at `at` as a whole identifier.
fn whole_ident_at(line: &str, at: usize, name: &str) -> bool {
    let b = line.as_bytes();
    let end = at + name.len();
    (at == 0 || !is_ident(b[at - 1])) && (end >= b.len() || !is_ident(b[end]))
}

/// Whether the text before `at` ends with a binary `*` or `/` (an operand
/// ends in an identifier, a literal, `)` or `]` before the operator).
fn binary_op_before(line: &str, at: usize) -> bool {
    let before = line[..at].trim_end();
    let before = before.strip_suffix('(').map_or(before, str::trim_end);
    let Some(rest) = before
        .strip_suffix('*')
        .or_else(|| before.strip_suffix('/'))
    else {
        return false;
    };
    rest.trim_end()
        .bytes()
        .last()
        .is_some_and(|c| is_ident(c) || c == b')' || c == b']' || c == b'.')
}

/// Whether the text after `end` starts with a binary `*` or `/` (not `*=`,
/// `/=`), past one `)`.
fn binary_op_after(line: &str, end: usize) -> bool {
    let after = line[end..].trim_start();
    let after = after.strip_prefix(')').map_or(after, str::trim_start);
    (after.starts_with('*') || after.starts_with('/'))
        && !after.starts_with("*=")
        && !after.starts_with("/=")
}

/// Whether the line names a half angle (or an included angle).
fn names_a_half_angle(line: &str) -> bool {
    line.contains("half") || line.contains("included_angle")
}

/// The local bound by `let NAME = <..>.tan();` on a line that names a half
/// angle.
fn tangent_local(line: &str) -> Option<String> {
    let rest = line.trim_start().strip_prefix("let ")?;
    let rest = rest.strip_prefix("mut ").unwrap_or(rest);
    let name: String = rest
        .bytes()
        .take_while(|b| is_ident(*b))
        .map(char::from)
        .collect();
    let value = line.split_once('=')?.1.trim_end();
    let value = value.strip_suffix(';').unwrap_or(value).trim_end();
    (!name.is_empty() && value.ends_with(".tan()") && names_a_half_angle(line)).then_some(name)
}

/// Whether the line computes with a tangent of a half angle.
fn computes_with_a_tangent(line: &str, locals: &[String]) -> bool {
    // A `.tan()` call of a half angle as an operand.
    if names_a_half_angle(line) {
        for (at, _) in line.match_indices(".tan()") {
            let end = at + ".tan()".len();
            let recv_start = line[..at]
                .rfind(|c: char| !(c.is_alphanumeric() || c == '_' || c == '.'))
                .map_or(0, |i| i + 1);
            let recv = &line[recv_start..at];
            if binary_op_after(line, end)
                || (recv.contains("half") && binary_op_before(line, recv_start))
            {
                return true;
            }
        }
    }
    // A tangent identifier as an operand.
    let mut names: Vec<&str> = TAN_NAMES.to_vec();
    names.extend(locals.iter().map(String::as_str));
    for (at, _) in line.match_indices("tan_half") {
        let len = line[at..].bytes().take_while(|b| is_ident(*b)).count();
        if (at == 0 || !is_ident(line.as_bytes()[at - 1]))
            && (binary_op_before(line, at) || binary_op_after(line, at + len))
        {
            return true;
        }
    }
    for name in names {
        for (at, _) in line.match_indices(name) {
            if whole_ident_at(line, at, name)
                && (binary_op_before(line, at) || binary_op_after(line, at + name.len()))
            {
                return true;
            }
        }
    }
    false
}

/// The count of computing lines per file, keyed by the path under `src/`.
fn scan(src: &Path) -> BTreeMap<String, Vec<String>> {
    let mut hits: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for path in source_scan::rust_files(src) {
        let file = path.file_name().and_then(|f| f.to_str()).unwrap_or("");
        if file == "tests.rs" || file.ends_with("_tests.rs") {
            continue;
        }
        let rel = path
            .strip_prefix(src)
            .expect("under src")
            .to_string_lossy()
            .replace('\\', "/");
        let text = std::fs::read_to_string(&path).expect("a readable source");
        let lines = product_text(&source_scan::strip_comments(&text));
        let locals: Vec<String> = lines.iter().filter_map(|l| tangent_local(l)).collect();
        for line in &lines {
            if computes_with_a_tangent(line, &locals) {
                hits.entry(rel.clone())
                    .or_default()
                    .push(line.trim().to_owned());
            }
        }
    }
    hits
}

#[test]
fn no_file_computes_the_vbit_shape_outside_its_owner() {
    let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let hits = scan(&src);

    // Non-vacuity: the owner holds the width `h * t + r_tip` and the height
    // `excess / t`, and the scan sees both.
    let owner = hits.get(OWNER).map_or(&[][..], Vec::as_slice);
    assert!(
        owner
            .iter()
            .any(|l| l.contains("h * tan_half_angle + tip_radius"))
            && owner.iter().any(|l| l.contains("excess / tan_half_angle")),
        "the scan does not see the owner formulas in {OWNER}: {owner:?}"
    );

    let mut failures = Vec::new();
    for (path, lines) in &hits {
        if path == OWNER {
            continue;
        }
        let allowed = ALLOWED
            .iter()
            .find(|(p, _, _)| p == path)
            .map_or(0, |(_, n, _)| *n);
        if lines.len() != allowed {
            failures.push(format!(
                "{path}: {} line(s), {allowed} allowed:\n    {}",
                lines.len(),
                lines.join("\n    ")
            ));
        }
    }
    for (path, n, _) in ALLOWED {
        if !hits.contains_key(*path) {
            failures.push(format!("{path}: 0 line(s), {n} allowed (remove the door)"));
        }
    }
    assert!(
        failures.is_empty(),
        "a V-bit width or depth is computed from `tan` outside `tool/vbit.rs`. Read \
         `vbit_cone_radius_at_height`, `vbit_height_at_cone_radius` or \
         `vbit_flank_height`, or name the door in ALLOWED with its reason:\n{}",
        failures.join("\n")
    );
}

#[test]
fn the_scan_sees_a_copied_formula() {
    let locals = vec!["t".to_owned()];
    for line in [
        "let w = h * tan_half_angle;",
        "let d = r / tan_half;",
        "let d = r / half_angle.tan();",
        "let w = (h * params.half_angle.tan()).min(r);",
        "let d = dist / t;",
        "let d = (a - b) / tan_a;",
    ] {
        assert!(computes_with_a_tangent(line, &locals), "missed: {line}");
    }
    for line in [
        "vbit_height_at_cone_radius(*tan_half_angle, tip, r)",
        "let t = *tan_half_angle;",
        "let tan_half = params.half_angle.tan();",
        "f(half_angle.tan(), tip / 2.0, depth)",
        "let x = a * b;",
    ] {
        assert!(!computes_with_a_tangent(line, &locals), "false hit: {line}");
    }
    assert_eq!(
        tangent_local("    let t = (included_angle * 0.5).to_radians().tan();").as_deref(),
        Some("t")
    );
}
