# Open every docx in <Root>\wp_in read-only in Word and write what Word sees.
#
# tools/winvm_word.py copies this into the Windows VM and runs it as the
# signed-in user (a scheduled task), like ms_pdf.ps1 (read its header first for
# what we ran into: [string] paths, read-only, never kill Word).
#
# For each <name>.docx it writes in <Root>\wp_out:
#   <name>.json        opened or not (and the error), Word's version, the options
#                      UpdateFieldsAtPrint / UpdateLinksAtPrint, then for every
#                      story the revisions (Type, Author, Date, Range.Text), the
#                      comments and the fields (Type, Code.Text, Result.Text)
#   <name>.ms.pdf      the document as Word exports it (no markup)
#   <name>.markup.pdf  the same with markup (wdExportDocumentWithMarkup = 7),
#                      with all markup shown, only when -Markup is given
# -Print also prints the document to <name>.print.pdf with PrintOut, but only when
# Word's active printer is a PDF printer (it never changes the printer), to see
# what printing does that the export does not (options such as "Update fields
# before printing" belong to printing).
# -Update works every field out again (Fields.Update) before the export, which
# is what Word does when it prints with "Update fields before printing" on.
# The document is opened with OpenAndRepair = false, so a file that needs
# repair gives an error here instead of being repaired, and is never saved
# (Close with wdDoNotSaveChanges). Writes <Root>\wp_log.txt and, at the end,
# <Root>\wp_done.txt.
param([string]$Root = 'C:\owcmp', [switch]$Update, [switch]$Markup, [switch]$Print)

$in = Join-Path $Root 'wp_in'
$out = [string](Join-Path $Root 'wp_out')
$log = Join-Path $Root 'wp_log.txt'
New-Item -ItemType Directory -Force $out | Out-Null
Remove-Item -Force -ErrorAction SilentlyContinue (Join-Path $Root 'wp_done.txt')
Set-Content -Encoding UTF8 $log ('start ' + (Get-Date -Format s))
function Log($s) { Add-Content -Encoding UTF8 $log ((Get-Date -Format HH:mm:ss) + ' ' + $s) }

function Cut([string]$s, [int]$n) {
  if ($s -and $s.Length -gt $n) { return $s.Substring(0, $n) + '...' }
  return $s
}

