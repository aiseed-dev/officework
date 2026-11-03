#!/usr/bin/env python3
"""Ask Word in the Windows VM what it sees in docx files, and get its PDFs (Linux).

    python3 tools/winvm_word.py a.docx b.docx --out DIR [--update] [--markup] [--timeout 300]

For each `<name>.docx` it writes, in DIR, `<name>.json` (what
`tools/winvm/word_probe.ps1` records: whether the file opened without repair,
the revisions, comments and fields of every story, Word's options and
clock), `<name>.ms.pdf` (Word's export) and, with `--markup`,
`<name>.markup.pdf` (the export with markup) and, with `--print`, `<name>.print.pdf`
(PrintOut to a PDF printer, if that is Word's active printer). `--update` works every field
out again before the export, the way printing does.

It shares its parts with `tools/winvm_pdf.py` (read the header there for how
the VM is reached, why Word runs as the signed-in user and why it is never
killed). The VM is started if it is off and shut down again; one that was
already running is left running. If Word or Excel is already running nothing is
started: it may be a window of the user. After a run the tool checks that no
Word is left. `import winvm_word` also gives `probe(files, out_dir, ...)` to
other scripts; it returns the parsed JSON of each file.
"""
import argparse
import json
import sys
import time
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import winvm_pdf as w  # noqa: E402

TASK = "officework-word-probe"
TASK_CLOSE = "officework-word-probe-close"


def run(sources, out_dir, timeout, update=False, markup=False, do_print=False):
    R = w.ROOT
    user = w.ps_ok("(Get-CimInstance Win32_ComputerSystem).UserName").strip()
    if not user:
        raise w.VmError("nobody is signed in to Windows; sign in first")
    busy = w.office_running()
    if busy:
        raise w.VmError(f"Word or Excel is already running ({busy}); close it first")
    # `; $true`: see winvm_pdf.run
    w.ps_ok(f"New-Item -ItemType Directory -Force {R}\\wp_in,{R}\\wp_out | Out-Null; "
            f"Remove-Item -Force {R}\\wp_in\\*,{R}\\wp_out\\*,{R}\\wp_done.txt -ErrorAction SilentlyContinue; $true")
    for name in ("word_probe.ps1", "close.ps1"):
        w.put_script(name)
    for src in sources:
        w.put(src.read_bytes(), f"{R}\\wp_in\\{src.name}")
    since = w.ps_ok("Get-Date -Format s").strip()
    flags = (" -Update" if update else "") + (" -Markup" if markup else "") + (" -Print" if do_print else "")
    w.register(TASK, "word_probe.ps1", f"-Root {R}{flags}", user)
    w.register(TASK_CLOSE, "close.ps1", f"-Root {R} -Since {since}", user)
    status = 0
    try:
        w.ps_ok(f"Start-ScheduledTask -TaskName '{TASK}'")
        t0 = time.time()
        done = False
        while time.time() - t0 < timeout:
            time.sleep(2)
            if w.ps_ok(f"Test-Path {R}\\wp_done.txt").strip() == "True":
                done = True
                break
        if not done:
            print(f"Word did not finish in {timeout}s; closing it", file=sys.stderr)
            w.ps_ok(f"Start-ScheduledTask -TaskName '{TASK_CLOSE}'; Start-Sleep 15; "
                    f"Get-Content -Encoding UTF8 {R}\\close.txt")
        left = ""
        for _ in range(15):
            left = w.ps_ok("@(Get-Process WINWORD,EXCEL -ErrorAction SilentlyContinue | "
                           f"Where-Object {{ $_.StartTime -ge [datetime]::Parse('{since}') }} | "
                           "ForEach-Object { $_.ProcessName + ' ' + $_.Id }) -join ', '").strip()
            if not left:
                break
            time.sleep(2)
        if left:
            print(f"STILL RUNNING in Windows: {left}. Not killed; close it there", file=sys.stderr)
            status = 2
        print(w.ps_ok(f"Get-Content -Encoding UTF8 {R}\\wp_log.txt"), end="")
    finally:
        if status != 2:
            w.ps(f"Stop-ScheduledTask -TaskName '{TASK}' -ErrorAction SilentlyContinue")
        w.ps(f"Unregister-ScheduledTask -TaskName '{TASK}' -Confirm:$false -ErrorAction SilentlyContinue; "
             f"Unregister-ScheduledTask -TaskName '{TASK_CLOSE}' -Confirm:$false -ErrorAction SilentlyContinue")
    out_dir.mkdir(parents=True, exist_ok=True)
    results = {}
    for src in sources:
        for suffix in (".json", ".ms.pdf", ".markup.pdf", ".print.pdf"):
            remote = f"{R}\\wp_out\\{src.stem}{suffix}"
            if w.ps_ok(f"Test-Path '{remote}'").strip() != "True":
                continue
            data = w.get(remote)
            (out_dir / (src.stem + suffix)).write_bytes(data)
            if suffix == ".json":
                results[src.name] = json.loads(data.decode("utf-8-sig"))
        if src.name not in results:
            print(f"x {src.name}: no result", file=sys.stderr)
            status = status or 1
    return status, results


def probe(sources, out_dir, timeout=300, update=False, markup=False, do_print=False):
    """Run the probe, starting the VM when it is off. Returns the parsed JSON of each file."""
    started, results = False, {}
    try:
        if not w.running():
            w.start_vm()
            started = True
            w.wait_for_sign_in()
        status, results = run([Path(f).resolve() for f in sources], Path(out_dir), timeout, update, markup, do_print)
        if status:
            raise w.VmError(f"the run ended with status {status}")
    finally:
        if started:
            try:
                if not w.office_running():
                    w.shut_down()
            except w.VmError as e:
                print(f"winvm_word: {e}", file=sys.stderr)
    return results


def main():
    ap = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    ap.add_argument("files", nargs="+", type=Path)
    ap.add_argument("--out", type=Path, required=True)
    ap.add_argument("--update", action="store_true", help="update every field before the export")
    ap.add_argument("--markup", action="store_true", help="also export with markup")
    ap.add_argument("--print", dest="do_print", action="store_true",
                    help="also print with PrintOut when Word's active printer is a PDF printer")
    ap.add_argument("--timeout", type=int, default=300)
    a = ap.parse_args()
    bad = [f for f in a.files if f.suffix.lower() != ".docx" or not f.is_file()]
    if bad:
        ap.error("not a docx file: " + ", ".join(map(str, bad)))
    names = [f.name for f in a.files]
    if len(set(names)) != len(names):
        ap.error("two files have the same name")
    try:
        probe(a.files, a.out, a.timeout, a.update, a.markup, a.do_print)
    except w.VmError as e:
        print(f"winvm_word: {e}", file=sys.stderr)
        sys.exit(2)


if __name__ == "__main__":
    main()
