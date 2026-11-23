//! The vector drawings of the run book: the tool profile to scale and the
//! top view of a setup with its dimensions to the zero. SVG keeps the text
//! sharp at any zoom on a phone.

use std::fmt::Write;

use super::scene::SetupBase;
use crate::tool::MillingCutter;

/// Escape text for an SVG or HTML text node.
pub(super) fn esc(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            _ => out.push(ch),
        }
    }
    out
}

/// The number of height samples of the cutting profile.
const PROFILE_SAMPLES: usize = 48;

/// The tool profile to scale: the cutting profile up to the flute length,
/// the shank up to the stick-out (the holder face), and the collet above.
/// `None` when the tool does not build (`build_cutter` refuses it).
pub(super) fn tool_profile(tool: &crate::compute::tool_config::ToolConfig) -> Option<String> {
    let def = crate::compute::cutter::build_cutter(tool).ok()?;
    let body = def.body();
    let flute = body.flute_length_mm();
    let stickout = body.holder_face_mm();
    let shank_r = 0.5 * body.upper_diameter_mm();
    let env_r = body.envelope_radius_mm();
    if !(flute > 0.0 && stickout > 0.0 && env_r > 0.0) {
        return None;
    }
    // The right half of the outline, tip up: (radius, height).
    let mut half: Vec<(f64, f64)> = Vec::with_capacity(PROFILE_SAMPLES + 4);
    for i in 0..=PROFILE_SAMPLES {
        let h = flute * i as f64 / PROFILE_SAMPLES as f64;
        half.push((def.width_at_height(h).min(env_r).max(0.0), h));
    }
    let top = stickout.max(flute);
    half.push((shank_r, flute));
    half.push((shank_r, top));
    // The collet: drawn as a band above the holder face. Its size is a
    // drawing choice (the head parts live in the machine profile).
    let collet_h = 0.18 * top;
    let collet_r = (shank_r * 2.2).max(env_r * 1.2);
    let width_mm = 2.0 * collet_r.max(env_r).max(shank_r);
    let height_mm = top + collet_h;

    // Fit the drawing into a fixed pixel height, with room for the labels.
    let draw_h = 300.0;
    let scale = draw_h / height_mm;
    let pad_l = 120.0;
    let pad_r = 150.0;
    let pad_t = 20.0;
    let pad_b = 40.0;
    let draw_w = width_mm * scale;
    let vw = pad_l + draw_w + pad_r;
    let vh = pad_t + draw_h + pad_b;
    let cx = pad_l + 0.5 * draw_w;
    let y0 = pad_t + draw_h; // the tip
    let px = |r: f64| cx + r * scale;
    let nx = |r: f64| cx - r * scale;
    let py = |h: f64| y0 - h * scale;

    let mut path = String::new();
    for (i, (r, h)) in half.iter().enumerate() {
        let _ = write!(
            path,
            "{}{:.2},{:.2} ",
            if i == 0 { "M" } else { "L" },
            px(*r),
            py(*h)
        );
    }
    for (r, h) in half.iter().rev() {
        let _ = write!(path, "L{:.2},{:.2} ", nx(*r), py(*h));
    }
    path.push('Z');

    let mut s = String::new();
    let _ = write!(
        s,
        r#"<svg class="tool" viewBox="0 0 {vw:.0} {vh:.0}" role="img" aria-label="Tool profile to scale">"#
    );
    // The collet band.
    let _ = write!(
        s,
        r#"<rect class="collet" x="{:.2}" y="{:.2}" width="{:.2}" height="{:.2}"/>"#,
        nx(collet_r),
        py(top + collet_h),
        2.0 * collet_r * scale,
        collet_h * scale
    );
    // The flute zone fill and the outline.
    let _ = write!(
        s,
        r#"<path class="body" d="{path}"/><line class="flutetop" x1="{:.2}" y1="{:.2}" x2="{:.2}" y2="{:.2}"/>"#,
        nx(env_r),
        py(flute),
        px(env_r),
        py(flute)
    );
    // Dimensions: flute length and stick-out at the right, diameter under
    // the tip, shank at the top.
    let rx = px(collet_r.max(env_r)) + 16.0;
    dim_v(&mut s, rx, py(0.0), py(flute), &format!("flute {flute:.1}"));
    dim_v(
        &mut s,
        rx + 62.0,
        py(0.0),
        py(stickout),
        &format!("stick-out {stickout:.1}"),
    );
    let _ = write!(
        s,
        r#"<line class="dim" x1="{:.2}" y1="{:.2}" x2="{:.2}" y2="{:.2}"/><text class="dimt" x="{cx:.2}" y="{:.2}" text-anchor="middle">Ø {:.2}</text>"#,
        nx(0.5 * tool.diameter),
        y0 + 14.0,
        px(0.5 * tool.diameter),
        y0 + 14.0,
        y0 + 32.0,
        tool.diameter
    );
    let _ = write!(
        s,
        r#"<text class="dimt" x="{:.2}" y="{:.2}" text-anchor="end">shank Ø {:.2}</text>"#,
        nx(collet_r) - 8.0,
        py(top) + 4.0,
        2.0 * shank_r
    );
    let _ = write!(
        s,
        r#"<text class="dimt" x="{:.2}" y="{:.2}" text-anchor="end">holder face</text>"#,
        nx(collet_r) - 8.0,
        py(top) + 20.0
    );
    if matches!(tool.tool_type, crate::compute::tool_config::ToolType::VBit) {
        let _ = write!(
            s,
            r#"<text class="dimt" x="{:.2}" y="{:.2}" text-anchor="end">{:.0}° V</text>"#,
            nx(env_r) - 8.0,
            py(0.5 * flute),
            tool.included_angle
        );
    }
    s.push_str("</svg>");
    Some(s)
}

