#!/usr/bin/env python3
"""Set the grid of officework's screen beside Excel's: the width of every
column and the height of every row, in pixels at 96 dpi.

    .venv/bin/python tools/xlsx_geom_compare.py ours.png|ours.json book.geom.json [--sheet N]

`ours.json` is what `sheet/examples/geometry.rs` prints for the book (the sizes
as officework reads them, in points; they are the ones its screen and its
print are set with). `ours.png` is a picture of officework's spreadsheet screen from
`tools/nested_display.py shot` (the book opened with `xlsx_edit = "1"` in the
settings, window 1100 pixels wide); `book.geom.json` is what Excel says, from
`tools/winvm_geom.py`. Excel's sizes are exact (COM gives points); ours are
read off the heading strips of the picture: the lines between the column
letters and between the row numbers. Only the part of the grid inside the
picture is compared. Prints the columns and rows that differ and by how many
pixels; exit status 1 when there are some.
"""
import json
import sys

from PIL import Image

HEAD_FILL = (239, 242, 244)   # the heading's background
HEAD_SEL = (207, 230, 216)    # the heading of the selected row or column
ORIGIN = (45, 142)            # where the first column and the first row start in the picture


def runs(im, horizontal, at, start):
    """Lengths between the heading lines along one scan line."""
    w, h = im.size
    px = im.load()
    pos = [start]
    n = w if horizontal else h
    for k in range(start + 1, n):
        p = px[k, at] if horizontal else px[at, k]
        # A line between two headings has its own colour (the selected one
        # has another); the headings' fills are not lines
        if p not in (HEAD_FILL, HEAD_SEL) and p[0] < 232:
            pos.append(k)
    return [b - a for a, b in zip(pos, pos[1:])]


def main():
    args = sys.argv[1:]
    sheet = 0
    if "--sheet" in args:
        i = args.index("--sheet")
        sheet = int(args[i + 1])
        del args[i:i + 2]
    if len(args) != 2:
        raise SystemExit(__doc__)
    ex = json.load(open(args[1], encoding="utf-8-sig"))
    sh = ex["sheets"][sheet]
    # Excel: pixel = point * 96 / 72
    ecol = [round(c[0] * 96 / 72) for c in sh["col_pt_chars"]]
    erow = [round(r * 96 / 72) for r in sh["row_pt"]]
    # Ours: the line between two headings is 1 pixel, and counts to the next cell
    if args[0].endswith(".json"):
        mine = json.load(open(args[0], encoding="utf-8-sig"))["sheets"][sheet]
        ocol = [round(c[0] * 96 / 72) for c in mine["col_pt"]] + [0]
        orow = [round(r * 96 / 72) for r in mine["row_pt"]] + [0]
    else:
        im = Image.open(args[0]).convert("RGB")
        ocol = runs(im, True, ORIGIN[1] - 20, ORIGIN[0])
        orow = runs(im, False, 3, ORIGIN[1])
    print(f"{ex['file']}: Excel {ex['excel']}, {ex['normal_font']} {ex['normal_size']}pt, "
          f"sheet {sh['name']} used {sh['used']}")
    bad = 0
    for k, (o, e) in enumerate(zip(ocol, ecol)):
        # the last column of the picture is cut by its edge
        if k == len(ocol) - 1:
            break
        if abs(o - e) > 1:
            print(f"  column {k + 1}: ours {o}px, Excel {e}px ({o - e:+d})")
            bad += 1
    for k, (o, e) in enumerate(zip(orow, erow)):
        if k == len(orow) - 1:
            break
        if abs(o - e) > 1:
            print(f"  row {k + 1}: ours {o}px, Excel {e}px ({o - e:+d})")
            bad += 1
    if not bad:
        print(f"  the same ({min(len(ocol) - 1, len(ecol))} columns, {min(len(orow) - 1, len(erow))} rows)")
    sys.exit(1 if bad else 0)


if __name__ == "__main__":
    main()
