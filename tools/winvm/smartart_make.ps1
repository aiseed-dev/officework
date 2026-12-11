# Make a docx and an xlsx with SmartArt and WordArt in Word / Excel (over COM).
#
# tools/winvm_smartart.py copies this into the Windows VM and runs it as the
# signed-in user (a scheduled task), like ms_pdf.ps1. Output, in <Root>\sa_out:
#   sa_word.docx   a paragraph, an inline basic process (3 nodes), an inline
#                  organisation chart, an inline basic cycle, a floating (wrap
#                  square) basic process, and a WordArt
#   sa_excel.xlsx  numbers in A1:B3, a basic process at D2, an organisation
#                  chart lower down, and a WordArt
# Layouts are picked by Id (never by index); the names Word reports are logged
# so a run on a Japanese Office can be read. Log: <Root>\sa_log.txt, and
# <Root>\sa_done.txt at the end.
param([string]$Root = 'C:\owcmp')

$out = Join-Path $Root 'sa_out'
$log = Join-Path $Root 'sa_log.txt'
New-Item -ItemType Directory -Force $out | Out-Null
Remove-Item -Force -ErrorAction SilentlyContinue (Join-Path $Root 'sa_done.txt')
Set-Content -Encoding UTF8 $log ('start ' + (Get-Date -Format s))
function Log($s) { Add-Content -Encoding UTF8 $log ((Get-Date -Format HH:mm:ss) + ' ' + $s) }

$base = 'urn:microsoft.com/office/officeart/2005/8/layout/'
function FindLayout($app, $id) {
  $ls = $app.SmartArtLayouts
  for ($i = 1; $i -le $ls.Count; $i++) {
    $l = $ls.Item($i)
    if ($l.Id -eq ($base + $id)) { Log ('layout ' + $id + ' = ' + $l.Name); return $l }
  }
  throw ('no SmartArt layout with id ' + $id)
}
# Fill the nodes (as many as the layout starts with) with the given texts
function FillNodes($sa, [string[]]$texts) {
  $n = $sa.AllNodes.Count
  while ($n -lt $texts.Count) { [void]$sa.AllNodes.Add(); $n = $sa.AllNodes.Count }
  Log ('nodes ' + $n)
  for ($i = 1; $i -le $texts.Count; $i++) {
    $sa.AllNodes.Item($i).TextFrame2.TextRange.Text = $texts[$i - 1]
  }
}

