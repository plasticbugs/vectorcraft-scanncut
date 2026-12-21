#![allow(clippy::unwrap_used, clippy::expect_used)]
//! The filter run against a stand-in for VectorCraft 0.25.1's commands: each one the filter calls,
//! with the arguments VectorCraft takes and what it does with them (read from its source), on a
//! small document. The document it leaves is then exported with the ScanNCut FCM exporter.

use std::collections::HashMap;

use base64::Engine as _;
use scanncut_marks::marks::{self, PT_PER_MM};
use serde_json::{Value, json};

const A4: [f64; 4] = [0.0, 0.0, 210.0 * 72.0 / 25.4, 297.0 * 72.0 / 25.4];
const LETTER: [f64; 4] = [0.0, 0.0, 612.0, 792.0];

#[test]
fn the_manifest_is_a_filter_that_calls_commands() {
    let m = scanncut_marks::manifest();
    assert_eq!((m["kind"].as_str(), m["api"].as_u64(), m["abi"].as_u64()), (Some("filter"), Some(3), Some(1)));
    assert_eq!(m["permissions"], json!(["doc.read", "doc.write", "commands"]));
    assert_eq!(m["context"], json!(["artboards", "layers"]));
    assert_eq!(m["params"], json!({}), "no dialog: it runs at once");
    // Every command it may call is one it calls, running again (replacing the marks) included.
    let mut doc = Doc::new(A4);
    run(&mut doc, &[]);
    let first = doc.calls.clone();
    run(&mut doc, &[]);
    let mut called: Vec<&str> = first.iter().chain(&doc.calls).map(String::as_str).collect();
    called.sort_unstable();
    called.dedup();
    let mut allowed: Vec<&str> = m["commandAllowlist"].as_array().unwrap().iter().map(|v| v.as_str().unwrap()).collect();
    allowed.sort_unstable();
    assert_eq!(called, allowed);
}

#[test]
fn marks_go_on_a_locked_layer_above_the_art() {
    let mut doc = Doc::new(A4);
    let out = run(&mut doc, &[]);
    assert_eq!(out["notice"], "Added registration marks for an A4 page to artboard 1.");
    assert_eq!(out["objects"], json!([]));
    let names: Vec<&str> = doc.layers.iter().map(|l| l.name.as_str()).collect();
    assert_eq!(names, ["Layer 1", marks::LAYER_NAME], "on top");
    let layer = doc.layers.last().unwrap();
    assert!(layer.locked);
    assert_eq!(doc.current, Some(1), "the art's layer is current again");
    assert!(doc.selection.is_empty());

    // Bottom to top: the four white boxes, then the four marks, black, even-odd, no stroke, tagged.
    let objs: Vec<&Obj> = layer.children.iter().map(|id| &doc.objects[id]).collect();
    assert_eq!(objs.len(), 8);
    for (i, o) in objs.iter().enumerate() {
        let mark = i >= 4;
        assert_eq!(o.fill, Some(json!({"gray": if mark { 1 } else { 0 }})), "{i}");
        assert!(o.no_stroke, "{i}");
        assert_eq!(o.rule, if mark { "evenOdd" } else { "nonZero" }, "{i}");
        let tag = if mark { marks::TAG_MARK } else { marks::TAG_BACKGROUND };
        assert_eq!(o.data, vec![(marks::TAG_KEY.to_string(), tag.to_string())], "{i}");
        assert_eq!(o.name, if mark { "Registration mark" } else { "Registration mark background" });
    }

    // Each mark is a dot, two rings and a bar 12 mm from the sides and bottom and 14 mm from the
    // top, read back as VectorCraft reads the path data.
    let want = [(12.0, 14.0), (198.0, 14.0), (198.0, 285.0), (12.0, 285.0)];
    for (o, (x, y)) in objs[4..].iter().zip(want) {
        assert_eq!(o.subpaths.len(), 6);
        assert!(o.subpaths.iter().all(|s| s["closed"] == true && s["anchors"].as_array().unwrap().len() == 4));
        let [x0, y0, x1, y1] = bounds(&o.subpaths[..5]);
        assert!(((x0 + x1) / 2.0 / PT_PER_MM - x).abs() < 1e-3 && ((y0 + y1) / 2.0 / PT_PER_MM - y).abs() < 1e-3);
        assert!(((x1 - x0) / PT_PER_MM - 10.0).abs() < 1e-3, "5 mm outer ring");
        let [bx0, by0, bx1, by1] = bounds(&o.subpaths[5..]);
        assert!(((bx1 - bx0) / PT_PER_MM - 10.0).abs() < 1e-3 && ((by1 - by0) / PT_PER_MM - 1.0).abs() < 1e-3, "10 x 1 mm bar");
        assert!((by0 / PT_PER_MM - (y - 7.0)).abs() < 1e-3, "its top 7 mm above the centre");
    }
    for (o, (x, y)) in objs[..4].iter().zip(want) {
        let [x0, y0, x1, y1] = bounds(&o.subpaths);
        let b = [x0 / PT_PER_MM, y0 / PT_PER_MM, x1 / PT_PER_MM, y1 / PT_PER_MM];
        let w = [x - 8.0, y - 10.0, x + 8.0, y + 8.0];
        assert!(b.iter().zip(w).all(|(a, b)| (a - b).abs() < 1e-3), "{b:?}");
    }
}

