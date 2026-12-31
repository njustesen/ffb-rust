# Certification chain (BACKLOG §M phase 5; cert6 = the frozen exe built from e0f63037e).
# usage: powershell -NoProfile -File scripts/cert_chain.ps1 -suites starrest,skill [-maxRun 4] [-anytime]
# Suites:
#   mirror   330 cells   (sweepjobs/w1-6.txt, sweep_worker.ps1)
#   cross    4012 gates  (../crossjobs_cert2/w1-6.txt, cross_worker.ps1)
#   star     4012 gates  (../starjobs_full/w1-3.txt, star_worker.ps1)
#   starrest the star gates a run did not reach (../runs/starjobs_<name>/rest_r1-3.txt, tags r1-r3;
#            first used for cert6's 3023, whose job files are still in ../starjobs_cert6)
#   skill    121 gates = 110 _sk + 6 _st squads + 5 seed hunts (scripts/sksweep.py, SKSWEEP_DIRS,
#            star_hires.json, seed_hunts.json; resumable via results.txt)
#   replay   docs/replay_suite.json (100 seeded-random BB2025 replays, scripts/replay_suite.py;
#            needs D:/ffb_star/bin/tape_replay-<name>.exe frozen with the pair; U2.4)
#   bias     330 cells   (the mirror job files with --coverage-bias 1; U5.2; logs ../runs/bias_<name>)
#   options  107 cells x 10 = 1,070 games (scripts/options_gate.py, one game option per cell;
#            R3.8; resumable via D:/ffb_options/<name>/summary.txt; not in the default list)
# Low footprint: at most $maxRun workers at once (job files queued), JVM heap capped at 1 GB.
# Resource budget (user): <=70% of the machine (cores 0-10, mask 0x7FF), only 21:00-07:00 unless
# the user says otherwise (-anytime). Outside the window no new suite starts and workers get
# STOP_SWEEP (each finishes its current gate, then exits).
# SIZES (user, 2026-12-04, "Mirror 2 seeds, Cross all 2 seeds, Star all 2 seeds, Skills 10 seeds"):
#   mirror 330 cells x 2 = 660 games, cross 4012 x 2 = 8,024, star 4012 x 2 = 8,024,
#   skill 121 squads x 10 = 1,210. The seed counts are the workers' defaults ("fresh:2") and the
#   "fresh:10" of the sksweep call below. Before this the chain played 33,000 + 12,036 + 8,024 +
#   2,420 games. Do not raise them without asking.
#   User, 2026-12-15 (docs/PARITY_SUITE_REVIEW_2026-12-15.md step 3): cross 4012 x 1 = 4,012 (the
#   cross worker's default is "fresh:1"; star plays the same match-ups on 2). cert_tally.py judges
#   a cross cell on 1 or 2 seeds (runs started before the change played 2).
# SEEDS (user, 2026-12-05, "One unique seed per run"): every cell draws never-played seeds from
#   scripts/seed_alloc.py; each verdict line ends with the seeds it played.
# -name certN selects the frozen pair D:/ffb_star/bin/ffb-parity-certN.exe + ffb-ai-certN.jar and
# the output dirs ../runs/mirror_certN, ../runs/cross_certN, ../runs/starjobs_certN (scratch + sweep logs),
# D:/ffb_star/{mirror_certN,cross_certN,certN} (game roots) and D:/ffb_sksweep/certN (skill).
# (cert6 itself ran with the mirror dirs named mirror_cert6b; that run is complete.)
# -startHour / -endHour move the window (user, 2026-12-03: the machine is free 16:00-09:00 on
# weekdays; pass -startHour 16 -endHour 8 to use it and be done before 09:00).
# SEEDS (user, 2026-12-21, replaces the 12-05 rule): "we need a stable test set to see that we
#   are progressing ... the same set of seeds per parity suite run". By default every suite plays
#   FIXED seeds, each cell its own from the seed map (below). -fresh restores the old never-played draw.
# JAVA CACHE (12-21, docs/PARITY_PROCESS.md "Java-output cache"): with fixed seeds a cell's Java
#   side repeats, so mirror / bias / cross / star / skill / options run through
#   scripts/java_cache.py: Java's logs come from -javaCache when jar sha256, Java-side data,
#   FFB_SERVER_REVISION, cell and seeds all match, else Java plays and is stored. Verdict lines end
#   with java=hit|miss|bypass|none. -javaCache none (and -fresh, whose seeds never repeat) turn it off.
param([string[]]$suites = @("mirror","cross","star","skill"), [int]$maxRun = 4, [switch]$anytime,
      [string]$name = "cert6", [int]$startHour = 21, [int]$endHour = 7, [switch]$fresh,
      [string]$javaCache = "D:/ffb_java_cache")