$word = $null
try {
  $word = New-Object -ComObject Word.Application
  $word.DisplayAlerts = 0
  $word.Visible = $false
  Log ('Word ' + $word.Version + ' build ' + $word.Build)
  $d = $word.Documents.Add()
  $d.Content.Text = 'SmartArt の見本です。'
  $d.Content.InsertParagraphAfter()

  # 1. inline basic process, 3 nodes
  $r = $d.Paragraphs.Item($d.Paragraphs.Count).Range
  $r.Text = "1 行内の基本プロセス"
  $r.InsertParagraphAfter()
  $r = $d.Paragraphs.Item($d.Paragraphs.Count).Range
  $il = $d.InlineShapes.AddSmartArt((FindLayout $word 'process1'), $r)
  $il.Width = 360; $il.Height = 100
  FillNodes $il.SmartArt @('企画', '実行', '評価')
  $d.Content.InsertParagraphAfter()

  # 2. inline organisation chart
  $r = $d.Paragraphs.Item($d.Paragraphs.Count).Range
  $r.Text = "2 組織図"
  $r.InsertParagraphAfter()
  $r = $d.Paragraphs.Item($d.Paragraphs.Count).Range
  $il = $d.InlineShapes.AddSmartArt((FindLayout $word 'orgChart1'), $r)
  $il.Width = 360; $il.Height = 180
  FillNodes $il.SmartArt @('部長', '課長A', '課長B', '係員1', '係員2')
  $d.Content.InsertParagraphAfter()

  # 3. inline basic cycle
  $r = $d.Paragraphs.Item($d.Paragraphs.Count).Range
  $r.Text = "3 循環"
  $r.InsertParagraphAfter()
  $r = $d.Paragraphs.Item($d.Paragraphs.Count).Range
  $il = $d.InlineShapes.AddSmartArt((FindLayout $word 'cycle2'), $r)
  $il.Width = 240; $il.Height = 240
  FillNodes $il.SmartArt @('計画', '実施', '確認', '改善', '標準化')
  $d.Content.InsertParagraphAfter()

  # 4. floating (wrap square) basic process, anchored to the first paragraph
  $anchor = $d.Paragraphs.Item(1).Range
  $sh = $d.Shapes.AddSmartArt((FindLayout $word 'process1'), 300, 60, 200, 90, $anchor)
  $sh.WrapFormat.Type = 0
  FillNodes $sh.SmartArt @('入力', '処理', '出力')

  # 5. WordArt
  $r = $d.Paragraphs.Item($d.Paragraphs.Count).Range
  $wa = $d.Shapes.AddTextEffect(0, 'ワードアート', 'MS Gothic', 36, 0, 0, 72, 560, $r)
  # AddTextEffect's Left/Top are relative to the paragraph; put it on the page
  $wa.RelativeHorizontalPosition = 1
  $wa.RelativeVerticalPosition = 1
  $wa.Left = 72; $wa.Top = 640
  Log ('wordart ' + $wa.Name)

  [string]$path = Join-Path $out 'sa_word.docx'
  Remove-Item -Force -ErrorAction SilentlyContinue $path
  $d.SaveAs2($path, 16)
  $d.Close(0)
  Log 'ok sa_word.docx'
} catch {
  Log ('fail word ' + $_.Exception.Message + ' @' + $_.InvocationInfo.ScriptLineNumber)
} finally {
  if ($word) { $word.Quit(); [void][Runtime.InteropServices.Marshal]::ReleaseComObject($word) }
}

$excel = $null
try {
  $excel = New-Object -ComObject Excel.Application
  $excel.DisplayAlerts = $false
  $excel.Visible = $false
  Log ('Excel ' + $excel.Version + ' build ' + $excel.Build)
  $b = $excel.Workbooks.Add()
  $ws = $b.Worksheets.Item(1)
  $ws.Range('A1').Value2 = 10; $ws.Range('B1').Value2 = 20
  $ws.Range('A2').Value2 = 30; $ws.Range('B2').Value2 = 40
  $ws.Range('A3').Value2 = 50; $ws.Range('B3').Value2 = 60

  $top = $ws.Range('D2').Top; $left = $ws.Range('D2').Left
  $sh = $ws.Shapes.AddSmartArt((FindLayout $excel 'process1'), $left, $top, 300, 90)
  FillNodes $sh.SmartArt @('企画', '実行', '評価')

  $top = $ws.Range('D10').Top
  $sh = $ws.Shapes.AddSmartArt((FindLayout $excel 'orgChart1'), $left, $top, 300, 170)
  FillNodes $sh.SmartArt @('部長', '課長A', '課長B', '係員1', '係員2')

  $top = $ws.Range('D28').Top
  $wa = $ws.Shapes.AddTextEffect(0, 'ワードアート', 'MS Gothic', 36, 0, 0, $left, $top)
  Log ('wordart ' + $wa.Name)

  [string]$path = Join-Path $out 'sa_excel.xlsx'
  Remove-Item -Force -ErrorAction SilentlyContinue $path
  $b.SaveAs($path, 51)
  $b.Close($false)
  Log 'ok sa_excel.xlsx'
} catch {
  Log ('fail excel ' + $_.Exception.Message + ' @' + $_.InvocationInfo.ScriptLineNumber)
} finally {
  if ($excel) { $excel.Quit(); [void][Runtime.InteropServices.Marshal]::ReleaseComObject($excel) }
}
Log 'end'
Set-Content (Join-Path $Root 'sa_done.txt') 'done'
