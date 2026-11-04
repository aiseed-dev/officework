# Open every xlsx in <Root>\geom_in in Excel (hidden, read-only) and write what
# Excel says of the sheet's grid to <Root>\geom_out\<name>.json: the Normal
# style's font, the default row height and column width, and the height (points)
# of every row and the width (points) of every column up to the used range plus
# a margin, for every sheet.
#
# tools/winvm_geom.py copies this into the Windows VM and runs it as the
# signed-in user (a scheduled task). Excel is quit the normal way and never
# killed (see ms_pdf.ps1). Writes <Root>\geom_log.txt as it goes and
# <Root>\geom_done.txt at the end.
param([string]$Root = 'C:\owcmp', [int]$Extra = 12, [switch]$Activate)

$in = Join-Path $Root 'geom_in'
$out = [string](Join-Path $Root 'geom_out')
$log = Join-Path $Root 'geom_log.txt'
New-Item -ItemType Directory -Force $out | Out-Null
Remove-Item -Force -ErrorAction SilentlyContinue (Join-Path $Root 'geom_done.txt')
Set-Content -Encoding UTF8 $log ('start ' + (Get-Date -Format s))
function Log($s) { Add-Content -Encoding UTF8 $log ((Get-Date -Format HH:mm:ss) + ' ' + $s) }

$books = @(Get-ChildItem $in -Filter *.xlsx)
$failed = 0
if ($books.Count -gt 0) {
  $xl = New-Object -ComObject Excel.Application
  $xl.Visible = $false
  $xl.DisplayAlerts = $false
  Log ('Excel ' + $xl.Version + ' build ' + $xl.Build)
  try {
  foreach ($f in $books) {
    # Excel that cannot open three workbooks in a row will not open the rest:
    # stop, close and quit instead of running to the timeout
    if ($failed -ge 3) { Log 'abort: three workbooks in a row did not open'; break }
    try {
      $wb = $null
      for ($try = 0; $try -lt 4 -and -not $wb; $try++) {
        try { $wb = $xl.Workbooks.Open([string]$f.FullName, 0, $true) } catch {
          if ($try -eq 0) { Log ('  first try: 0x{0:X8} {1}' -f $_.Exception.HResult, $_.Exception.Message) }
          Start-Sleep -Seconds 1 }
      }
      if (-not $wb) { throw 'Workbooks.Open did not answer' }
      $normal = $wb.Styles.Item('Normal')
      $res = [ordered]@{
        file = $f.Name
        excel = ($xl.Version + '.' + $xl.Build)
        normal_font = $normal.Font.Name
        normal_size = $normal.Font.Size
        sheets = @()
      }
      foreach ($ws in $wb.Worksheets) {
        # A sheet that is not shown has its rows fitted late: show each first
        if ($Activate) { $ws.Activate() }
        $used = $ws.UsedRange
        $lastRow = $used.Row + $used.Rows.Count - 1
        $lastCol = $used.Column + $used.Columns.Count - 1
        $nr = [Math]::Min($lastRow + $Extra, 200)
        $nc = [Math]::Min($lastCol + 3, 60)
        $rows = @(); $cols = @()
        for ($r = 1; $r -le $nr; $r++) { $rows += [Math]::Round($ws.Rows.Item($r).RowHeight, 3) }
        for ($c = 1; $c -le $nc; $c++) {
          $col = $ws.Columns.Item($c)
          $cols += , @([Math]::Round($col.Width, 3), [Math]::Round($col.ColumnWidth, 4))
        }
        $res.sheets += [ordered]@{
          name = $ws.Name
          used = $used.Address($false, $false)
          standard_width_chars = $ws.StandardWidth
          standard_height = $ws.StandardHeight
          row_pt = $rows
          col_pt_chars = $cols
        }
      }
      $json = $res | ConvertTo-Json -Depth 8 -Compress
      [IO.File]::WriteAllText([string](Join-Path $out ($f.BaseName + '.json')), $json, (New-Object Text.UTF8Encoding $false))
      Log ('ok   ' + $f.Name)
      $wb.Close($false)
      $failed = 0
    } catch {
      $failed++
      Log ('fail ' + $f.Name + ' ' + $_.Exception.Message)
      # close whatever is open so that nothing is left behind
      try { foreach ($b in @($xl.Workbooks)) { $b.Close($false) } } catch {}
    }
  }
  } finally {
    try { foreach ($b in @($xl.Workbooks)) { $b.Close($false) } } catch {}
    try { $xl.Quit() } catch { Log ('quit: ' + $_.Exception.Message) }
    [void][Runtime.InteropServices.Marshal]::ReleaseComObject($xl)
  }
}
Log 'end'
Set-Content -Encoding UTF8 (Join-Path $Root 'geom_done.txt') 'done'
