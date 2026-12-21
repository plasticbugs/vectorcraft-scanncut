"""Minimal FCM (Brother ScanNCut) writer, used to check the writer rules in FCM-FORMAT.md.

Geometry is given in millimetres, y down, origin at the top-left of the artboard. Each piece is a
list of subpaths; a subpath is (start, segments, closed) where a segment is ('L', (x, y)) or
('C', (x1, y1), (x2, y2), (x, y)).

    python3 -I tools/fcmwrite.py out.fcm                       # writes the built-in test sheet
    python3 -I tools/fcmwrite.py --print-and-cut A4 OUTDIR     # print-and-cut test: a PDF and two FCMs
"""
import math
import struct
import sys
import zlib

UNITS_PER_MM = 100  # FCM coordinates are 0.01 mm

# Path tool flags
PATH_OPEN = 0x0001
TOOL_CUT = 0x0002
TOOL_DRAW = 0x0004

# Header values copied from the known-good sample (Brother's Illustrator plug-in output)
CONTENT_ID = 400000002
GENERATOR = (b'1PLG', 0)
FILE_TYPE_CUT = 0x10
SEAM_ALLOWANCE = 2000
RESTRICTIONS = 0x0004  # PROHIBITION_OF_SEAM_ALLOWANCE_SETTING, on every normal piece
CLOSED_DIAMETER = 0x3F000000  # f32 0.5 in the rhinestone-diameter slot of closed paths; open paths write 0

# Print and cut, as CanvasWorkspace's print-and-cut file (fcmlib's one sample, A4) and the mark PDFs
# of Brother's Illustrator plug-in (A4 and Letter) agree. Not yet checked on a machine.
FILE_TYPE_PRINT_AND_CUT = 0x38
PAGES_MM = {'A4': (210, 297), 'Letter': (215.9, 279.4)}
PNC_INSET_MM = 3  # the cut area starts 3 mm inside the page's corner and is 6 mm smaller than the page
PNC_MARK_SIDE_MM = 12  # mark centres: 12 mm from the left, right and bottom edges,
PNC_MARK_TOP_MM = 14  # and 14 mm from the top
# The test sheet's two FCM headers: 1 as CanvasWorkspace's sample, 2 as this writer and the plug-in
PNC_HEADERS = {1: (b'#VCM', (b'1APP', 206)), 2: (b'#FCM', GENERATOR)}
PT_PER_MM = 72 / 25.4

# Thumbnail: 88x88 1-bit BMP, about 3.57 mm per pixel, mat origin at pixel (2, 3)
THUMB_W = THUMB_H = 88
THUMB_UNITS_PER_PX = 357
THUMB_ORIGIN_PX = (2, 3)


def write_fcm(pieces, artboard_mm, op=TOOL_CUT | TOOL_DRAW, marks=None, variant=b'#FCM', generator=GENERATOR):
    """The FCM file of `pieces`. With `marks`, the registration-mark centres in the pieces'
    coordinates, it is a print-and-cut file and `artboard_mm` is its cut area."""
    cut_w = round(artboard_mm[0] * UNITS_PER_MM)
    cut_h = round(artboard_mm[1] * UNITS_PER_MM)
    encoded = [encode_piece(p, op) for p in pieces]
    out = bytearray(variant + b'0100')
    out += u32(CONTENT_ID)
    out += var_header(thumbnail(pieces), generator, print_to_cut=marks is not None)
    out += u32(FILE_TYPE_CUT if marks is None else FILE_TYPE_PRINT_AND_CUT)
    out += u32(0) + u32(cut_w) + u32(cut_h) + u32(SEAM_ALLOWANCE)
    if marks is not None:
        out += u32(1) + u32(len(marks))  # 'needed', then the marks
        for x, y in marks:
            out += pt((round(x * UNITS_PER_MM), round(y * UNITS_PER_MM)))
    out += piece_table(encoded)
    return bytes(out)


