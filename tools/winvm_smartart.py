#!/usr/bin/env python3
"""Have Word and Excel in the Windows VM make files with SmartArt and WordArt (Linux).

    python3 tools/winvm_smartart.py --out DIR [--timeout 300] [--no-pdf] [--keep]

Writes `sa_word.docx` and `sa_excel.xlsx` into DIR (made over COM by
`tools/winvm/smartart_make.ps1`: inline and floating SmartArt, three layouts,
WordArt) and, unless `--no-pdf`, `sa_word.ms.pdf` / `sa_excel.ms.pdf` (Word's
and Excel's own export of them, through `tools/winvm_pdf.py`).

The VM, the sign-in wait, the scheduled task that runs as the signed-in user,
the refusal to start when Word or Excel is already running, and the closing of
Word / Excel without killing them are all those of `tools/winvm_pdf.py`; read
the header there. The VM is shut down at the end only when this run started
it (`--keep` leaves it running).
"""
import argparse
import sys
import time
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import winvm_pdf as w  # noqa: E402

TASK = "officework-smartart-make"
TASK_CLOSE = "officework-smartart-close"


def make(out_dir, timeout):
    R = w.ROOT
    user = w.ps_ok("(Get-CimInstance Win32_ComputerSystem).UserName").strip()
    if not user:
        raise w.VmError("nobody is signed in to Windows; sign in first")
    busy = w.office_running()
    if busy:
        raise w.VmError(f"Word or Excel is already running ({busy}); close it first")
    w.ps_ok(f"New-Item -ItemType Directory -Force {R}\\sa_out | Out-Null; "
            f"Remove-Item -Force {R}\\sa_out\\*,{R}\\sa_done.txt -ErrorAction SilentlyContinue; $true")
    for name in ("smartart_make.ps1", "close.ps1"):
        w.put_script(name)
    since = w.ps_ok("Get-Date -Format s").strip()
    w.register(TASK, "smartart_make.ps1", f"-Root {R}", user)
    w.register(TASK_CLOSE, "close.ps1", f"-Root {R} -Since {since}", user)
    status = 0
    try:
        w.ps_ok(f"Start-ScheduledTask -TaskName '{TASK}'")
        t0 = time.time()
        done = False
        while time.time() - t0 < timeout:
            time.sleep(2)
            if w.ps_ok(f"Test-Path {R}\\sa_done.txt").strip() == "True":
                done = True
                break
        if not done:
            print(f"Word / Excel did not finish in {timeout}s; closing them", file=sys.stderr)
            w.ps_ok(f"Start-ScheduledTask -TaskName '{TASK_CLOSE}'; Start-Sleep 15; "
                    f"Get-Content -Encoding UTF8 {R}\\close.txt")
            status = 1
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
        print(w.ps_ok(f"Get-Content -Encoding UTF8 {R}\\sa_log.txt"), end="")
    finally:
        if status != 2:
            w.ps(f"Stop-ScheduledTask -TaskName '{TASK}' -ErrorAction SilentlyContinue")
        w.ps(f"Unregister-ScheduledTask -TaskName '{TASK}' -Confirm:$false -ErrorAction SilentlyContinue; "
             f"Unregister-ScheduledTask -TaskName '{TASK_CLOSE}' -Confirm:$false -ErrorAction SilentlyContinue")
    made = []
    for name in ("sa_word.docx", "sa_excel.xlsx"):
        try:
            data = w.get(f"{R}\\sa_out\\{name}")
        except w.VmError:
            print(f"× {name}: not made", file=sys.stderr)
            status = status or 1
            continue
        dst = out_dir / name
        dst.write_bytes(data)
        print(f"→ {dst}")
        made.append(dst)
    return status, made


def main():
    ap = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    ap.add_argument("--out", type=Path, required=True)
    ap.add_argument("--timeout", type=int, default=300)
    ap.add_argument("--no-pdf", action="store_true")
    ap.add_argument("--keep", action="store_true", help="leave the VM running if the tool started it")
    a = ap.parse_args()
    a.out.mkdir(parents=True, exist_ok=True)
    started = False
    status = 2
    try:
        if not w.running():
            w.start_vm()
            started = True
            w.wait_for_sign_in()
        status, made = make(a.out, a.timeout)
        if made and not a.no_pdf and status == 0:
            status = w.run(made, a.out, a.timeout) or status
    except w.VmError as e:
        print(f"winvm_smartart: {e}", file=sys.stderr)
    finally:
        if started and not a.keep:
            try:
                if not w.office_running():
                    w.shut_down()
                else:
                    print("Word or Excel is still running; the VM is left on", file=sys.stderr)
            except w.VmError as e:
                print(f"winvm_smartart: {e}", file=sys.stderr)
    sys.exit(status)


if __name__ == "__main__":
    main()
