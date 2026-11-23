//! The run book images: one orthographic view of a scene in the program
//! frame of a setup, rasterized on the CPU by `export::raster`.
//!
//! The text is not in the PNG. Each label is a point in the scene; the
//! camera projects it, and the page draws the text in an SVG layer over
//! the image. The 5 x 7 glyph table of the composite has no lower case and
//! no `=`, and SVG text reads better on a phone.

use crate::geo::{BoundingBox3, P3};

/// An RGB colour, each channel 0..1.
pub(crate) type Rgb = [f32; 3];

/// The colours of the scene parts. A drawing choice, not a measure.
pub(crate) mod colour {
    use super::Rgb;
    pub(crate) const BED: Rgb = [0.80, 0.80, 0.76];
    pub(crate) const BED_GRID: Rgb = [0.62, 0.62, 0.58];
    pub(crate) const STOCK: Rgb = [0.86, 0.70, 0.47];
    pub(crate) const STOCK_EDGE: Rgb = [0.45, 0.32, 0.16];
    pub(crate) const MODEL: Rgb = [0.55, 0.62, 0.70];
    pub(crate) const GHOST: Rgb = [0.18, 0.45, 0.95];
    pub(crate) const CLAMP: Rgb = [0.95, 0.52, 0.12];
    pub(crate) const PIN: Rgb = [0.20, 0.20, 0.22];
    pub(crate) const AXIS_X: Rgb = [0.86, 0.12, 0.10];
    pub(crate) const AXIS_Y: Rgb = [0.10, 0.62, 0.18];
    pub(crate) const AXIS_Z: Rgb = [0.12, 0.32, 0.90];
    pub(crate) const ZERO: Rgb = [1.0, 1.0, 1.0];
    pub(crate) const HALO: Rgb = [0.08, 0.08, 0.08];
    pub(crate) const BACKGROUND: Rgb = [0.97, 0.97, 0.96];
}

/// One mesh of a scene, in the program frame.
pub(crate) struct SceneMesh {
    pub(crate) vertices: Vec<[f64; 3]>,
    /// One colour per vertex.
    pub(crate) colors: Vec<Rgb>,
    pub(crate) tris: Vec<[u32; 3]>,
    /// 1 is opaque. Below 1 the mesh blends over the parts behind it.
    pub(crate) alpha: f64,
}

impl SceneMesh {
    pub(crate) fn new(alpha: f64) -> Self {
        Self {
            vertices: Vec::new(),
            colors: Vec::new(),
            tris: Vec::new(),
            alpha,
        }
    }

    /// Add one triangle of one colour.
    pub(crate) fn push_tri(&mut self, a: P3, b: P3, c: P3, color: Rgb) {
        let Ok(base) = u32::try_from(self.vertices.len()) else {
            return;
        };
        for p in [a, b, c] {
            self.vertices.push([p.x, p.y, p.z]);
            self.colors.push(color);
        }
        self.tris.push([base, base + 1, base + 2]);
    }

    /// Add one quad (two triangles) of one colour.
    pub(crate) fn push_quad(&mut self, a: P3, b: P3, c: P3, d: P3, color: Rgb) {
        self.push_tri(a, b, c, color);
        self.push_tri(a, c, d, color);
    }

    /// Add an axis-aligned box of one colour.
    pub(crate) fn push_box(&mut self, min: P3, max: P3, color: Rgb) {
        let c = |x: bool, y: bool, z: bool| {
            P3::new(
                if x { max.x } else { min.x },
                if y { max.y } else { min.y },
                if z { max.z } else { min.z },
            )
        };
        let (f, t) = (false, true);
        self.push_quad(c(f, f, f), c(t, f, f), c(t, t, f), c(f, t, f), color);
        self.push_quad(c(f, f, t), c(t, f, t), c(t, t, t), c(f, t, t), color);
        self.push_quad(c(f, f, f), c(t, f, f), c(t, f, t), c(f, f, t), color);
        self.push_quad(c(f, t, f), c(t, t, f), c(t, t, t), c(f, t, t), color);
        self.push_quad(c(f, f, f), c(f, t, f), c(f, t, t), c(f, f, t), color);
        self.push_quad(c(t, f, f), c(t, t, f), c(t, t, t), c(t, f, t), color);
    }