#[test]
fn the_selection_is_kept() {
    let mut doc = Doc::new(A4);
    let out = run(&mut doc, &[json!({"id": 7, "type": "path"}), json!({"id": 9, "type": "compound"})]);
    assert_eq!(out["objects"], json!([{"id": 7}, {"id": 9}]));
}

#[test]
fn running_again_replaces_the_marks() {
    let mut doc = Doc::new(A4);
    run(&mut doc, &[]);
    // The marks layer is current when it runs again: the art's layer is current afterwards.
    doc.current = Some(doc.layers[1].id);
    doc.artboards = vec![(LETTER, true)];
    let out = run(&mut doc, &[]);
    assert_eq!(out["notice"], "Added registration marks for a Letter page to artboard 1. The old ones were removed.");
    let names: Vec<&str> = doc.layers.iter().map(|l| l.name.as_str()).collect();
    assert_eq!(names, ["Layer 1", marks::LAYER_NAME]);
    assert_eq!(doc.layers[1].children.len(), 8);
    assert_eq!(doc.current, Some(1));
}

#[test]
fn the_marks_go_on_the_active_artboard() {
    let mut doc = Doc::new(A4);
    let second = [700.0, 0.0, 700.0 + A4[2], A4[3]];
    doc.artboards = vec![(A4, false), (second, true)];
    let out = run(&mut doc, &[]);
    assert_eq!(out["notice"], "Added registration marks for an A4 page to artboard 2.");
    let first = &doc.objects[&doc.layers[1].children[4]];
    let [x0, ..] = bounds(&first.subpaths);
    assert!(((x0 - 700.0) / PT_PER_MM - 7.0).abs() < 1e-3);
}

#[test]
fn draw_behind_and_draw_inside_still_leave_each_mark_above_its_box_on_the_marks_layer() {
    for (behind, inside) in [(true, None), (false, Some(1)), (true, Some(1))] {
        let mut doc = Doc::new(A4);
        doc.behind = behind;
        doc.inside = inside;
        run(&mut doc, &[]);
        assert!(doc.layers[0].children.is_empty(), "{behind} {inside:?}");
        let kinds: Vec<&str> = doc.layers[1].children.iter().map(|id| doc.objects[id].data[0].1.as_str()).collect();
        assert!(kinds[..4].iter().all(|k| *k == marks::TAG_BACKGROUND) && kinds[4..].iter().all(|k| *k == marks::TAG_MARK), "{kinds:?}");
    }
}

#[test]
fn other_page_sizes_are_marked_and_reported() {
    let mut doc = Doc::new([0.0, 0.0, 300.0 * PT_PER_MM, 300.0 * PT_PER_MM]);
    let out = run(&mut doc, &[]);
    assert_eq!(out["notice"], "Added registration marks to artboard 1, which is 300.0 × 300.0 mm: Brother's print and cut takes A4 and Letter pages.");
}

#[test]
fn a_page_too_small_or_none_at_all_is_refused_before_anything_changes() {
    let mut doc = Doc::new([0.0, 0.0, 100.0, 100.0]);
    let out = run(&mut doc, &[]);
    assert_eq!(out["error"], "Artboard 1 is too small for registration marks: they go 12 mm from the edges of a printed page.");
    assert!(doc.calls.is_empty());
    doc.artboards.clear();
    let out = run(&mut doc, &[]);
    assert_eq!(out["error"], "The document has no artboard to put the registration marks on.");
    assert!(doc.calls.is_empty());
}

