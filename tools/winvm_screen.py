#!/usr/bin/env python3
"""Have Excel in the Windows VM show xlsx files and take a picture of its window.

    python3 tools/winvm_screen.py book.xlsx [more.xlsx …] [--out DIR] [--timeout 300] [--keep]

Each `<name>.xlsx` gives `<name>.excel.png`: Excel's window, maximized, at a
zoom of 100% with A1 at the top left. `tools/grid_compare.py` compares it with
a picture of officework's screen (`tools/nested_display.py shot`).

It works as `tools/winvm_pdf.py` does and reuses its parts: the VM is started
if it is off and shut down afterwards, someone signs in to Windows (the tool
does not), files go in and out through the guest agent, and
`tools/winvm/excel_shot.ps1` runs as the signed-in user through a scheduled
task, since a window is drawn only on that user's desktop. Excel is never
killed. The window shows on the VM's own screen, not on the desktop of the
machine the VM runs on.
"""
import argparse
import sys
import time
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import winvm_pdf as w  # noqa: E402

TASK = "officework-excel-shot"


def run(sources, out_dir, timeout):
    R = w.ROOT
    user = w.ps_ok("(Get-CimInstance Win32_ComputerSystem).UserName").strip()
    if not user:
        raise w.VmError("nobody is signed in to Windows; sign in first")
    busy = w.office_running()
    if busy:
        raise w.VmError(f"Word or Excel is already running ({busy}); close it first")
    # `; $true`: Remove-Item on a missing path sets $? to false even with
    # SilentlyContinue, so powershell.exe would exit with 1 on the first run
    w.ps_ok(f"New-Item -ItemType Directory -Force {R}\\shot_in,{R}\\shot_out | Out-Null; "
            f"Remove-Item -Force {R}\\shot_in\\*,{R}\\shot_out\\*,{R}\\shot_done.txt -ErrorAction SilentlyContinue; $true")
    w.put_script("excel_shot.ps1")
    for src in sources:
        w.put(src.read_bytes(), f"{R}\\shot_in\\{src.name}")
    w.register(TASK, "excel_shot.ps1", f"-Root {R}", user)
    try:
        w.ps_ok(f"Start-ScheduledTask -TaskName '{TASK}'")
        t0 = time.time()
        while time.time() - t0 < timeout:
            time.sleep(3)
            if w.ps_ok(f"Test-Path {R}\\shot_done.txt").strip() == "True":
                break
        else:
            print("Excel did not finish in time; it is left for you to close in Windows", file=sys.stderr)
        print(w.ps_ok(f"Get-Content -Encoding UTF8 {R}\\shot_log.txt"), end="")
    finally:
        w.ps(f"Unregister-ScheduledTask -TaskName '{TASK}' -Confirm:$false -ErrorAction SilentlyContinue")
    status = 0
    for src in sources:
        dst = (out_dir or src.parent) / (src.stem + ".excel.png")
        try:
            dst.write_bytes(w.get(f"{R}\\shot_out\\{src.stem}.png"))
            print(f"→ {dst}")
        except w.VmError:
            print(f"× {src.name}: no picture", file=sys.stderr)
            status = 1
    return status


def main():
    ap = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    ap.add_argument("files", nargs="+", type=Path)
    ap.add_argument("--out", type=Path)
    ap.add_argument("--timeout", type=int, default=300)
    ap.add_argument("--keep", action="store_true", help="leave the VM running if the tool started it")
    a = ap.parse_args()
    bad = [f for f in a.files if f.suffix.lower() != ".xlsx" or not f.is_file()]
    if bad:
        ap.error("not an xlsx file: " + ", ".join(map(str, bad)))
    if a.out:
        a.out.mkdir(parents=True, exist_ok=True)
    started, status = False, 2
    try:
        if not w.running():
            w.start_vm()
            started = True
            w.wait_for_sign_in()
        status = run([f.resolve() for f in a.files], a.out, a.timeout)
    except w.VmError as e:
        print(f"winvm_screen: {e}", file=sys.stderr)
    finally:
        if started and not a.keep:
            try:
                if not w.office_running():
                    w.shut_down()
                else:
                    print("Excel is still running; the VM is left on", file=sys.stderr)
            except w.VmError as e:
                print(f"winvm_screen: {e}", file=sys.stderr)
    sys.exit(status)


if __name__ == "__main__":
    main()