    /// The box of the vertices, or `None` for an empty mesh.
    pub(crate) fn bbox(&self) -> Option<BoundingBox3> {
        bbox_of(self.vertices.iter().map(|v| P3::new(v[0], v[1], v[2])))
    }
}

/// The box of `points`, or `None` when there is none.
pub(crate) fn bbox_of(points: impl Iterator<Item = P3>) -> Option<BoundingBox3> {
    let mut out: Option<BoundingBox3> = None;
    for p in points {
        if !(p.x.is_finite() && p.y.is_finite() && p.z.is_finite()) {
            continue;
        }
        out = Some(match out {
            None => BoundingBox3 { min: p, max: p },
            Some(b) => BoundingBox3 {
                min: P3::new(b.min.x.min(p.x), b.min.y.min(p.y), b.min.z.min(p.z)),
                max: P3::new(b.max.x.max(p.x), b.max.y.max(p.y), b.max.z.max(p.z)),
            },
        });
    }
    out
}

/// One line segment of a scene.
pub(crate) struct SceneLine {
    pub(crate) a: P3,
    pub(crate) b: P3,
    pub(crate) color: Rgb,
    /// The width in output pixels.
    pub(crate) width_px: f64,
    /// True: the line draws over everything (the zero triad). False: the
    /// nearer surfaces hide it.
    pub(crate) on_top: bool,
}

/// The kind of a label, which sets its style on the page.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LabelKind {
    AxisX,
    AxisY,
    AxisZ,
    Zero,
    Part,
    Note,
}

impl LabelKind {
    /// The CSS class of the label.
    #[must_use]
    pub fn class(self) -> &'static str {
        match self {
            Self::AxisX => "lx",
            Self::AxisY => "ly",
            Self::AxisZ => "lz",
            Self::Zero => "l0",
            Self::Part => "lp",
            Self::Note => "ln",
        }
    }
}

/// A label at a scene point.
pub(crate) struct SceneLabel {
    pub(crate) at: P3,
    pub(crate) text: String,
    pub(crate) kind: LabelKind,
}

/// A scene: meshes, lines and labels in one frame.
#[derive(Default)]
pub(crate) struct Scene {
    pub(crate) meshes: Vec<SceneMesh>,
    pub(crate) lines: Vec<SceneLine>,
    pub(crate) labels: Vec<SceneLabel>,
}

/// A label after the projection, in output pixels.
#[derive(Debug, Clone, PartialEq)]
pub struct FigureLabel {
    pub x: f64,
    pub y: f64,
    pub text: String,
    pub kind: LabelKind,
}

/// One image of the run book: the PNG and the labels over it.
#[derive(Debug, Clone)]
pub struct Figure {
    pub width: u32,
    pub height: u32,
    /// The PNG bytes.
    pub png: Vec<u8>,
    pub labels: Vec<FigureLabel>,
    /// The caption under the image.
    pub caption: String,
}

/// An orthographic camera. The eye looks along `-n`; `right` and `up` span
/// the image plane.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Camera {
    right: [f64; 3],
    up: [f64; 3],
    n: [f64; 3],
    center: [f64; 3],
    /// Output pixels per mm.
    pub(crate) scale: f64,
    pub(crate) width: u32,
    pub(crate) height: u32,
}

/// The eye azimuth (rad) of the run book view: from the front, to the left
/// of the stock, so the X0 Y0 corner (front left) is the nearest corner.
const EYE_AZIMUTH: f64 = -35.0 * std::f64::consts::PI / 180.0;
/// The eye elevation (rad) above the table plane.
const EYE_ELEVATION: f64 = 32.0 * std::f64::consts::PI / 180.0;
/// The margin (output pixels) between the scene and the image edge.
const MARGIN_PX: f64 = 24.0;

