# Open each <Root>\in\*.xlsx in Excel, calculate, write what Excel sees to <Root>\out\<name>.dump.tsv
# and let Excel save a copy as <Root>\out\<name>.saved.xlsx.
#
# tools/winvm_xlfn.py copies this into the Windows VM and runs it as the signed-in user (a scheduled
# task). Used to check the prefixes _xlfn. / _xlws. / _xlpm. of newer functions in a file:
# does the file open (a file that needs repair loses formulas, see the line "repair"), does every
# cell compute (no #NAME?), and which names does Excel write when it saves.
#
# dump.tsv lines: cell TAB formula (local English form, as the formula bar shows it) TAB value text
# TAB error flag. Conditional formats and data validations come as "cond" and "validation" lines.
param([string]$Root = 'C:\owcmp')

$in = Join-Path $Root 'in'
$out = Join-Path $Root 'out'
$log = Join-Path $Root 'log.txt'
New-Item -ItemType Directory -Force $out | Out-Null
Remove-Item -Force -ErrorAction SilentlyContinue (Join-Path $Root 'done.txt')
Set-Content -Encoding UTF8 $log ('start ' + (Get-Date -Format s))
function Log($s) { Add-Content -Encoding UTF8 $log ((Get-Date -Format HH:mm:ss) + ' ' + $s) }

$excel = New-Object -ComObject Excel.Application
try {
  $excel.DisplayAlerts = $false
  $excel.Visible = $false
  $excel.AutomationSecurity = 3
  Log ('Excel ' + $excel.Version + ' build ' + $excel.Build)
  Set-Content -Encoding UTF8 (Join-Path $out 'version.txt') ('Excel ' + $excel.Version + ' build ' + $excel.Build)
  foreach ($f in (Get-ChildItem $in -Filter *.xlsx)) {
    $name = [IO.Path]::GetFileNameWithoutExtension($f.Name)
    $lines = New-Object System.Collections.Generic.List[string]
    try {
      $path = [string]$f.FullName
      # The first call can fail while Excel is still starting up: try again
      $wb = $null
      for ($try = 0; $try -lt 5 -and -not $wb; $try++) {
        try { $wb = $excel.Workbooks.Open($path, 0, $true) } catch { Log ('open try ' + $try + ': 0x{0:X8} {1}' -f $_.Exception.HResult, $_.Exception.Message); Start-Sleep -Seconds 2 }
      }
      if (-not $wb) { throw 'Excel could not open the file' }
      $excel.CalculateFull()
      $ws = $wb.Worksheets.Item(1)
      $ur = $ws.UsedRange
      $lines.Add("used`t" + $ur.Address($false, $false))
      foreach ($c in $ur.Cells) {
        if ($c.HasFormula) {
          $txt = [string]$c.Text
          $v = $c.Value2
          $isErr = ($v -is [int]) -and ($txt.StartsWith('#'))
          $lines.Add(("{0}`t{1}`t{2}`t{3}" -f $c.Address($false, $false), $c.Formula, $txt, $isErr))
        }
      }
      $nc = $ws.Cells.FormatConditions.Count
      for ($i = 1; $i -le $nc; $i++) {
        $fc = $ws.Cells.FormatConditions.Item($i)
        $lines.Add("cond`t" + $fc.AppliesTo.Address($false, $false) + "`t" + $fc.Formula1)
      }
      # Cells with a data validation (xlCellTypeAllValidation = -4174): the first cell of each
      try {
        $v = $ws.Cells.SpecialCells(-4174)
        foreach ($area in $v.Areas) {
          $first = $area.Cells.Item(1, 1)
          $lines.Add("validation`t" + $area.Address($false, $false) + "`t" + $first.Validation.Formula1)
        }
      } catch { }
      try { $wb.SaveAs([string](Join-Path $out ($name + '.saved.xlsx')), 51) } catch { Log ('save failed ' + $name + ' ' + $_.Exception.Message) }
      $wb.Close($false)
      Log ('ok ' + $name)
    } catch {
      $lines.Add('error`t' + $_.Exception.Message)
      Log ('fail ' + $name + ' ' + $_.Exception.Message)
      try { foreach ($b in @($excel.Workbooks)) { $b.Close($false) } } catch { }
    }
    Set-Content -Encoding UTF8 (Join-Path $out ($name + '.dump.tsv')) $lines
  }
} catch {
  Log ('fail ' + $_.Exception.Message)
} finally {
  $excel.Quit()
  [void][Runtime.InteropServices.Marshal]::ReleaseComObject($excel)
}
Log 'end'
Set-Content (Join-Path $Root 'done.txt') 'done'
