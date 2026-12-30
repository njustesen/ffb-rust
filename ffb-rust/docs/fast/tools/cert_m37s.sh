#!/bin/bash
# m37: lane S's half of the certification list (COVERAGE_STATUS "The m37 certification command
# list"), one fast-bench run at a time. Small sets first, star then full last, so a kill costs
# the least. Resumable: the games are recorded in cache_m37_cert, so a re-run reads them and
# only the fast side (oracle, early check) repeats; a set whose summary exists is skipped.
# Before each set the free memory is read: THREADS when at least 6 GB is free, else 2.
# Prints START/END lines and each set's FASTDIFF, STOPS, OUTS, CACHE, ORACLE and EARLY totals.
# Usage: bash cert_m37s.sh EXE DEBUG_EXE THREADS [SET...]
E="$1"; D="$2"; T="$3"; shift 3
M=D:/ffb_fast/runs_start/matchups
O=D:/ffb_fast/cert_m37
C=D:/ffb_fast/cache_m37_cert
BIAS="--coverage-bias 1"
CASH="--coverage-bias 1 --inducement-cash 2000000"
# (12-29) --cert: a decision without a list prints FAIL and exits non-zero (a set that FAILs is not done).
oracle="--legal-oracle --legal-early --cert"
SP=C:/Users/Admin/niels/ffb-fast-start-wt/ffb-rust/docs/fast/matchups/m37s_selfplay_wide.txt
free_gb() {
  kb=$(powershell -NoProfile -Command "(Get-CimInstance Win32_OperatingSystem).FreePhysicalMemory" | tr -d '\r ')
  echo $((kb / 1048576))
}
report() {
  name="$1"
  grep -h -E '^(FASTDIFF|STOPS|OUTS|CACHE |FASTPATH .*checked|SPEED wall|SELFPLAY |SELFPLAY-END|LEGAL-COVERAGE|FAIL)' "$O/$name.log" "$O/$name/summary.txt" 2>/dev/null
  if [ -f "$O/$name/legal.txt" ]; then
    # (12-29) listed / unsupported / overflow beside the oracle: the oracle checks listed decisions only.
    awk -F'\t' '$1=="TOTAL" {print "ORACLE decisions=" $2 " listed=" $3 " unsupported=" $4 " overflow=" $5 " checks=" $27 " equal=" $28 " missing=" $29 " extra_refused=" $30 " extra_unported=" $31 " extra_accepted=" $32 " sound_refused=" $14}' "$O/$name/legal.txt"
    grep -h -E '^EARLY stops' "$O/$name/legal.txt"
  fi
}
# run NAME ARGS...: the word THREADS in ARGS becomes the thread count of the moment.
run() {
  name="$1"; shift
  if [ -s "$O/$name/summary.txt" ] || [ -s "$O/$name.done" ]; then
    echo "SKIP $name (done)"
    return
  fi
  g=$(free_gb)
  t=$T
  if [ "$g" -lt 6 ]; then t=2; fi
  args=()
  for a in "$@"; do
    if [ "$a" = THREADS ]; then args+=("$t"); else args+=("$a"); fi
  done
  echo "START $name $(date +%H:%M:%S) free_gb=$g threads=$t"
  "${args[@]}" > "$O/$name.log" 2>&1
  code=$?
  echo "END $name $(date +%H:%M:%S) exit=$code"
  report "$name"
  if [ $code -eq 0 ] && ! [ -d "$O/$name" ]; then
    echo done > "$O/$name.done"
  fi
}
set_line() {
  s="$1"
  case $s in
    full|options|skill_dir|star) run $s "$E" --diff --cache $C $oracle --threads THREADS --agent both --matchups $M/m37s_r17e_$s.txt --out $O/$s ;;
    bias|forced) run $s "$E" --diff --cache $C $oracle $BIAS --threads THREADS --agent both --matchups $M/m37s_r17e_$s.txt --out $O/$s ;;
    inducement|forced2|options2|forced3) run $s "$E" --diff --cache $C $oracle $CASH --threads THREADS --agent both --matchups $M/m37s_r17e_$s.txt --out $O/$s ;;
    inducement_same) run $s "$E" --diff --cache $C $oracle $CASH --hire-same-star --threads THREADS --agent both --matchups $M/m37s_r17e_inducement_same.txt --out $O/$s ;;
    scenes) run $s "$E" --diff --no-cache $oracle --threads THREADS --agent both --matchups $M/m37s_r16_search_probe.txt --out $O/$s ;;
    wisdom_forced) run $s "$E" --diff --cache $C $oracle --threads THREADS --agent both --matchups $M/m37s_r18_wisdom_forced.txt --out $O/$s ;;
    setup) run $s "$E" --diff --cache $C $oracle $CASH --threads THREADS --agent random --matchups $M/m37s_r18_setup.txt --out $O/$s ;;
    bc1) run $s "$E" --diff --no-cache $oracle --threads THREADS --agent both --matchups $M/m37s_r18_bc1.txt --out $O/$s ;;
    rg1) run $s "$E" --diff --no-cache $oracle --threads THREADS --agent both --matchups $M/m37s_r18_rg1.txt --out $O/$s ;;
    fastpath_lineman) run $s "$E" --speed --verify-fastpath --matchup lineman,lineman --seeds 1-20 --reps 3 ;;
    fastpath_nurgle) run $s "$E" --speed --verify-fastpath --matchup nurgle_sk,nurgle_sk --seeds 1-20 --reps 3 ;;
    debug_scenes) run $s "$D" --diff --no-cache --legal-oracle --cert --threads THREADS --agent both --matchups $M/m37s_r16_search_probe.txt --out $O/$s ;;
    debug_wisdom_forced) run $s "$D" --diff --no-cache --legal-oracle --cert --threads THREADS --agent both --matchups $M/m37s_r18_wisdom_forced.txt --out $O/$s ;;
    # (12-29) Fast self-play on legal codes, release and debug: 0 stops required
    # (COVERAGE_STATUS "12-29 The measurement hole closed"). FFB_COVERAGE_BIAS steers the
    # engine agents only: a biased and a plain self-play played the same 10,200 games. The
    # uniform and by-kind picks never leave the set-up (every game capped), so the guided pick
    # is the only one. Matchups: docs/fast/matchups.
    selfplay) run $s "$E" --selfplay --cert --reps 0 --threads THREADS --matchups $SP ;;
    debug_selfplay) run $s "$D" --selfplay --cert --reps 0 --threads THREADS --matchups $SP ;;
    *) echo "unknown set $s" ;;
  esac
}
mkdir -p "$O"
# (12-30) The source checks first (no exe): every code a waiting step's command accepts is
# listed or has a verdict row (accepted_codes.py), and the unported-site table is current.
TOOLS=C:/Users/Admin/niels/ffb-fast-start-wt/ffb-rust/docs/fast/tools
echo "CHECK accepted_codes: $(python -I $TOOLS/accepted_codes.py --check)"
echo "CHECK unported_sites: $(python -I $TOOLS/unported_sites.py --check)"
sets=("$@")
if [ ${#sets[@]} -eq 0 ]; then
  sets=(inducement_same inducement options2 bias forced3 forced forced2 skill_dir options
        scenes wisdom_forced setup bc1 rg1 fastpath_lineman fastpath_nurgle
        debug_scenes debug_wisdom_forced selfplay debug_selfplay star full)
fi
for s in "${sets[@]}"; do
  set_line "$s"
done
echo "ALL DONE $(date +%H:%M:%S)"
