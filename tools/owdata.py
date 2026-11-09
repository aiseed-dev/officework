"""Where the comparison tools keep their data, outside git.

On the Debian PC everything lives under /mnt/hdd2/officework (decided by the
owner on 2026-11-09: nothing new directly under the home folder). Another
folder can be named with OFFICEWORK_DATA. A machine without that folder (the
Mac, where Excel saves only under ~/Documents) keeps the old places: the
corpora in ~/<kind>-corpus and the outputs in ~/Documents/officework-cmp.
"""
import os
from pathlib import Path

BASE = Path(os.environ.get("OFFICEWORK_DATA", "/mnt/hdd2/officework"))


def _here() -> bool:
    return BASE.is_dir()


def corpus(kind: str) -> Path:
    """The folder of the collected files of one kind: docx, xlsx, odt or ods."""
    return BASE / f"{kind}-corpus" if _here() else Path.home() / f"{kind}-corpus"


def cmp(*parts: str) -> Path:
    """The folder of the comparison outputs (PDFs, results, templates, ECMA-376)."""
    root = BASE / "cmp" if _here() else Path.home() / "Documents" / "officework-cmp"
    return root.joinpath(*parts)
