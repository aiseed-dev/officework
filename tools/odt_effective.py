#!/usr/bin/env python3
"""Compare the effective formatting of two odt files, paragraph by paragraph.

    python3 tools/odt_effective.py ORIGINAL.odt OURS.odt [--page] [--all]

The automatic and the named styles of both files are resolved (default style,
parent chain, automatic style on top), so the same formatting written in a
different place (on a style, or on the paragraph) compares as equal. For every
paragraph, in document order and including those in tables, the tool prints the
effective paragraph properties, the properties of the paragraph mark
(`loext:marker-style-name`), and the properties of every run, and then lists
the properties whose values differ between the two files.

* Lengths are converted to points and rounded to 0.1.
* Only the local name of a property is used, so `fo:font-size` and
  `style:font-size-asian` stay apart and the prefix does not matter.
* `--page` also compares the page layouts and the master pages that the
  paragraphs use. `--all` prints the paragraphs that are equal too.

It only reads the files. It is a tool to find what a writer loses, not a test.
"""
import argparse
import re
import sys
import zipfile
import xml.etree.ElementTree as ET

NS = {
    "office": "urn:oasis:names:tc:opendocument:xmlns:office:1.0",
    "style": "urn:oasis:names:tc:opendocument:xmlns:style:1.0",
    "text": "urn:oasis:names:tc:opendocument:xmlns:text:1.0",
    "table": "urn:oasis:names:tc:opendocument:xmlns:table:1.0",
    "draw": "urn:oasis:names:tc:opendocument:xmlns:drawing:1.0",
    "fo": "urn:oasis:names:tc:opendocument:xmlns:xsl-fo-compatible:1.0",
    "loext": "urn:org:documentfoundation:names:experimental:office:xmlns:loext:1.0",
}


def q(prefix, name):
    return "{%s}%s" % (NS[prefix], name)


def local(tag):
    return tag.split("}")[-1]


def norm(v):
    """Lengths in points (rounded to 0.1); other values as they are."""
    m = re.fullmatch(r"(-?[\d.]+)(cm|mm|in|pt|px)", v)
    if m:
        n = float(m.group(1))
        f = {"cm": 28.3465, "mm": 2.83465, "in": 72.0, "pt": 1.0, "px": 0.75}[m.group(2)]
        return "%.1fpt" % (n * f)
    if v == "bold":
        return "700"
    return v


class Styles:
    def __init__(self, zf):
        self.named = {}  # (family, name) -> element
        self.auto = {}
        self.default = {}  # family -> element
        self.page_layout = {}
        self.master = {}
        self.content = ET.fromstring(zf.read("content.xml"))
        sty = ET.fromstring(zf.read("styles.xml"))
        self.fonts = {}
        for root in (sty, self.content):
            for ff in root.iter(q("style", "font-face")):
                self.fonts[ff.get(q("style", "name"))] = (ff.get("{urn:oasis:names:tc:opendocument:xmlns:svg-compatible:1.0}font-family") or "").strip("'")
        for root, auto in ((sty, False), (self.content, True)):
            for st in root.iter(q("style", "style")):
                fam = st.get(q("style", "family"))
                name = st.get(q("style", "name"))
                # automatic styles of content.xml shadow nothing in styles.xml
                # (the names are separate), but keep them apart anyway.
                (self.auto if (auto or st in self._autos(root)) else self.named)[(fam, name)] = st
            for d in root.iter(q("style", "default-style")):
                self.default[d.get(q("style", "family"))] = d
            for pl in root.iter(q("style", "page-layout")):
                self.page_layout[pl.get(q("style", "name"))] = pl
            for mp in root.iter(q("style", "master-page")):
                self.master[mp.get(q("style", "name"))] = mp

    @staticmethod
    def _autos(root):
        a = root.find(q("office", "automatic-styles"))
        return set(a) if a is not None else set()

    def props(self, family, name, kind, seen=None):
        """Effective properties `kind` (paragraph-properties / text-properties)
        of the style, parents first."""
        out = {}
        if name is None:
            d = self.default.get(family)
            if d is not None:
                self._add(out, d, kind)
            return out
        st = self.auto.get((family, name))
        if st is None:
            st = self.named.get((family, name))
        if st is None:
            return self.props(family, None, kind)
        parent = st.get(q("style", "parent-style-name"))
        if parent is None and (family, name) in self.named and False:
            pass
        out.update(self.props(family, parent, kind))
        self._add(out, st, kind)
        return out

    @staticmethod
    def _add(out, st, kind):
        for pp in st.findall(q("style", kind)):
            for k, v in pp.attrib.items():
                out[local(k)] = norm(v)
            # tab stops and other children are summarised
            for ch in pp:
                if local(ch.tag) == "tab-stops":
                    out["tab-stops"] = ";".join(
                        sorted("%s@%s" % (t.get(q("style", "type"), "left"), norm(t.get(q("style", "position"), "")))
                               for t in ch))


