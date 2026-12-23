//! G-SVGYUP — an SVG import shows the drawing as a browser shows it: +Y up,
//! not mirrored (operator ruling, 2026-12-23).
//!
//! An SVG file measures Y down from the top of the page. The model frame has
//! +Y up. The door turns the page: `y' = H - y`, with `H` the page height in
//! mm, so the bottom of the page is y = 0. Before this rule the door kept
//! the Y-down values, and each import was a mirror image.
//!
//! The picture has three marks on a page of 100 x 80 mm: an L (left and
//! low), a circle to the right of it, and an open path above it. The test
//! gives the same picture to the SVG door and to the DXF door (a DXF has
//! +Y up). The claims, for each way a file can state its page:
//!
//! 1. The turn from the L to the circle and to the open path has the same
//!    sign in the two imports (the cross product of the mark centres).
//! 2. The positions agree in mm.
//! 3. The open path keeps its order of points.
//!
//! Each `Page` gives its map from the picture to the file. The map comes
//! from the SVG rules, not from the code of the door.

#![expect(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "test code: a panic is how a test reports a failure"
)]

use std::fmt::Write as _;
use std::path::PathBuf;

use rs_cam_core::compute::stock_config::{ModelKind, ModelUnits};
use rs_cam_core::geo::P2;
use rs_cam_core::io::svg_input::MM_PER_PX;
use rs_cam_core::io::{ImportOptions, load_model_file};
use rs_cam_core::selection::Shape;
use rs_cam_core::session::LoadedModel;

/// The height of the picture page, mm.
const PAGE_H: f64 = 80.0;

/// The L, closed. Its box is 10 x 10 about (20, 20). It has no symmetry
/// axis along X or Y.
const L_MARK: [(f64, f64); 6] = [
    (15.0, 15.0),
    (25.0, 15.0),
    (25.0, 18.0),
    (18.0, 18.0),
    (18.0, 25.0),
    (15.0, 25.0),
];
/// The circle: centre and radius.
const CIRCLE: (f64, f64, f64) = (80.0, 20.0, 4.0);
/// The open path, in its drawn order. Its box is 6 x 10 about (20, 65).
const OPEN: [(f64, f64); 3] = [(17.0, 60.0), (23.0, 62.0), (19.0, 70.0)];

/// The usvg geometry is f32. A coordinate of the px pages is below 1100 px,
/// so one f32 step there is 2^-13 px. The bound holds many steps.
const POSITION_TOL_MM: f64 = 1e-3;

/// One way a file states its page.
struct Page {
    name: &'static str,
    /// The attributes of the root element.
    root: String,
    /// The transform of the group that holds the marks.
    group: Option<&'static str>,
    /// Picture mm (+Y up, from the bottom of the page) to file units.
    to_file: Box<dyn Fn(f64, f64) -> (f64, f64)>,
    /// File units per mm, for the circle radius.
    units_per_mm: f64,
    /// The y in mm of the picture that lands at y = 0.
    zero_y: f64,
}

impl Page {
    fn svg(&self) -> String {
        let at = |x: f64, y: f64| {
            let (u, v) = (self.to_file)(x, y);
            format!("{u} {v}")
        };
        let line = |pts: &[(f64, f64)]| {
            let pts: Vec<String> = pts.iter().map(|&(x, y)| at(x, y)).collect();
            format!("M {}", pts.join(" L "))
        };
        let (cx, cy) = (self.to_file)(CIRCLE.0, CIRCLE.1);
        let r = CIRCLE.2 * self.units_per_mm;
        let marks = format!(
            r#"<path fill="none" stroke="black" d="{} Z"/>
<circle fill="none" stroke="black" cx="{cx}" cy="{cy}" r="{r}"/>
<path fill="none" stroke="black" d="{}"/>"#,
            line(&L_MARK),
            line(&OPEN)
        );
        let body = match self.group {
            Some(t) => format!("<g transform=\"{t}\">{marks}</g>"),
            None => marks,
        };
        format!(
            "<svg xmlns=\"http://www.w3.org/2000/svg\" {}>{body}</svg>",
            self.root
        )
    }
}

/// The same picture as a DXF in mm, `zero_y` lower.
fn dxf(zero_y: f64) -> String {
    let mut s = String::from(
        "0\nSECTION\n2\nHEADER\n9\n$INSUNITS\n70\n4\n0\nENDSEC\n0\nSECTION\n2\nENTITIES\n",
    );
    let mut polyline = |pts: &[(f64, f64)], closed: u8| {
        write!(s, "0\nLWPOLYLINE\n8\n0\n90\n{}\n70\n{closed}\n", pts.len()).unwrap();
        for (x, y) in pts {
            write!(s, "10\n{x}\n20\n{}\n", y - zero_y).unwrap();
        }
    };
    polyline(&L_MARK, 1);
    polyline(&OPEN, 0);
    let (x, y, r) = CIRCLE;
    write!(
        s,
        "0\nCIRCLE\n8\n0\n10\n{x}\n20\n{}\n30\n0\n40\n{r}\n",
        y - zero_y
    )
    .unwrap();
    s.push_str("0\nENDSEC\n0\nEOF\n");
    s
}

