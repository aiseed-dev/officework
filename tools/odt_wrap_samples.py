#!/usr/bin/env python3
"""Make odt files that show how LibreOffice wraps text around floating frames and shapes, and
measure the PDFs LibreOffice and officework make of them.

    python3 tools/odt_wrap_samples.py make OUTDIR
        # writes <name>.odt for every case and cases.json
    soffice -env:UserInstallation=file://PROFILE --headless --convert-to pdf --outdir OUTDIR/lo OUTDIR/*.odt
    for f in OUTDIR/*.odt; do cargo run -q -p paper --example odt_pdf -- $f OUTDIR/ow/$(basename $f .odt).pdf; done
    python3 tools/odt_wrap_samples.py measure OUTDIR lo|ow [name-prefix]
        # per case: the object's rectangle and, per text line, the baseline and the x-segments
    python3 tools/odt_wrap_samples.py compare OUTDIR
        # per case: whether the lines of the two PDFs agree (same text rows, same x, y within 1.5 pt)

Page: A4, margins 20 mm (56.7 pt), so the column runs from x = 56.7 to x = 538.6 pt. The text is
12 pt Liberation Serif, Latin, in one paragraph `P` that holds the anchor of the object. A
marker paragraph comes before it. The object is 40 mm x 30 mm, 60 mm from the left edge of the
column and 5 mm below the top of the paragraph (page anchored: 80 mm and 100 mm from the page's
edges). Uses pdfplumber (the .venv of the project) when measuring.
"""
import base64
import json
import struct
import sys
import zipfile
import zlib
from pathlib import Path

TEXT = ("The quick brown fox jumps over the lazy dog while the five boxing wizards jump quickly "
        "and a mad boxer shot a quick, gloved jab to the jaw of his dizzy opponent. ") * 5


def png(w, h):
    raw = b"".join(b"\x00" + b"\x20\x40\xc0" * w for _ in range(h))

    def chunk(t, d):
        c = struct.pack(">I", len(d)) + t + d
        return c + struct.pack(">I", zlib.crc32(t + d) & 0xFFFFFFFF)

    return (b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", struct.pack(">IIBBBBB", w, h, 8, 2, 0, 0, 0))
            + chunk(b"IDAT", zlib.compress(raw)) + chunk(b"IEND", b""))


NS = ('xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" '
      'xmlns:style="urn:oasis:names:tc:opendocument:xmlns:style:1.0" '
      'xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0" '
      'xmlns:draw="urn:oasis:names:tc:opendocument:xmlns:drawing:1.0" '
      'xmlns:fo="urn:oasis:names:tc:opendocument:xmlns:xsl-fo-compatible:1.0" '
      'xmlns:svg="urn:oasis:names:tc:opendocument:xmlns:svg-compatible:1.0" '
      'xmlns:xlink="http://www.w3.org/1999/xlink" xmlns:loext="urn:org:documentfoundation:names:experimental:office:xmlns:loext:1.0"')

STYLES = f'''<?xml version="1.0" encoding="UTF-8"?>
<office:document-styles {NS} office:version="1.3">
<office:styles>
<style:default-style style:family="paragraph"><style:paragraph-properties fo:margin-top="0mm" fo:margin-bottom="0mm"/></style:default-style>
<style:style style:name="Standard" style:family="paragraph"><style:text-properties style:font-name="Liberation Serif" fo:font-size="12pt"/></style:style>
</office:styles>
<office:automatic-styles>
<style:page-layout style:name="pm1"><style:page-layout-properties fo:page-width="210mm" fo:page-height="297mm" fo:margin-top="20mm" fo:margin-bottom="20mm" fo:margin-left="20mm" fo:margin-right="20mm"/></style:page-layout>
</office:automatic-styles>
<office:master-styles><style:master-page style:name="Standard" style:page-layout-name="pm1"/></office:master-styles>
</office:document-styles>'''