$suites = @($suites | ForEach-Object { $_ -split "," })
if ($fresh -or $javaCache -eq "none" -or $javaCache -eq "off") { $javaCache = "" }
# sksweep.py and options_gate.py (via gate.py) read the cache dir from the environment.
if ($javaCache) { $env:FFB_JAVA_CACHE = $javaCache } else { Remove-Item Env:FFB_JAVA_CACHE -ErrorAction SilentlyContinue }
# SEED MAP (user, 2026-12-21, replaces "1-2 in every cell"): "Make sure that all the thousand
#   matches across all parity suites all use a unique seed. I.e. not 1,2,3... for star players,
#   1,2,3.. for cross, etc. It should be 1,2,3... and then 1001, 1002, ..." and "And still make
#   sure that when we run all the tests again, each match use the same seed again". Every cell
#   plays its own range from scripts/seed_map.py (each suite + revision a fixed block; the block
#   follows FFB_SERVER_REVISION: set = head, unset = base). `python -I scripts/seed_map.py table`
#   prints the blocks; `seed_map.py --check <name>` (run by cert_tally.py) flags any verdict whose
#   seeds differ from the map.
function FixedSeeds($suite) {
  if ($fresh) { return $null }
  switch ($suite) { "starrest" { "map:star" } "options" { "map" } default { "map:$suite" } }
}
$exe   = "D:/ffb_star/bin/ffb-parity-$name.exe"
$repo  = "C:\Users\Admin\niels\ffb-rust\ffb-rust"
$outer = "C:\Users\Admin\niels\ffb-rust"
# U9.7: run output (the suites' scratch dirs and sweep logs) goes under runs/ (scripts/run_paths.py
# RUNS, where cert_tally.py reads it); the job files stay in $outer. Send a launcher's chain log
# there too ($runs\<name>_chain.log).
$runs  = "$outer\runs"
$mask  = 2047
$env:JAVA_TOOL_OPTIONS = "-Xmx1g -XX:+UseSerialGC"
# Freeze the Java harness too: runner.rs otherwise resolves the IN-REPO jar, so any `mvn package`
# during a cert silently swaps the oracle mid-run (happened 2026-11-20 14:40). Workers inherit this.
$env:PARITY_CP = "D:/ffb_star/bin/ffb-ai-$name.jar"
if (-not (Test-Path $exe) -or -not (Test-Path $env:PARITY_CP)) { throw "frozen pair for $name missing: $exe / $env:PARITY_CP" }
try { (Get-Process -Id $PID).ProcessorAffinity = [IntPtr]$mask } catch {}

function InWindow { if ($anytime) { return $true }; $h = (Get-Date).Hour; return ($h -ge $startHour -or $h -lt $endHour) }
while (-not (InWindow)) { Start-Sleep -Seconds 60 }