fn load(name: &str, ext: &str, body: &str, kind: ModelKind) -> LoadedModel {
    let dir = std::env::temp_dir().join(format!("rs_cam_g_svgyup_{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path: PathBuf = dir.join(format!("{name}.{ext}"));
    std::fs::write(&path, body).unwrap();
    load_model_file(
        &path,
        rs_cam_core::ids::ModelId::from_raw(0),
        kind,
        ModelUnits::Millimeters,
        ImportOptions::default(),
    )
    .unwrap_or_else(|e| panic!("{name}.{ext} loads: {e}"))
}

/// The three marks of an import.
struct Marks {
    ring: Vec<P2>,
    circle: (P2, f64),
    open: Vec<P2>,
}

fn marks(model: &LoadedModel) -> Marks {
    let (mut ring, mut circle, mut open) = (None, None, None);
    for item in model.items.iter() {
        match item.shape() {
            Shape::Loop(p) => assert!(ring.replace(p.exterior.clone()).is_none()),
            Shape::Path(p) => assert!(open.replace(p.exterior.clone()).is_none()),
            Shape::Circle {
                centre, diameter, ..
            } => assert!(circle.replace((*centre, *diameter)).is_none()),
            Shape::Point(_) | Shape::Face(_) => panic!("an unexpected item: {item:?}"),
        }
    }
    Marks {
        ring: ring.expect("the L is one loop"),
        circle: circle.expect("the circle is one circle"),
        open: open.expect("the open path is one path"),
    }
}

/// The centre of the box of some points.
fn centre(pts: &[P2]) -> P2 {
    let (mut lo, mut hi) = (P2::new(f64::MAX, f64::MAX), P2::new(f64::MIN, f64::MIN));
    for p in pts {
        lo = P2::new(lo.x.min(p.x), lo.y.min(p.y));
        hi = P2::new(hi.x.max(p.x), hi.y.max(p.y));
    }
    P2::new((lo.x + hi.x) * 0.5, (lo.y + hi.y) * 0.5)
}

/// (circle - L) x (open path - L). It is above zero when the open path is
/// on the left of the line from the L to the circle, as the picture shows.
fn chirality(m: &Marks) -> f64 {
    let (a, b, c) = (centre(&m.ring), m.circle.0, centre(&m.open));
    (b.x - a.x) * (c.y - a.y) - (b.y - a.y) * (c.x - a.x)
}

fn apart(a: P2, b: P2) -> f64 {
    (a.x - b.x).hypot(a.y - b.y)
}

fn pages() -> Vec<Page> {
    // px per mm.
    let px = 1.0 / MM_PER_PX;
    let page =
        |name, root: &str, to_file: Box<dyn Fn(f64, f64) -> (f64, f64)>, units_per_mm| Page {
            name,
            root: root.to_owned(),
            group: None,
            to_file,
            units_per_mm,
            zero_y: 0.0,
        };
    let mm_page = r#"width="100mm" height="80mm" viewBox="0 0 100 80""#;
    // One user unit is 1 px, and the page is PAGE_H high.
    let px_map = move || -> Box<dyn Fn(f64, f64) -> (f64, f64)> {
        Box::new(move |x, y| (x * px, (PAGE_H - y) * px))
    };
    vec![
        page(
            "view_box_mm",
            mm_page,
            Box::new(|x, y| (x, PAGE_H - y)),
            1.0,
        ),
        page(
            "view_box_ten_units_per_mm",
            r#"width="100mm" height="80mm" viewBox="0 0 1000 800""#,
            Box::new(|x, y| (10.0 * x, 10.0 * (PAGE_H - y))),
            10.0,
        ),
        // No width and no height: the viewport is the viewBox in px.
        page(
            "view_box_only",
            &format!(r#"viewBox="0 0 {} {}""#, 100.0 * px, PAGE_H * px),
            px_map(),
            px,
        ),
        // A page of 100 x 120 mm holds the viewBox of 100 x 80 at scale 1.
        // The free space is 40 mm in Y. `xMidYMid` puts 20 mm above the
        // viewBox, so a picture point is v = 120 - 20 - y in the viewBox.
        page(
            "aspect_mid",
            r#"width="100mm" height="120mm" viewBox="0 0 100 80""#,
            Box::new(|x, y| (x, 100.0 - y)),
            1.0,
        ),
        // `xMidYMax` puts all 40 mm above the viewBox: v = 120 - 40 - y.
        page(
            "aspect_max",
            r#"width="100mm" height="120mm" viewBox="0 0 100 80" preserveAspectRatio="xMidYMax meet""#,
            Box::new(|x, y| (x, PAGE_H - y)),
            1.0,
        ),
        page(
            "view_box_min_y",
            r#"width="100mm" height="80mm" viewBox="10 30 100 80""#,
            Box::new(|x, y| (x + 10.0, PAGE_H - y + 30.0)),
            1.0,
        ),
        page(
            "no_view_box",
            r#"width="100mm" height="80mm""#,
            px_map(),
            px,
        ),
        // The page height is the declared height, with no width too.
        page("no_view_box_height_only", r#"height="80mm""#, px_map(), px),
        // No size at all: the page ends at the lowest point of the drawing
        // (y = 15 mm, the L), so that point lands at y = 0.
        Page {
            zero_y: 15.0,
            ..page("no_size", "", px_map(), px)
        },
        Page {
            zero_y: 15.0,
            ..page("no_view_box_width_only", r#"width="100mm""#, px_map(), px)
        },
        // `rotate(90)` maps (u, v) to (-v, u), then the translation gives
        // (100 - v, u). So v = 100 - x and u = 80 - y.
        Page {
            group: Some("translate(100 0) rotate(90)"),
            ..page(
                "group_transform",
                mm_page,
                Box::new(|x, y| (PAGE_H - y, 100.0 - x)),
                1.0,
            )
        },
    ]
}

#[test]
fn an_svg_reads_as_the_picture() {
    let mut wrong = String::new();
    for page in pages() {
        let from_dxf = marks(&load(page.name, "dxf", &dxf(page.zero_y), ModelKind::Dxf));
        let from_svg = marks(&load(page.name, "svg", &page.svg(), ModelKind::Svg));
        let (want, got) = (chirality(&from_dxf), chirality(&from_svg));
        // (80 - 20) * (65 - 20) = 2700.
        assert!((want - 2700.0).abs() < 1e-6, "the DXF picture: {want}");
        if (got - want).abs() > 1.0 {
            writeln!(
                wrong,
                "{}: cross product {got:.1}, want {want:.1}",
                page.name
            )
            .unwrap();
        }
        let mut worst = apart(from_svg.circle.0, from_dxf.circle.0);
        assert_eq!(from_svg.ring.len(), L_MARK.len(), "{}", page.name);
        // The two rings can start at different points of the L.
        for p in &from_svg.ring {
            let nearest = from_dxf
                .ring
                .iter()
                .map(|q| apart(*p, *q))
                .fold(f64::MAX, f64::min);
            worst = worst.max(nearest);
        }
        assert_eq!(from_svg.open.len(), OPEN.len(), "{}", page.name);
        // The open path: point by point, in the drawn order.
        for (p, q) in from_svg.open.iter().zip(&from_dxf.open) {
            worst = worst.max(apart(*p, *q));
        }
        if worst > POSITION_TOL_MM {
            writeln!(wrong, "{}: a mark is {worst:.4} mm away", page.name).unwrap();
        }
    }
    assert!(wrong.is_empty(), "the SVG is not the picture:\n{wrong}");
}

/// A length in `em` has no absolute size, so the door takes the page of
/// usvg. The test reads the page size from usvg too: it holds the turn on
/// that branch, not the size of an `em`.
#[test]
fn an_svg_sized_in_em_reads_as_the_picture() {
    let page = Page {
        name: "em",
        root: r#"width="50em" height="40em" viewBox="0 0 100 80""#.to_owned(),
        group: None,
        to_file: Box::new(|x, y| (x, PAGE_H - y)),
        units_per_mm: 1.0,
        zero_y: 0.0,
    };
    let svg = page.svg();
    let tree = usvg::Tree::from_str(&svg, &usvg::Options::default()).unwrap();
    let scale = f64::from(tree.size().height()) * MM_PER_PX / PAGE_H;
    let from_svg = marks(&load("em", "svg", &svg, ModelKind::Svg));
    let got = chirality(&from_svg);
    let want = 2700.0 * scale * scale;
    assert!((got - want).abs() < 1.0, "cross product {got}, want {want}");
    let at = |x: f64, y: f64| P2::new(x * scale, y * scale);
    assert!(apart(from_svg.circle.0, at(CIRCLE.0, CIRCLE.1)) < POSITION_TOL_MM);
    for (p, &(x, y)) in from_svg.open.iter().zip(&OPEN) {
        assert!(apart(*p, at(x, y)) < POSITION_TOL_MM, "{p:?}");
    }
}