#[test]
fn the_exporter_writes_a_print_and_cut_file_from_the_marks() {
    for (page, cut, far) in [(A4, (20_400, 29_100), (19_500, 28_200)), (LETTER, (20_990, 27_340), (20_090, 26_440))] {
        let mut doc = Doc::new(page);
        run(&mut doc, &[]);
        let square = doc.add_art_rect(1, 30.0 * PT_PER_MM, 35.0 * PT_PER_MM, 72.0, 72.0);
        assert!(square > 0);
        let out = vectorcraft_fcm::export(doc.native().to_string().as_bytes(), br#"{"lines": "Cut only"}"#);
        assert!(out.get("error").is_none(), "{out}");
        assert_eq!(out["warnings"], json!([]));
        let f = base64::engine::general_purpose::STANDARD.decode(out["dataBase64"].as_str().unwrap()).unwrap();
        assert_eq!(&f[..8], b"#VCM0100");
        let at = 16 + u32le(&f, 12) as usize;
        let [file_type, mat, w, h, seam, needed, n] = [0, 1, 2, 3, 4, 5, 6].map(|i| u32le(&f, at + 4 * i));
        assert_eq!((file_type, mat, (w, h), seam, needed, n), (0x38, 0, cut, 2000, 1, 4));
        let pts: Vec<(i32, i32)> = (0..4).map(|i| (i32le(&f, at + 28 + 8 * i), i32le(&f, at + 32 + 8 * i))).collect();
        assert_eq!(pts, [(900, 1100), (far.0, 1100), far, (900, far.1)]);
        let pieces = u32le(&f, at + 60);
        assert_eq!(pieces, 1, "the marks and their boxes are not cut");
    }
}

#[test]
fn the_path_data_is_what_vectorcraft_reads_back() {
    // kurbo 0.13.1 is the parser behind path.create's `d`. Every shape ends exactly on its start,
    // so the closing anchor merges into the first and a circle keeps four anchors.
    let d = marks::svg(&marks::mark(100.0, 100.0));
    let bp = kurbo::BezPath::from_svg(&d).unwrap();
    let subpaths = native_subpaths(&bp);
    assert_eq!(subpaths.len(), 6);
    assert!(subpaths.iter().all(|s| s["anchors"].as_array().unwrap().len() == 4));
    assert!(!d.contains('e'), "no exponents: {d}");
}

// ---- a stand-in for VectorCraft ----

struct Layer {
    id: u64,
    name: String,
    locked: bool,
    children: Vec<u64>,
}

struct Obj {
    subpaths: Vec<Value>,
    fill: Option<Value>,
    no_stroke: bool,
    rule: &'static str,
    name: String,
    data: Vec<(String, String)>,
}

struct Doc {
    artboards: Vec<([f64; 4], bool)>,
    layers: Vec<Layer>,
    current: Option<u64>,
    objects: HashMap<u64, Obj>,
    selection: Vec<u64>,
    next: u64,
    /// Draw Behind: new art goes below the selection, or at the bottom of its layer.
    behind: bool,
    /// Draw Inside (or an isolated group): new art goes into this layer instead of the current one.
    inside: Option<u64>,
    allowed: Vec<String>,
    calls: Vec<String>,
}

impl Doc {
    fn new(page: [f64; 4]) -> Doc {
        let allowed = scanncut_marks::manifest()["commandAllowlist"].as_array().unwrap().iter().map(|v| v.as_str().unwrap().to_string()).collect();
        Doc {
            artboards: vec![(page, true)],
            layers: vec![Layer { id: 1, name: "Layer 1".into(), locked: false, children: vec![] }],
            current: Some(1),
            objects: HashMap::new(),
            selection: vec![],
            next: 100,
            behind: false,
            inside: None,
            allowed,
            calls: vec![],
        }
    }

    /// `_context.document` as VectorCraft gives it.
    fn context(&self) -> Value {
        let artboards: Vec<Value> = self
            .artboards
            .iter()
            .enumerate()
            .map(|(i, (r, active))| json!({"id": i + 1, "index": i, "name": format!("Artboard {}", i + 1), "rect": r, "active": active}))
            .collect();
        let layers: Vec<Value> = self
            .layers
            .iter()
            .map(|l| json!({"id": l.id, "parentId": null, "depth": 0, "name": l.name, "visible": true, "locked": l.locked,
                "template": false, "color": "Light Blue", "sublayers": 0, "current": self.current == Some(l.id)}))
            .collect();
        json!({"revision": 1, "artboards": artboards, "layers": layers})
    }

    fn layer_mut(&mut self, id: u64) -> Result<&mut Layer, String> {
        self.layers.iter_mut().find(|l| l.id == id).ok_or(format!("no layer {id}"))
    }

    fn layer_of(&self, obj: u64) -> Option<u64> {
        self.layers.iter().find(|l| l.children.contains(&obj)).map(|l| l.id)
    }

    fn ids(&self, args: &Value) -> Result<Vec<u64>, String> {
        let ids: Vec<u64> = match (&args["ids"], &args["id"]) {
            (Value::Array(a), _) => a.iter().map(|v| v.as_u64().ok_or("ids are whole numbers")).collect::<Result<_, _>>()?,
            (Value::Null, v) if v.is_u64() => vec![v.as_u64().unwrap()],
            _ => self.selection.clone(),
        };
        Ok(ids)
    }

    fn objs(&self, args: &Value) -> Result<Vec<u64>, String> {
        let ids = self.ids(args)?;
        if ids.is_empty() {
            return Err("disabled: nothing selected".into());
        }
        match ids.iter().find(|id| !self.objects.contains_key(id)) {
            Some(id) => Err(format!("no object {id}")),
            None => Ok(ids),
        }
    }

    fn editable(&self, layer: u64) -> Result<(), String> {
        match self.layers.iter().find(|l| l.id == layer) {
            Some(l) if !l.locked => Ok(()),
            Some(_) => Err("the target layer is locked or hidden".into()),
            None => Err("no current layer".into()),
        }
    }

    fn exec(&mut self, id: &str, a: &Value) -> Result<Value, String> {
        let known = |keys: &[&str]| match a.as_object().unwrap().keys().find(|k| !keys.contains(&k.as_str())) {
            Some(k) => Err(format!("{id}: unknown param `{k}`")),
            None => Ok(()),
        };
        match id {
            "layer.new" => {
                known(&["name", "top"])?;
                let id = self.alloc();
                let layer = Layer { id, name: a["name"].as_str().unwrap_or("Layer").into(), locked: false, children: vec![] };
                match a["top"].as_bool() {
                    Some(true) => self.layers.push(layer),
                    _ => {
                        let at = self.current.and_then(|c| self.layers.iter().position(|l| l.id == c)).map_or(self.layers.len(), |i| i + 1);
                        self.layers.insert(at, layer);
                    }
                }
                self.current = Some(id);
                Ok(json!({"id": id}))
            }
            "layer.delete" => {
                known(&["ids", "id"])?;
                let ids = self.ids(a)?;
                if self.layers.iter().all(|l| ids.contains(&l.id)) {
                    return Err("a document needs at least one layer".into());
                }
                for l in self.layers.iter().filter(|l| ids.contains(&l.id)) {
                    for c in &l.children {
                        self.objects.remove(c);
                    }
                }
                self.layers.retain(|l| !ids.contains(&l.id));
                self.selection.retain(|s| self.objects.contains_key(s));
                if self.current.is_some_and(|c| ids.contains(&c)) {
                    self.current = self.layers.last().map(|l| l.id);
                }
                Ok(json!({"deleted": ids.len()}))
            }
            "layer.setProps" => {
                known(&["ids", "id", "locked", "name"])?;
                for id in self.ids(a)? {
                    let l = self.layer_mut(id)?;
                    if let Some(v) = a["locked"].as_bool() {
                        l.locked = v;
                    }
                }
                Ok(Value::Null)
            }
            "layer.setCurrent" => {
                known(&["id"])?;
                let id = a["id"].as_u64().ok_or("layer.setCurrent: id")?;
                self.layer_mut(id)?;
                self.current = Some(id);
                Ok(json!({"id": id}))
            }
            "select.none" => {
                known(&[])?;
                self.selection.clear();
                Ok(Value::Null)
            }
            "path.create" => {
                known(&["d", "closed"])?;
                let bp = kurbo::BezPath::from_svg(a["d"].as_str().ok_or("path.create: d")?).map_err(|e| format!("bad path data: {e}"))?;
                let target = self.inside.or(self.current).ok_or("no current layer")?;
                self.editable(target)?;
                let id = self.alloc();
                let obj = Obj { subpaths: native_subpaths(&bp), fill: None, no_stroke: false, rule: "nonZero", name: String::new(), data: vec![] };
                self.objects.insert(id, obj);
                let below = self.selection.first().copied().filter(|_| self.behind);
                let (layer, at) = match below.and_then(|b| self.layer_of(b).map(|l| (l, b))) {
                    Some((l, b)) => (l, self.layers.iter().find(|x| x.id == l).unwrap().children.iter().position(|c| *c == b).unwrap()),
                    None if self.behind => (target, 0),
                    None => (target, usize::MAX),
                };
                let ch = &mut self.layer_mut(layer)?.children;
                ch.insert(at.min(ch.len()), id);
                self.selection = vec![id];
                Ok(json!({"id": id}))
            }
            "object.arrange.sendToCurrentLayer" => {
                known(&["ids", "id"])?;
                let ids = self.objs(a)?;
                let current = self.current.ok_or("no current layer")?;
                self.editable(current)?;
                // In paint order, as `selected_roots` gives them.
                let mut ordered = vec![];
                for l in &self.layers {
                    ordered.extend(l.children.iter().filter(|c| ids.contains(c)).copied());
                }
                for l in &mut self.layers {
                    l.children.retain(|c| !ids.contains(c));
                }
                self.layer_mut(current)?.children.extend(ordered);
                self.selection = ids;
                Ok(Value::Null)
            }
            "object.arrange.bringToFront" => {
                known(&["ids", "id"])?;
                let ids = self.objs(a)?;
                for l in &mut self.layers {
                    let (front, mut rest): (Vec<u64>, Vec<u64>) = l.children.iter().partition(|c| ids.contains(c));
                    rest.extend(front);
                    l.children = rest;
                }
                self.selection = ids;
                Ok(Value::Null)
            }
            "paint.setFill" | "paint.setStroke" => {
                known(&["ids", "id", "color", "none"])?;
                let ids = self.objs(a)?;
                let color = a.get("color").cloned();
                if let Some(c) = &color {
                    assert!(c["gray"].as_f64().is_some_and(|g| g == 0.0 || g == 1.0), "{c}");
                }
                let none = a["none"] == true;
                assert!(color.is_some() != none, "{id}: a color or none");
                for i in ids {
                    let o = self.objects.get_mut(&i).unwrap();
                    match id {
                        "paint.setFill" => o.fill = color.clone(),
                        _ => o.no_stroke = none,
                    }
                }
                Ok(Value::Null)
            }
            "path.setFillRule" => {
                known(&["ids", "id", "rule"])?;
                let rule = match a["rule"].as_str() {
                    Some("evenOdd") => "evenOdd",
                    Some("nonZero") => "nonZero",
                    _ => return Err("`rule` must be nonZero or evenOdd".into()),
                };
                for i in self.objs(a)? {
                    self.objects.get_mut(&i).unwrap().rule = rule;
                }
                Ok(json!({"changed": 1}))
            }
            "object.setProps" => {
                known(&["ids", "id", "name", "data"])?;
                let ids = self.objs(a)?;
                for i in ids {
                    let o = self.objects.get_mut(&i).unwrap();
                    if let Some(n) = a["name"].as_str() {
                        o.name = n.into();
                    }
                    for (k, v) in a["data"].as_object().into_iter().flatten() {
                        let ok = !k.is_empty() && k != "name" && !k.starts_with("vc-") && k.chars().all(|c| c.is_ascii_alphanumeric() || "-_.".contains(c));
                        assert!(ok, "bad data key {k}");
                        o.data.retain(|(key, _)| key != k);
                        o.data.push((k.clone(), v.as_str().unwrap().into()));
                    }
                }
                Ok(Value::Null)
            }
            _ => Err(format!("{id}: not in the stand-in")),
        }
    }

    fn alloc(&mut self) -> u64 {
        self.next += 1;
        self.next
    }

    /// A rectangle of art on layer `layer`.
    fn add_art_rect(&mut self, layer: u64, x: f64, y: f64, w: f64, h: f64) -> u64 {
        let bp = kurbo::BezPath::from_svg(&format!("M {x} {y} L {} {y} L {} {} L {x} {} Z", x + w, x + w, y + h, y + h)).unwrap();
        let id = self.alloc();
        self.objects.insert(id, Obj { subpaths: native_subpaths(&bp), fill: None, no_stroke: false, rule: "nonZero", name: String::new(), data: vec![] });
        self.layer_mut(layer).unwrap().children.push(id);
        id
    }

    /// The document as a native file, as VectorCraft hands it to an exporter.
    fn native(&self) -> Value {
        let (page, _) = self.artboards.iter().find(|(_, a)| *a).unwrap();
        let layers: Vec<Value> = self
            .layers
            .iter()
            .map(|l| {
                let children: Vec<Value> = l
                    .children
                    .iter()
                    .map(|id| {
                        let o = &self.objects[id];
                        json!({"id": id, "name": o.name, "attrs": {"data": o.data},
                            "kind": {"type": "path", "path": {"subpaths": o.subpaths}, "rule": o.rule}})
                    })
                    .collect();
                json!({"id": l.id, "name": l.name, "locked": l.locked,
                    "kind": {"type": "layer", "color": {"Preset": 0}, "template": false, "printable": true, "children": children}})
            })
            .collect();
        json!({"format": "vectorcraft", "version": 4, "generator": "test", "document": {
            "version": 1, "title": "t", "units": "Millimeters",
            "artboards": [{"id": 1, "name": "Page", "rect": {"x0": page[0], "y0": page[1], "x1": page[2], "y1": page[3]}}],
            "layers": layers, "symbols": []}})
    }
}

impl scanncut_marks::Host for Doc {
    fn call(&mut self, id: &str, args: Value) -> Result<Value, String> {
        assert!(self.allowed.iter().any(|a| a == id), "{id} is not in the commandAllowlist");
        assert!(args.is_object(), "{id}: arguments are a JSON object");
        self.calls.push(id.to_string());
        let r = self.exec(id, &args);
        // A call that fails fails the run: the test does too.
        r.map_err(|e| panic!("{id} {args}: {e}"))
    }
}

fn run(doc: &mut Doc, selected: &[Value]) -> Value {
    doc.calls.clear();
    let params = json!({"_context": {"mode": "filter", "document": doc.context()}});
    let input = json!({"objects": selected});
    scanncut_marks::run(input.to_string().as_bytes(), params.to_string().as_bytes(), doc)
}

/// The native subpaths `PathData::from_bezpath` (VectorCraft 0.25.1) makes of `bp`: an anchor per
/// point, a curve's handles on the anchors around it, and a closing anchor on the start merged
/// into the first.
fn native_subpaths(bp: &kurbo::BezPath) -> Vec<Value> {
    use kurbo::PathEl;
    let mut out: Vec<Value> = vec![];
    let mut cur: Option<Vec<Value>> = None;
    let pt = |p: kurbo::Point| json!([p.x, p.y]);
    for el in bp.elements() {
        match *el {
            PathEl::MoveTo(p) => {
                if let Some(a) = cur.take() {
                    out.push(json!({"anchors": a, "closed": false}));
                }
                cur = Some(vec![json!({"p": pt(p)})]);
            }
            PathEl::LineTo(p) => cur.as_mut().unwrap().push(json!({"p": pt(p)})),
            PathEl::CurveTo(c1, c2, p) => {
                let a = cur.as_mut().unwrap();
                a.last_mut().unwrap()["out"] = pt(c1);
                a.push(json!({"p": pt(p), "in": pt(c2)}));
            }
            PathEl::QuadTo(..) => panic!("no quadratics"),
            PathEl::ClosePath => {
                let mut a = cur.take().unwrap();
                if a.len() > 1 && a[0]["p"] == a[a.len() - 1]["p"] {
                    let last = a.pop().unwrap();
                    if let Some(h) = last.get("in") {
                        a[0]["in"] = h.clone();
                    }
                }
                out.push(json!({"anchors": a, "closed": true}));
            }
        }
    }
    if let Some(a) = cur {
        out.push(json!({"anchors": a, "closed": false}));
    }
    out
}

/// The bounds of the anchors (handles too) of `subpaths`.
fn bounds(subpaths: &[Value]) -> [f64; 4] {
    let mut b = [f64::MAX, f64::MAX, f64::MIN, f64::MIN];
    for s in subpaths {
        for a in s["anchors"].as_array().unwrap() {
            for k in ["p", "in", "out"] {
                if let Some(p) = a.get(k) {
                    let (x, y) = (p[0].as_f64().unwrap(), p[1].as_f64().unwrap());
                    b = [b[0].min(x), b[1].min(y), b[2].max(x), b[3].max(y)];
                }
            }
        }
    }
    b
}

fn u32le(b: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(b[at..at + 4].try_into().unwrap())
}

fn i32le(b: &[u8], at: usize) -> i32 {
    i32::from_le_bytes(b[at..at + 4].try_into().unwrap())
}