def walk(el, st, ctx, out):
    """Collect paragraphs and headings in document order."""
    for ch in el:
        t = local(ch.tag)
        if t in ("p", "h") and ch.tag.startswith("{" + NS["text"]):
            out.append((ctx, ch))
        elif t == "table" and ch.tag.startswith("{" + NS["table"]):
            tn = ch.get(q("table", "style-name"))
            out.append((ctx, ch))
            r = 0
            for row in ch.iter(q("table", "table-row")):
                c = 0
                for cell in row.findall(q("table", "table-cell")):
                    walk(cell, st, ctx + ["t[%d,%d]" % (r, c)], out)
                    c += 1
                r += 1
        elif t in ("section", "list", "list-item", "list-header", "span", "a", "tracked-changes",
                   "table-of-content", "index-body", "alphabetical-index", "illustration-index", "table-index", "user-index") \
                or t in ("frame", "text-box", "g"):
            if t == "tracked-changes":
                continue
            walk(ch, st, ctx, out)
        elif t in ("custom-shape", "line", "rect", "ellipse", "polygon", "polyline", "path"):
            walk(ch, st, ctx + [t], out)


def text_of(p):
    s = "".join(p.itertext())
    return s.strip()[:24]


def runs(p, st, base):
    """(text, effective text props) for each run of a paragraph."""
    res = []

    def go(el, cur):
        if el.text:
            res.append((el.text, cur))
        for ch in el:
            t = local(ch.tag)
            if t == "span":
                sn = ch.get(q("text", "style-name"))
                nxt = dict(cur)
                nxt.update(st.props("text", sn, "text-properties"))
                go(ch, nxt)
            elif t in ("tab", "line-break", "s"):
                res.append(("\t" if t == "tab" else " ", cur))
            elif t in ("a",):
                go(ch, cur)
            elif t in ("note", "annotation", "frame", "custom-shape", "g", "tracked-changes", "change-start", "change-end", "change"):
                pass
            else:
                go(ch, cur)
            if ch.tail:
                res.append((ch.tail, cur))

    go(p, base)
    return res


def resolve_fonts(st, props):
    """Replace style:font-name* by the family it names (as `fam`, `fam-asian`)."""
    out = dict(props)
    for k in ("font-name", "font-name-asian"):
        if k in out:
            out["fam" + k[9:]] = st.fonts.get(out.pop(k), out.get(k))
    for k in ("font-family", "font-family-asian"):
        if k in out:
            out["fam" + k[11:]] = out[k].strip("'")
    return out


def describe(path):
    z = zipfile.ZipFile(path)
    st = Styles(z)
    body = st.content.find(q("office", "body")).find(q("office", "text"))
    items = []
    walk(body, st, [], items)
    rows = []
    for ctx, el in items:
        t = local(el.tag)
        if t == "table":
            tn = el.get(q("table", "style-name"))
            props = {}
            for k in ("table-properties",):
                props.update(st.props("table", tn, k))
            rows.append(("TABLE " + "/".join(ctx), props, {}, []))
            continue
        sn = el.get(q("text", "style-name"))
        pp = st.props("paragraph", sn, "paragraph-properties")
        tp = st.props("paragraph", sn, "text-properties")
        mk = el.get(q("loext", "marker-style-name"))
        mprops = dict(tp)
        if mk:
            mprops.update(st.props("text", mk, "text-properties"))
        mprops = resolve_fonts(st, mprops)
        label = "%s %s %r" % ("/".join(ctx), sn, text_of(el))
        rs = []
        for txt, props in runs(el, st, tp):
            rs.append((txt, resolve_fonts(st, props)))
        rows.append((label, pp, mprops, rs))
    page = {}
    for name, pl in st.page_layout.items():
        d = {}
        for k in ("page-layout-properties", "header-footer-properties"):
            for e in pl.iter(q("style", k)):
                for a, v in e.attrib.items():
                    d[local(a)] = norm(v)
        for e in pl.iter(q("style", "header-style")):
            for hp in e.iter(q("style", "header-footer-properties")):
                for a, v in hp.attrib.items():
                    d["header." + local(a)] = norm(v)
        for e in pl.iter(q("style", "footer-style")):
            for hp in e.iter(q("style", "header-footer-properties")):
                for a, v in hp.attrib.items():
                    d["footer." + local(a)] = norm(v)
        page[name] = d
    masters = []
    for name, mp in st.master.items():
        masters.append((name, st.page_layout.get(mp.get(q("style", "page-layout-name"))) is not None,
                        page.get(mp.get(q("style", "page-layout-name")), {}),
                        [local(c.tag) for c in mp]))
    return rows, masters