MANIFEST = '''<?xml version="1.0" encoding="UTF-8"?>
<manifest:manifest xmlns:manifest="urn:oasis:names:tc:opendocument:xmlns:manifest:1.0" manifest:version="1.3">
<manifest:file-entry manifest:full-path="/" manifest:media-type="application/vnd.oasis.opendocument.text"/>
<manifest:file-entry manifest:full-path="content.xml" manifest:media-type="text/xml"/>
<manifest:file-entry manifest:full-path="styles.xml" manifest:media-type="text/xml"/>
<manifest:file-entry manifest:full-path="Pictures/p.png" manifest:media-type="image/png"/>
</manifest:manifest>'''


def content(c):
    """content.xml of a case: dict with kind (pic|shape), wrap, anchor (paragraph|page|char), margin (mm),
    contour, hpos/hrel/vpos/vrel overrides."""
    m = c.get("margin", 0)
    gs = [f'style:wrap="{c["wrap"]}"']
    if c["wrap"] in ("run-through",):
        gs.append('style:run-through="foreground"')
    if c.get("contour"):
        gs.append('style:wrap-contour="true" style:wrap-contour-mode="outside"')
    if c.get("npw") is not None:
        gs.append(f'style:number-wrapped-paragraphs="{c["npw"]}"')
    page = c.get("anchor") == "page"
    hrel = c.get("hrel", "page" if page else "paragraph")
    vrel = c.get("vrel", "page" if page else "paragraph")
    gs.append(f'style:horizontal-pos="{c.get("hpos", "from-left")}" style:horizontal-rel="{hrel}"')
    gs.append(f'style:vertical-pos="{c.get("vpos", "from-top")}" style:vertical-rel="{vrel}"')
    gs.append(f'fo:margin-left="{m}mm" fo:margin-right="{m}mm" fo:margin-top="{m}mm" fo:margin-bottom="{m}mm"')
    gs.append('fo:padding="0mm" fo:border="none"')
    if c["kind"] == "shape":
        fam = ('<style:style style:name="gr1" style:family="graphic"><style:graphic-properties '
               + " ".join(gs) + ' draw:fill="solid" draw:fill-color="#2040c0" draw:stroke="none"/></style:style>')
    else:
        fam = ('<style:style style:name="fr1" style:family="graphic"><style:graphic-properties '
               + " ".join(gs) + '/></style:style>')
    if page:
        x, y = c.get("x", 80), c.get("y", 100)
        at = 'text:anchor-type="page" text:anchor-page-number="1"'
    else:
        x, y = c.get("x", 60), c.get("y", 5)
        at = f'text:anchor-type="{c.get("anchor", "paragraph")}"'
    geom = f'svg:x="{x}mm" svg:y="{y}mm" svg:width="40mm" svg:height="{c.get("h", 30)}mm"'
    if c["kind"] == "shape":
        obj = f'<draw:rect draw:style-name="gr1" draw:z-index="0" {at} {geom}/>'
    else:
        obj = (f'<draw:frame draw:style-name="fr1" draw:name="f" draw:z-index="0" {at} {geom}>'
               '<draw:image xlink:href="Pictures/p.png" xlink:type="simple" xlink:show="embed" xlink:actuate="onLoad"/></draw:frame>')
    pre = c.get("pre", 3)
    return (f'<?xml version="1.0" encoding="UTF-8"?><office:document-content {NS} office:version="1.3">'
            f'<office:automatic-styles>{fam}</office:automatic-styles><office:body><office:text>'
            + "".join(f'<text:p text:style-name="Standard">Before {i}.</text:p>' for i in range(pre))
            + f'<text:p text:style-name="Standard">{obj}{TEXT[:c.get("chars", 10**6)]}</text:p>'
            + f'<text:p text:style-name="Standard">After. {TEXT[:300]}</text:p>'
            '</office:text></office:body></office:document-content>')


