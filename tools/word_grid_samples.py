#!/usr/bin/env python3
"""Make docx files that show how Word sets the height of a line holding an inline
drawing on a document grid, and measure the PDFs Word makes of them.

    python3 tools/word_grid_samples.py make OUTDIR       # writes grid_<variant>.docx and cases.json
    python3 tools/winvm_pdf.py OUTDIR/grid_*.docx        # Word's PDFs (grid_<variant>.ms.pdf)
    python3 tools/word_grid_samples.py measure OUTDIR [ms|ow]   # one row per case; `ow` reads grid_<variant>.ow.pdf (officework's)

Each case is one page: a text paragraph `M`, the paragraph under test `P`, a text
paragraph `Z`. Paragraph spacing is 0 and the top margin is 1985 twips, so the top of
the line of `M` is at the margin. `h` is the step of a text-only line (from the
reference case `ref`: M, T, Z). For a case the measure gives
  L    = height of the line of P  = (Z.bottom - M.bottom) - h
  off  = top of the drawing minus the top of the line of P
  tail = bottom of the line of P minus the bottom of the drawing
where M.bottom / Z.bottom are the bottoms of the characters (same font, so the same
offset from the baseline). Uses pdfplumber (the .venv of the project).
"""
import json
import struct
import sys
import zlib
import zipfile
from pathlib import Path

MARGIN_TOP_PT = 1985 / 20
EMU = 12700

# (name, docGrid attributes)
VARIANTS = [
    ("none", ""),
    ("lines360", ' w:type="lines" w:linePitch="360"'),
    ("lines292", ' w:type="lines" w:linePitch="292"'),
    ("chars360", ' w:type="linesAndChars" w:linePitch="360" w:charSpace="-1000"'),
    ("lines360_big", ' w:type="lines" w:linePitch="360"'),  # 10.5pt face with a taller natural line (see FONT_BIG)
]
FONT = "ＭＳ 明朝"
FONT_BIG = "游明朝"  # natural line 18.4pt at 10.5pt: more than one grid line

NS = ('xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" '
      'xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" '
      'xmlns:wp="http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing" '
      'xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" '
      'xmlns:pic="http://schemas.openxmlformats.org/drawingml/2006/picture" '
      'xmlns:wps="http://schemas.microsoft.com/office/word/2010/wordprocessingShape" '
      'xmlns:mc="http://schemas.openxmlformats.org/markup-compatibility/2006"')


def png(w, h):
    """A solid blue PNG (no PIL needed)."""
    raw = b"".join(b"\x00" + b"\x20\x40\xc0" * w for _ in range(h))
    def chunk(t, d):
        c = struct.pack(">I", len(d)) + t + d
        return c + struct.pack(">I", zlib.crc32(t + d) & 0xFFFFFFFF)
    return (b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", struct.pack(">IIBBBBB", w, h, 8, 2, 0, 0, 0))
            + chunk(b"IDAT", zlib.compress(raw)) + chunk(b"IEND", b""))


def picture(h_pt, w_pt=100, eff=(0, 0, 0, 0)):
    """`eff` is `wp:effectExtent` (l, t, r, b) in pt."""
    cx, cy = int(w_pt * EMU), int(h_pt * EMU)
    l, t, r, b = (int(v * EMU) for v in eff)
    return (f'<w:r><w:drawing><wp:inline distT="0" distB="0" distL="0" distR="0"><wp:extent cx="{cx}" cy="{cy}"/>'
            f'<wp:effectExtent l="{l}" t="{t}" r="{r}" b="{b}"/>'
            f'<wp:docPr id="1" name="p"/><a:graphic><a:graphicData uri="http://schemas.openxmlformats.org/drawingml/2006/picture">'
            f'<pic:pic><pic:nvPicPr><pic:cNvPr id="0" name="p.png"/><pic:cNvPicPr/></pic:nvPicPr>'
            f'<pic:blipFill><a:blip r:embed="rId2"/><a:stretch><a:fillRect/></a:stretch></pic:blipFill>'
            f'<pic:spPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="{cx}" cy="{cy}"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom></pic:spPr>'
            f'</pic:pic></a:graphicData></a:graphic></wp:inline></w:drawing></w:r>')


