# VectorCraft → ScanNCut

Cut your [VectorCraft](https://github.com/storytold/vectorcraft) designs on a Brother ScanNCut.

This is a plug-in that adds **ScanNCut FCM** to VectorCraft's export formats. It saves the paths in
your drawing as an `.fcm` file, the cut-file format ScanNCut machines and CanvasWorkspace open. It
works in the VectorCraft desktop app and in the browser version.

A second, optional plug-in adds Brother's registration marks to a page, for
[print and cut](#print-and-cut): print your design, and the machine cuts around it.

![The ScanNCut FCM export options](docs/images/3-export-options.png)

## Installation guide (for dummies like me!)

You only need to do this once.

### 1. Get VectorCraft

Download VectorCraft from [getartcraft.com](https://getartcraft.com/apps/vectorcraft) or its
[releases page](https://github.com/storytold/vectorcraft/releases), and install it. You need
**version 0.16 or newer**. To check, look in VectorCraft's About window.

### 2. Download the plug-in

Download **[scanncut-fcm.wasm](https://github.com/plasticbugs/vectorcraft-scanncut/raw/main/vectorcraft-fcm/dist/scanncut-fcm.wasm)**.
It's one small file (about 150 KB). Remember where you saved it, probably your Downloads folder.

### 3. Install it in VectorCraft

1. Open VectorCraft.
2. Choose **File › Open…**
3. Pick the `scanncut-fcm.wasm` file you downloaded and click **Open**.

That's it. VectorCraft installs the plug-in instead of opening it as a drawing. The desktop app
remembers it, so you won't need to install it again. In the browser version, if it's gone after
you reload the page, open the file again.

## Cutting a design

### 1. Get your design ready

- **Put it in the top-left corner of the artboard.** The artboard's top-left corner becomes the
  top-left corner of the mat, and sizes come out exactly as drawn: 1 inch in VectorCraft is 1 inch
  on the mat.
- **Turn text into shapes.** Select the text and choose **Type › Create Outlines**. Text that isn't
  outlined is skipped.
- **Delete anything you don't want cut.** Every visible path is cut, including a background
  rectangle, whatever its colour. Hide a layer to leave its contents out.

### 2. Export

1. Choose **File › Export › Export As…**

   ![File › Export › Export As…](docs/images/1-export-menu.png)

2. Set **Format** to **ScanNCut FCM**, then click **Export…** and choose a name and folder.

   ![Choosing ScanNCut FCM in the Format list](docs/images/2-export-format.png)

3. Pick your options (the defaults are fine for most designs) and click **Export**.

   | Option   | What it means                                                                          |
   | -------- | -------------------------------------------------------------------------------------- |
   | Mat      | The mat you'll use: 12 x 12 in or 12 x 24 in                                           |
   | Lines    | **Cut or draw:** you choose on the machine. **Cut only** / **Draw only:** every line does that |
   | Pieces   | **Groups stay together:** each group moves as one piece on the machine. **Every path separately:** each shape is its own piece |
   | Artboard | Which artboard's top-left corner is the mat's corner (1 is the first)                   |

If anything was left out, VectorCraft shows a list of warnings after the export, saying what was
skipped and how to fix it.

### 3. Send it to the machine

Copy the `.fcm` file to a USB stick and open it on your ScanNCut. Or import it into CanvasWorkspace
and send it from there.

## Print and cut

Print your design on paper or sticker sheets, and the machine cuts around the printed shapes. The
machine finds four registration marks printed in the corners of the page and lines the cuts up
with them. Only the ScanNCut **DX** machines do print and cut.

### Install the registration marks plug-in

You need VectorCraft **0.25.1 or newer** for this one.

1. Download **[scanncut-registration-marks.wasm](https://github.com/plasticbugs/vectorcraft-scanncut/raw/main/vectorcraft-fcm/dist/scanncut-registration-marks.wasm)**
   (about 120 KB).
2. In VectorCraft, choose **File › Open…** and pick it, as with the first plug-in.
3. VectorCraft asks whether to let it read and change your document and run commands in it, since it
   adds a layer of its own. Click **OK**.

### Make a print-and-cut page

1. **Make the artboard an A4 or Letter page**, the paper you'll print on.
2. **Draw your design on it**, with the cut lines on top of the art they cut around. Keep clear of
   the corners and of the 3 mm next to the edges of the page.
3. Choose **Object › Plug-ins › ScanNCut Registration Marks**. The marks go in the corners of the
   page, on a locked layer of their own named *ScanNCut registration marks*. Run it again if you
   change the page: it replaces the old marks.
4. **Print the page at 100%** ("Actual size", no "Fit to page"). Cut lines are cut whatever their
   colour, so give them no stroke if you don't want them printed.
5. **Export it as ScanNCut FCM**, as above. With the marks in the document, the file is a
   print-and-cut file for that page: the marks aren't cut, and the page is the artboard the marks
   are on. The export warns you if a mark was moved or art is in a corner.
6. Put the printed page on the mat and open the file on the machine. It scans the page, finds the
   marks and cuts.

To make an ordinary cut file again, hide or delete the *ScanNCut registration marks* layer.

## Troubleshooting

| Problem                                   | Fix                                                                          |
| ----------------------------------------- | ---------------------------------------------------------------------------- |
| **ScanNCut FCM** isn't in the Format list | Install the plug-in (step 3 above), and check VectorCraft is 0.16 or newer    |
| Text didn't come out                      | Outline it first: **Type › Create Outlines**                                  |
| A big rectangle around everything got cut | That's the background shape: delete it, or hide its layer                    |
| Effects like Roughen or Warp were ignored | Apply them first: **Object › Expand Appearance**                              |
| Blends or repeats are missing             | Expand them first: **Object › Expand…**                                      |
| Part of the design hangs off the mat      | Move it inside the artboard's top-left area, or pick the 12 x 24 in mat      |
| **ScanNCut Registration Marks** isn't in **Object › Plug-ins** | Install it (see [Print and cut](#print-and-cut)), with VectorCraft 0.25.1 or newer |
| The export says it needs four registration marks | Run **Object › Plug-ins › ScanNCut Registration Marks** again |
| The machine can't find the marks          | Print at 100%, keep the corners clear, and use the page size the marks were made for |

## What's in this repository

| Path                | What it is                                                                     |
| ------------------- | ------------------------------------------------------------------------------ |
| `vectorcraft-fcm/`  | The plug-in's source code (Rust, built to WebAssembly) and its tests          |
| `FCM-FORMAT.md`     | A description of the FCM file format, enough to write files the machine cuts  |
| `tools/`            | `fcmdump.py` (reads an FCM file and draws it as SVG) and `fcmwrite.py` (a small reference writer) |
| `samples/`          | Test sheets made by the writer and by the plug-in                              |

Building it yourself is covered in [`vectorcraft-fcm/README.md`](vectorcraft-fcm/README.md).

## Credits and notes

The file format was worked out with the help of [fcmlib](https://github.com/justjanne/fcmlib) by
Janne Mareike Koschinski, a Rust library used as a reference only (no code is copied), and checked
against real files.

Not affiliated with or endorsed by Brother. Brother and ScanNCut are trademarks of Brother
Industries, Ltd.

[MIT License](LICENSE)
