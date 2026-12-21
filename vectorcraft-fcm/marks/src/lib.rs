//! ScanNCut Registration Marks: a VectorCraft filter plug-in (plug-in API level 3, `docs/plugins.md`
//! in VectorCraft) that puts Brother's print-and-cut registration marks on the active artboard, on
//! a locked layer of their own above the art. The ScanNCut FCM exporter finds them there and
//! writes a print-and-cut file.
//!
//! It draws through command calls (`vc_call`), since a filter's own output can't make a layer, and
//! reads the artboards and layers from the document information its manifest asks for. Running it
//! again replaces the marks: the old marks layer is deleted.

#[path = "../../src/marks.rs"]
pub mod marks;

use serde_json::{Value, json};

const MANIFEST: &str = r#"{
  "abi": 1,
  "id": "scanncut-registration-marks",
  "name": "ScanNCut Registration Marks",
  "version": "0.1.0",
  "kind": "filter",
  "api": 3,
  "author": "Scott Moschella",
  "description": "Adds Brother's print-and-cut registration marks to the active artboard, on a locked layer of their own.",
  "permissions": ["doc.read", "doc.write", "commands"],
  "context": ["artboards", "layers"],
  "commandAllowlist": [
    "layer.new", "layer.delete", "layer.setProps", "layer.setCurrent", "select.none", "path.create",
    "object.arrange.sendToCurrentLayer", "object.arrange.bringToFront", "paint.setFill", "paint.setStroke",
    "path.setFillRule", "object.setProps"
  ],
  "params": {}
}"#;

/// The smallest artboard the marks fit on, in millimetres.
const MIN_PAGE_MM: f64 = 50.0;
/// How far a page may be from A4 or Letter and still count as one, in millimetres.
const PAGE_TOLERANCE_MM: f64 = 1.0;

/// The document as the plug-in reaches it: by running commands.
pub trait Host {
    /// Runs command `id` with `args` → its result, or why it failed. A call that fails fails the
    /// whole run, and the document stays as it was.
    fn call(&mut self, id: &str, args: Value) -> Result<Value, String>;
}

/// The filter's output for the input JSON `input` and the parameters JSON `params`, after it added
/// the marks through `host`: `{"objects", "notice"}`, or `{"error"}` to decline with a message.
pub fn run(input: &[u8], params: &[u8], host: &mut impl Host) -> Value {
    match add_marks(input, params, host) {
        Ok((objects, notice)) => json!({"objects": objects, "notice": notice}),
        Err(e) => json!({"error": e}),
    }
}

