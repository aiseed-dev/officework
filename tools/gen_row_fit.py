#!/usr/bin/env python3
"""Make `book/src/row_fit.txt`: how tall Excel makes a row for a font and size.

    python3 tools/gen_row_fit.py probes DIR          # write the probe workbooks
    python3 tools/winvm_geom.py DIR/*.xlsx --out DIR # Excel measures them (Windows VM)
    python3 tools/gen_row_fit.py table DIR book/src/row_fit.txt

ECMA-376 (18.3.1.73 `row`) gives a row's height in points and says nothing of
how Excel works one out for a row that has none, so Excel's own numbers are
taken (`book::row_fit`). The probes are one workbook per font:

* `s_<n>.xlsx`: a row for each size from 6 to 72pt (half points), a cell with
  one line in it. The row height is the height of one line (not below the
  standard font's: small sizes are hidden by it).
* `l_<n>.xlsx`: the same with four lines in a cell (wrapped, a newline between
  them). A quarter of the row is the height of a line, which is fractional
  (21.25 pixels for Yu Gothic 9pt) where one line is a whole number of pixels.

The workbooks' standard font is Yu Gothic 11pt, as in a Japanese Excel. The
height of a line moves by up to a pixel with the standard font (Yu Gothic 9pt
lines are 21.0 pixels with Arial, 21.25 with Yu Gothic, 21.5 with Meiryo).

The height of a line and the default row move with the workbook's standard font
(the first workbooks are all Yu Gothic 11pt). `std-probes` makes workbooks of
another standard font, and `std-table` sets what Excel measured in them beside
the table; see `book/src/row_default.txt`:

    python3 tools/gen_row_fit.py std-probes DIR2
    python3 tools/winvm_geom.py DIR2/*.xlsx --out DIR2
    python3 tools/gen_row_fit.py std-table DIR2 [book/src/row_fit.txt]

The table keeps the height of a line in pixels at 96 dpi, as the four-line
measure gives it, and the one-line measure where four lines would pass the
409.5pt Excel stops a row at.

Measured by Excel 16.0.20527 on Windows 11 (2026-11-04).
"""
import json
import re
import sys
import zipfile
from pathlib import Path

FONTS = [
    "游ゴシック", "游明朝", "メイリオ", "Meiryo UI", "ＭＳ Ｐゴシック", "ＭＳ ゴシック",
    "ＭＳ Ｐ明朝", "ＭＳ 明朝", "BIZ UDPゴシック", "BIZ UDゴシック", "BIZ UDP明朝", "BIZ UD明朝",
    "Yu Gothic UI", "Segoe UI", "Calibri", "Cambria", "Arial", "Times New Roman",
    "Century", "Verdana", "Tahoma",
]
SIZES = [x / 2 for x in range(12, 145)]   # 6 .. 72 pt


