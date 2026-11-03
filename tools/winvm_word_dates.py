#!/usr/bin/env python3
"""Ask Word in the Windows VM what the date and time pictures of `\\@` give, and keep
the answers as the fixture of `engine/tests/word_date_pictures.rs`.

    python3 tools/winvm_word_dates.py WORKDIR [--fixture engine/tests/data/word_date_pictures.tsv]

`tools/word_fields_sample.py` makes the files (`CREATEDATE` fields, one per picture, for
five moments, in a `ja-JP` and an `en-US` run, and the same pictures as `DATE` fields);
`tools/winvm_word.py` has Word update them. The fixture has the lines
`moment <TAB> language <TAB> picture <TAB> Word's answer`, where the moment is the local
time Word reports for the creation date (the VM's own zone, seconds cut off by Word).
The `DATE` answers are printed next to the clock Word reports, for a look; they are not
kept, since the clock moves.
"""
import json
import re
import sys
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))
import winvm_word  # noqa: E402
import word_fields_sample  # noqa: E402


def main():
    args = sys.argv[1:]
    fixture = HERE.parent / "engine/tests/data/word_date_pictures.tsv"
    if "--fixture" in args:
        i = args.index("--fixture")
        fixture = Path(args[i + 1])
        del args[i:i + 2]
    work = Path(args[0]).resolve()
    word_fields_sample.build(work / "in")
    files = sorted((work / "in").glob("datepics-*.docx"))
    res = winvm_word.probe(files, work / "out", update=True)
    lines = []
    for name, r in sorted(res.items()):
        kind = Path(name).stem.split("-")[1]
        fields = r["stories"][0]["fields"]
        if kind == "now":
            print("DATE answers at", r["clock"])
            for f in fields:
                print("  ", f["code"].strip(), "->", f["result"])
            continue
        for f in fields:
            pic = re.search(r'\\@ "(.*)"\s*$', f["code"].strip()).group(1)
            lines.append(f"{r['createdIso']}\t{kind}\t{pic}\t{f['result']}")
    header = ["# What Word answers to CREATEDATE \\@ \"picture\" (tools/winvm_word_dates.py).",
              f"# Word {next(iter(res.values()))['build']}, 2026-11-04.",
              "# moment (local, seconds cut off) <TAB> language of the run (ja = ja-JP, en = en-US) <TAB> picture <TAB> answer"]
    fixture.parent.mkdir(parents=True, exist_ok=True)
    fixture.write_text("\n".join(header + lines) + "\n", encoding="utf-8")
    print(f"{len(lines)} answers in {fixture}")


if __name__ == "__main__":
    main()