impl Camera {
    /// The run book view of `frame`, fitted to an image of `width` by
    /// `height` pixels.
    pub(crate) fn fitted(frame: &BoundingBox3, width: u32, height: u32) -> Self {
        let (sa, ca) = EYE_AZIMUTH.sin_cos();
        let (se, ce) = EYE_ELEVATION.sin_cos();
        // The eye direction: front (-Y) turned by the azimuth, raised by the
        // elevation. right = (cos a, sin a, 0); up = n x right.
        let n = [sa * ce, -ca * ce, se];
        let right = [ca, sa, 0.0];
        let up = [-se * sa, se * ca, ce];
        let mut cam = Self {
            right,
            up,
            n,
            center: [0.0; 3],
            scale: 1.0,
            width,
            height,
        };
        let corners = box_corners(frame);
        let (mut lo_r, mut hi_r, mut lo_u, mut hi_u) = (f64::MAX, f64::MIN, f64::MAX, f64::MIN);
        for c in &corners {
            let r = dot(right, *c);
            let u = dot(up, *c);
            lo_r = lo_r.min(r);
            hi_r = hi_r.max(r);
            lo_u = lo_u.min(u);
            hi_u = hi_u.max(u);
        }
        let span_r = (hi_r - lo_r).max(1e-6);
        let span_u = (hi_u - lo_u).max(1e-6);
        let avail_w = (f64::from(width) - 2.0 * MARGIN_PX).max(1.0);
        let avail_h = (f64::from(height) - 2.0 * MARGIN_PX).max(1.0);
        cam.scale = (avail_w / span_r).min(avail_h / span_u);
        let mid_r = 0.5 * (lo_r + hi_r);
        let mid_u = 0.5 * (lo_u + hi_u);
        // The centre point on the image plane (depth 0).
        cam.center = [
            mid_r * right[0] + mid_u * up[0],
            mid_r * right[1] + mid_u * up[1],
            mid_r * right[2] + mid_u * up[2],
        ];
        cam
    }

    /// The output pixel of `p` and its depth (larger is nearer).
    pub(crate) fn project(&self, p: P3) -> (f64, f64, f64) {
        let d = [
            p.x - self.center[0],
            p.y - self.center[1],
            p.z - self.center[2],
        ];
        let x = f64::from(self.width) * 0.5 + dot(self.right, d) * self.scale;
        let y = f64::from(self.height) * 0.5 - dot(self.up, d) * self.scale;
        (x, y, dot(self.n, d))
    }

    /// `p` moved `distance` (mm) toward the eye. The projection is
    /// orthographic, so the pixel of the point does not change; only its
    /// depth does.
    pub(crate) fn toward_eye(&self, p: P3, distance: f64) -> P3 {
        P3::new(
            p.x + self.n[0] * distance,
            p.y + self.n[1] * distance,
            p.z + self.n[2] * distance,
        )
    }

    /// The light direction: over the left shoulder of the viewer.
    fn light(&self) -> [f64; 3] {
        let l = [
            -0.35 * self.right[0] + 0.6 * self.up[0] + 0.7 * self.n[0],
            -0.35 * self.right[1] + 0.6 * self.up[1] + 0.7 * self.n[1],
            -0.35 * self.right[2] + 0.6 * self.up[2] + 0.7 * self.n[2],
        ];
        normalize(l)
    }
}

