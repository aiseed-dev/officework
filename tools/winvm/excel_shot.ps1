# Open every xlsx in <Root>\shot_in in Excel on screen, at 100% with A1 at the
# top left, and save a picture of Excel's window as <Root>\shot_out\<name>.png.
#
# tools/winvm_screen.py copies this into the Windows VM and runs it as the
# signed-in user (a scheduled task), since a window can only be drawn on that
# user's desktop. The workbook is opened read-only and closed without saving.
# Excel is quit the normal way and never killed (see ms_pdf.ps1). Writes
# <Root>\shot_log.txt as it goes and <Root>\shot_done.txt at the end.
param([string]$Root = 'C:\owcmp')

$in = Join-Path $Root 'shot_in'
$out = [string](Join-Path $Root 'shot_out')
$log = Join-Path $Root 'shot_log.txt'
New-Item -ItemType Directory -Force $out | Out-Null
Remove-Item -Force -ErrorAction SilentlyContinue (Join-Path $Root 'shot_done.txt')
Set-Content -Encoding UTF8 $log ('start ' + (Get-Date -Format s))
function Log($s) { Add-Content -Encoding UTF8 $log ((Get-Date -Format HH:mm:ss) + ' ' + $s) }

Add-Type -AssemblyName System.Drawing
Add-Type @'
using System;
using System.Runtime.InteropServices;
public class Win {
  [StructLayout(LayoutKind.Sequential)] public struct RECT { public int L, T, R, B; }
  [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out RECT r);
  [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr h);
  [DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
  [DllImport("user32.dll")] public static extern int GetDpiForWindow(IntPtr h);
}
'@
[Win]::SetProcessDPIAware() | Out-Null

$books = @(Get-ChildItem $in -Filter *.xlsx)
if ($books.Count -gt 0) {
  $xl = New-Object -ComObject Excel.Application
  $xl.Visible = $true
  $xl.DisplayAlerts = $false
  Log ('Excel ' + $xl.Version + ' build ' + $xl.Build)
  foreach ($f in $books) {
    try {
      # Excel rejects calls while it is still starting up: ask again. A book it
      # finds damaged (a relationship to a part that is not there) never opens
      # with the warnings off: 0x800A03EC every time
      $wb = $null
      for ($try = 0; $try -lt 8 -and -not $wb; $try++) {
        try { $wb = $xl.Workbooks.Open([string]$f.FullName, 0, $true) } catch { if ($try -eq 0) { Log ('  first try: 0x{0:X8} {1}' -f $_.Exception.HResult, $_.Exception.Message) }; Start-Sleep -Seconds 1 }
      }
      if (-not $wb) { throw 'Workbooks.Open did not open' }
      $xl.WindowState = -4137   # xlMaximized
      $w = $xl.ActiveWindow
      $w.Zoom = 100
      $w.ScrollRow = 1
      $w.ScrollColumn = 1
      [void]$wb.ActiveSheet.Range('A1').Select()
      $h = [IntPtr]$xl.Hwnd
      [Win]::SetForegroundWindow($h) | Out-Null
      Start-Sleep -Seconds 3
      $r = New-Object Win+RECT
      [Win]::GetWindowRect($h, [ref]$r) | Out-Null
      $dpi = [Win]::GetDpiForWindow($h)
      $bw, $bh = ($r.R - $r.L), ($r.B - $r.T)
      $bmp = New-Object System.Drawing.Bitmap $bw, $bh
      $g = [System.Drawing.Graphics]::FromImage($bmp)
      $g.CopyFromScreen($r.L, $r.T, 0, 0, $bmp.Size)
      $png = [string](Join-Path $out ($f.BaseName + '.png'))
      $bmp.Save($png, [System.Drawing.Imaging.ImageFormat]::Png)
      $g.Dispose(); $bmp.Dispose()
      Log ('ok   ' + $f.Name + ' ' + $bw + 'x' + $bh + ' dpi ' + $dpi)
      $wb.Close($false)
    } catch {
      Log ('fail ' + $f.Name + ' ' + $_.Exception.Message)
    }
  }
  $xl.Quit()
  [void][Runtime.InteropServices.Marshal]::ReleaseComObject($xl)
}
Log 'end'
Set-Content -Encoding UTF8 (Join-Path $Root 'shot_done.txt') 'done'