def package(path, std_font, std_size, fonts_xml, xfs_xml, rows_xml, cols_xml=""):
    ns = "http://schemas.openxmlformats.org/spreadsheetml/2006/main"
    rel = "http://schemas.openxmlformats.org/officeDocument/2006/relationships"
    parts = {
        "[Content_Types].xml": '<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/xl/workbook.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml"/><Override PartName="/xl/worksheets/sheet1.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml"/><Override PartName="/xl/styles.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.styles+xml"/></Types>',
        "_rels/.rels": f'<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="{rel}/officeDocument" Target="xl/workbook.xml"/></Relationships>',
        "xl/workbook.xml": f'<?xml version="1.0" encoding="UTF-8" standalone="yes"?><workbook xmlns="{ns}" xmlns:r="{rel}"><sheets><sheet name="S" sheetId="1" r:id="rId1"/></sheets></workbook>',
        "xl/_rels/workbook.xml.rels": f'<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="{rel}/worksheet" Target="worksheets/sheet1.xml"/><Relationship Id="rId2" Type="{rel}/styles" Target="styles.xml"/></Relationships>',
        "xl/styles.xml": f'<?xml version="1.0" encoding="UTF-8" standalone="yes"?><styleSheet xmlns="{ns}"><fonts count="{1 + fonts_xml.count("<font>")}"><font><sz val="{std_size}"/><name val="{std_font}"/><family val="3"/></font>{fonts_xml}</fonts><fills count="2"><fill><patternFill patternType="none"/></fill><fill><patternFill patternType="gray125"/></fill></fills><borders count="1"><border><left/><right/><top/><bottom/><diagonal/></border></borders><cellStyleXfs count="1"><xf numFmtId="0" fontId="0" fillId="0" borderId="0"/></cellStyleXfs><cellXfs count="{1 + xfs_xml.count("<xf ")}"><xf numFmtId="0" fontId="0" fillId="0" borderId="0" xfId="0"/>{xfs_xml}</cellXfs><cellStyles count="1"><cellStyle name="Normal" xfId="0" builtinId="0"/></cellStyles></styleSheet>',
        "xl/worksheets/sheet1.xml": f'<?xml version="1.0" encoding="UTF-8" standalone="yes"?><worksheet xmlns="{ns}">{cols_xml}<sheetData>{rows_xml}</sheetData></worksheet>',
    }
    with zipfile.ZipFile(path, "w", zipfile.ZIP_DEFLATED) as z:
        for name, text in parts.items():
            z.writestr(name, text)


def probes(out):
    out.mkdir(parents=True, exist_ok=True)
    for k, font in enumerate(FONTS):
        fonts = "".join(f'<font><sz val="{s}"/><name val="{font}"/><family val="3"/></font>' for s in SIZES)
        for kind, text, wrap in (("s", "あ", ""), ("l", "あ\nあ\nあ\nあ", ' applyAlignment="1"><alignment wrapText="1"/></xf>')):
            xfs = "".join(
                f'<xf numFmtId="0" fontId="{i + 1}" fillId="0" borderId="0" xfId="0" applyFont="1"' + (wrap or "/>")
                for i in range(len(SIZES)))
            rows = "".join(
                f'<row r="{i + 1}"><c r="A{i + 1}" s="{i + 1}" t="inlineStr"><is><t xml:space="preserve">{text}</t></is></c></row>'
                for i in range(len(SIZES)))
            package(out / f"{kind}_{k:02d}.xlsx", "游ゴシック", 11, fonts, xfs, rows,
                    '<cols><col min="1" max="1" width="30" customWidth="1"/></cols>')
    print(f"{len(FONTS) * 2} workbooks in {out}")


def table(dirp, outp):
    lines = ["# How tall Excel makes a row of one line, in pixels at 96 dpi, for each font",
             "# and each size from 6 to 72pt in half points (`book::row_fit`).",
             "# Made by `tools/gen_row_fit.py` from what Excel 16.0.20527 on Windows 11 says",
             "# (2026-11-04). Fonts with the same numbers share a line.", ""]
    rows = {}
    for k, font in enumerate(FONTS):
        s = json.load(open(dirp / f"s_{k:02d}.geom.json", encoding="utf-8-sig"))["sheets"][0]["row_pt"]
        l4 = json.load(open(dirp / f"l_{k:02d}.geom.json", encoding="utf-8-sig"))["sheets"][0]["row_pt"]
        vals = []
        for i in range(len(SIZES)):
            four = l4[i] * 4 / 3 / 4
            one = s[i] * 4 / 3
            # four lines at the 409.5pt limit say nothing of a line
            vals.append(one if four * 4 >= 545.9 else four)
        rows.setdefault(tuple(vals), []).append(font)
    for vals, names in rows.items():
        lines.append("|".join(names) + ":" + " ".join(f"{v:g}" for v in vals))
    outp.write_text("\n".join(lines) + "\n", encoding="utf-8")
    print(f"{len(rows)} lines in {outp}")


STD_SIZES = [10, 11, 12]
CELL_SIZES = [9, 10, 11, 12, 14, 18, 24, 36]


