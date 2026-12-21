//! Print and cut: when the document holds registration marks, the page they are printed on and the
//! FCM's cut area and alignment data.
//!
//! The marks' positions are read from the marks themselves, so the file says where they were
//! printed. The page is the artboard they are on; the cut area starts 3 mm inside its corner, as in
//! Brother's own print-and-cut file.

use serde_json::Value;

use crate::fcm::{PrintAndCut, UNITS_PER_INCH};
use crate::geom::{Affine, Piece, Pt, Seg, SubPath, bounds};
use crate::marks::{self, PT_PER_MM, Shape};

/// Mat units (0.01 mm) per point.
const UNITS_PER_PT: f64 = UNITS_PER_INCH / 72.0;
/// How far a mark may sit from where Brother puts it before the export says so, in millimetres.
const MARK_TOLERANCE_MM: f64 = 1.0;
/// How far a page may be from A4 or Letter before the export says so, in millimetres.
const PAGE_TOLERANCE_MM: f64 = 1.0;
const ADD_AGAIN: &str = "Add them again with Object › Plug-ins › ScanNCut Registration Marks.";

pub struct Page {
    /// The artboard the marks are on, counted from 1.
    pub artboard: usize,
    /// The marks' centres in document points, clockwise from the top left.
    pub centres: [(f64, f64); 4],
    /// Document points → mat units, with the cut area's corner at the origin.
    pub to_mat: Affine,
    pub print: PrintAndCut,
}

/// The page of `doc` (the native file's `document`) that the registration marks `found` (their
/// outlines, in document points) are on. Warns about marks out of place and pages that aren't A4
/// or Letter; an error when the marks can't say where the page is.
pub fn page(doc: &Value, found: &[Vec<SubPath>], warnings: &mut Vec<String>) -> Result<Page, String> {
    if found.len() != 4 {
        let n = found.len();
        return Err(format!(
            "Print and cut needs four registration marks, one in each corner of the page; the document has {n}. {ADD_AGAIN}"
        ));
    }
    let centres = found.iter().map(|m| centre(m)).collect::<Option<Vec<_>>>().ok_or(format!("A registration mark could not be read. {ADD_AGAIN}"))?;

    let artboards = doc["artboards"].as_array().map_or(&[][..], Vec::as_slice);
    let (index, rect) = artboards
        .iter()
        .enumerate()
        .filter_map(|(i, a)| Some((i, rect(&a["rect"])?)))
        .find(|(_, r)| centres.iter().all(|&(x, y)| r[0] <= x && x <= r[2] && r[1] <= y && y <= r[3]))
        .ok_or(format!("The registration marks aren't all on one artboard. {ADD_AGAIN}"))?;

    // Clockwise from the top left, one in each quarter of the page.
    let (mx, my) = ((rect[0] + rect[2]) / 2.0, (rect[1] + rect[3]) / 2.0);
    let mut by_corner = [None; 4];
    for &(x, y) in &centres {
        let corner = match (x < mx, y < my) {
            (true, true) => 0,
            (false, true) => 1,
            (false, false) => 2,
            (true, false) => 3,
        };
        if by_corner[corner].replace((x, y)).is_some() {
            return Err(format!("There should be one registration mark in each corner of the page. {ADD_AGAIN}"));
        }
    }
    let ordered = by_corner.map(|c| c.unwrap_or_default()); // four marks, no corner twice: all set

    for ((&(x, y), (wx, wy)), corner) in ordered.iter().zip(marks::centres(rect)).zip(marks::CORNERS) {
        let off = (x - wx).hypot(y - wy) / PT_PER_MM;
        if off > MARK_TOLERANCE_MM {
            warnings.push(format!(
                "The {corner} registration mark is {off:.1} mm from where Brother puts it, so the machine may not find it. {ADD_AGAIN}"
            ));
        }
    }
    let (w_mm, h_mm) = ((rect[2] - rect[0]) / PT_PER_MM, (rect[3] - rect[1]) / PT_PER_MM);
    let brother_page = marks::PAGES_MM.iter().any(|&(_, w, h)| (w - w_mm).abs() <= PAGE_TOLERANCE_MM && (h - h_mm).abs() <= PAGE_TOLERANCE_MM);
    if !brother_page {
        warnings.push(format!("Brother's print and cut is made for A4 and Letter pages; artboard {} is {w_mm:.1} × {h_mm:.1} mm.", index + 1));
    }

    let inset = marks::INSET_MM * PT_PER_MM;
    let (ox, oy) = (rect[0] + inset, rect[1] + inset);
    let units = |pt: f64| (pt * UNITS_PER_PT).round();
    let (w, h) = (units(rect[2] - rect[0] - 2.0 * inset), units(rect[3] - rect[1] - 2.0 * inset));
    if w < 1.0 || h < 1.0 || w > f64::from(i32::MAX) || h > f64::from(i32::MAX) {
        return Err(format!("Artboard {} is too small or too large to print and cut.", index + 1));
    }
    // Within the artboard, so within i32 as checked.
    let marks = ordered.map(|(x, y)| [units(x - ox) as i32, units(y - oy) as i32]);
    Ok(Page {
        artboard: index + 1,
        centres: ordered,
        to_mat: Affine([UNITS_PER_PT, 0.0, 0.0, UNITS_PER_PT, -ox * UNITS_PER_PT, -oy * UNITS_PER_PT]),
        print: PrintAndCut { cut_area: (w as u32, h as u32), marks },
    })
}

impl Page {
    /// How many of `pieces` (in mat units) reach into the white box around a mark, where art can
    /// keep the machine from finding it.
    pub fn crowding(&self, pieces: &[Piece]) -> usize {
        let zones: Vec<[f64; 4]> = self
            .centres
            .iter()
            .filter_map(|&(cx, cy)| {
                let Shape::Rect { x, y, w, h } = marks::background(cx, cy) else { return None };
                let (a, b) = (self.to_mat.apply(Pt::new(x, y)), self.to_mat.apply(Pt::new(x + w, y + h)));
                Some([a.x, a.y, b.x, b.y])
            })
            .collect();
        pieces
            .iter()
            .filter_map(bounds)
            .filter(|p| zones.iter().any(|z| p[0] < z[2] && z[0] < p[2] && p[1] < z[3] && z[1] < p[3]))
            .count()
    }
}

/// A mark's centre: the middle of its rings (the outlines with curves), else of all of it.
fn centre(outlines: &[SubPath]) -> Option<(f64, f64)> {
    let curved = || outlines.iter().filter(|sp| sp.segs.iter().any(|s| matches!(s, Seg::Cubic(..))));
    let [x0, y0, x1, y1] = if curved().next().is_some() { bounds(curved())? } else { bounds(outlines)? };
    Some(((x0 + x1) / 2.0, (y0 + y1) / 2.0))
}

/// An artboard's `{"x0", "y0", "x1", "y1"}`.
fn rect(r: &Value) -> Option<[f64; 4]> {
    let v = [r["x0"].as_f64()?, r["y0"].as_f64()?, r["x1"].as_f64()?, r["y1"].as_f64()?];
    (v.iter().all(|c| c.is_finite()) && v[0] < v[2] && v[1] < v[3]).then_some(v)
}
