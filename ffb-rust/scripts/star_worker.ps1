# One STAR-tier sweep worker (BACKLOG §L): runs its shard's gates sequentially, pinned to its own
# core mask. Sibling of cross_worker.ps1; each job line carries both squads AND their hired star.
#
# Usage:
#   powershell -File scripts/star_worker.ps1 -jobfile <file> -mask <affinity> -tag w1 -scratch <dir>
#       [-root D:/ffb_star/sweep] [-seeds 1-2] [-scale 1.0] [-exe <ffb-parity.exe>]
#
# Job line: "<edition> <home> <home_star> <away> <away_star>" (scripts/star_jobs.py).
# FFB_PARITY_ROOT is PER GATE (<root>/<tag>/<n>): the logs and the private Java server dir hang
# off <root>/<edition>/<home>_vs_<away>/, and one ordered squad pair appears once per schedule,
# but a per-gate root also keeps a re-run of a single line from touching any other gate.
#
# sweep_<tag>.log line shape (scripts/sweep_verdicts.py --per-cell 1 after concatenation):
#   <home>_vs_<away> <edition> @<scale> [<home_star>|<away_star>]   <minutes>m  PARITY: ...
param(
  [Parameter(Mandatory=$true)][string]$jobfile,
  [Parameter(Mandatory=$true)][int]$mask,
  [Parameter(Mandatory=$true)][string]$tag,
  [Parameter(Mandatory=$true)][string]$scratch,
  [string]$root = "D:/ffb_star/sweep",
  # User, 2026-12-05: "One unique seed per run" -- "fresh:N" draws N never-played seeds per
  # cell (scripts/seed_alloc.py); an explicit "a-b" reproduces a run. User, 2026-12-21:
  # "map:star" = each cell's own range from scripts/seed_map.py (see sweep_worker.ps1).
  [string]$seeds = "fresh:2",
  [string]$scale = "1.0",
  [string]$exe = "",
  # User, 2026-12-21: a Java-output cache dir (scripts/java_cache.py); see sweep_worker.ps1.
  [string]$javaCache = ""
)
$repo = "C:\Users\Admin\niels\ffb-rust\ffb-rust"
if (-not $exe) { $exe = Join-Path $repo "target\release\ffb-parity.exe" }
$log  = Join-Path $scratch ("sweep_" + $tag + ".log")
$stop = Join-Path $scratch "STOP_SWEEP"
New-Item -ItemType Directory -Force -Path $scratch | Out-Null
$env:PARITY_JVM_CORES = "2"
# FINISH_BACKLOG S1: one persistent Java parity server for this worker (started by the first
# cell, reused by the rest, exits 10 min after the last); ~3x faster per cell than a JVM each.
$env:FFB_JAVA_SERVE_DIR = Join-Path $scratch ("jvm_" + $tag)
$n = 0
# Resumable: a gate that already has a verdict line in this worker's log is skipped, so a cert cut
# off at 07:00 (budget window) is continued by re-running the same chain the next evening.
$judged = @(); if (Test-Path $log) { $judged = @(Get-Content $log | Where-Object { $_ -notmatch 'NO VERDICT' }) }
foreach ($line in (Get-Content $jobfile)) {
  $t = $line.Trim(); if (-not $t) { continue }
  $n++
  if (Test-Path $stop) { try { Add-Content $log ("[" + $tag + "] STOPPED") } catch {}; exit 0 }
  $f = $t -split '\s+'; $ed = $f[0]; $hm = $f[1]; $hs = $f[2]; $aw = $f[3]; $as = $f[4]
  $key = "$hm" + "_vs_" + "$aw $ed @$scale [$hs|$as] #$tag/$n "
  if (@($judged | Where-Object { $_.StartsWith($key) }).Count -gt 0) { continue }
  $env:FFB_PARITY_ROOT = $root + "/" + $tag + "/" + $n
  $cell = $hm + "_vs_" + $aw
  $out = Join-Path $scratch ("sw_" + $tag + "_" + $n + ".log")
  $gs = $seeds
  if ($seeds.StartsWith("map:")) {
    # User, 2026-12-21: every game its own seed, the same on every run (scripts/seed_map.py).
    $gs = ("" + (& python -I (Join-Path $PSScriptRoot "seed_map.py") seeds $seeds.Substring(4) $t 2>&1)).Trim()
    if ($gs -notmatch '^\d+-\d+$') { ($key + "  0m  NO VERDICT seed map: " + $gs) | Add-Content $log; continue }
  }
  if ($seeds.StartsWith("fresh:")) {
    # a range "a-b" or nothing: an allocation that failed is retried, never passed on as "fresh:N"
    for ($try = 0; $try -lt 5; $try++) {
      $gs = "" + (& python -I (Join-Path $repo "scripts\seed_alloc.py") $seeds.Substring(6))
      $gs = $gs.Trim()
      if ($gs -match '^\d+-\d+$') { break }
      Start-Sleep -Milliseconds 500
    }
    if ($gs -notmatch '^\d+-\d+$') { ($key + "  0m  NO VERDICT seed allocation failed") | Add-Content $log; continue }
  }
  $t0 = Get-Date
  $fp = $exe
  $gargs = @("--home",$hm,"--away",$aw,"--home-star",$hs,"--away-star",$as,
       "--edition",$ed,"--tier","3","--seeds",$gs,"--no-abort","--agent","heuristic",
       "--heur-scale",$scale,"--heur-classes","all")
  if ($javaCache -and -not $seeds.StartsWith("fresh:")) {   # fresh seeds never repeat
    $fp = "python"
    $gargs = @("-I",(Join-Path $PSScriptRoot "java_cache.py"),"run","--cache",$javaCache,"--mask",$mask,"--",$exe) + $gargs
  }
  $p = Start-Process -FilePath $fp -WorkingDirectory $repo `
     -NoNewWindow -PassThru -ArgumentList $gargs `
     -RedirectStandardOutput $out -RedirectStandardError "$out.err"
  Start-Sleep -Milliseconds 300
  try { $p.ProcessorAffinity = [IntPtr]$mask } catch {}
  $p.WaitForExit()
  $v = $null; $ff = $null; $rep = $null; $evs = $null; $stk = $null; $unhandled = 0; $jc = $null
  foreach ($g in @($out,"$out.err")) {
    if (Test-Path $g) {
      $c = Get-Content $g -ErrorAction SilentlyContinue
      if (-not $jc) { $jc = ($c | Where-Object {$_ -match '^JAVA-CACHE \S+'} | Select-Object -First 1) }
      $h = ($c | Where-Object {$_ -match '^PARITY: '} | Select-Object -Last 1)
      if ($h) { if (-not $v -or $h -match 'games match') { $v = $h } }
      if (-not $ff) { $ff = ($c | Where-Object {$_ -match '^PARITY FAIL seed='} | Select-Object -First 1) }
      if (-not $rep) { $rep = ($c | Where-Object {$_ -match '^REPORTS: '} | Select-Object -Last 1) }
      # U0.1: the EVENTS and STACK verdicts are recorded too; a judge counts a missing one as red.
      if (-not $evs) { $evs = ($c | Where-Object {$_ -match '^EVENTS: '} | Select-Object -Last 1) }
      if (-not $stk) { $stk = ($c | Where-Object {$_ -match '^STACK: '} | Select-Object -Last 1) }
      # FINISH_BACKLOG R1.2: a dialog ParityRunner left to the unseeded RandomStrategy.
      $unhandled += @($c | Where-Object {$_ -match 'UNHANDLED_DIALOG'}).Count
    }
  }
  if (-not $v) { $v = "NO VERDICT exit=" + $p.ExitCode }
  if ($ff -and $ff -match '^PARITY FAIL seed=(\d+)[^,]*, step (\d+)') { $v = $v + "  first-fail seed=" + $matches[1] + " step=" + $matches[2] }
  if ($rep) { $v = $v + "  " + $rep }
  if ($evs) { $v = $v + '  ' + $evs }
  if ($stk) { $v = $v + '  ' + $stk }
  if ($unhandled -gt 0) { $v = $v + "  unhandled=" + $unhandled }
  $v = $v + "  seeds=" + $gs
  if ($jc -and $jc -match '^JAVA-CACHE (\S+)') { $v = $v + "  java=" + $matches[1] }
  $line = ("{0,-50} {1,5}m  {2}" -f ("$cell $ed @$scale [$hs|$as] #$tag/$n"), [math]::Round(((Get-Date)-$t0).TotalMinutes,1), $v)
  $ok = $false
  for ($try = 0; $try -lt 20 -and -not $ok; $try++) {
    try { Add-Content $log $line -ErrorAction Stop; $ok = $true } catch { Start-Sleep -Milliseconds 250 }
  }
  if (-not $ok) { Add-Content (Join-Path $scratch ("sweep_" + $tag + ".lost")) $line }
}
try { Add-Content $log ("[" + $tag + "] shard done") } catch {}