/// A vertical dimension line from `y_a` to `y_b` at `x`, with its text.
fn dim_v(s: &mut String, x: f64, y_a: f64, y_b: f64, text: &str) {
    let _ = write!(
        s,
        r#"<line class="dim" x1="{x:.2}" y1="{y_a:.2}" x2="{x:.2}" y2="{y_b:.2}"/><line class="dim" x1="{:.2}" y1="{y_a:.2}" x2="{:.2}" y2="{y_a:.2}"/><line class="dim" x1="{:.2}" y1="{y_b:.2}" x2="{:.2}" y2="{y_b:.2}"/><text class="dimt" x="{:.2}" y="{:.2}" transform="rotate(-90 {:.2} {:.2})" text-anchor="middle">{}</text>"#,
        x - 5.0,
        x + 5.0,
        x - 5.0,
        x + 5.0,
        x + 14.0,
        0.5 * (y_a + y_b),
        x + 14.0,
        0.5 * (y_a + y_b),
        esc(text)
    );
}

/// The top view of a setup: the stock, the clamps, the pins with their
/// coordinates, and the dimensions from the zero. Program frame; +X right,
/// +Y up.
pub(super) fn top_view(base: &SetupBase) -> String {
    let st = base.stock;
    let side = (st.max.x - st.min.x).max(st.max.y - st.min.y).max(1.0);
    // The view box in mm, with a margin for the dimensions and the triad.
    let m = 0.16 * side;
    let mut lo_x = st.min.x.min(0.0);
    let mut lo_y = st.min.y.min(0.0);
    let mut hi_x = st.max.x.max(0.0);
    let mut hi_y = st.max.y.max(0.0);
    for (_, rings, _) in &base.clamp_outlines {
        for p in rings.iter().flatten() {
            lo_x = lo_x.min(p[0]);
            lo_y = lo_y.min(p[1]);
            hi_x = hi_x.max(p[0]);
            hi_y = hi_y.max(p[1]);
        }
    }
    let (vx, vy) = (lo_x - m, lo_y - m);
    let (vw, vh) = (hi_x - lo_x + 2.0 * m, hi_y - lo_y + 2.0 * m);
    // SVG y runs down: draw at y' = -y.
    let f = side / 26.0; // the text size and the stroke scale
    let mut s = String::new();
    let _ = write!(
        s,
        r#"<svg class="topview" viewBox="{:.2} {:.2} {:.2} {:.2}" role="img" aria-label="Top view with dimensions to the zero" style="--f:{f:.3}">"#,
        vx,
        -(vy + vh),
        vw,
        vh
    );
    let _ = write!(
        s,
        r#"<rect class="stock" x="{:.2}" y="{:.2}" width="{:.2}" height="{:.2}" stroke-width="{:.3}"/>"#,
        st.min.x,
        -st.max.y,
        st.max.x - st.min.x,
        st.max.y - st.min.y,
        0.12 * f
    );
    for (name, rings, top) in &base.clamp_outlines {
        for ring in rings {
            let pts: Vec<String> = ring
                .iter()
                .map(|p| format!("{:.2},{:.2}", p[0], -p[1]))
                .collect();
            let _ = write!(
                s,
                r#"<polygon class="clamp" points="{}" stroke-width="{:.3}"/>"#,
                pts.join(" "),
                0.08 * f
            );
        }
        if let Some(p) = rings.iter().flatten().next() {
            let _ = write!(
                s,
                r#"<text class="tl" x="{:.2}" y="{:.2}" font-size="{:.2}">{} (top Z {:.1})</text>"#,
                p[0],
                -p[1] - 0.4 * f,
                0.75 * f,
                esc(name),
                top
            );
        }
    }
    for (label, x, y, d) in &base.pins {
        let _ = write!(
            s,
            r#"<circle class="pin" cx="{x:.2}" cy="{:.2}" r="{:.2}" stroke-width="{:.3}"/><text class="tl" x="{:.2}" y="{:.2}" font-size="{:.2}">{} X {x:.2} Y {y:.2}</text>"#,
            -y,
            0.5 * d,
            0.08 * f,
            x + 0.5 * d + 0.3 * f,
            -y + 0.3 * f,
            0.75 * f,
            esc(label)
        );
    }
    // Dimensions: the stock width under the stock, the depth at its left,
    // each from the zero.
    let dy = st.min.y - 0.55 * m;
    let dx = st.min.x - 0.55 * m;
    let sw = 0.08 * f;
    let _ = write!(
        s,
        r#"<g class="dims" stroke-width="{sw:.3}"><line x1="{:.2}" y1="{:.2}" x2="{:.2}" y2="{:.2}"/><line x1="{:.2}" y1="{:.2}" x2="{:.2}" y2="{:.2}"/></g>"#,
        st.min.x, -dy, st.max.x, -dy, dx, -st.min.y, dx, -st.max.y
    );
    let _ = write!(
        s,
        r#"<text class="dimt" x="{:.2}" y="{:.2}" font-size="{:.2}" text-anchor="middle">X {:.1} to {:.1} ({:.1} mm)</text>"#,
        0.5 * (st.min.x + st.max.x),
        -dy + 1.1 * f,
        0.85 * f,
        st.min.x,
        st.max.x,
        st.max.x - st.min.x
    );
    let tx = dx - 0.5 * f;
    let ty = -0.5 * (st.min.y + st.max.y);
    let _ = write!(
        s,
        r#"<text class="dimt" x="{tx:.2}" y="{ty:.2}" font-size="{:.2}" text-anchor="middle" transform="rotate(-90 {tx:.2} {ty:.2})">Y {:.1} to {:.1} ({:.1} mm)</text>"#,
        0.85 * f,
        st.min.y,
        st.max.y,
        st.max.y - st.min.y
    );
    // The zero triad.
    let len = base.triad_len;
    let _ = write!(
        s,
        r#"<g class="triad" stroke-width="{:.3}"><line class="ax" x1="0" y1="0" x2="{len:.2}" y2="0"/><line class="ay" x1="0" y1="0" x2="0" y2="{:.2}"/></g><circle class="zero" cx="0" cy="0" r="{:.2}" stroke-width="{:.3}"/><text class="tx" x="{:.2}" y="{:.2}" font-size="{:.2}">X+</text><text class="ty" x="{:.2}" y="{:.2}" font-size="{:.2}">Y+</text><text class="t0" x="{:.2}" y="{:.2}" font-size="{:.2}">X0 Y0</text>"#,
        0.3 * f,
        -len,
        0.45 * f,
        0.15 * f,
        len + 0.3 * f,
        0.35 * f,
        f,
        0.3 * f,
        -len - 0.3 * f,
        f,
        0.6 * f,
        1.4 * f,
        f
    );
    s.push_str("</svg>");
    s
}
