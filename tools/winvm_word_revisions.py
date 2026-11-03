#!/usr/bin/env python3
"""Do the docx files officework saves open in Word without repair, and does Word see the
tracked changes and fields our model holds? (Linux, Word in the Windows VM)

    .venv/bin/python tools/winvm_word_revisions.py WORKDIR [TEMPLATE_WITH_TOC.docx]

It makes the files with our own code, has Word open them read-only
(`tools/winvm_word.py`, OpenAndRepair = false, so a file that needs repair gives an
error), and prints, for each file, what Word reports next to what our model says:

  * `tools/docx_revision_samples.py` makes `rev-report.docx` (a real report with a
    tracked change of every kind) and `rev-template.docx` (changes in a header and a
    footnote); officework opens them and saves them as they are, after
    `accept_all_changes`, after `reject_all_changes` and after accepting one change
  * `odt/testdata/changes-*.odt`, opened and saved as docx
  * a docx with a table of contents (TEMPLATE_WITH_TOC.docx, the Microsoft template
    `b1c069f4` of the corpus), saved as it is and after `update_fields()`
  * a docx cut in half, as the control: Word must refuse it

For every file: whether Word opened it, `Revisions.Count` with each revision's Type,
Author and Range.Text, `Comments.Count`, `Fields.Count` with each field's code. The
exports are in WORKDIR/word: `<name>.ms.pdf` without markup and `<name>.markup.pdf`
with markup (wdExportDocumentWithMarkup = 7, all markup shown). Needs the officework
engine in the .venv built from this checkout (AGENTS.md has the command).
"""
import json
import shutil
import subprocess
import sys
import zipfile
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(ROOT / "tools"))
import winvm_word  # noqa: E402

# wdRevisionType
WD_TYPE = {0: "none", 1: "insert", 2: "delete", 3: "property", 4: "paragraph-number", 5: "display-field",
           6: "reconcile", 7: "conflict", 8: "style", 9: "replace", 10: "paragraph-property",
           11: "table-property", 12: "section-property", 13: "style-definition", 14: "moved-from",
           15: "moved-to", 16: "cell-insertion", 17: "cell-deletion", 18: "cell-merge"}
STORY = {1: "main", 2: "footnotes", 3: "endnotes", 4: "comments", 5: "text-frame", 6: "even-header",
         7: "primary-header", 8: "even-footer", 9: "primary-footer", 10: "first-header", 11: "first-footer"}


def build(work, template):
    from officework import doc as D

    src = work / "src"
    out = work / "in"
    src.mkdir(parents=True, exist_ok=True)
    out.mkdir(parents=True, exist_ok=True)
    args = [sys.executable, str(ROOT / "tools/docx_revision_samples.py"), str(src)]
    if template:
        args.append(str(template))
    subprocess.run(args, check=True)
    ours = {}  # file name -> what our model says

    def record(name, d):
        ours[name] = {"changes": [(c.kind, c.author, c.date, c.text) for c in d.changes],
                      "unsupported": [list(u) for u in d.unsupported]}

    for base in ("rev-report", "rev-template"):
        p = src / f"{base}.docx"
        if not p.exists():
            continue
        shutil.copy(p, out / f"{base}.source.docx")
        variants = [("as-is", lambda d: None), ("accept-all", lambda d: d.accept_all_changes()),
                    ("reject-all", lambda d: d.reject_all_changes()),
                    ("accept-one", lambda d: d.changes[0].accept())]
        for tag, act in variants:
            d = D.Doc.open(str(p))
            act(d)
            name = f"{base}.{tag}.docx"
            d.save(str(out / name))
            record(name, D.Doc.open(str(out / name)))
    for odt in sorted((ROOT / "odt/testdata").glob("changes-*.odt")):
        d = D.Doc.open(str(odt))
        name = f"{odt.stem}.from-odt.docx"
        d.save(str(out / name))
        record(name, D.Doc.open(str(out / name)))
        ours[name]["odt_changes"] = [(c.kind, c.author, c.date, c.text) for c in d.changes]
    if template:
        shutil.copy(template, out / "toc.source.docx")
        d = D.Doc.open(str(template))
        d.save(str(out / "toc.as-is.docx"))
        d = D.Doc.open(str(template))
        ours["toc.updated.docx"] = {"updated": d.update_fields()}
        d.save(str(out / "toc.updated.docx"))
    # The control: half of document.xml
    with zipfile.ZipFile(src / "rev-report.docx") as zin, zipfile.ZipFile(out / "control.broken.docx", "w") as zout:
        for i in zin.infolist():
            data = zin.read(i.filename)
            zout.writestr(i, data[:len(data) // 2] if i.filename == "word/document.xml" else data)
    return out, ours


def summarize(name, r, ours):
    print(f"== {name}")
    if not r["opened"]:
        print(f"   NOT OPENED: {r['error'].strip().splitlines()[0]}")
        return
    print(f"   opened without repair; pages {r['pages']}; Revisions.Count {r['docRevisions']}; "
          f"Comments.Count {r['docComments']}; Fields.Count {r['docFields']}")
    for st in r["stories"]:
        label = STORY.get(st["type"], st["type"])
        for rv in st["revisions"]:
            print(f"   rev  [{label}] {WD_TYPE.get(rv['type'], rv['type'])}  {rv['author']}  {rv['date']}  {rv['text']!r}")
        for c in st["comments"]:
            print(f"   comment {c['author']} {c['text']!r} on {c['scope']!r}")
        for f in st["fields"]:
            print(f"   field [{label}] type {f['type']}  {f['code'].strip()!r} -> {f['result']!r}")
    if name in ours:
        o = ours[name]
        print(f"   ours: {len(o.get('changes', []))} changes", *[f"{k}/{a}/{t!r}" for k, a, _, t in o.get("changes", [])])
        if o.get("unsupported"):
            print("   ours unsupported:", o["unsupported"])


def main():
    if len(sys.argv) < 2:
        raise SystemExit(__doc__)
    work = Path(sys.argv[1]).resolve()
    template = Path(sys.argv[2]).resolve() if len(sys.argv) > 2 else None
    inp, ours = build(work, template)
    files = sorted(inp.glob("*.docx"))
    res = winvm_word.probe(files, work / "word", markup=True)
    (work / "word" / "result.json").write_text(json.dumps({"word": res, "ours": ours}, ensure_ascii=False, indent=1))
    for f in files:
        summarize(f.name, res[f.name], ours)


if __name__ == "__main__":
    main()