def cases():
    cs = []
    for kind in ("pic", "shape"):
        for wrap in ("parallel", "left", "right", "dynamic", "biggest", "none", "run-through"):
            for m in (0, 3):
                cs.append(dict(name=f"{kind}_{wrap}_m{m}", kind=kind, wrap=wrap, margin=m))
        for wrap in ("parallel", "none", "run-through", "left"):
            cs.append(dict(name=f"{kind}_{wrap}_page", kind=kind, wrap=wrap, anchor="page"))
        cs.append(dict(name=f"{kind}_parallel_col_wide", kind=kind, wrap="parallel", x=30, y=5, hrel="paragraph-content"))
    for x in (20, 30, 70, 100, 130):
        cs.append(dict(name=f"pic_dynamic_x{x}", kind="pic", wrap="dynamic", x=x))
    for wrap in ("parallel", "none", "left", "dynamic"):
        # a short paragraph and a tall object: the paragraph after it wraps too
        cs.append(dict(name=f"pic_{wrap}_tall", kind="pic", wrap=wrap, h=70, chars=120))
        cs.append(dict(name=f"shape_{wrap}_tall_m3", kind="shape", wrap=wrap, h=70, chars=120, margin=3))
    cs.append(dict(name="pic_parallel_page_content", kind="pic", wrap="parallel", x=100, y=40, hrel="page-content", vrel="page-content"))
    cs.append(dict(name="pic_parallel_cen", kind="pic", wrap="parallel", hpos="center", hrel="paragraph"))
    cs.append(dict(name="pic_parallel_right", kind="pic", wrap="parallel", hpos="right", hrel="paragraph"))
    cs.append(dict(name="pic_parallel_vmid", kind="pic", wrap="parallel", vpos="middle", vrel="paragraph"))
    cs.append(dict(name="pic_parallel_contour", kind="pic", wrap="parallel", contour=True))
    cs.append(dict(name="pic_parallel_npw1", kind="pic", wrap="parallel", npw=1))
    cs.append(dict(name="pic_parallel_up", kind="pic", wrap="parallel", y=-8))
    cs.append(dict(name="pic_parallel_x0", kind="pic", wrap="parallel", x=0))
    cs.append(dict(name="pic_parallel_xr", kind="pic", wrap="parallel", x=140))
    cs.append(dict(name="pic_parallel_bottom", kind="pic", wrap="parallel", pre=40))
    cs.append(dict(name="pic_none_bottom", kind="pic", wrap="none", pre=40))
    # round 2: vertical alignment in the paragraph, for paragraphs of different heights
    for vpos in ("top", "middle", "bottom"):
        for vrel in ("paragraph", "paragraph-content"):
            for chars in (150, 400, 900):
                cs.append(dict(name=f"pic_valign_{vpos}_{vrel}_{chars}", kind="pic", wrap="parallel", vpos=vpos, vrel=vrel, chars=chars))
    # round 2: an object that does not fit above the bottom margin
    for wrap in ("parallel", "none"):
        for pre in (36, 38, 40, 42, 44):
            for h in (30, 60):
                cs.append(dict(name=f"pic_{wrap}_low_p{pre}_h{h}", kind="pic", wrap=wrap, pre=pre, h=h, chars=300))
    return cs


def make(out):
    out = Path(out)
    out.mkdir(parents=True, exist_ok=True)
    cs = cases()
    for c in cs:
        with zipfile.ZipFile(out / f"{c['name']}.odt", "w") as z:
            z.writestr(zipfile.ZipInfo("mimetype"), "application/vnd.oasis.opendocument.text")
            z.writestr("META-INF/manifest.xml", MANIFEST)
            z.writestr("styles.xml", STYLES)
            z.writestr("content.xml", content(c))
            z.writestr("Pictures/p.png", png(40, 30))
    (out / "cases.json").write_text(json.dumps(cs, indent=1))
    print(len(cs), "cases in", out)