def std_probes(out):
    """One workbook per standard font and size (and kind, as `probes`): row 1
    holds a 6pt cell, so it is as tall as the default row; the rows after it
    are `CELL_SIZES` of each font in `FONTS`."""
    out.mkdir(parents=True, exist_ok=True)
    n = 0
    for sk, std in enumerate(FONTS):
        for zk, zs in enumerate(STD_SIZES):
            fonts = "".join(f'<font><sz val="{z}"/><name val="{f}"/><family val="3"/></font>'
                            for f in FONTS for z in [6] + CELL_SIZES)
            for kind, text, wrap in (("s", "あ", ""), ("l", "あ\nあ\nあ\nあ", ' applyAlignment="1"><alignment wrapText="1"/></xf>')):
                count = len(FONTS) * (1 + len(CELL_SIZES))
                xfs = "".join(f'<xf numFmtId="0" fontId="{i + 1}" fillId="0" borderId="0" xfId="0" applyFont="1"' + (wrap or "/>")
                              for i in range(count))
                # row 1 is the first font's 6pt cell (xf 1); each next row is one font and size;
                # xf k+1 has font k+1, so a font's xf is its index in the list plus 1 (and
                # `s` below adds the default xf 0)
                order = [0] + [f * (1 + len(CELL_SIZES)) + 1 + z for f in range(len(FONTS)) for z in range(len(CELL_SIZES))]
                rows = "".join(f'<row r="{r + 1}"><c r="A{r + 1}" s="{x + 1}" t="inlineStr"><is><t xml:space="preserve">{text}</t></is></c></row>'
                               for r, x in enumerate(order))
                package(out / f"{kind}_{sk:02d}_{zk}.xlsx", std, zs, fonts, xfs, rows,
                        '<cols><col min="1" max="1" width="30" customWidth="1"/></cols>')
                n += 1
    print(f"{n} workbooks in {out}")


def std_table(dirp, outp):
    """For each standard font and size: the default row, and how far each
    font and size is from the Yu Gothic table, in pixels."""
    ref = {}
    for line in outp.read_text(encoding="utf-8").splitlines():
        if ":" in line and not line.startswith("#"):
            names, vals = line.split(":")
            for nm in names.split("|"):
                ref[nm] = [float(v) for v in vals.split()]
    for sk, std in enumerate(FONTS):
        for zk, zs in enumerate(STD_SIZES):
            try:
                sh = json.load(open(dirp / f"l_{sk:02d}_{zk}.geom.json", encoding="utf-8-sig"))["sheets"][0]
                s1 = json.load(open(dirp / f"s_{sk:02d}_{zk}.geom.json", encoding="utf-8-sig"))["sheets"][0]
            except FileNotFoundError:
                continue
            default_px = s1["row_pt"][0] * 4 / 3
            diffs = []
            for f, font in enumerate(FONTS):
                for z, size in enumerate(CELL_SIZES):
                    r = 1 + f * len(CELL_SIZES) + z
                    if sh["row_pt"][r] * 4 / 3 / 4 * 4 >= 545.9:
                        continue
                    here = sh["row_pt"][r] * 4 / 3 / 4
                    there = ref[font][int((size - 6) * 2)]
                    diffs.append(round(here - there, 2))
            print(f"{std} {zs}pt: default row {default_px:g}px; "
                  f"lines differ from the Yu Gothic table by {min(diffs):g}..{max(diffs):g}px (mean {sum(diffs) / len(diffs):.2f})")


if __name__ == "__main__":
    a = sys.argv[1:]
    if len(a) == 2 and a[0] == "probes":
        probes(Path(a[1]))
    elif len(a) == 3 and a[0] == "table":
        table(Path(a[1]), Path(a[2]))
    elif len(a) == 2 and a[0] == "std-probes":
        std_probes(Path(a[1]))
    elif a and a[0] == "std-table" and len(a) in (2, 3):
        std_table(Path(a[1]), Path(a[2]) if len(a) == 3 else Path(__file__).resolve().parent.parent / "book/src/row_fit.txt")
    else:
        raise SystemExit(__doc__)