$M = [Type]::Missing
$docs = @(Get-ChildItem $in -Filter *.docx)
$word = New-Object -ComObject Word.Application
try {
  $word.DisplayAlerts = 0
  $word.Visible = $false
  foreach ($f in $docs) {
    [string]$src = $f.FullName
    [string]$json = Join-Path $out ($f.BaseName + '.json')
    [string]$pdf = Join-Path $out ($f.BaseName + '.ms.pdf')
    [string]$pdfm = Join-Path $out ($f.BaseName + '.markup.pdf')
    [string]$pdfp = Join-Path $out ($f.BaseName + '.print.pdf')
    Remove-Item -Force -ErrorAction SilentlyContinue $json, $pdf, $pdfm, $pdfp
    $r = [ordered]@{
      name = $f.Name; word = $word.Version; build = $word.Build
      updateFieldsAtPrint = $word.Options.UpdateFieldsAtPrint
      updateLinksAtPrint = $word.Options.UpdateLinksAtPrint
      activePrinter = $word.ActivePrinter
      clock = (Get-Date -Format 'yyyy-MM-ddTHH:mm:ss')
      opened = $false; error = $null
    }
    try {
      Log ('open ' + $f.Name)
      # Open(FileName, ConfirmConversions, ReadOnly, AddToRecentFiles,
      #   PasswordDocument, PasswordTemplate, Revert, WritePasswordDocument,
      #   WritePasswordTemplate, Format, Encoding, Visible, OpenAndRepair)
      $d = $word.Documents.Open($src, $false, $true, $false, $M, $M, $M, $M, $M, $M, $M, $M, $false)
      $r.opened = $true
      $r.readOnly = $d.ReadOnly
      $r.compat = $d.CompatibilityMode
      $r.trackRevisions = $d.TrackRevisions
      $r.pages = $d.ComputeStatistics(2)
      $r.docRevisions = $d.Revisions.Count
      $r.docComments = $d.Comments.Count
      $r.docFields = $d.Fields.Count
      # BuiltInDocumentProperties is late bound: read it through reflection
      try {
        $bf = [System.Reflection.BindingFlags]
        $props = $d.BuiltInDocumentProperties
        $cd = [System.__ComObject].InvokeMember('Item', $bf::GetProperty, $null, $props, @('Creation Date'))
        $r.created = [string][System.__ComObject].InvokeMember('Value', $bf::GetProperty, $null, $cd, $null)
        $r.createdIso = ([datetime][System.__ComObject].InvokeMember('Value', $bf::GetProperty, $null, $cd, $null)).ToString('yyyy-MM-ddTHH:mm:ss')
        $ti = [System.__ComObject].InvokeMember('Item', $bf::GetProperty, $null, $props, @('Title'))
        $r.title = [string][System.__ComObject].InvokeMember('Value', $bf::GetProperty, $null, $ti, $null)
      } catch { $r.propError = $_.Exception.Message }
      if ($Update) {
        foreach ($s in $d.StoryRanges) {
          $sr = $s
          while ($sr -ne $null) { [void]$sr.Fields.Update(); $sr = $sr.NextStoryRange }
        }
        $r.updated = $true
      }
      $stories = @()
      foreach ($s in $d.StoryRanges) {
        $sr = $s
        while ($sr -ne $null) {
          $st = [ordered]@{ type = $sr.StoryType; text = (Cut $sr.Text 300); revisions = @(); comments = @(); fields = @() }
          foreach ($rv in $sr.Revisions) {
            $st.revisions += [ordered]@{
              type = $rv.Type; author = $rv.Author; date = [string]$rv.Date
              text = (Cut $rv.Range.Text 200); format = (Cut $rv.FormatDescription 100) }
          }
          if ($sr.StoryType -eq 1) {
            foreach ($c in $d.Comments) {
              $st.comments += [ordered]@{ author = $c.Author; date = [string]$c.Date; text = (Cut $c.Range.Text 200); scope = (Cut $c.Scope.Text 100) }
            }
          }
          foreach ($fd in $sr.Fields) {
            $st.fields += [ordered]@{ type = $fd.Type; code = (Cut $fd.Code.Text 300); result = (Cut $fd.Result.Text 300) }
          }
          $stories += $st
          $sr = $sr.NextStoryRange
        }
      }
      $r.stories = $stories
      # 17 = wdExportFormatPDF; Item 0 = document content, 7 = with markup
      [string]$p1 = $pdf
      $d.ExportAsFixedFormat($p1, 17)
      if ($Markup) {
        try {
          $v = $d.ActiveWindow.View
          $v.ShowRevisionsAndComments = $true
          $v.RevisionsView = 0
          $v.RevisionsFilter.Markup = 2
          $v.RevisionsFilter.View = 0
          $r.markupMode = $v.MarkupMode
        } catch { $r.markupViewError = $_.Exception.Message }
        [string]$p2 = $pdfm
        # ExportAsFixedFormat(OutputFileName, ExportFormat, OpenAfterExport,
        #   OptimizeFor, Range, From, To, Item)
        $d.ExportAsFixedFormat($p2, 17, $false, 0, 0, 1, 1, 7)
      }
      # The results of the PAGEREF-like fields after the export
      $after = @()
      foreach ($fd in $d.Fields) { $after += (Cut $fd.Result.Text 60) }
      $r.resultsAfterExport = $after
      if ($Print) {
        if ($word.ActivePrinter -match 'PDF') {
          [string]$p3 = $pdfp
          # PrintOut(Background, Append, Range, OutputFileName, From, To, Item,
          #   Copies, Pages, PageType, PrintToFile)
          $d.PrintOut($false, $false, 0, $p3, $M, $M, $M, $M, $M, $M, $true)
          $r.printed = $true
        } else { $r.printed = $false }
      }
      $d.Close(0)
      Log ('ok   ' + $f.Name)
    } catch {
      $r.error = $_.Exception.Message
      Log ('fail ' + $f.Name + ' ' + $_.Exception.Message)
    }
    $r | ConvertTo-Json -Depth 8 | Set-Content -Encoding UTF8 $json
  }
} finally {
  $word.Quit()
  [void][Runtime.InteropServices.Marshal]::ReleaseComObject($word)
}
Log 'end'
Set-Content (Join-Path $Root 'wp_done.txt') 'done'
