#!/usr/bin/env python3
"""Check that the parts of an xlsx package agree with each other.

Excel treats a package whose relationships point at a missing part as damaged
and refuses to open it (it stops with 0x800A03EC when the warning is off).
LibreOffice and openpyxl read such a file without complaint, so this check
stands in for Excel when it is not at hand.

The problems it reports (ECMA-376 Part 2, Open Packaging Conventions):

* a relationship (not external) whose target is not a part of the package
* two relationships with the same Id in one .rels part
* a part with no content type (neither an Override nor a Default for its
  extension), 10.1.2.3 / 10.1.2.4
* an Override for a part that is not in the package
* an r:id / r:embed / r:link / r:pict attribute in an XML part that names a
  relationship the part's .rels does not have
* an XML part that is not well-formed
* a cell whose style index `s` is not in `cellXfs` of xl/styles.xml (Excel
  refuses to open such a file)

Usage:
    python3 tools/xlsx_package_check.py FILE.xlsx...
    python3 tools/xlsx_package_check.py            # every sample/*.xlsx

Exit status is 1 when any problem is found. `problems(path_or_bytes)` returns
the list for use in tests.
"""
import io
import posixpath
import sys
import urllib.parse
import xml.etree.ElementTree as ET
import zipfile

NS_REL = "http://schemas.openxmlformats.org/package/2006/relationships"
NS_CT = "http://schemas.openxmlformats.org/package/2006/content-types"
NS_R = "http://schemas.openxmlformats.org/officeDocument/2006/relationships"
R_ATTRS = {f"{{{NS_R}}}{a}" for a in ("id", "embed", "link", "pict", "href")}


def _source_of(rels_name):
    """The part a .rels part belongs to ('' for the package root)."""
    d, base = posixpath.split(rels_name)
    owner_dir = posixpath.dirname(d)  # strip the '_rels' folder
    owner = base[: -len(".rels")]
    return posixpath.join(owner_dir, owner) if owner else ""


def _resolve(source, target):
    target = urllib.parse.unquote(target)
    if target.startswith("/"):
        return posixpath.normpath(target.lstrip("/"))
    base = posixpath.dirname(source)
    return posixpath.normpath(posixpath.join(base, target))


def problems(src):
    """Return a list of problem strings for the xlsx at `src` (path or bytes)."""
    zf = zipfile.ZipFile(io.BytesIO(src) if isinstance(src, (bytes, bytearray)) else src)
    names = [n for n in zf.namelist() if not n.endswith("/")]
    nameset = set(names)
    out = []

    # content types
    defaults, overrides = {}, {}
    if "[Content_Types].xml" not in nameset:
        out.append("[Content_Types].xml is missing")
    else:
        try:
            root = ET.fromstring(zf.read("[Content_Types].xml"))
            for e in root:
                if e.tag == f"{{{NS_CT}}}Default":
                    defaults[e.get("Extension", "").lower()] = e.get("ContentType")
                elif e.tag == f"{{{NS_CT}}}Override":
                    overrides[e.get("PartName", "").lstrip("/")] = e.get("ContentType")
        except ET.ParseError as e:
            out.append(f"[Content_Types].xml is not well-formed: {e}")
    for n in names:
        if n == "[Content_Types].xml":
            continue
        # splitext() treats ".rels" as a name without an extension
        ext = posixpath.basename(n).rsplit(".", 1)[-1].lower()
        if n not in overrides and ext not in defaults:
            out.append(f"no content type for {n}")
    for n in overrides:
        if n not in nameset:
            out.append(f"Override for a part that is not there: {n}")

    # relationships
    rel_ids = {}  # source part -> set of Ids
    for n in names:
        if not n.endswith(".rels"):
            continue
        source = _source_of(n)
        try:
            root = ET.fromstring(zf.read(n))
        except ET.ParseError as e:
            out.append(f"{n} is not well-formed: {e}")
            continue
        ids = rel_ids.setdefault(source, set())
        for e in root:
            if e.tag != f"{{{NS_REL}}}Relationship":
                continue
            rid = e.get("Id")
            if rid in ids:
                out.append(f"{n}: Id {rid} appears twice")
            ids.add(rid)
            if e.get("TargetMode") == "External":
                continue
            full = _resolve(source, e.get("Target", ""))
            if full not in nameset:
                out.append(f"{n}: {rid} points at {full}, which is not in the package")

    # r:id and friends inside the XML parts
    for n in names:
        if n.endswith(".rels") or n == "[Content_Types].xml":
            continue
        if not n.endswith(".xml"):
            continue
        try:
            root = ET.fromstring(zf.read(n))
        except ET.ParseError as e:
            out.append(f"{n} is not well-formed: {e}")
            continue
        have = rel_ids.get(n, set())
        for el in root.iter():
            for a, v in el.attrib.items():
                if a in R_ATTRS and v and v not in have:
                    out.append(f"{n}: {a.split('}')[1]}=\"{v}\" has no relationship")
    # style indexes
    if "xl/styles.xml" in nameset:
        try:
            st = ET.fromstring(zf.read("xl/styles.xml"))
            main = st.tag.split("}")[0] + "}"
            xfs = st.find(f"{main}cellXfs")
            n = len(list(xfs)) if xfs is not None else 0
            for name in names:
                if name.startswith("xl/worksheets/sheet") and name.endswith(".xml"):
                    sh = ET.fromstring(zf.read(name))
                    for el in sh.iter():
                        if el.tag.endswith("}c") or el.tag.endswith("}row"):
                            s = el.get("s")
                            if s is not None and s.isdigit() and int(s) >= n:
                                out.append(f"{name}: style index {s} is not in cellXfs ({n})")
                                break
        except ET.ParseError:
            pass
    return out


def main(argv):
    paths = argv[1:]
    if not paths:
        import glob
        here = posixpath.dirname(posixpath.dirname(posixpath.abspath(__file__)))
        paths = sorted(glob.glob(posixpath.join(here, "sample", "*.xlsx")))
    bad = 0
    for p in paths:
        try:
            ps = problems(p)
        except (OSError, zipfile.BadZipFile) as e:
            ps = [f"cannot open: {e}"]
        if ps:
            bad += 1
            print(f"NG {p}")
            for x in ps:
                print(f"    {x}")
        else:
            print(f"ok {p}")
    return 1 if bad else 0


if __name__ == "__main__":
    sys.exit(main(sys.argv))
