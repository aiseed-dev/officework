#!/usr/bin/env python3
"""How wide Excel prints a column, for each standard font: probes and analysis.

ECMA-376 gives a column's width in digits of the standard font (18.3.1.13) and
says nothing of the width on paper. `book::ColBasis::excel_print` multiplies
the screen width by the true digit over the screen's digit. That agrees with
Excel for Yu Gothic only: a column of the default width printed 1.075 times
its screen width in Calibri 11pt (the formula gives 1.062) and 1.035 times in
MS PGothic 11pt (1.048). This tool measures the factor for each standard font
and size so that the rule behind it can be found (the digit width in printer
pixels, the padding in printer pixels, or something else).

    python3 tools/gen_col_print.py probes DIR          # one workbook per standard font and size
    python3 tools/winvm_pdf.py DIR/*.xlsx --out DIR    # Excel prints them (Windows VM)
    python3 tools/gen_col_print.py table DIR           # the factors, one line per workbook

A probe has a cell with `x` in each of `WIDTHS` columns of row 1, left aligned.
The distance between the left edges of two `x` in the PDF is the printed width
of the column between them. `table` prints it per digit of the stored width,
and over the screen's digit (`mdw` pixels, from `book/src/mdw.txt`).
"""
import re
import subprocess
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import gen_row_fit as g  # noqa: E402

FONTS = g.FONTS
SIZES = [10, 11, 12]
WIDTHS = [2, 4, 6, 8.43, 10, 14, 20, 2]
MDW = {}  # filled from book/src/mdw.txt


def load_mdw():
    for line in (Path(__file__).resolve().parent.parent / "book/src/mdw.txt").read_text(encoding="utf-8").splitlines():
        if ":" in line and not line.startswith("#"):
            names, vals = line.split(":")
            tbl = {float(a): float(b) for a, b in (v.split("=") for v in vals.split())}
            for n in names.split("|"):
                MDW[n] = tbl


def probes(out):
    out.mkdir(parents=True, exist_ok=True)
    cols = "".join(f'<col min="{i + 1}" max="{i + 1}" width="{w}" customWidth="1"/>' for i, w in enumerate(WIDTHS))
    cells = "".join(f'<c r="{chr(65 + i)}1" t="inlineStr"><is><t>x</t></is></c>' for i in range(len(WIDTHS)))
    rows = f'<row r="1">{cells}</row>'
    for k, font in enumerate(FONTS):
        for z, size in enumerate(SIZES):
            g.package(out / f"c_{k:02d}_{z}.xlsx", font, size, "", "", rows, f"<cols>{cols}</cols>")
    print(f"{len(FONTS) * len(SIZES)} workbooks in {out}")


def xs(pdf):
    """The left edge of each word `x` in the first row, in points."""
    t = subprocess.run(["pdftotext", "-bbox", str(pdf), "-"], capture_output=True, text=True, check=True).stdout
    words = re.findall(r'<word xMin="([\d.]+)" yMin="([\d.]+)"[^>]*>x</word>', t)
    return [float(a) for a, _ in words]


def table(d):
    load_mdw()
    for k, font in enumerate(FONTS):
        for z, size in enumerate(SIZES):
            pdf = d / f"c_{k:02d}_{z}.ms.pdf"
            if not pdf.exists():
                continue
            pos = xs(pdf)
            mdw = None
            for n, tbl in MDW.items():
                if g_key(n) == g_key(font) and size in tbl:
                    mdw = tbl[size]
            if len(pos) < len(WIDTHS) or mdw is None:
                print(f"{font} {size}pt: no data (x={len(pos)}, mdw={mdw})")
                continue
            # points on paper per digit of the stored width, and that over the
            # screen's pixels (mdw * 0.75 points)
            per = [(pos[i + 1] - pos[i]) / w for i, w in enumerate(WIDTHS[:-1])]
            print(f"{font} {size}pt (mdw {mdw:g}): " + " ".join(f"{p:.3f}pt" for p in per)
                  + f"  factor {sum(per) / len(per) / (mdw * 0.75):.4f}")


def g_key(name):
    return "".join(name.split()).lower()


if __name__ == "__main__":
    a = sys.argv[1:]
    if len(a) == 2 and a[0] == "probes":
        probes(Path(a[1]))
    elif len(a) == 2 and a[0] == "table":
        table(Path(a[1]))
    else:
        raise SystemExit(__doc__)
