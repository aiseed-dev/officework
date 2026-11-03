#!/usr/bin/env python3
"""Make `book/src/mdw.txt`: how many pixels wide Excel counts a digit of a font.

    python3 tools/gen_mdw.py probes DIR              # write the probe workbooks
    python3 tools/winvm_geom.py DIR/*.xlsx --out DIR # Excel measures them (Windows VM)
    python3 tools/gen_mdw.py table DIR book/src/mdw.txt

ECMA-376 18.3.1.13 counts a column's width in the widest digit of the standard
font, in whole pixels, and does not say how wide that is for a font. The
probes are one workbook per font and size, with the standard font set to it
and a column 100 digits wide; Excel's width of the column in pixels divided by
100 is the digit. Measured by Excel 16.0.20527 on Windows 11 (2026-11-04).
"""
import json
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from gen_row_fit import FONTS, package  # noqa: E402

SIZES = [6, 7, 8, 9, 10, 10.5, 11, 12, 14, 16, 18, 20, 22, 24, 26, 28, 36, 48, 72]


def name_of(k, s):
    return f"m_{k:02d}_{str(s).replace('.', '_')}.xlsx"


def probes(out):
    out.mkdir(parents=True, exist_ok=True)
    n = 0
    for k, font in enumerate(FONTS):
        for s in SIZES:
            package(out / name_of(k, s), font, s, "", "",
                    '<row r="1"><c r="A1" t="inlineStr"><is><t>0</t></is></c></row>',
                    '<cols><col min="1" max="1" width="100" customWidth="1"/></cols>')
            n += 1
    print(f"{n} workbooks in {out}")


def table(dirp, outp):
    lines = ["# How many pixels wide Excel counts a digit of a font (the widest one, at 96 dpi)",
             "# for the standard font of a workbook, by size in points (`book::mdw_of`).",
             "# Made by `tools/gen_mdw.py` from what Excel 16.0.20527 on Windows 11 says",
             "# (2026-11-04). Fonts with the same numbers share a line.",
             "# size=pixels ...", ""]
    rows = {}
    for k, font in enumerate(FONTS):
        vals = []
        for s in SIZES:
            f = dirp / (name_of(k, s)[:-5] + ".geom.json")
            d = json.load(open(f, encoding="utf-8-sig"))["sheets"][0]
            px = round(d["col_pt_chars"][0][0] * 4 / 3)
            vals.append(f"{s:g}={px / 100:g}")
        rows.setdefault(tuple(vals), []).append(font)
    for vals, names in rows.items():
        lines.append("|".join(names) + ":" + " ".join(vals))
    outp.write_text("\n".join(lines) + "\n", encoding="utf-8")
    print(f"{len(rows)} lines in {outp}")


if __name__ == "__main__":
    a = sys.argv[1:]
    if len(a) == 2 and a[0] == "probes":
        probes(Path(a[1]))
    elif len(a) == 3 and a[0] == "table":
        table(Path(a[1]), Path(a[2]))
    else:
        raise SystemExit(__doc__)