# Properties that have no effect on the layout, or that LibreOffice fills in with
# the same value when they are missing, are not compared.
NOISE = re.compile(
    r"hyphenat|orphans|widows|opacity|use-window-font-color|justify-single-word|tab-stop-distance"
    r"|writing-mode|-complex$|^font-pitch|^font-family|font-name-complex"
    r"|^country$|^language$|^country-asian$|^language-asian$|letter-kerning|^text-autospace$|^punctuation-wrap$"
    r"|^line-break$|^hyphenate$|^text-underline-color|^font-charset|^font-style-name")


def diff_props(a, b, skip=()):
    out = []
    for k in sorted(set(a) | set(b)):
        if k in skip or NOISE.search(k):
            continue
        # (the property off and the property not given are the same for the layout)
        va, vb = a.get(k), b.get(k)
        if k == "contextual-spacing":
            va, vb = va or "false", vb or "false"
        if va != vb:
            out.append("%s: %s -> %s" % (k, a.get(k), b.get(k)))
    return out


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("orig")
    ap.add_argument("ours")
    ap.add_argument("--page", action="store_true")
    ap.add_argument("--all", action="store_true")
    ap.add_argument("--skip-ours", type=int, action="append", default=[], help="drop this block of the second file before comparing (a paragraph the writer added)")
    ap.add_argument("--skip-orig", type=int, action="append", default=[], help="drop this block of the first file before comparing")
    a = ap.parse_args()
    ro, mo = describe(a.orig)
    rw, mw = describe(a.ours)
    ro = [r for i, r in enumerate(ro) if i not in a.skip_orig]
    rw = [r for i, r in enumerate(rw) if i not in a.skip_ours]
    print("blocks: %d / %d" % (len(ro), len(rw)))
    n = 0
    for i, (x, y) in enumerate(zip(ro, rw)):
        lines = []
        if x[0].split(" ")[0] != y[0].split(" ")[0] or (x[0].startswith("TABLE") != y[0].startswith("TABLE")):
            lines.append("  structure: %s | %s" % (x[0], y[0]))
        lines += ["  para " + d for d in diff_props(x[1], y[1])]
        lines += ["  mark " + d for d in diff_props(x[2], y[2])]
        if len(x[3]) != len(y[3]):
            ex = "".join(t for t, _ in x[3])
            ey = "".join(t for t, _ in y[3])
            if ex != ey:
                lines.append("  text: %r -> %r" % (ex[:40], ey[:40]))
        # compare runs by character offset
        def per_char(rs):
            o = []
            for t, p in rs:
                for ch in t:
                    o.append(p)
            return o
        cx, cy = per_char(x[3]), per_char(y[3])
        seen = set()
        for j, (p, q_) in enumerate(zip(cx, cy)):
            for d in diff_props(p, q_):
                if d not in seen:
                    seen.add(d)
                    lines.append("  run@%d %s" % (j, d))
        if lines or a.all:
            n += 1
            print("[%d] %s" % (i, x[0]))
            for l in lines:
                print(l)
    if a.page:
        print("--- master pages (original)")
        for m in mo:
            print(m[0], m[2], m[3])
        print("--- master pages (ours)")
        for m in mw:
            print(m[0], m[2], m[3])
    print("%d blocks differ" % n)


if __name__ == "__main__":
    sys.exit(main())
