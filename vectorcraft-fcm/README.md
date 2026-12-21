# ScanNCut FCM plug-in: developer notes

A VectorCraft exporter plug-in (WebAssembly plug-in ABI v1) that writes Brother ScanNCut cut files,
and a filter plug-in (`marks/`) that adds Brother's print-and-cut registration marks to a page.
Installing and using it is covered in the [main README](../README.md); the file format is described in
[`FCM-FORMAT.md`](../FCM-FORMAT.md).

## Layout

| File               | What it does                                                                  |
| ------------------ | ----------------------------------------------------------------------------- |
| `src/lib.rs`       | Manifest, ABI exports (`vc_manifest`, `vc_alloc`, `vc_run`), options, warnings |
| `src/document.rs`  | VectorCraft's native document JSON → the pieces to cut, and what was skipped  |
| `src/fcm.rs`       | The FCM encoder                                                               |
| `src/thumbnail.rs` | The file's 88 × 88 preview of the mat                                         |
| `src/geom.rs`      | Subpaths, affine maps, exact curve bounds                                     |
| `src/marks.rs`     | The registration marks: where they go, their shapes, the tag that finds them   |
| `src/print_and_cut.rs` | The page, cut area and alignment data of a document with marks            |
| `tests/export.rs`  | Exports test documents and reads the bytes back with an independent reader     |
| `marks/src/lib.rs` | The marks filter: draws `src/marks.rs`'s marks through command calls          |
| `marks/tests/filter.rs` | Runs the filter against a stand-in for VectorCraft's commands, then exports the result |
| `host-check/`      | Runs the built exporter through VectorCraft's own plug-in host                |

## Build and test

```sh
rustup target add wasm32-unknown-unknown
./build.sh            # dist/scanncut-fcm.wasm and dist/scanncut-registration-marks.wasm
cargo test
(cd marks && cargo test)
```

`host-check/` loads the built plug-in with VectorCraft's own host, the same manifest checks,
sandbox and budgets the app uses, and runs it as Export As does. It needs a VectorCraft checkout at
`../../vectorcraft`:

```sh
cd host-check
cargo run --release -- ../dist/scanncut-fcm.wasm DOC.vectorcraft OUT.fcm '{"mat": "12 x 24 in"}'
```

`../tools/fcmdump.py FILE.fcm OUTDIR` dumps any FCM file and draws it as SVG.

## Behaviour

- **Placement:** the chosen artboard's top-left corner is the top-left corner of the mat's cutting
  area, at 1:1. The file records the mat's cutting area, as CanvasWorkspace does (29667 × 29880 or
  29667 × 60360, in 0.01 mm).
- **Pieces:** each top-level object is a piece, or each path and compound path with *Every path
  separately*. Sublayers split into pieces like layers.
- **What's cut:** paths, compound paths, groups, Intertwine groups and symbol instances (placed by
  their transform), whatever their paint.
- **What's skipped, each with a warning:** type, images, blends, envelopes, meshes, repeats,
  placed documents, dimensions, and clipping paths (the clipped art is cut whole). Hidden objects,
  guides and template layers are skipped silently. Non-printing layers are skipped with a warning.
- **Live effects:** shape-changing ones (`distort.*`, `warp.*`, `path.*`, `threeD.*`, plug-in
  effects, Round Corners, Scribble) are reported, since the plug-in gets the paths without them.
- **Print and cut:** objects whose data (`object.setProps` `data`) has `scanncut` =
  `registration-mark` are marks: each one's centre (the middle of its curved outlines) is read from
  the document, and `registration-mark-background` objects are left out. With four marks, one in
  each quarter of one artboard, the file is a print-and-cut file for that page: the cut area is the
  artboard less 3 mm on every side, its origin 3 mm inside the artboard's corner, and the header is
  the one Brother's own print-and-cut file has (`#VCM`, `1APP` v206, `print_to_cut` 1, file type
  `0x38`). Warnings: a mark more than 1 mm from where Brother puts it, a page other than A4 or
  Letter, art in a mark's white box or past the cut area, the 12 x 24 in mat. Images aren't
  reported (they're the print). Any other number of marks is an error.

## The marks filter

`marks/` is a filter (plug-in API level 3, so VectorCraft 0.25.1 or newer) with the permissions
`doc.read`, `doc.write` and `commands`, which VectorCraft asks the user to approve when it is
installed. It has no parameters, so **Object › Plug-ins › ScanNCut Registration Marks** runs it at
once, with or without a selection. It reads the artboards and layers (`context`), then through
command calls: makes a layer *ScanNCut registration marks* above all others, deletes any older
top-level layer of that name, draws each corner's white box and mark with `path.create`, sends them
to that layer and brings the marks to the front (so Draw Behind, Draw Inside and isolation mode
can't misplace them), paints them, tags them, locks the layer and makes the user's layer current
again. Every selected object is returned as it was. The whole run is one undo step, and a failing
call fails all of it.

`marks/tests/filter.rs` checks each call against what VectorCraft 0.25.1 does with it (read from its
source; its path data parsed with kurbo 0.13.1, which `path.create` uses), and exports the result
with the exporter. `host-check/` builds against an older checkout and can't run the filter.