fn dot(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn normalize(v: [f64; 3]) -> [f64; 3] {
    let len = dot(v, v).sqrt().max(1e-12);
    [v[0] / len, v[1] / len, v[2] / len]
}

fn box_corners(b: &BoundingBox3) -> [[f64; 3]; 8] {
    let mut out = [[0.0; 3]; 8];
    for (i, slot) in out.iter_mut().enumerate() {
        *slot = [
            if i & 1 == 0 { b.min.x } else { b.max.x },
            if i & 2 == 0 { b.min.y } else { b.max.y },
            if i & 4 == 0 { b.min.z } else { b.max.z },
        ];
    }
    out
}

/// The supersample factor of a run book image.
const SUPERSAMPLE: usize = 2;

/// Render `scene` with `camera` into a figure.
pub(crate) fn render(scene: &Scene, camera: &Camera, caption: String) -> Figure {
    let w = camera.width as usize;
    let h = camera.height as usize;
    let ss = SUPERSAMPLE;
    let hw = w * ss;
    let hh = h * ss;
    let mut hi = vec![0u8; hw * hh * 4];
    let background = rgba(colour::BACKGROUND);
    for px in hi.as_chunks_mut::<4>().0 {
        *px = background;
    }
    let mut zbuf = vec![f64::MIN; hw * hh];
    let hi_cam = Camera {
        scale: camera.scale * ss as f64,
        width: camera.width * ss as u32,
        height: camera.height * ss as u32,
        ..*camera
    };
    let light = camera.light();

    // Opaque meshes first, then the transparent ones over them.
    let mut order: Vec<&SceneMesh> = scene.meshes.iter().filter(|m| m.alpha >= 1.0).collect();
    order.extend(scene.meshes.iter().filter(|m| m.alpha < 1.0));
    for mesh in order {
        draw_mesh(&mut hi, &mut zbuf, hw, hh, mesh, &hi_cam, light);
    }
    for line in scene.lines.iter().filter(|l| !l.on_top) {
        draw_line(&mut hi, &zbuf, hw, hh, line, &hi_cam, ss);
    }
    for line in scene.lines.iter().filter(|l| l.on_top) {
        draw_line(&mut hi, &zbuf, hw, hh, line, &hi_cam, ss);
    }

    let mut out = vec![0u8; w * h * 4];
    crate::export::raster::downsample_into(&hi, hw, &mut out, w, w, h, ss);
    let png = encode_png(&out, camera.width, camera.height);
    let labels = scene
        .labels
        .iter()
        .map(|l| {
            let (x, y, _) = camera.project(l.at);
            FigureLabel {
                x,
                y,
                text: l.text.clone(),
                kind: l.kind,
            }
        })
        .collect();
    Figure {
        width: camera.width,
        height: camera.height,
        png,
        labels,
        caption,
    }
}

fn rgba(c: Rgb) -> [u8; 4] {
    let ch = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
    [ch(c[0]), ch(c[1]), ch(c[2]), 255]
}

/// Encode an RGBA buffer as PNG bytes. An encode error gives no bytes.
fn encode_png(pixels: &[u8], width: u32, height: u32) -> Vec<u8> {
    let mut bytes: Vec<u8> = Vec::new();
    let Some(img) = image::RgbaImage::from_raw(width, height, pixels.to_vec()) else {
        return bytes;
    };
    if img
        .write_to(
            &mut std::io::Cursor::new(&mut bytes),
            image::ImageFormat::Png,
        )
        .is_err()
    {
        bytes.clear();
    }
    bytes
}

#[expect(
    clippy::indexing_slicing,
    reason = "vertex and colour reads use indices checked against `vertices.len()` before use"
)]
fn draw_mesh(
    pixels: &mut [u8],
    zbuf: &mut [f64],
    w: usize,
    h: usize,
    mesh: &SceneMesh,
    cam: &Camera,
    light: [f64; 3],
) {
    let n = mesh.vertices.len();
    if n == 0 || mesh.colors.len() < n {
        return;
    }
    let projected: Vec<(f64, f64, f64)> = mesh
        .vertices
        .iter()
        .map(|v| cam.project(P3::new(v[0], v[1], v[2])))
        .collect();
    let mut tris: Vec<&[u32; 3]> = mesh
        .tris
        .iter()
        .filter(|t| t.iter().all(|i| (*i as usize) < n))
        .collect();
    if mesh.alpha < 1.0 {
        // Back to front, so the blend reads in depth order.
        tris.sort_by(|a, b| {
            let da: f64 = a.iter().map(|i| projected[*i as usize].2).sum();
            let db: f64 = b.iter().map(|i| projected[*i as usize].2).sum();
            da.partial_cmp(&db).unwrap_or(std::cmp::Ordering::Equal)
        });
    }
    for t in tris {
        let [i0, i1, i2] = [t[0] as usize, t[1] as usize, t[2] as usize];
        let (v0, v1, v2) = (mesh.vertices[i0], mesh.vertices[i1], mesh.vertices[i2]);
        let a = [v1[0] - v0[0], v1[1] - v0[1], v1[2] - v0[2]];
        let b = [v2[0] - v0[0], v2[1] - v0[1], v2[2] - v0[2]];
        let normal = normalize([
            a[1] * b[2] - a[2] * b[1],
            a[2] * b[0] - a[0] * b[2],
            a[0] * b[1] - a[1] * b[0],
        ]);
        // Two-sided light: a mirrored mesh (a flipped setup) shades the
        // same way.
        let shade = 0.42 + 0.58 * dot(normal, light).abs();
        let col = |i: usize| {
            let c = mesh.colors[i];
            [f64::from(c[0]), f64::from(c[1]), f64::from(c[2])]
        };
        let (p0, p1, p2) = (projected[i0], projected[i1], projected[i2]);
        crate::export::raster::rasterize_triangle(
            pixels,
            zbuf,
            w,
            0,
            0,
            w,
            h,
            [p0.0, p0.1, p1.0, p1.1, p2.0, p2.1],
            [p0.2, p1.2, p2.2],
            shade,
            col(i0),
            col(i1),
            col(i2),
            mesh.alpha,
        );
    }
}

