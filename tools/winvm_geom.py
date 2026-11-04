#!/usr/bin/env python3
"""Ask Excel in the Windows VM how big the rows and columns of xlsx files are.

    python3 tools/winvm_geom.py book.xlsx [more.xlsx …] --out DIR [--timeout 300] [--keep]

Each `<name>.xlsx` gives `<name>.geom.json` in DIR: Excel's version, the Normal
style's font, and per sheet the default row height and column width, the height
in points of every row and the width in points (and in digits) of every column
(`tools/winvm/excel_geom.ps1`). `tools/xlsx_geom_compare.py` sets it beside
the sizes officework computes.

It works as `tools/winvm_screen.py` does: the VM is started if it is off and
shut down afterwards, files go in and out through the guest agent, and the
script runs as the signed-in user through a scheduled task. Excel runs hidden
and is never killed.
"""
import argparse
import sys
import time
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import winvm_pdf as w  # noqa: E402

TASK = "officework-excel-geom"
TASK_CLOSE = "officework-excel-geom-close"


def run(sources, out_dir, timeout, activate=False):
    R = w.ROOT
    user = w.ps_ok("(Get-CimInstance Win32_ComputerSystem).UserName").strip()
    if not user:
        raise w.VmError("nobody is signed in to Windows; sign in first")
    busy = w.office_running()
    if busy:
        raise w.VmError(f"Word or Excel is already running ({busy}); close it first")
    # `; $true`: see winvm_pdf.run
    w.ps_ok(f"New-Item -ItemType Directory -Force {R}\\geom_in,{R}\\geom_out | Out-Null; "
            f"Remove-Item -Force {R}\\geom_in\\*,{R}\\geom_out\\*,{R}\\geom_done.txt -ErrorAction SilentlyContinue; $true")
    for name in ("excel_geom.ps1", "close.ps1"):
        w.put_script(name)
    for src in sources:
        w.put(src.read_bytes(), f"{R}\\geom_in\\{src.name}")
    since = w.ps_ok("Get-Date -Format s").strip()
    w.register(TASK, "excel_geom.ps1", f"-Root {R}" + (" -Activate" if activate else ""), user)
    w.register(TASK_CLOSE, "close.ps1", f"-Root {R} -Since {since}", user)
    status = 0
    try:
        w.ps_ok(f"Start-ScheduledTask -TaskName '{TASK}'")
        t0 = time.time()
        done = False
        while time.time() - t0 < timeout:
            time.sleep(2)
            if w.ps_ok(f"Test-Path {R}\\geom_done.txt").strip() == "True":
                done = True
                break
        if not done:
            print(f"Excel did not finish in {timeout}s; closing it", file=sys.stderr)
            w.ps_ok(f"Start-ScheduledTask -TaskName '{TASK_CLOSE}'; Start-Sleep 15; "
                    f"Get-Content -Encoding UTF8 {R}\\close.txt")
        left = ""
        for _ in range(15):
            left = w.ps_ok("@(Get-Process EXCEL -ErrorAction SilentlyContinue | "
                           f"Where-Object {{ $_.StartTime -ge [datetime]::Parse('{since}') }} | "
                           "ForEach-Object { $_.ProcessName + ' ' + $_.Id }) -join ', '").strip()
            if not left:
                break
            time.sleep(2)
        if not left:
            # An Excel was seen 10 seconds after a run had quit its own
            # (2026-11-04, cause not found): look again after a pause
            time.sleep(20)
            left = w.ps_ok("@(Get-Process EXCEL -ErrorAction SilentlyContinue | "
                           f"Where-Object {{ $_.StartTime -ge [datetime]::Parse('{since}') }} | "
                           "ForEach-Object { $_.ProcessName + ' ' + $_.Id }) -join ', '").strip()
        if left:
            # Who started it: the parent and the command line say
            print(w.ps_ok("Get-CimInstance Win32_Process -Filter \"Name='EXCEL.EXE'\" | ForEach-Object { "
                          "'EXCEL ' + $_.ProcessId + ' parent=' + $_.ParentProcessId + ' ' + "
                          "(Get-Process -Id $_.ParentProcessId -ErrorAction SilentlyContinue).ProcessName + "
                          "' started ' + $_.CreationDate + ' ' + $_.CommandLine }; $true"), file=sys.stderr)
            print(f"STILL RUNNING in Windows: {left}. Not killed; close it there", file=sys.stderr)
            status = 2
        print(w.ps_ok(f"Get-Content -Encoding UTF8 {R}\\geom_log.txt"), end="")
    finally:
        if status != 2:
            w.ps(f"Stop-ScheduledTask -TaskName '{TASK}' -ErrorAction SilentlyContinue")
        w.ps(f"Unregister-ScheduledTask -TaskName '{TASK}' -Confirm:$false -ErrorAction SilentlyContinue; "
             f"Unregister-ScheduledTask -TaskName '{TASK_CLOSE}' -Confirm:$false -ErrorAction SilentlyContinue")
    for src in sources:
        dst = out_dir / (src.stem + ".geom.json")
        try:
            dst.write_bytes(w.get(f"{R}\\geom_out\\{src.stem}.json"))
            print(f"→ {dst}")
        except w.VmError:
            print(f"× {src.name}: no answer", file=sys.stderr)
            status = status or 1
    return status


def main():
    ap = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    ap.add_argument("files", nargs="+", type=Path)
    ap.add_argument("--out", type=Path, required=True)
    ap.add_argument("--timeout", type=int, default=300)
    ap.add_argument("--activate", action="store_true", help="show every sheet before measuring it")
    ap.add_argument("--keep", action="store_true", help="leave the VM running if the tool started it")
    a = ap.parse_args()
    bad = [f for f in a.files if f.suffix.lower() != ".xlsx" or not f.is_file()]
    if bad:
        ap.error("not an xlsx file: " + ", ".join(map(str, bad)))
    a.out.mkdir(parents=True, exist_ok=True)
    # Excel keeps running without a window when it is asked to open a file it
    # cannot, so a file that is not a sound package is never sent
    import xlsx_package_check as chk
    broken = {str(f): chk.problems(str(f)) for f in a.files}
    broken = {k: v for k, v in broken.items() if v}
    if broken:
        for k, v in broken.items():
            print(f"winvm_geom: {k} is not a sound package: {v[:3]}", file=sys.stderr)
        sys.exit(1)
    started, status = False, 2
    try:
        if not w.running():
            w.start_vm()
            started = True
            w.wait_for_sign_in()
        status = run([f.resolve() for f in a.files], a.out, a.timeout, a.activate)
    except w.VmError as e:
        print(f"winvm_geom: {e}", file=sys.stderr)
    finally:
        if started and not a.keep:
            try:
                if not w.office_running():
                    w.shut_down()
                else:
                    print("Excel is still running; the VM is left on", file=sys.stderr)
            except w.VmError as e:
                print(f"winvm_geom: {e}", file=sys.stderr)
    sys.exit(status)


if __name__ == "__main__":
    main()
