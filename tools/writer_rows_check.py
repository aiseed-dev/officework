#!/usr/bin/env python3
"""**押せるのに見えないボタン**を見張る(writer)。

writer のリボンは**正本が2つ**ある:

1. `face/src/ribbon.rs` — 何があるか(id・札・ready)
2. `writer/src/rib.rs` の `home_groups` と `const …: &[LItem]` の表 — 段ごとにどう並べるか

`ready` なのに並びに載っていないボタンは、**押せる約束なのに画面に出ない**。
灰色(できないのに押せそうに見える)の裏返しで、同じくらい嘘。
配線の門番(wiring_check)は「腕があるか」しか見ないので、ここを素通りする。

2026-08-17 に `printview`(印刷レイアウト)がこれで消えていた。
そのとき手で書いた数え手は**正規表現が最初の表だけを掴み、残りを黙って
飛ばして「0件」**と言った。**黙って飛ばす検査は、無い検査より悪い** —
だから、この門番は表を見つけられなかったらそれ自体を落とす。

    python3 tools/writer_rows_check.py
"""

import pathlib
import re
import sys

ROOT = pathlib.Path(__file__).resolve().parent.parent
sys.path.insert(0, str(ROOT / "tools"))
import ribbon_parse  # noqa: E402

# Tab name -> the table of writer/src/rib.rs that lays it out. Every tab that has a
# layout must be listed here; a listed tab whose table is not found fails below.
# Home is built by `fn home_groups`, the other tabs by `const NAME: &[LItem]` tables.
ROWS_OF = {
    "Home": "home_groups",
    "Insert": "INSERT",
    "Draw": "DRAW",
    "Layout": "LAYOUT",
    "References": "REFS",
    "Forms": "FORMS",
    "Collaboration": "COLLAB",
    "Protection": "PROT",
    "View": "VIEW",
}


# Ready buttons that are on the screen but not as a button of the tab's rows,
# each with the place where the user finds it. An id not in this table and not
# in the rows fails the check.
ELSEWHERE = {
    "fontname": "the font name box of the Home tab (Sm::Font)",
    "fontsize": "the font size box of the Home tab (Sm::Size)",
    "parastyle": "the styles gallery of the Home tab (Cell::Gallery)",
    "edit-header": "an entry of the Header & Footer drop-down (hf-menu), as in Euro-Office",
    "edit-footer": "an entry of the Header & Footer drop-down (hf-menu), as in Euro-Office",
    "numpages": "a button of the Header & Footer tab (hf_groups), as in Euro-Office",
    "zoom-in": "the + button of the status bar, as in Euro-Office",
    "zoom-out": "the - button of the status bar, as in Euro-Office",
}


def _body(src, start):
    """The text between the bracket that opens at `start` and the one that closes it.

    The end is found by counting brackets, not by indentation, so that a change of
    layout cannot make the parser swallow the next table without a word.
    """
    open_ch = src[start]
    close_ch = {"[": "]", "{": "}"}[open_ch]
    depth = 0
    i = start
    while i < len(src):
        if src[i] == open_ch:
            depth += 1
        elif src[i] == close_ch:
            depth -= 1
            if depth == 0:
                return src[start + 1 : i]
        i += 1
    return src[start + 1 :]


def row_tables(src):
    """The ids laid out on each tab, by the name of the table in writer/src/rib.rs."""
    out = {}
    for m in re.finditer(r"const (\w+): &\[LItem\] = &\[", src):
        body = _body(src, m.end() - 1)
        ids = set()
        for t in re.findall(r'\("([^"]+)"', body):
            t = t.lstrip("+?")
            if t in ("‖", "[", "]") or t.startswith("#"):
                continue
            ids.add(t)
        out[m.group(1)] = ids
    m = re.search(r"fn home_groups\(\) -> Vec<Grp> \{", src)
    if m:
        out["home_groups"] = set(re.findall(r'\bb\("([^"]+)"\)', _body(src, m.end() - 1)))
    # Every tab but Home starts with the clipboard group
    m = re.search(r"fn clipboard_group\(\) -> Grp \{", src)
    if m:
        clip = set(re.findall(r'\bb\("([^"]+)"\)', _body(src, m.end() - 1)))
        for k in out:
            if k != "home_groups":
                out[k] |= clip
    return out


def main():
    src = (ROOT / "writer/src/rib.rs").read_text(encoding="utf-8")
    rows = row_tables(src)
    if not rows:
        print("並びの表が1つも読めません(writer/src/rib.rs の形が変わった?)")
        return 1

    tabs = ribbon_parse.tables_or_die()["WRITER"]
    missing_tables = []
    invisible = []
    for tab in tabs:
        key = ROWS_OF.get(tab.name)
        if key is None:
            continue  # ファイルの段など、並びを持たない段
        if key not in rows:
            missing_tables.append((tab.name, key))
            continue
        for c in tab.cmds:
            if c.ready and c.id and c.id not in rows[key] and c.id not in ELSEWHERE:
                invisible.append((tab.name, c.id, c.label))

    if missing_tables:
        print("**並びの表が見つかりません**(名前が変わった? この門番が嘘をつく前に落とす)")
        for name, key in missing_tables:
            print(f"  {name} → {key}")
        return 1

    if invisible:
        print(f"**押せるのに見えないボタンが {len(invisible)} 件あります。**")
        print("リボンの表では ready なのに、段の並び(*_ROWS)に載っていません。")
        print("writer/src/rib.rs の並びに足すか、リボンの表から外してください。\n")
        for name, cid, label in invisible:
            print(f"  {name}: {cid}  {label}")
        return 1

    n = sum(len(v) for v in rows.values())
    print(f"writer: 押せるボタンは全部 段の並びに載っています(並びの表 {len(rows)} 枚・{n} 項目)")
    return 0


if __name__ == "__main__":
    sys.exit(main())
