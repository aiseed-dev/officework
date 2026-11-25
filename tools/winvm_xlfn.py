#!/usr/bin/env python3
"""Open xlsx files in Excel in the Windows 11 VM and let Excel save them again (Linux).

    python3 tools/winvm_xlfn.py in1.xlsx [in2.xlsx ...] --out DIR

For each file, DIR gets `<name>.dump.tsv` (what Excel sees: formulas, values, conditional
formats, data validations) and `<name>.saved.xlsx` (the file Excel wrote). The VM handling is
the one of tools/winvm_pdf.py: nothing is started when Word or Excel is already running, Excel
is closed the normal way and never killed, and a VM that was already running stays running.
"""
import argparse
import sys
import time
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import winvm_pdf as w  # noqa: E402


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("files", nargs="+")
    ap.add_argument("--out", required=True)
    ap.add_argument("--timeout", type=int, default=300)
    a = ap.parse_args()
    out = Path(a.out)
    out.mkdir(parents=True, exist_ok=True)
    root = w.ROOT
    if not w.running():
        raise w.VmError("the VM is not running; start it and sign in first (this tool does not start it)")
    user = w.ps_ok("(Get-CimInstance Win32_ComputerSystem).UserName").strip()
    if not user:
        raise w.VmError("nobody is signed in to Windows")
    busy = w.office_running()
    if busy:
        raise w.VmError(f"Word or Excel is already running ({busy}); close it first")
    w.ps_ok(f"New-Item -ItemType Directory -Force {root}\\in,{root}\\out | Out-Null; "
            f"Remove-Item -Force {root}\\in\\*,{root}\\out\\*,{root}\\done.txt -ErrorAction SilentlyContinue; $true")
    for name in ("xlfn_excel.ps1", "close.ps1"):
        w.put_script(name)
    for f in a.files:
        w.put(Path(f).read_bytes(), f"{root}\\in\\{Path(f).name}")
    since = w.ps_ok("Get-Date -Format s").strip()
    task, task_close = "officework-xlfn", "officework-xlfn-close"
    w.register(task, "xlfn_excel.ps1", f"-Root {root}", user)
    w.register(task_close, "close.ps1", f"-Root {root} -Since {since}", user)
    try:
        w.ps_ok(f"Start-ScheduledTask -TaskName '{task}'")
        t0 = time.time()
        done = False
        while time.time() - t0 < a.timeout:
            time.sleep(3)
            if w.ps_ok(f"Test-Path {root}\\done.txt").strip() == "True":
                done = True
                break
        if not done:
            print(f"Excel did not finish in {a.timeout}s; closing it", file=sys.stderr)
            w.ps_ok(f"Start-ScheduledTask -TaskName '{task_close}'; Start-Sleep 15")
        left = ""
        for _ in range(45):
            left = w.ps_ok("@(Get-Process EXCEL -ErrorAction SilentlyContinue | "
                           f"Where-Object {{ $_.StartTime -ge [datetime]::Parse('{since}') }} | "
                           "ForEach-Object { $_.ProcessName + ' ' + $_.Id }) -join ', '").strip()
            if not left:
                break
            time.sleep(2)
        if left:
            raise w.VmError(f"Excel is still running in Windows ({left}); it was not killed. Close it there")
        print(w.ps_ok(f"Get-Content -Encoding UTF8 {root}\\log.txt"), end="", file=sys.stderr)
        for f in a.files:
            n = Path(f).stem
            for suffix in (".dump.tsv", ".saved.xlsx"):
                try:
                    (out / (n + suffix)).write_bytes(w.get(f"{root}\\out\\{n}{suffix}"))
                except w.VmError as e:
                    print(f"{n}{suffix}: {e}", file=sys.stderr)
        (out / "version.txt").write_bytes(w.get(f"{root}\\out\\version.txt"))
    finally:
        w.ps(f"Unregister-ScheduledTask -TaskName '{task}' -Confirm:$false -ErrorAction SilentlyContinue; "
             f"Unregister-ScheduledTask -TaskName '{task_close}' -Confirm:$false -ErrorAction SilentlyContinue")


if __name__ == "__main__":
    main()