def shape(h_pt, w_pt=100):
    cx, cy = int(w_pt * EMU), int(h_pt * EMU)
    return (f'<w:r><w:drawing><wp:inline distT="0" distB="0" distL="0" distR="0"><wp:extent cx="{cx}" cy="{cy}"/>'
            f'<wp:docPr id="2" name="s"/><a:graphic><a:graphicData uri="http://schemas.microsoft.com/office/word/2010/wordprocessingShape">'
            f'<wps:wsp><wps:cNvSpPr/><wps:spPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="{cx}" cy="{cy}"/></a:xfrm>'
            f'<a:prstGeom prst="rect"><a:avLst/></a:prstGeom><a:solidFill><a:srgbClr val="C04020"/></a:solidFill><a:ln><a:noFill/></a:ln></wps:spPr>'
            f'<wps:bodyPr/></wps:wsp></a:graphicData></a:graphic></wp:inline></w:drawing></w:r>')


def text(t):
    return f'<w:r><w:t xml:space="preserve">{t}</w:t></w:r>'


def para(inner, ppr=""):
    return f"<w:p><w:pPr>{ppr}</w:pPr>{inner}</w:p>"


def spacing(kind):
    return {
        "single": "",
        "exact20": '<w:spacing w:line="400" w:lineRule="exact"/>',
        "atleast20": '<w:spacing w:line="400" w:lineRule="atLeast"/>',
        "atleast0": '<w:spacing w:line="0" w:lineRule="atLeast"/>',
        "x1.5": '<w:spacing w:line="360" w:lineRule="auto"/>',
        "x0.8": '<w:spacing w:line="192" w:lineRule="auto"/>',
        "nosnap": '<w:snapToGrid w:val="0"/>',
    }[kind]


def cases():
    cs = [dict(name="ref", kind="text", h=0, sp="single")]
    for kind in ("pic", "shape"):
        for h in (10, 14, 17, 18, 19, 36, 50, 100, 101, 240):
            cs.append(dict(name=f"{kind}{h}", kind=kind, h=h, sp="single"))
    for sp in ("exact20", "atleast20", "atleast0", "x1.5", "x0.8", "nosnap"):
        for h in (14, 50, 100):
            cs.append(dict(name=f"pic{h}_{sp}", kind="pic", h=h, sp=sp))
    for h in (14, 50, 100):
        cs.append(dict(name=f"pic{h}_withtext", kind="pic+text", h=h, sp="single"))
        cs.append(dict(name=f"pic{h}_textafter", kind="pic+textafter", h=h, sp="single"))
    cs.append(dict(name="twopics50", kind="two", h=50, sp="single"))
    # `wp:effectExtent` (l, t, r, b) in pt: does it count in the height of the line?
    for name, eff in (("eff_lr", (3, 0, 4.5, 0)), ("eff_b", (0, 0, 0, 4.5)), ("eff_t", (0, 4.5, 0, 0)), ("eff_tb", (0, 1.5, 0, 4.5))):
        for h in (100, 180):
            cs.append(dict(name=f"pic{h}_{name}", kind="pic", h=h, sp="single", eff=eff))
    return cs


def body(cs, font):
    rpr = f'<w:rPr><w:rFonts w:ascii="{font}" w:eastAsia="{font}" w:hAnsi="{font}"/></w:rPr>'
    out = []
    for i, c in enumerate(cs):
        brk = '<w:pageBreakBefore/>' if i else ""
        out.append(para(text(f"M{i}"), brk))
        sp = spacing(c["sp"])
        k, h = c["kind"], c["h"]
        if k == "text":
            inner = text("T")
        elif k == "pic":
            inner = picture(h, eff=tuple(c.get("eff", (0, 0, 0, 0))))
        elif k == "shape":
            inner = shape(h)
        elif k == "pic+text":
            inner = text("前") + picture(h) + text("後")
        elif k == "pic+textafter":
            inner = picture(h) + text("後")
        else:
            inner = picture(h, 60) + picture(h, 60)
        out.append(para(inner, sp))
        out.append(para(text(f"Z{i}")))
    return "".join(out), rpr


