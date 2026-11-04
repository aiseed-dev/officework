#!/usr/bin/env python3
"""Compare LibreOffice's PDF of an odt with LibreOffice's PDF of the odt that
officework writes from it (read, then written again).

    python3 tools/odt_write_compare.py FILE.odt... [--work DIR] [-v]

For each file:

1. LibreOffice makes a PDF of the original (`tools/lo_pdf.py`, its own profile).
2. `cargo run -p odt --example odt_odt` reads the file and writes an odt.
3. LibreOffice makes a PDF of that odt.
4. The two PDFs are compared: the number of pages, and the text of every line
   (`pdftotext -layout`). A line is equal when its text is equal; the
   positions are compared by `pdftotext -bbox-layout` of the first and last
   word of every line (to 0.5 pt), so a changed indent or a changed line break
   shows up.

The result is printed for each file. Needs `pdftotext` (poppler).
"""
import argparse
import os
import re
import subprocess
import sys
import tempfile

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
PY = os.path.join(ROOT, ".venv", "bin", "python")


def lines(pdf):
    """The lines of a PDF as (page, text, x0, y0): text from -bbox-layout."""
    out = subprocess.run(["pdftotext", "-bbox-layout", pdf, "-"], capture_output=True, text=True).stdout
    page = 0
    res = []
    for m in re.finditer(r'<page |<line xMin="([\d.]+)" yMin="([\d.]+)" xMax="([\d.]+)" yMax="([\d.]+)">(.*?)</line>', out, re.S):
        if m.group(0).startswith("<page"):
            page += 1
            continue
        words = re.findall(r">([^<]*)</word>", m.group(5))
        text = " ".join(w.replace("&amp;", "&").replace("&lt;", "<").replace("&gt;", ">").replace("&quot;", '"') for w in words)
        res.append((page, text, float(m.group(1)), float(m.group(2)), float(m.group(3))))
    return page, res


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("files", nargs="+")
    ap.add_argument("--work", default="")
    ap.add_argument("--chunk", type=int, default=10, help="how many files LibreOffice gets in one run")
    ap.add_argument("--exe", default="", help="an odt_odt binary to use instead of building the current one (to compare revisions)")
    ap.add_argument("-v", action="store_true")
    a = ap.parse_args()
    work = a.work or tempfile.mkdtemp(prefix="odtw-")
    os.makedirs(work, exist_ok=True)
    env = dict(os.environ, PYO3_PYTHON=PY)
    exe = a.exe
    if not exe:
        b = subprocess.run(["cargo", "build", "-q", "-p", "odt", "--example", "odt_odt"], cwd=ROOT, env=env)
        if b.returncode:
            return b.returncode
        exe = os.path.join(ROOT, "target/debug/examples/odt_odt")
    files = [os.path.abspath(f) for f in a.files]
    ours = {}
    for f in files:
        name = os.path.basename(f)[:-4]
        dst = os.path.join(work, name + ".ow.odt")
        r = subprocess.run([exe, f, dst], capture_output=True, text=True)
        if r.returncode:
            print(f"{name}: write failed: {r.stderr.strip()[:200]}")
            continue
        ours[name] = (f, dst, r.stderr)
    # LibreOffice does not give the same PDF for a file when it has already shown many others in
    # the same run (a Japanese text came out four characters narrower per line in the 190th
    # document), so the files go to it a few at a time, each with its own original
    items = list(ours.items())
    for i in range(0, len(items), a.chunk):
        part = items[i : i + a.chunk]
        todo = [f for n, (f, d, _) in part] + [d for n, (f, d, _) in part]
        subprocess.run([sys.executable, os.path.join(ROOT, "tools/lo_pdf.py"), *todo, "--out", work], capture_output=True)
    for name, (src, dst, err) in ours.items():
        p1 = os.path.join(work, name + ".lo.pdf")
        p2 = os.path.join(work, name + ".ow.lo.pdf")
        if not (os.path.exists(p1) and os.path.exists(p2)):
            print(f"{name}: no PDF (LibreOffice could not open one of the files)")
            continue
        n1, l1 = lines(p1)
        n2, l2 = lines(p2)
        same_text = [x[1] for x in l1] == [x[1] for x in l2]
        text_diff = sum(1 for x, y in zip(l1, l2) if x[1] != y[1]) + abs(len(l1) - len(l2))
        pos_diff = sum(1 for x, y in zip(l1, l2) if x[1] == y[1] and (abs(x[2] - y[2]) > 0.5 or abs(x[3] - y[3]) > 0.5 or abs(x[4] - y[4]) > 0.5 or x[0] != y[0]))
        status = "same" if same_text and pos_diff == 0 and n1 == n2 else "DIFF"
        print(f"{name}: {status}  pages {n1}/{n2}  lines {len(l1)}/{len(l2)}  text-differs {text_diff}  position-differs {pos_diff}")
        notes = [l for l in err.splitlines() if l.startswith("not written")]
        for n in notes:
            print("    " + n)
        if a.v and status == "DIFF":
            shown = 0
            for x, y in zip(l1, l2):
                if x[1] != y[1] or abs(x[2] - y[2]) > 0.5 or abs(x[3] - y[3]) > 0.5:
                    print(f"    p{x[0]} LO  : {x[1][:70]!r} x={x[2]:.1f} y={x[3]:.1f}")
                    print(f"    p{y[0]} ours: {y[1][:70]!r} x={y[2]:.1f} y={y[3]:.1f}")
                    shown += 1
                    if shown >= 4:
                        break
    return 0


if __name__ == "__main__":
    sys.exit(main())