foreach ($suite in $suites) {
  if (-not (InWindow)) { "[" + (Get-Date) + "] outside ${startHour}:00-${endHour}:00, not starting $suite"; break }
  $jobs = @(); $tagp = "w"
  switch ($suite) {
    "mirror" { $scratch = "$runs\mirror_$name\scratch"; $script = "sweep_worker.ps1"; $root = "D:/ffb_star/mirror_$name"
      1..6 | ForEach-Object { $jobs += "$repo\sweepjobs\w$_.txt" } }
    # UPSTREAM_BACKLOG U5.2: the `bias` suite = the mirror schedule (330 cells x 2 fresh seeds,
    # three editions) with --coverage-bias 1, same worker and verdict; logs ../runs/bias_<name>.
    "bias"   { $scratch = "$runs\bias_$name\scratch"; $script = "sweep_worker.ps1"; $root = "D:/ffb_star/bias_$name"
      1..6 | ForEach-Object { $jobs += "$repo\sweepjobs\w$_.txt" } }
    "cross"  { $scratch = "$runs\cross_$name\scratch"; $script = "cross_worker.ps1"; $root = "D:/ffb_star/cross_$name"
      1..6 | ForEach-Object { $jobs += "$outer\crossjobs_cert2\w$_.txt" } }
    "star"   { $scratch = "$runs\starjobs_$name\scratch"; $script = "star_worker.ps1"; $root = "D:/ffb_star/$name"
      1..3 | ForEach-Object { $jobs += "$outer\starjobs_full\w$_.txt" } }
    "starrest" { $scratch = "$runs\starjobs_$name\scratch"; $script = "star_worker.ps1"; $root = "D:/ffb_star/$name"; $tagp = "r"
      1..3 | ForEach-Object { $jobs += "$runs\starjobs_$name\rest_r$_.txt" } }
    "skill"  { $scratch = "D:\ffb_sksweep\$name" }
    # FINISH_BACKLOG R3.8: the options suite -- scripts/options_gate.py's 107 cells (one game
    # option, or set, per cell on a squad that fields its skill) x 10 fresh seeds, $maxRun cells at
    # once (suite review 2026-12-15 step 5; it ran one after the other before), pinned to the
    # chain's $mask; resumable; verdicts in D:/ffb_options/<name>/summary.txt (cert_tally.py).
    "options" { $scratch = "D:\ffb_options\$name" }
    # UPSTREAM_BACKLOG U2.4: the replay suite (docs/replay_suite.json, a seeded random sample of
    # the BB2025 corpus) on the frozen jar and a frozen tape_replay (D:/ffb_star/bin/
    # tape_replay-<name>.exe, copied with the pair); verdict D:/ffb_replay_suite/<name>/verdict.txt.
    "replay" { $scratch = "D:\ffb_replay_suite\$name" }
    default { throw "unknown suite $suite" }
  }
  $procs = @()
  # A resumed chain (next evening) must clear the previous window's 07:00 STOP_SWEEP first, or
  # every worker sees it before its first gate and exits -- the suite then "finishes" unjudged.
  $single = @("skill", "options", "replay") -contains $suite   # one python process, no job files
  if (-not $single) { Remove-Item (Join-Path $scratch "STOP_SWEEP") -ErrorAction SilentlyContinue }
  if ($suite -eq "replay") {
    $tr = "D:/ffb_star/bin/tape_replay-$name.exe"
    if (-not (Test-Path $tr)) { throw "frozen tape_replay for $name missing: $tr" }
    $procs += Start-Process python -PassThru -WindowStyle Hidden -ArgumentList @(
      "-I","$repo\scripts\replay_suite.py","run","D:/ffb_replay_suite/$name","--workers",$maxRun,
      "--jar",$env:PARITY_CP,"--rust",$tr)
  }
  if ($suite -eq "options") {
    $oargs = @("-I","$repo\scripts\options_gate.py","--exe",$exe,"--jar",$env:PARITY_CP,
      "--root","D:/ffb_options/$name","--n","10","--workers",$maxRun,"--mask",$mask)
    $os = FixedSeeds "options"
    if ($os) { $oargs += @("--seeds",$os) }
    $procs += Start-Process python -PassThru -WindowStyle Hidden -ArgumentList $oargs
  }
  if ($suite -eq "skill") {
    # §M 2b(h): the stat-increase squads (data/teams_stats) belong to the skill suite too.
    $env:SKSWEEP_DIRS = "teams_skills,teams_stats"
    $procs += Start-Process python -PassThru -WindowStyle Hidden -ArgumentList @(
      "-I","$repo\scripts\sksweep.py",$exe,"D:/ffb_sksweep/$name",
      $(if (FixedSeeds "skill") { FixedSeeds "skill" } else { "fresh:10" }),"1.0","0","$maxRun")
  }
  "[" + (Get-Date) + "] started $suite (" + $jobs.Count + " job files, max $maxRun at once)"
  $next = 0
  while ($true) {
    $running = @($procs | Where-Object { -not $_.HasExited })
    if (InWindow) {
      while ($next -lt $jobs.Count -and $running.Count -lt $maxRun) {
        $tag = $tagp + ($next + 1)
        $wargs = @("-NoProfile","-File","$repo\scripts\$script","-jobfile",$jobs[$next],
          "-mask",$mask,"-tag",$tag,"-scratch",$scratch,"-root",$root,"-exe",$exe)
        if ($suite -eq "bias") { $wargs += @("-bias","1") }
        $ws = FixedSeeds $suite
        if ($ws) { $wargs += @("-seeds",$ws) }
        if ($javaCache) { $wargs += @("-javaCache",$javaCache) }
        $p = Start-Process powershell -PassThru -WindowStyle Hidden -ArgumentList $wargs
        $procs += $p; $running += $p; $next++
        "[" + (Get-Date) + "]   $suite $tag started"
      }
    } elseif (-not $single) {
      New-Item -ItemType Directory -Force -Path $scratch | Out-Null
      Set-Content (Join-Path $scratch "STOP_SWEEP") "07:00 budget window closed"
    } else {
      $running | ForEach-Object { Stop-Process -Id $_.Id -Force }
    }
    if ($running.Count -eq 0 -and ($next -ge $jobs.Count -or -not (InWindow))) { break }
    Start-Sleep -Seconds 60
  }
  "[" + (Get-Date) + "] finished $suite"
}
"cert chain done"
