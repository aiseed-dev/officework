#!/usr/bin/env python3
"""Compare the cell grid of two screen pictures of a sheet: ours and Excel's.

    .venv/bin/python tools/grid_compare.py ours.png excel.png [--scale 1.0] [--tol 1]

The pictures come from `tools/nested_display.py shot` (officework) and
`tools/winvm_screen.py` (Excel at 100%). The letters are not compared, so a
substitute face does not count: only where the grid's lines are (2026-10-16).

A grid line is a straight run of plain grey or dark pixels at least a quarter
of the picture long: the gridlines, the borders and the edges of the row and
column headings. Each picture gives its horizontal and its vertical lines. The
two sets are lined up by the offset that matches the most lines (the ribbons
differ in height), and then the rows' heights and the columns' widths are
compared in order. `--scale` multiplies our positions first, for a VM screen
at another scale (Windows at 125% draws at 1.25 times 96 dpi).

The last line counts the lines of Excel's grid that have no line of ours
within `--tol` pixels.
"""
import sys

from PIL import Image


def is_line_pixel(p):
    r, g, b = p
    return max(r, g, b) - min(r, g, b) <= 14 and max(r, g, b) <= 238


def lines(im, horizontal):
    """Positions of the long straight lines across (horizontal) or down."""
    w, h = im.size
    px = im.load()
    n, m = (h, w) if horizontal else (w, h)
    want = m // 4
    found = []
    for k in range(n):
        run = best = 0
        for t in range(m):
            p = px[t, k] if horizontal else px[k, t]
            if is_line_pixel(p):
                run += 1
                best = max(best, run)
            else:
                run = 0
        if best >= want:
            found.append(k)
    # A line two or three pixels thick is one line
    out = []
    for k in found:
        if out and k - out[-1][-1] <= 1:
            out[-1].append(k)
        else:
            out.append([k])
    return [sum(g) / len(g) for g in out]


def line_up(ours, theirs, tol):
    """The offset (theirs - ours) that matches the most lines, and the pairs."""
    best = (-1, 0.0, [])
    for a in ours:
        for b in theirs:
            d = b - a
            pairs, used = [], set()
            for x in ours:
                for j, y in enumerate(theirs):
                    if j not in used and abs(x + d - y) <= tol:
                        pairs.append((x, y))
                        used.add(j)
                        break
            if len(pairs) > best[0]:
                best = (len(pairs), d, pairs)
    return best[1], best[2]


def report(name, ours, theirs, tol, what):
    d, pairs = line_up(ours, theirs, tol)
    missing = len(theirs) - len(pairs)
    print(f"{name}: Excel {len(theirs)} 本、うち {len(ours)} 本、合った {len(pairs)} 本(ずらし {d:+.1f}px)")
    # Sizes in order: the gaps between consecutive lines of each, from the
    # first matched line
    if pairs:
        x0, y0 = pairs[0]
        o = [x - x0 for x in ours if x >= x0]
        t = [y - y0 for y in theirs if y >= y0]
        for k in range(1, min(len(o), len(t), 30)):
            so, st = o[k] - o[k - 1], t[k] - t[k - 1]
            if abs(so - st) > tol:
                print(f"  {what} {k} の大きさ: うち {so:.1f}px / Excel {st:.1f}px")
    return missing


def main():
    args = sys.argv[1:]
    opt = {"--scale": "1.0", "--tol": "1"}
    for k in list(opt):
        if k in args:
            i = args.index(k)
            opt[k] = args[i + 1]
            del args[i:i + 2]
    if len(args) != 2:
        raise SystemExit(__doc__)
    scale, tol = float(opt["--scale"]), float(opt["--tol"])
    a, b = Image.open(args[0]).convert("RGB"), Image.open(args[1]).convert("RGB")
    miss = 0
    for name, horiz, what in (("横線", True, "行"), ("縦線", False, "列")):
        ours = [v * scale for v in lines(a, horiz)]
        theirs = lines(b, horiz)
        miss += report(name, ours, theirs, tol, what)
    print(f"合わない線 {miss} 本")
    sys.exit(1 if miss else 0)


if __name__ == "__main__":
    main()