def var_header(bmp, generator=GENERATOR, print_to_cut=False):
    v = bytearray(8)  # short name: 8 bytes, NUL padded
    for s in (' ', ' ', ' '):  # long name, author, copyright: u8 count + UTF-16LE
        units = s.encode('utf-16-le')
        v += bytes([len(units) // 2]) + units
    v += bytes([3, 3])  # thumbnail block size
    v += u32(len(bmp)) + bmp
    v += generator[0] + u32(generator[1])
    if print_to_cut:
        v += u32(1)
    return u32(len(v)) + v


def piece_table(encoded):
    out = bytearray(u32(len(encoded)))
    off = 0
    for e in encoded:
        out += u32(off)
        off += len(e)
    out += u32(off) + u32(len(encoded))
    for i in range(len(encoded)):
        out += struct.pack('<H', i)
    for e in encoded:
        out += e
    return out


def encode_piece(subpaths, op):
    pts = [to_units(p) for p in bbox_points(subpaths)]
    x0, x1 = min(p[0] for p in pts), max(p[0] for p in pts)
    y0, y1 = min(p[1] for p in pts), max(p[1] for p in pts)
    cx, cy = (x0 + x1) / 2, (y0 + y1) / 2
    local = lambda p: (round(p[0] * UNITS_PER_MM - cx), round(p[1] * UNITS_PER_MM - cy))
    out = bytearray(8)
    out += u32(math.ceil(x1 - x0)) + u32(math.ceil(y1 - y0))
    out += u32(1) + struct.pack('<6f', 1, 0, 0, 1, cx, cy)
    out += u32(0) + u32(0) + u32(RESTRICTIONS)
    out += u32(4) + u32(0)  # no label
    out += u32(len(subpaths))
    for start, segs, closed in subpaths:
        segs = list(segs)
        if closed and segs and segs[-1][-1] != start:
            segs.append(('L', start))  # closed paths end exactly on their start point
        tool = op | (0 if closed else PATH_OPEN)
        runs = []
        for s in segs:  # consecutive segments of one kind share a run
            if runs and runs[-1][0] == s[0]:
                runs[-1][1].append(s)
            else:
                runs.append((s[0], [s]))
        p = bytearray(u32(4) + u32(tool) + u32(len(runs)) + u32(0))
        p += u32(CLOSED_DIAMETER if closed else 0)
        p += pt(local(start))
        for kind, run in runs:
            p += u32(0 if kind == 'L' else 1) + u32(len(run))
            for s in run:
                for q in s[1:]:
                    p += pt(local(q))
        out += u32(len(p)) + p
    return bytes(out)


def bbox_points(subpaths):
    """Every point the piece's true bounding box passes through: anchors plus cubic extrema."""
    for start, segs, _ in subpaths:
        cur = start
        yield cur
        for s in segs:
            if s[0] == 'C':
                yield from cubic_extrema(cur, s[1], s[2], s[3])
            cur = s[-1]
            yield cur


def cubic_extrema(p0, p1, p2, p3):
    for i in (0, 1):
        a = -p0[i] + 3 * p1[i] - 3 * p2[i] + p3[i]
        b = 2 * (p0[i] - 2 * p1[i] + p2[i])
        c = p1[i] - p0[i]
        if abs(a) < 1e-12:
            ts = [-c / b] if abs(b) > 1e-12 else []
        else:
            d = b * b - 4 * a * c
            ts = [(-b + s * math.sqrt(d)) / (2 * a) for s in (1, -1)] if d >= 0 else []
        for t in ts:
            if 0 < t < 1:
                yield cubic_at(p0, p1, p2, p3, t)


def cubic_at(p0, p1, p2, p3, t):
    m = 1 - t
    return tuple(m**3 * p0[i] + 3 * m * m * t * p1[i] + 3 * m * t * t * p2[i] + t**3 * p3[i] for i in (0, 1))


def thumbnail(pieces):
    stride = ((THUMB_W + 31) // 32) * 4
    data_bytes = (THUMB_W + 7) // 8
    rows = [bytearray(b'\xff' * data_bytes + b'\0' * (stride - data_bytes)) for _ in range(THUMB_H)]

    def plot(x, y):
        if 0 <= x < THUMB_W and 0 <= y < THUMB_H:
            rows[y][x >> 3] &= ~(0x80 >> (x & 7))

    def px(p):
        return (round(p[0] * UNITS_PER_MM / THUMB_UNITS_PER_PX + THUMB_ORIGIN_PX[0]),
                round(p[1] * UNITS_PER_MM / THUMB_UNITS_PER_PX + THUMB_ORIGIN_PX[1]))

    for piece in pieces:
        for start, segs, closed in piece:
            cur = start
            for s in list(segs) + ([('L', start)] if closed else []):
                pts = [s[1]] if s[0] == 'L' else [cubic_at(cur, s[1], s[2], s[3], k / 12) for k in range(1, 13)]
                for q in pts:
                    line(px(cur), px(q), plot)
                    cur = q
    body = b''.join(bytes(r) for r in reversed(rows))  # bottom-up
    header = struct.pack('<2sIHHI', b'BM', 62 + len(body), 0, 0, 62)
    info = struct.pack('<IiiHHIIiiII', 40, THUMB_W, THUMB_H, 1, 1, 0, 0, 3780, 3780, 2, 2)
    palette = b'\x00\x00\x00\xff\xff\xff\xff\xff'
    return header + info + palette + body


def line(a, b, plot):
    (x0, y0), (x1, y1) = a, b
    dx, dy = abs(x1 - x0), -abs(y1 - y0)
    sx, sy = (1 if x0 < x1 else -1), (1 if y0 < y1 else -1)
    err = dx + dy
    while True:
        plot(x0, y0)
        if (x0, y0) == (x1, y1):
            return
        e2 = 2 * err
        if e2 >= dy:
            err += dy
            x0 += sx
        if e2 <= dx:
            err += dx
            y0 += sy


def to_units(p):
    return (p[0] * UNITS_PER_MM, p[1] * UNITS_PER_MM)


def u32(v):
    return struct.pack('<I', v)


def pt(p):
    return struct.pack('<ii', *p)


def circle(cx, cy, r):
    k = 0.5522847498 * r
    return ((cx + r, cy), [
        ('C', (cx + r, cy + k), (cx + k, cy + r), (cx, cy + r)),
        ('C', (cx - k, cy + r), (cx - r, cy + k), (cx - r, cy)),
        ('C', (cx - r, cy - k), (cx - k, cy - r), (cx, cy - r)),
        ('C', (cx + k, cy - r), (cx + r, cy - k), (cx + r, cy)),
    ], True)


def test_sheet():
    """Six shapes on a 150 x 150 mm artboard, one per writer rule worth checking on the machine."""
    rect = [((10, 10), [('L', (50, 10)), ('L', (50, 40)), ('L', (10, 40))], True)]
    disc = [circle(80, 25, 15)]
    ring = [circle(125, 25, 15), circle(125, 25, 7)]  # one piece, two subpaths: a washer
    d_shape = [((10, 60), [('L', (30, 60)), ('C', (52, 60), (52, 100), (30, 100)), ('L', (10, 100))], True)]
    zigzag = [((65, 100), [('L', (75, 60)), ('L', (85, 100)), ('L', (95, 60)), ('L', (105, 100))], False)]
    s_curve = [((115, 100), [('C', (150, 100), (110, 60), (140, 60))], False)]
    return [rect, disc, ring, d_shape, zigzag, s_curve]


def pnc_marks(page_mm):
    """Registration-mark centres on the page, clockwise from the top left, as Brother places them."""
    w, h = page_mm
    s, t = PNC_MARK_SIDE_MM, PNC_MARK_TOP_MM
    return [(s, t), (w - s, t), (w - s, h - s), (s, h - s)]


def pnc_test_shapes(page_mm):
    """The print-and-cut test's cut lines on the page: a 25 mm square inside each corner, to show an
    offset, a rotation or a scale error, and a 50 mm circle in the middle."""
    w, h = page_mm
    square = lambda x, y: [((x, y), [('L', (x + 25, y)), ('L', (x + 25, y + 25)), ('L', (x, y + 25))], True)]
    return [square(30, 35), square(w - 55, 35), square(w - 55, h - 60), square(30, h - 60), [circle(w / 2, h / 2, 25)]]


def moved(piece, dx, dy):
    mv = lambda p: (p[0] + dx, p[1] + dy)
    return [(mv(start), [(s[0], *map(mv, s[1:])) for s in segs], closed) for start, segs, closed in piece]


def write_pnc_test_sheet(page_name, outdir):
    """pnc-test-<page>.pdf to print, and pnc-test-<page>-1.fcm and -2.fcm to cut it with."""
    page = PAGES_MM[page_name]
    shapes, marks = pnc_test_shapes(page), pnc_marks(page)
    i = PNC_INSET_MM
    area = (page[0] - 2 * i, page[1] - 2 * i)
    pieces = [moved(p, -i, -i) for p in shapes]
    fcm_marks = [(x - i, y - i) for x, y in marks]
    stem = f'{outdir}/pnc-test-{page_name.lower()}'
    for n, (variant, generator) in PNC_HEADERS.items():
        with open(f'{stem}-{n}.fcm', 'wb') as fh:
            fh.write(write_fcm(pieces, area, TOOL_CUT, fcm_marks, variant, generator))
    with open(f'{stem}.pdf', 'wb') as fh:
        fh.write(pnc_pdf(page, page_name, shapes, marks))


def pnc_pdf(page_mm, page_name, shapes, marks):
    """The page to print: the registration marks, and along every cut line a guide that shows how
    far the cut landed from it: a black line on it, a dark band to 0.5 mm, a light one to 1.5 mm."""
    w, h = page_mm
    ops = [f'q {PT_PER_MM:.6f} 0 0 {-PT_PER_MM:.6f} 0 {h * PT_PER_MM:.4f} cm 1 J 1 j']  # mm, y down
    for width, grey in ((3, 0.85), (1, 0.6), (0.15, 0)):
        ops.append(f'{grey} G {width} w')
        ops += [pdf_path(piece) + ' S' for piece in shapes]
    ops += [pdf_mark(x, y) for x, y in marks]
    x0, ruler_y = w / 2 - 50, 190
    ops.append(f'0 G 0.3 w {x0:.3f} {ruler_y} m {x0 + 100:.3f} {ruler_y} l S')
    for k in range(11):
        tick = 5 if k in (0, 5, 10) else 3
        ops.append(f'{x0 + 10 * k:.3f} {ruler_y} m {x0 + 10 * k:.3f} {ruler_y - tick} l S')
    lines = [
        (80, 5, f'ScanNCut print-and-cut test ({page_name})'),
        (90, 3.5, '1. Print this page at Actual size (100%): no scaling, no fit to page.'),
        (96, 3.5, '2. Check that the bar below measures exactly 100 mm.'),
        (102, 3.5, '3. Put it on the mat the right way up (bars above the marks at the top).'),
        (ruler_y + 7, 3.5, '100 mm'),
        (212, 3.5, 'Every cut should run along a black line. In the dark grey band it is'),
        (218, 3.5, 'within 0.5 mm of it, in the light grey band within 1.5 mm.'),
    ]
    ops.append('0 g')
    for y, size, text in lines:
        x = w / 2 - 6 if text == '100 mm' else 30
        text = text.replace('\\', '\\\\').replace('(', '\\(').replace(')', '\\)')
        ops.append(f'BT /F1 {size} Tf 1 0 0 -1 {x:.3f} {y} Tm ({text}) Tj ET')  # upright in y-down space
    ops.append('Q')
    return pdf_document(page_mm, '\n'.join(ops))


def pdf_mark(cx, cy):
    """Brother's registration mark centred on (cx, cy): a bullseye of 1 mm bands (a dot of radius 1,
    rings from 2 to 3 and 4 to 5 mm), a 10 x 1 mm bar 1 mm above it, all on a white 16 x 18 mm box."""
    ops = [f'1 g {cx - 8:.3f} {cy - 10:.3f} 16 18 re f 0 g', pdf_path([circle(cx, cy, 1)]) + ' f']
    for r0, r1 in ((2, 3), (4, 5)):
        ops.append(pdf_path([circle(cx, cy, r1), circle(cx, cy, r0)]) + ' f*')
    ops.append(f'{cx - 5:.3f} {cy - 7:.3f} 10 1 re f')
    return '\n'.join(ops)


def pdf_path(piece):
    f = lambda *ps: ' '.join(f'{v:.3f}' for p in ps for v in p)
    ops = []
    for start, segs, closed in piece:
        ops.append(f(start) + ' m')
        ops += [f(s[1]) + ' l' if s[0] == 'L' else f(*s[1:]) + ' c' for s in segs]
        if closed:
            ops.append('h')
    return ' '.join(ops)


def pdf_document(page_mm, content):
    w, h = (v * PT_PER_MM for v in page_mm)
    stream = zlib.compress(content.encode('latin-1'))
    objs = [
        b'<< /Type /Catalog /Pages 2 0 R >>',
        b'<< /Type /Pages /Kids [3 0 R] /Count 1 >>',
        f'<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {w:.3f} {h:.3f}] '
        f'/Resources << /Font << /F1 5 0 R >> >> /Contents 4 0 R >>'.encode(),
        b'<< /Length %d /Filter /FlateDecode >>\nstream\n' % len(stream) + stream + b'\nendstream',
        b'<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>',
    ]
    out = bytearray(b'%PDF-1.4\n%\xe2\xe3\xcf\xd3\n')
    offsets = []
    for n, body in enumerate(objs, 1):
        offsets.append(len(out))
        out += b'%d 0 obj\n' % n + body + b'\nendobj\n'
    xref = len(out)
    out += b'xref\n0 %d\n0000000000 65535 f \n' % (len(objs) + 1)
    out += b''.join(b'%010d 00000 n \n' % off for off in offsets)
    out += b'trailer\n<< /Size %d /Root 1 0 R >>\nstartxref\n%d\n%%%%EOF\n' % (len(objs) + 1, xref)
    return bytes(out)


if __name__ == '__main__':
    if sys.argv[1] == '--print-and-cut':
        write_pnc_test_sheet(sys.argv[2], sys.argv[3])
    else:
        with open(sys.argv[1], 'wb') as fh:
            fh.write(write_fcm(test_sheet(), (150, 150)))
