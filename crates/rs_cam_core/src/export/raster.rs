//! The CPU triangle rasterizer that the 6-view composite
//! (`fingerprint.rs`) and the run book images (`runbook/`) share: a
//! per-pixel z-test with barycentric depth and colour, and the box filter
//! that takes a supersampled buffer down to the output size.

/// Box-filter the supersampled buffer down into the output buffer.
#[expect(
    clippy::indexing_slicing,
    reason = "`src` is `src_w * region_h * ss` rows of `src_w` RGBA pixels and `dst` is at least `dst_w * region_h` RGBA pixels; every index below is `(row_in_range * width + col_in_range) * 4 + {0..3}`, bounded by the loop ranges that were used to size both buffers."
)]
pub(crate) fn downsample_into(
    src: &[u8],
    src_w: usize,
    dst: &mut [u8],
    dst_w: usize,
    region_w: usize,
    region_h: usize,
    ss: usize,
) {
    if ss == 0 {
        return;
    }
    let inv = 1.0f32 / (ss * ss) as f32;
    for oy in 0..region_h {
        for ox in 0..region_w {
            let mut r = 0.0f32;
            let mut g = 0.0f32;
            let mut b = 0.0f32;
            for sy in 0..ss {
                let row = (oy * ss + sy) * src_w;
                for sx in 0..ss {
                    let si = (row + ox * ss + sx) * 4;
                    if si + 2 >= src.len() {
                        continue;
                    }
                    r += f32::from(src[si]);
                    g += f32::from(src[si + 1]);
                    b += f32::from(src[si + 2]);
                }
            }
            let di = (oy * dst_w + ox) * 4;
            if di + 3 >= dst.len() {
                continue;
            }
            dst[di] = (r * inv) as u8;
            dst[di + 1] = (g * inv) as u8;
            dst[di + 2] = (b * inv) as u8;
            dst[di + 3] = 255;
        }
    }
}