def build(path, grid, font, cs):
    b, _ = body(cs, font)
    doc = (f'<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:document {NS}><w:body>{b}'
           f'<w:sectPr><w:pgSz w:w="11906" w:h="16838"/><w:pgMar w:top="1985" w:right="1701" w:bottom="1701" w:left="1701" '
           f'w:header="851" w:footer="992" w:gutter="0"/>' + (f"<w:docGrid{grid}/>" if grid else "") + '</w:sectPr></w:body></w:document>')
    styles = (f'<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:styles {NS}><w:docDefaults><w:rPrDefault><w:rPr>'
              f'<w:rFonts w:ascii="{font}" w:eastAsia="{font}" w:hAnsi="{font}"/><w:sz w:val="21"/><w:szCs w:val="21"/>'
              '<w:lang w:val="en-US" w:eastAsia="ja-JP"/></w:rPr></w:rPrDefault><w:pPrDefault><w:pPr><w:spacing w:after="0" w:line="240" w:lineRule="auto"/></w:pPr></w:pPrDefault></w:docDefaults>'
              '<w:style w:type="paragraph" w:default="1" w:styleId="Normal"><w:name w:val="Normal"/></w:style></w:styles>')
    with zipfile.ZipFile(path, "w", zipfile.ZIP_DEFLATED) as z:
        z.writestr("[Content_Types].xml",
                   '<?xml version="1.0" encoding="UTF-8"?><Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types">'
                   '<Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/>'
                   '<Default Extension="xml" ContentType="application/xml"/><Default Extension="png" ContentType="image/png"/>'
                   '<Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/>'
                   '<Override PartName="/word/styles.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.styles+xml"/></Types>')
        z.writestr("_rels/.rels",
                   '<?xml version="1.0" encoding="UTF-8"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">'
                   '<Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/></Relationships>')
        z.writestr("word/_rels/document.xml.rels",
                   '<?xml version="1.0" encoding="UTF-8"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">'
                   '<Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles" Target="styles.xml"/>'
                   '<Relationship Id="rId2" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/image" Target="media/p.png"/></Relationships>')
        z.writestr("word/media/p.png", png(40, 40))
        z.writestr("word/document.xml", doc)
        z.writestr("word/styles.xml", styles)


def make(out):
    out = Path(out)
    out.mkdir(parents=True, exist_ok=True)
    cs = cases()
    for name, grid in VARIANTS:
        build(out / f"grid_{name}.docx", grid, FONT_BIG if name.endswith("_big") else FONT, cs)
    (out / "cases.json").write_text(json.dumps(cs, ensure_ascii=False, indent=1))


def measure(out, suffix="ms"):
    import pdfplumber
    out = Path(out)
    cs = json.loads((out / "cases.json").read_text())
    for name, _ in VARIANTS:
        pdf = out / f"grid_{name}.{suffix}.pdf"
        if not pdf.exists():
            continue
        print(f"== {name}")
        with pdfplumber.open(pdf) as p:
            rows = []
            for i, c in enumerate(cs):
                if i >= len(p.pages):
                    break
                pg = p.pages[i]
                def mark(prefix):
                    ch = [x for x in pg.chars if x["text"] in (prefix,)]
                    return ch[0] if ch else None
                m, z = mark("M"), mark("Z")
                im = [x for x in pg.images] + [r for r in pg.rects if r.get("non_stroking_color") not in (None, (1, 1, 1), 1)]
                rows.append((c, m, z, im))
            h = None
            if rows and rows[0][0]["name"] == "ref":
                h = (rows[0][2]["bottom"] - rows[0][1]["bottom"]) / 2
                print(f"h (text line step) = {h:.2f}  M.bottom = {rows[0][1]['bottom']:.2f}  margin = {MARGIN_TOP_PT}")
            for c, m, z, im in rows[1:]:
                if not (m and z and h):
                    print(c["name"], "no marks")
                    continue
                L = z["bottom"] - m["bottom"] - h
                line_top = MARGIN_TOP_PT + h
                if im:
                    t = min(x["top"] for x in im)
                    b = max(x["bottom"] for x in im)
                    print(f"{c['name']:22s} H={c['h']:4d} L={L:7.2f} off={t - line_top:7.2f} tail={line_top + L - b:7.2f} draw={b - t:6.2f}")
                else:
                    print(f"{c['name']:22s} L={L:7.2f} (no drawing found)")


if __name__ == "__main__":
    {"make": make, "measure": measure}[sys.argv[1]](*sys.argv[2:])