def lines_of(pg, split=8.0):
    chars = [c for c in pg.chars if c["text"].strip()]
    chars.sort(key=lambda c: (round(c["bottom"], 0), c["x0"]))
    rows = []
    for c in chars:
        if rows and abs(rows[-1][0] - c["bottom"]) < 2.0:
            rows[-1][1].append(c)
        else:
            rows.append([c["bottom"], [c]])
    res = []
    for b, cs in rows:
        cs.sort(key=lambda c: c["x0"])
        segs = []
        for c in cs:
            if segs and c["x0"] - segs[-1][1] <= split:
                segs[-1][1] = c["x1"]
                segs[-1][2] += c["text"]
            else:
                segs.append([c["x0"], c["x1"], c["text"]])
        res.append((b, segs))
    return res


def objects_of(pg):
    """The picture and the filled rectangle, (x0, top, x1, bottom) in pt."""
    out = [(i["x0"], i["top"], i["x1"], i["bottom"]) for i in pg.images]
    for r in list(pg.rects) + list(pg.curves):
        col = r.get("non_stroking_color")
        if r.get("fill") and col and tuple(col) not in ((1,), (1, 1, 1), (1.0,)) and r["width"] < 400:
            out.append((r["x0"], r["top"], r["x1"], r["bottom"]))
    return out


def load(out, which):
    import pdfplumber
    d = {}
    for c in json.loads((Path(out) / "cases.json").read_text()):
        f = Path(out) / which / f"{c['name']}.pdf"
        if not f.exists():
            continue
        with pdfplumber.open(f) as p:
            d[c["name"]] = [(objects_of(pg), lines_of(pg)) for pg in p.pages]
    return d


def measure(out, which, prefix=""):
    for name, pages in load(out, which).items():
        if not name.startswith(prefix):
            continue
        print("==", name)
        for n, (objs, lines) in enumerate(pages):
            print(" page", n, "objects", [tuple(round(v, 1) for v in o) for o in objs])
            for b, segs in lines[:40]:
                print("   %.1f" % b, [(round(a, 1), round(e, 1), len(t)) for a, e, t in segs])


def compare(out):
    lo, ow = load(out, "lo"), load(out, "ow")
    good = 0
    for name in lo:
        if name not in ow:
            print("no ow", name)
            continue
        ok = len(lo[name]) == len(ow[name])
        why = ""
        for (ob_a, la), (ob_b, lb) in zip(lo[name], ow[name]):
            # the picture and the filled shape: same count, and every edge within 1.5 pt
            if len(ob_a) != len(ob_b) or any(abs(p - q) > 1.5 for a, b in zip(sorted(ob_a), sorted(ob_b)) for p, q in zip(a, b)):
                ok, why = False, f"objects {[tuple(round(v, 1) for v in o) for o in ob_a]} / {[tuple(round(v, 1) for v in o) for o in ob_b]}"
                break
            if len(la) != len(lb):
                ok, why = False, f"{len(la)} vs {len(lb)} rows"
                break
            for (ya, sa), (yb, sb) in zip(la, lb):
                if abs(ya - yb) > 1.5 or len(sa) != len(sb) or any(abs(p[0] - q[0]) > 1.5 or abs(p[1] - q[1]) > 3 for p, q in zip(sa, sb)):
                    ok, why = False, f"row {ya:.1f}/{yb:.1f} {[round(p[0]) for p in sa]}/{[round(q[0]) for q in sb]}"
                    break
            if not ok:
                break
        good += ok
        if not ok:
            print("DIFF", name, why)
    print("same", good, "of", len(lo))


if __name__ == "__main__":
    a = sys.argv[1:]
    if a[:1] == ["make"]:
        make(a[1])
    elif a[:1] == ["measure"]:
        measure(a[1], a[2], a[3] if len(a) > 3 else "")
    elif a[:1] == ["compare"]:
        compare(a[1])
    else:
        print(__doc__)