fn add_marks(input: &[u8], params: &[u8], host: &mut impl Host) -> Result<(Vec<Value>, String), String> {
    let input: Value = serde_json::from_slice(input).map_err(|e| format!("The selection could not be read: {e}."))?;
    let params: Value = serde_json::from_slice(params).map_err(|e| format!("The document information could not be read: {e}."))?;
    // Every object the filter was given stays as it is: one left out of the output is deleted.
    let objects: Vec<Value> = list(&input["objects"]).iter().filter_map(|o| o.get("id")).map(|id| json!({"id": id})).collect();

    let document = &params["_context"]["document"];
    let artboards = list(&document["artboards"]);
    let (number, page) = artboards
        .iter()
        .enumerate()
        .find(|(_, a)| a["active"] == true)
        .or_else(|| artboards.iter().enumerate().next())
        .and_then(|(i, a)| Some((a["index"].as_u64().map_or(i + 1, |n| n as usize + 1), rect(&a["rect"])?)))
        .ok_or("The document has no artboard to put the registration marks on.")?;
    let (w_mm, h_mm) = ((page[2] - page[0]) / marks::PT_PER_MM, (page[3] - page[1]) / marks::PT_PER_MM);
    if w_mm < MIN_PAGE_MM || h_mm < MIN_PAGE_MM {
        return Err(format!("Artboard {number} is too small for registration marks: they go 12 mm from the edges of a printed page."));
    }

    let layers = list(&document["layers"]);
    let old: Vec<u64> = layers
        .iter()
        .filter(|l| l["parentId"].is_null() && l["name"].as_str() == Some(marks::LAYER_NAME))
        .filter_map(|l| l["id"].as_u64())
        .collect();
    let current = layers.iter().find(|l| l["current"] == true).and_then(|l| l["id"].as_u64());

    // The marks' own layer, above every other, made first so the document always has a layer.
    // It is the current layer until the marks are drawn.
    let layer = host.call("layer.new", json!({"name": marks::LAYER_NAME, "top": true}))?["id"]
        .as_u64()
        .ok_or("VectorCraft didn't say which layer it made.")?;
    if !old.is_empty() {
        host.call("layer.delete", json!({"ids": old}))?;
    }

    // Nothing selected, so Draw Behind doesn't put the new paths beside the selection.
    host.call("select.none", json!({}))?;
    let (mut backgrounds, mut fronts) = (Vec::new(), Vec::new());
    for (cx, cy) in marks::centres(page) {
        backgrounds.push(create(host, &[marks::background(cx, cy)])?);
        fronts.push(create(host, &marks::mark(cx, cy))?);
    }
    let all: Vec<u64> = backgrounds.iter().chain(&fronts).copied().collect();
    // On the marks' layer whatever the drawing mode or an isolated group did with them, and every
    // mark above the white box behind it.
    host.call("object.arrange.sendToCurrentLayer", json!({"ids": all}))?;
    host.call("object.arrange.bringToFront", json!({"ids": fronts}))?;
    host.call("paint.setFill", json!({"ids": backgrounds, "color": {"gray": 0}}))?;
    host.call("paint.setFill", json!({"ids": fronts, "color": {"gray": 1}}))?;
    host.call("paint.setStroke", json!({"ids": all, "none": true}))?;
    host.call("path.setFillRule", json!({"ids": fronts, "rule": "evenOdd"}))?;
    host.call("object.setProps", json!({"ids": fronts, "name": "Registration mark", "data": {marks::TAG_KEY: marks::TAG_MARK}}))?;
    host.call(
        "object.setProps",
        json!({"ids": backgrounds, "name": "Registration mark background", "data": {marks::TAG_KEY: marks::TAG_BACKGROUND}}),
    )?;
    host.call("select.none", json!({}))?;
    host.call("layer.setProps", json!({"id": layer, "locked": true}))?;

    // Back to the layer the user was drawing on, or, when that was the old marks layer, the top one.
    let back = current.filter(|c| !old.contains(c)).or_else(|| {
        layers.iter().rev().filter(|l| l["parentId"].is_null()).filter_map(|l| l["id"].as_u64()).find(|id| !old.contains(id))
    });
    if let Some(id) = back {
        host.call("layer.setCurrent", json!({"id": id}))?;
    }

    let size = marks::PAGES_MM
        .iter()
        .find(|&&(_, w, h)| (w - w_mm).abs() <= PAGE_TOLERANCE_MM && (h - h_mm).abs() <= PAGE_TOLERANCE_MM)
        .map(|&(name, _, _)| name);
    let notice = match size {
        Some(name) => format!("Added registration marks for {} {name} page to artboard {number}.", if name == "A4" { "an" } else { "a" }),
        None => format!(
            "Added registration marks to artboard {number}, which is {w_mm:.1} × {h_mm:.1} mm: Brother's print and cut takes A4 and Letter pages."
        ),
    };
    let notice = if old.is_empty() { notice } else { format!("{notice} The old ones were removed.") };
    Ok((objects, notice))
}

/// Makes one path of `shapes` on the current layer → its id.
fn create(host: &mut impl Host, shapes: &[marks::Shape]) -> Result<u64, String> {
    host.call("path.create", json!({"d": marks::svg(shapes), "closed": true}))?["id"]
        .as_u64()
        .ok_or_else(|| "VectorCraft didn't say which path it made.".to_string())
}

/// An artboard's `[x0, y0, x1, y1]`.
fn rect(r: &Value) -> Option<[f64; 4]> {
    let a = r.as_array()?;
    let v = [a.first()?.as_f64()?, a.get(1)?.as_f64()?, a.get(2)?.as_f64()?, a.get(3)?.as_f64()?];
    (v.iter().all(|c| c.is_finite()) && v[0] < v[2] && v[1] < v[3]).then_some(v)
}

