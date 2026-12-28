# Opens the generated chart files in the installed Office and says which are refused. See README.md.
param(
  [Parameter(Mandatory)][string]$Out,
  [string[]]$App = @('ppt', 'word', 'excel'),
  [string]$Like = '*',
  [switch]$Generate,
  [switch]$Pdf
)
$ErrorActionPreference = 'Stop'
# "-App ppt,word" on the command line of -File arrives as one word.
$App = @($App -split ",")
$repo = Resolve-Path (Join-Path $PSScriptRoot '../..')
$Out = [IO.Path]::GetFullPath($Out, (Get-Location).Path)
if ($Generate) {
  $env:BO_CHART_OUT = $Out
  try { Push-Location $repo; cargo test -p bo-engine --test chart_every_kind --test doc_charts; if ($LASTEXITCODE) { exit $LASTEXITCODE } }
  finally { Pop-Location; Remove-Item Env:BO_CHART_OUT }
}
$kinds = @(Get-ChildItem $Out -Filter '*.pptx' | Where-Object { $_.BaseName -ne 'all' -and $_.BaseName -notlike '*-*' }).Count
$programs = @{
  ppt   = @{ id = 'PowerPoint.Application'; exe = 'POWERPNT'; ext = '.pptx' }
  word  = @{ id = 'Word.Application'; exe = 'WINWORD'; ext = '.docx' }
  excel = @{ id = 'Excel.Application'; exe = 'EXCEL'; ext = '.xlsx' }
}
$bad = $false
foreach ($name in $App) {
  $p = $programs[$name]
  $files = @(Get-ChildItem $Out -File | Where-Object { $_.Extension -eq $p.ext -and $_.Name -like $Like })
  if (-not $files) { continue }
  if (Get-Process $p.exe -ErrorAction SilentlyContinue) {
    Write-Error "Close $($p.exe) first." -ErrorAction Continue
    exit 2
  }
  $office = New-Object -ComObject $p.id
  try {
    $office.AutomationSecurity = 3   # msoAutomationSecurityForceDisable
    $office.DisplayAlerts = if ($name -eq 'ppt') { 1 } else { 0 }
    foreach ($f in $files) {
      $doc = $null; $charts = 0
      try {
        switch ($name) {
          'ppt' {
            $doc = $office.Presentations.Open($f.FullName, -1, 0, 0)
            foreach ($s in $doc.Slides) { foreach ($h in $s.Shapes) { if ($h.HasChart) { $charts++ } } }
            if ($Pdf) { $doc.SaveAs("$($f.FullName).pdf", 32) }
          }
          'word' {
            $doc = $office.Documents.Open($f.FullName, $false, $true, $false)
            foreach ($h in $doc.InlineShapes) { if ($h.HasChart) { $charts++ } }
            foreach ($h in $doc.Shapes) { if ($h.HasChart) { $charts++ } }
            if ($Pdf) { $doc.ExportAsFixedFormat("$($f.FullName).pdf", 17) }
          }
          'excel' {
            $doc = $office.Workbooks.Open($f.FullName, 0, $true)
            foreach ($s in $doc.Worksheets) { foreach ($h in $s.Shapes) { if ($h.HasChart) { $charts++ } } }
            if ($Pdf) { $doc.ExportAsFixedFormat(0, "$($f.FullName).pdf") }
          }
        }
        "ok $($f.Name) $charts"
        if ($f.BaseName -eq 'all' -and $charts -lt $kinds) { $bad = $true; "MISSING charts in $($f.Name): $charts of $kinds" }
      } catch {
        "REFUSED $($f.Name)"
        if ($f.BaseName -eq 'all') { $bad = $true }
      }
      if ($doc) {
        if ($name -eq 'ppt') { $doc.Saved = -1; $doc.Close() } else { $doc.Close($false) }
      }
    }
  } finally {
    # Somebody may have opened a document of their own in it meanwhile: then it stays.
    $open = switch ($name) { 'ppt' { $office.Presentations.Count } 'word' { $office.Documents.Count } 'excel' { $office.Workbooks.Count } }
    if ($open -eq 0) { $office.Quit() } else { "$name left open: it has $open other document(s)" }
    $doc = $null
    [void][Runtime.InteropServices.Marshal]::FinalReleaseComObject($office)
    [GC]::Collect(); [GC]::WaitForPendingFinalizers()
    foreach ($i in 1..100) { if (Get-Process $p.exe -ErrorAction SilentlyContinue) { Start-Sleep -Milliseconds 300 } else { break } }
  }
}
exit [int]$bad