/// Scanline rasterize a triangle with per-pixel color interpolation and a
/// per-pixel z-test.
///
/// `xy` holds the screen positions `[x0, y0, x1, y1, x2, y2]`. `depth` holds
/// the depth of each vertex (larger is nearer). The z-test interpolates the
/// depth at each pixel with the barycentric weights. Render review
/// 2026-10-09, F11: one depth per triangle (the centroid) let a tall wall or
/// skirt triangle paint over a nearer floor.
///
/// `alpha` below 1 blends the triangle over the pixel and does not write
/// the depth (the run book draws the stock half transparent).
#[expect(
    clippy::too_many_arguments,
    reason = "the arguments are the target buffer, its viewport and the triangle; a struct for them would only rename the same values."
)]
pub(crate) fn rasterize_triangle(
    pixels: &mut [u8],
    zbuf: &mut [f64],
    buf_w: usize,
    vx: usize,
    vy: usize,
    vw: usize,
    vh: usize,
    xy: [f64; 6],
    depth: [f64; 3],
    shade: f64,
    c0: [f64; 3],
    c1: [f64; 3],
    c2: [f64; 3],
    alpha: f64,
) {
    let [x0, y0, x1, y1, x2, y2] = xy;
    let [d0, d1, d2] = depth;
    if vw == 0 || vh == 0 {
        return;
    }
    let fmin_x = x0.min(x1).min(x2);
    let fmax_x = x0.max(x1).max(x2);
    let fmin_y = y0.min(y1).min(y2);
    let fmax_y = y0.max(y1).max(y2);
    if !(fmin_x.is_finite() && fmax_x.is_finite() && fmin_y.is_finite() && fmax_y.is_finite()) {
        return;
    }
    // With a fixed camera, geometry outside the frame is genuinely off-panel;
    // reject it up front rather than letting a saturating cast fold it onto
    // pixel 0, which would smear off-screen triangles along the panel edge.
    let last_x = vw.saturating_sub(1) as f64;
    let last_y = vh.saturating_sub(1) as f64;
    if fmax_x < 0.0 || fmax_y < 0.0 || fmin_x > last_x || fmin_y > last_y {
        return;
    }

    // Bounding box clipped to viewport
    let min_x = fmin_x.max(0.0) as usize;
    let max_x = (fmax_x.max(0.0) as usize).min(vw.saturating_sub(1));
    let min_y = fmin_y.max(0.0) as usize;
    let max_y = (fmax_y.max(0.0) as usize).min(vh.saturating_sub(1));

    // Edge function constants
    let dx01 = x1 - x0;
    let dy01 = y1 - y0;
    let dx12 = x2 - x1;
    let dy12 = y2 - y1;
    let dx20 = x0 - x2;
    let dy20 = y0 - y2;

    // Total area (2x) for barycentric normalization
    let area = (x1 - x0) * (y2 - y0) - (x2 - x0) * (y1 - y0);
    if area.abs() < 1e-10 {
        // A triangle seen edge-on covers no pixel area.
        return;
    }
    let inv_area = 1.0 / area;

    for py in min_y..=max_y {
        for px in min_x..=max_x {
            let fx = px as f64 + 0.5;
            let fy = py as f64 + 0.5;

            // Barycentric edge test
            let e0 = (fx - x0) * dy01 - (fy - y0) * dx01;
            let e1 = (fx - x1) * dy12 - (fy - y1) * dx12;
            let e2 = (fx - x2) * dy20 - (fy - y2) * dx20;

            if (e0 >= 0.0 && e1 >= 0.0 && e2 >= 0.0) || (e0 <= 0.0 && e1 <= 0.0 && e2 <= 0.0) {
                #[expect(
                    clippy::indexing_slicing,
                    reason = "zi is bounded by min_y..=max_y × vw + min_x..=max_x, which are clamped to the viewport dimensions that size zbuf. pi is bounds-checked explicitly before writing."
                )]
                {
                    let zi = py * vw + px;
                    if zi >= zbuf.len() {
                        continue;
                    }
                    // Barycentric weights for the per-pixel depth and colour.
                    let w0 = ((x1 - fx) * (y2 - fy) - (x2 - fx) * (y1 - fy)) * inv_area;
                    let w1 = ((x2 - fx) * (y0 - fy) - (x0 - fx) * (y2 - fy)) * inv_area;
                    let w2 = 1.0 - w0 - w1;
                    // The projection is orthographic, so the depth is linear
                    // in screen space.
                    let pixel_depth = d0 * w0 + d1 * w1 + d2 * w2;
                    if pixel_depth > zbuf[zi] {
                        // An opaque triangle writes the depth. A
                        // transparent one blends over what is behind it
                        // and keeps the depth, so the nearer opaque parts
                        // still hide it.
                        let opaque = alpha >= 1.0;
                        if opaque {
                            zbuf[zi] = pixel_depth;
                        }

                        let r = ((c0[0] * w0 + c1[0] * w1 + c2[0] * w2) * shade * 255.0)
                            .clamp(0.0, 255.0) as u8;
                        let g = ((c0[1] * w0 + c1[1] * w1 + c2[1] * w2) * shade * 255.0)
                            .clamp(0.0, 255.0) as u8;
                        let b = ((c0[2] * w0 + c1[2] * w1 + c2[2] * w2) * shade * 255.0)
                            .clamp(0.0, 255.0) as u8;

                        let pi = ((vy + py) * buf_w + (vx + px)) * 4;
                        if pi + 3 < pixels.len() {
                            if opaque {
                                pixels[pi] = r;
                                pixels[pi + 1] = g;
                                pixels[pi + 2] = b;
                            } else {
                                let a = alpha.clamp(0.0, 1.0);
                                let mix = |under: u8, over: u8| {
                                    (f64::from(under) * (1.0 - a) + f64::from(over) * a)
                                        .clamp(0.0, 255.0) as u8
                                };
                                pixels[pi] = mix(pixels[pi], r);
                                pixels[pi + 1] = mix(pixels[pi + 1], g);
                                pixels[pi + 2] = mix(pixels[pi + 2], b);
                            }
                            pixels[pi + 3] = 255;
                        }
                    }
                }
            }
        }
    }
}