fn list(v: &Value) -> &[Value] {
    v.as_array().map_or(&[], Vec::as_slice)
}

// ---- the WebAssembly side ----

/// The manifest as a `vc_manifest` custom section, so the host reads it without running the module.
#[cfg(target_arch = "wasm32")]
#[unsafe(link_section = "vc_manifest")]
#[used]
static MANIFEST_SECTION: [u8; MANIFEST.len()] = bytes(MANIFEST);

#[cfg(target_arch = "wasm32")]
const fn bytes<const N: usize>(s: &str) -> [u8; N] {
    let (from, mut out, mut i) = (s.as_bytes(), [0u8; N], 0);
    while i < N {
        out[i] = from[i];
        i += 1;
    }
    out
}

#[cfg(target_arch = "wasm32")]
#[link(wasm_import_module = "env")]
unsafe extern "C" {
    fn vc_call(id: *const u8, id_len: u32, args: *const u8, args_len: u32) -> i32;
    fn vc_call_result(out: *mut u8, out_cap: u32) -> i32;
}

/// The host's command calls.
#[cfg(target_arch = "wasm32")]
struct Wasm;

#[cfg(target_arch = "wasm32")]
impl Host for Wasm {
    fn call(&mut self, id: &str, args: Value) -> Result<Value, String> {
        let args = serde_json::to_vec(&args).map_err(|e| e.to_string())?;
        // SAFETY: both blocks are live for the call and their lengths are theirs.
        let code = unsafe { vc_call(id.as_ptr(), id.len() as u32, args.as_ptr(), args.len() as u32) };
        if code != 0 {
            // The host has failed the run already, and its error says why.
            return Err(format!("{id} failed ({code})."));
        }
        let mut out = vec![0u8; 4096];
        // SAFETY: `out` is live and holds `out.len()` bytes.
        let mut len = unsafe { vc_call_result(out.as_mut_ptr(), out.len() as u32) };
        if len > out.len() as i32 {
            out = vec![0u8; len as usize];
            // SAFETY: as above.
            len = unsafe { vc_call_result(out.as_mut_ptr(), out.len() as u32) };
        }
        match usize::try_from(len) {
            Ok(n) if n <= out.len() => serde_json::from_slice(&out[..n]).map_err(|e| format!("{id} gave a result that isn't JSON: {e}.")),
            _ => Ok(Value::Null),
        }
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn vc_abi_version() -> u32 {
    1
}

/// `len << 32 | ptr` of the UTF-8 manifest JSON, for hosts that don't read the custom section.
#[unsafe(no_mangle)]
pub extern "C" fn vc_manifest() -> u64 {
    pack(MANIFEST.as_bytes())
}

/// A block of `size` bytes the host writes the input and the parameters into. Never freed: every
/// run gets a fresh instance.
#[unsafe(no_mangle)]
pub extern "C" fn vc_alloc(size: u32) -> u32 {
    let mut block = Vec::<u8>::with_capacity(size as usize);
    let ptr = block.as_mut_ptr();
    std::mem::forget(block);
    ptr as u32
}

/// Runs the filter: `input` holds the selected objects, `params` the parameters with `_context`.
/// Returns the output JSON as `len << 32 | ptr`, or a negative error code.
///
/// # Safety
/// The host guarantees both blocks came from `vc_alloc` and hold `*_len` bytes.
#[cfg(target_arch = "wasm32")]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn vc_run(input: *const u8, input_len: u32, params: *const u8, params_len: u32) -> i64 {
    // SAFETY: see the function's contract.
    let (input, params) = unsafe { (std::slice::from_raw_parts(input, input_len as usize), std::slice::from_raw_parts(params, params_len as usize)) };
    let Ok(bytes) = serde_json::to_vec(&run(input, params, &mut Wasm)) else { return -2 };
    pack(bytes.leak()) as i64
}

fn pack(bytes: &[u8]) -> u64 {
    ((bytes.len() as u64) << 32) | bytes.as_ptr() as u64
}

/// The manifest, for tests.
pub fn manifest() -> Value {
    serde_json::from_str(MANIFEST).unwrap_or(Value::Null)
}