/// The depth bias (mm) that lets a line on a surface win the depth test
/// against that surface.
const LINE_DEPTH_BIAS_MM: f64 = 0.6;

#[expect(
    clippy::indexing_slicing,
    reason = "each write index is checked against the buffer length first"
)]
fn draw_line(
    pixels: &mut [u8],
    zbuf: &[f64],
    w: usize,
    h: usize,
    line: &SceneLine,
    cam: &Camera,
    ss: usize,
) {
    let (x0, y0, d0) = cam.project(line.a);
    let (x1, y1, d1) = cam.project(line.b);
    let len = ((x1 - x0).powi(2) + (y1 - y0).powi(2)).sqrt();
    let half = (line.width_px * ss as f64 * 0.5).max(0.5);
    let steps = (len / 0.5).ceil().max(1.0) as usize;
    let rgb = rgba(line.color);
    let reach = half.ceil() as i64;
    for s in 0..=steps {
        let t = s as f64 / steps as f64;
        let cx = x0 + (x1 - x0) * t;
        let cy = y0 + (y1 - y0) * t;
        let depth = d0 + (d1 - d0) * t;
        let (ix, iy) = (cx.floor() as i64, cy.floor() as i64);
        for dy in -reach..=reach {
            for dx in -reach..=reach {
                let px = ix + dx;
                let py = iy + dy;
                if px < 0 || py < 0 || px >= w as i64 || py >= h as i64 {
                    continue;
                }
                let fx = px as f64 + 0.5 - cx;
                let fy = py as f64 + 0.5 - cy;
                if fx * fx + fy * fy > half * half {
                    continue;
                }
                let zi = py as usize * w + px as usize;
                if zi >= zbuf.len() {
                    continue;
                }
                if !line.on_top && zbuf[zi] > depth + LINE_DEPTH_BIAS_MM {
                    continue;
                }
                let pi = zi * 4;
                if pi + 3 < pixels.len() {
                    pixels[pi..pi + 4].copy_from_slice(&rgb);
                }
            }
        }
    }
}
