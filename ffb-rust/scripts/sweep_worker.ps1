# One sweep worker: runs its shard's gates sequentially, pinned to its own core mask.
# Sharded by (edition, matchup) so all three scales of a matchup stay on ONE worker -- the
# campaign rule is that two runs of the same edition+matchup must never overlap.
#
# Usage:
#   powershell -File scripts/sweep_worker.ps1 -jobfile <file> -mask <affinity> -tag w1 -scratch <dir>
#
# The job file has one gate per line: "<edition> <matchup> <scale>".
# Each gate gets its own FFB_PARITY_ROOT so concurrent gates cannot clobber each other's
# seed_N_*.jsonl. No --reuse-java: a stale Java cache once turned a 100/100 gate into 30/100,
# so every gate gets a fresh JVM.
param(
  [Parameter(Mandatory=$true)][string]$jobfile,
  [Parameter(Mandatory=$true)][int]$mask,
  [Parameter(Mandatory=$true)][string]$tag,
  [Parameter(Mandatory=$true)][string]$scratch,
  [string]$root = "D:/ffb_sweep",
  # A frozen copy of the binary, so a certification never runs whatever target/release holds.
  [string]$exe = "",
  # Seeds per gate. User, 2026-12-04: the mirror suite plays 2 seeds per cell. User, 2026-12-05:
  # "One unique seed per run" -- "fresh:N" draws N seeds no earlier run played
  # (scripts/seed_alloc.py), per cell; an explicit "a-b" reproduces a run. User, 2026-12-21:
  # "map:<suite>" (cert_chain.ps1's default) gives each cell its own range from the suite seed map
  # (scripts/seed_map.py): every game in the whole test set its own seed, the same on every run.
  [string]$seeds = "fresh:2",
  # UPSTREAM_BACKLOG U5.2, the `bias` suite: the mirror schedule with `--coverage-bias <x>` (1 =
  # the agents always reach for the skill). Empty = the plain mirror suite. Every cell of one
  # worker gets the same value, so its persistent Java server (which reads FFB_COVERAGE_BIAS from
  # the environment the first cell's ffb-parity gives it) agrees with every Rust run.
  [string]$bias = "",
  # User, 2026-12-21 (fixed seeds, a stable test set): a Java-output cache dir
  # (scripts/java_cache.py, e.g. D:/ffb_java_cache). Set, each cell runs through java_cache.py:
  # Java's logs come from the cache when jar, data, revision, cell and seeds match, else Java plays
  # and they are stored. The verdict line ends with java=hit|miss|bypass|none. Empty = no cache.
  [string]$javaCache = ""
)
$repo = "C:\Users\Admin\niels\ffb-rust\ffb-rust"
if (-not $exe) { $exe = Join-Path $repo "target\release\ffb-parity.exe" }
# One verdict log PER WORKER (see cross_worker.ps1: a shared log got locked by a tail -f).
$log  = Join-Path $scratch ("sweep_" + $tag + ".log")
$stop = Join-Path $scratch "STOP_SWEEP"
New-Item -ItemType Directory -Force -Path $scratch | Out-Null  # a missing dir silently loses verdicts
# A verdict line is written with retries: cert26's mirror lost one line (khemri_fumbbl bb2016 @0,
# its cell log green) to a single Add-Content that failed while another process had the log open.
# A line that still cannot be written goes to <log>.lost, which cert_tally.py reads too.
function Write-Verdict([string]$path, [string]$text) {
  for ($i = 0; $i -lt 40; $i++) {
    try { Add-Content -Path $path -Value $text -ErrorAction Stop; return } catch { Start-Sleep -Milliseconds 250 }
  }
  Add-Content -Path ($path + ".lost") -Value $text
}
# FINISH_BACKLOG S1: one persistent Java parity server for this worker (started by the first
# cell, reused by the rest, exits 10 min after the last); ~3x faster per cell than a JVM each.
$env:FFB_JAVA_SERVE_DIR = Join-Path $scratch ("jvm_" + $tag)
# Resumable: a gate that already has a verdict line in this worker's log is skipped, so a cert cut
# off at 07:00 (budget window) is continued by re-running the same chain the next evening.
$judged = @(); if (Test-Path $log) { $judged = @(Get-Content $log | Where-Object { $_ -notmatch 'NO VERDICT' }) }
foreach ($line in (Get-Content $jobfile)) {
  $t = $line.Trim(); if (-not $t) { continue }
  if (Test-Path $stop) { Write-Verdict $log ("[" + $tag + "] STOPPED"); exit 0 }
  $f = $t -split '\s+'; $ed = $f[0]; $race = $f[1]; $sc = $f[2]
  $key = "$race $ed @$sc "
  if (@($judged | Where-Object { $_.StartsWith($key) }).Count -gt 0) { continue }
  $out = Join-Path $scratch ("sw_" + $race + "_" + $ed + "_" + $sc + ".log")
  # Sweep logs land on the DATA volume: a full 330-gate sweep writes ~8 GB of per-seed step,
  # event and report logs, which does not fit next to the repo. FFB_PARITY_ROOT takes an absolute
  # path and both engines create the directory tree under it.
  $env:FFB_PARITY_ROOT = $root + "/parity_" + $race + "_" + $ed + "_" + $sc
  $gs = $seeds
  if ($seeds.StartsWith("map:")) {
    # User, 2026-12-21: every game its own seed, the same on every run -- the cell's range from
    # the suite seed map (scripts/seed_map.py), looked up by the job line; unmapped = NO VERDICT.
    $gs = ("" + (& python -I (Join-Path $PSScriptRoot "seed_map.py") seeds $seeds.Substring(4) $t 2>&1)).Trim()
    if ($gs -notmatch '^\d+-\d+$') { Write-Verdict $log ($key + "  0m  NO VERDICT seed map: " + $gs); continue }
  }
  if ($seeds.StartsWith("fresh:")) {
    # a range "a-b" or nothing: an allocation that failed is retried, never passed on as "fresh:N"
    for ($try = 0; $try -lt 5; $try++) {
      $gs = "" + (& python -I (Join-Path $repo "scripts\seed_alloc.py") $seeds.Substring(6))
      $gs = $gs.Trim()
      if ($gs -match '^\d+-\d+$') { break }
      Start-Sleep -Milliseconds 500
    }
    if ($gs -notmatch '^\d+-\d+$') { Write-Verdict $log ($key + "  0m  NO VERDICT seed allocation failed"); continue }
  }
  $t0 = Get-Date
  $gargs = @("--home",$race,"--away",$race,"--edition",$ed,"--tier","3",
       "--seeds",$gs,"--no-abort","--agent","heuristic","--heur-scale",$sc,"--heur-classes","all")
  if ($bias) { $gargs += @("--coverage-bias",$bias) }
  $fp = $exe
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
  # Scrape the verdict from BOTH streams, preferring the "games match" line; the REPORTS line
  # too, because report identity is the bar (§J) and a steps-only verdict hid 120 report diffs.
  $v = $null; $rep = $null; $evs = $null; $stk = $null; $unhandled = 0; $jc = $null
  foreach ($g in @($out,"$out.err")) {
    if (Test-Path $g) {
      $c = Get-Content $g -ErrorAction SilentlyContinue
      if (-not $jc) { $jc = ($c | Where-Object {$_ -match '^JAVA-CACHE \S+'} | Select-Object -First 1) }
      $h = ($c | Where-Object {$_ -match '^PARITY: '} | Select-Object -Last 1)
      if ($h) { if (-not $v -or $h -match 'games match') { $v = $h } }
      if (-not $rep) { $rep = ($c | Where-Object {$_ -match '^REPORTS: '} | Select-Object -Last 1) }
      # U0.1: the EVENTS and STACK verdicts are recorded too; a judge counts a missing one as red.
      if (-not $evs) { $evs = ($c | Where-Object {$_ -match '^EVENTS: '} | Select-Object -Last 1) }
      if (-not $stk) { $stk = ($c | Where-Object {$_ -match '^STACK: '} | Select-Object -Last 1) }
      # FINISH_BACKLOG R1.2: a dialog ParityRunner left to the unseeded RandomStrategy.
      $unhandled += @($c | Where-Object {$_ -match 'UNHANDLED_DIALOG'}).Count
    }
  }
  if (-not $v) { $v = "NO VERDICT exit=" + $p.ExitCode }
  if ($rep) { $v = $v + "  " + $rep }
  if ($evs) { $v = $v + '  ' + $evs }
  if ($stk) { $v = $v + '  ' + $stk }
  if ($unhandled -gt 0) { $v = $v + "  unhandled=" + $unhandled }
  $v = $v + "  seeds=" + $gs
  if ($jc -and $jc -match '^JAVA-CACHE (\S+)') { $v = $v + "  java=" + $matches[1] }
  Write-Verdict $log ("{0,-34} {1,5}m  {2}" -f ("$race $ed @$sc"), [math]::Round(((Get-Date)-$t0).TotalMinutes,1), $v)
}
Write-Verdict $log ("[" + $tag + "] shard done")
