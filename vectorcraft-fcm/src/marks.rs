//! Brother's registration marks for print and cut: where they go on the page, what they look like,
//! and the data tag that tells the exporter which objects they are.
//!
//! Shared by the exporter and the marks filter (`marks/`, which includes this file), so the marks
//! one draws are the marks the other reads. Measured from Brother's own mark PDFs (A4 and Letter)
//! and its print-and-cut FCM; see FCM-FORMAT.md. Lengths are in millimetres, positions in document
//! points (y down) unless a name says otherwise.

/// Points per millimetre.
pub const PT_PER_MM: f64 = 72.0 / 25.4;

/// The `data-*` key the marks filter tags its objects with, and its two values.
pub const TAG_KEY: &str = "scanncut";
pub const TAG_MARK: &str = "registration-mark";
pub const TAG_BACKGROUND: &str = "registration-mark-background";

/// The layer the marks filter puts the marks on.
pub const LAYER_NAME: &str = "ScanNCut registration marks";

/// A mark's centre is this far from the left, right and bottom edges of the page,
pub const SIDE_MM: f64 = 12.0;
/// and this far from its top.
pub const TOP_MM: f64 = 14.0;
/// The FCM's cut area starts this far inside the page's top-left corner and stops this far
/// inside its other edges.
pub const INSET_MM: f64 = 3.0;

/// The white box behind a mark: its size, and its top-left corner from the mark's centre.
pub const BOX_MM: (f64, f64) = (16.0, 18.0);
pub const BOX_FROM_CENTRE_MM: (f64, f64) = (-8.0, -10.0);

/// Page sizes Brother's print and cut is made for, in millimetres.
pub const PAGES_MM: [(&str, f64, f64); 2] = [("A4", 210.0, 297.0), ("Letter", 215.9, 279.4)];

/// Where the four marks go on the page `[x0, y0, x1, y1]` (points), clockwise from the top left.
pub fn centres(page: [f64; 4]) -> [(f64, f64); 4] {
    let [x0, y0, x1, y1] = page;
    let (side, top) = (SIDE_MM * PT_PER_MM, TOP_MM * PT_PER_MM);
    [(x0 + side, y0 + top), (x1 - side, y0 + top), (x1 - side, y1 - side), (x0 + side, y1 - side)]
}

/// The names of the corners, in the order of [`centres`].
pub const CORNERS: [&str; 4] = ["top left", "top right", "bottom right", "bottom left"];

/// A closed outline in points.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Shape {
    Circle { cx: f64, cy: f64, r: f64 },
    Rect { x: f64, y: f64, w: f64, h: f64 },
}

/// The mark centred on `(cx, cy)`, filled even-odd: a bullseye of 1 mm bands (a dot of radius 1 mm,
/// rings from 2 to 3 mm and from 4 to 5 mm) and a 10 × 1 mm bar 1 mm above it, which shows the
/// machine which way is up.
pub fn mark(cx: f64, cy: f64) -> [Shape; 6] {
    let circle = |r_mm: f64| Shape::Circle { cx, cy, r: r_mm * PT_PER_MM };
    let bar = Shape::Rect { x: cx - 5.0 * PT_PER_MM, y: cy - 7.0 * PT_PER_MM, w: 10.0 * PT_PER_MM, h: PT_PER_MM };
    [circle(1.0), circle(2.0), circle(3.0), circle(4.0), circle(5.0), bar]
}

/// The white box behind the mark centred on `(cx, cy)`, which keeps art out of the scanner's way.
pub fn background(cx: f64, cy: f64) -> Shape {
    Shape::Rect {
        x: cx + BOX_FROM_CENTRE_MM.0 * PT_PER_MM,
        y: cy + BOX_FROM_CENTRE_MM.1 * PT_PER_MM,
        w: BOX_MM.0 * PT_PER_MM,
        h: BOX_MM.1 * PT_PER_MM,
    }
}

/// How far a circle's Bézier handles reach, as a share of its radius.
pub const KAPPA: f64 = 0.552_284_749_830_793_6;

/// A point in document points.
pub type Point = (f64, f64);

/// A closed outline: its start, then each segment as the points after the current one (one for a
/// line, three for a cubic: two handles and the end), ending on the start.
pub type Outline = (Point, Vec<Vec<Point>>);

/// Each shape as a closed [`Outline`].
pub fn outline(shape: &Shape) -> Outline {
    match *shape {
        Shape::Circle { cx, cy, r } => {
            let k = KAPPA * r;
            let segs = vec![
                vec![(cx + r, cy + k), (cx + k, cy + r), (cx, cy + r)],
                vec![(cx - k, cy + r), (cx - r, cy + k), (cx - r, cy)],
                vec![(cx - r, cy - k), (cx - k, cy - r), (cx, cy - r)],
                vec![(cx + k, cy - r), (cx + r, cy - k), (cx + r, cy)],
            ];
            ((cx + r, cy), segs)
        }
        Shape::Rect { x, y, w, h } => ((x, y), vec![vec![(x + w, y)], vec![(x + w, y + h)], vec![(x, y + h)], vec![(x, y)]]),
    }
}

/// The shapes as SVG path data: absolute `M`, `L`, `C` and `Z`, every token apart. A shape ends on
/// its start point, written as the same number, so the closing anchor merges into the first.
pub fn svg(shapes: &[Shape]) -> String {
    let n = |v: f64| {
        let s = format!("{v:.4}");
        let s = s.trim_end_matches('0').trim_end_matches('.');
        if s == "-0" { "0".to_string() } else { s.to_string() }
    };
    let mut d: Vec<String> = Vec::new();
    for shape in shapes {
        let (start, segs) = outline(shape);
        d.extend(["M".into(), n(start.0), n(start.1)]);
        for seg in segs {
            d.push(if seg.len() == 1 { "L" } else { "C" }.into());
            d.extend(seg.iter().flat_map(|p| [n(p.0), n(p.1)]));
        }
        d.push("Z".into());
    }
    d.join(" ")
}
