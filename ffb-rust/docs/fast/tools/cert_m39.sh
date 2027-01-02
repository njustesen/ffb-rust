#!/bin/bash
# m39 certification (F17.1 close-out): every set of cert_m38.sh, plus the F17 sets (the stalling
# family, the Old Pro foul scene, the report coverage sets, the mascot and pregame sets), every
# --diff set with the report comparison (--reports --pregame-reports), into a fresh cache
# directory. Nothing here runs Java, Maven, ffb-parity or a script under scripts/.
#
# What m39 adds to m38's verdict: a set fails on a REPORTFAIL line (a report that differs, a
# record the bridge cannot rebuild, a pregame window refused or none compared), and every --diff
# set must print its REPORTS line.
#
# (m39d) The report comparison's one tolerance: the engine's process-random order of the Take
# Root and Monstrous Mouth strip-ball events (reports::HASH_ORDER_PAIR; m39c's f17_fk_strip red).
# It is counted (REPORTS ... hash_order=N, REPORTHASHORDER, REPORTKIND event hashorder=N) and does
# not fail a set; any other report difference still does. m39d reruns, with the m39d pair, the
# source checks, both unit suites and every set that compares reports (every --diff set); the
# six sets that never enter the report comparison (fastpath_lineman, fastpath_nurgle, selfplay,
# debug_selfplay, t_selfplay_f1, t_dbg_selfplay_f1) keep their m39c verdict: M39D_SETS below.
#
# Before it (by hand, on the frozen commit):
#   RUSTFLAGS=-Awarnings cargo build --profile fast -j 4 --target-dir $TARGET -p ffb-fast-bridge --bin fast-bench
#   RUSTFLAGS=-Awarnings cargo build --profile debugopt -j 4 --target-dir $TARGET -p ffb-fast-bridge --bin fast-bench
#   copy both exes to fixed names (m39: D:/ffb_fast/m39.exe from target/fast, D:/ffb_fast/m39_debug.exe
#   from target/debugopt) and record their sha256; the certificate names those copies.
#
# Two copies may run at once on disjoint set lists (m38: the release sets in one, the source
# checks, unit suites and debug sets in the other). Only the release sets read or write CACHE
# (every debug set is --no-cache), and only the second copy runs cargo; run `table` once, after
# both have ended.
#
# Usage: bash cert_m39.sh EXE DEBUG_EXE THREADS [SET...]
#   THREADS: 3 or 4 (a job runs with 2 when less than 6 GB is free when it starts).
#   SET...: the set names below (none: all, in the order of ALL_SETS). `table` prints the table.
# Environment (all optional):
#   REPO        the ffb-rust tree to check and test (default: this script's ../../..)
#   O           the output directory (default D:/ffb_fast/cert_m39)
#   CACHE       the one cache directory (default D:/ffb_fast/cache_m39_cert; m39 starts it empty:
#               the oracle was re-based to cert13 41edb3d1d, so no earlier recording is its)
#   SEED_CACHE  copied to CACHE when CACHE does not exist yet (unset for m39)
#   TARGET      the cargo target directory of the unit suites (default D:/ffb_fast/target_m39_cert)
#   JOBS        cargo -j (default 4)
#
# Resumable: a set that ended with exit 0 leaves $O/<set>.done and is skipped; one that failed
# leaves $O/<set>.fail and is skipped too (delete the .fail file to run it again). Every set's
# output is $O/<set>.log and, for a run set, the directory $O/<set>/ (summary.txt, legal.txt,
# engine_selfplay.txt or selfplay.txt). The end prints the done / fail list and writes
# $O/cert_table.md (cert_table.py: listed, input, truncated, unsupported, overflow, bad_code,
# no-inverse beside the differences, STOPs, OUTs and the oracle per set).
#
# Every --diff set carries --cert, so every one has a legal probe (fast-bench fails --cert
# without one): the oracle with the early side check where m37 had it, `--legal` on the debug
# sets that had none (the listing at every decision under the debug asserts), --legal-dialog and
# --legal-engine-selfplay on their own sets.
E="$1"; D="$2"; T="$3"; shift 3
REPO="${REPO:-$(cd "$(dirname "$0")/../../.." && pwd)}"
O="${O:-D:/ffb_fast/cert_m39}"
C="${CACHE:-D:/ffb_fast/cache_m39_cert}"
TARGET="${TARGET:-D:/ffb_fast/target_m39_cert}"
JOBS="${JOBS:-4}"
RPT="--reports --pregame-reports"
TOOLS="$REPO/docs/fast/tools"
MS=D:/ffb_fast/runs_start/matchups       # lane S: the m37s_r17e sets, scenes and forced files
MR=D:/ffb_fast/runs/matchups             # the m36 files: skill_dir, forced2, star
ML=D:/ffb_fast/runs_legal                # lane T: k1_scope, f1_matchups18, the 46031 line
MT="$REPO/docs/fast/matchups"            # lane T's forced files and both lanes' self-play lists
BIAS="--coverage-bias 1"
CASH="--inducement-cash 2000000"
ORA="--legal-oracle --legal-early --cert"
# (m39) The F17 sets (docs/fast/matchups/f17_*.txt): the Old Pro foul scene, the report coverage
# sets of F17.1 (apothecary, kick-off family, pregame, Old Pro, trap doors, mascot, armbar, TTM,
# VI, the rare kinds, stalling).
F17_SETS="f17_oldprofoul f17_cov_apo f17_cov_apo2 f17_fk_overtime f17_fk_strip f17_fk_blastit f17_l5_oldpro f17_l5_pregame
  f17_pg_cov f17_pg_cov2 f17_pg_cov3 f17_cov_trapfan f17_cov_armbar f17_cov_ttm f17_cov_vi f17_cov_mascot
  f17_cov_mascot_nobias f17_cov_rare f17_cov_trap f17_cov_trap2 f17_cov_stall"

ALL_SETS=(
  # Source checks (no exe).
  chk_unported chk_accepted chk_ledger chk_test_only chk_source chk_source_bridge
  # Unit suites (built from REPO).
  unit_release unit_debug
  # (m39c) The sets the first m39 run (m39.exe, stopped 10:47) never reached come first, so a new
  # red shows early; star and full, the longest, last of them.
  f17_cov_trap2 f17_cov_stall
  t_legal_skill_dir t_dialog_skill_dir t_dialog_k1 t_eng_k1 t_eng_f1
  fastpath_lineman fastpath_nurgle
  selfplay t_selfplay_f1
  debug_scenes debug_wisdom_forced t_dbg_zap2 t_dbg_lashmate t_dbg_mercvi t_dbg_forced2 t_dbg_bncrush
  t_dbg_eng_f1 t_dbg_selfplay_f1 debug_selfplay f17_dbg_oldprofoul
  star full
  # Then the sets the first run saw. Small sets first, the long ones last: a kill costs the least.
  inducement_same inducement options2 bias forced3 forced forced2 skill_dir options
  scenes wisdom_forced setup bc1 rg1
  t_bnc t_bnc2 t_feed t_options t_fo t_lashout t_lashany t_lashmate t_zapwisdom t_zap2 t_mercvi t_mercvll
  t_bncrush t_live46031 t_skill_dir_m36 t_forced2_m36 f17_stall
  $F17_SETS
  table
)
# (m39d) The rerun: ALL_SETS without the six sets that compare no reports, the m39c red first.
M39D_SETS=(
  chk_unported chk_accepted chk_ledger chk_test_only chk_source chk_source_bridge
  unit_release unit_debug
  f17_fk_strip
  f17_cov_trap2 f17_cov_stall
  t_legal_skill_dir t_dialog_skill_dir t_dialog_k1 t_eng_k1 t_eng_f1
  debug_scenes debug_wisdom_forced t_dbg_zap2 t_dbg_lashmate t_dbg_mercvi t_dbg_forced2 t_dbg_bncrush
  t_dbg_eng_f1 f17_dbg_oldprofoul
  inducement_same inducement options2 bias forced3 forced forced2 skill_dir options
  scenes wisdom_forced setup bc1 rg1
  t_bnc t_bnc2 t_feed t_options t_fo t_lashout t_lashany t_lashmate t_zapwisdom t_zap2 t_mercvi t_mercvll
  t_bncrush t_live46031 t_skill_dir_m36 t_forced2_m36 f17_stall
  f17_oldprofoul f17_cov_apo f17_cov_apo2 f17_fk_overtime f17_fk_blastit f17_l5_oldpro f17_l5_pregame
  f17_pg_cov f17_pg_cov2 f17_pg_cov3 f17_cov_trapfan f17_cov_armbar f17_cov_ttm f17_cov_vi f17_cov_mascot
  f17_cov_mascot_nobias f17_cov_rare f17_cov_trap
  star full
  table
)
# (m39f) The bias variants the F17.2 model-tree agent runs and the cert lacked (star seed 1134, a
# ball_moving difference, showed only with --coverage-bias 1): star, wisdom_forced, pg_cov and
# stall with the bias and no inducement cash, and the W2 apothecary-multiple set; release, and the
# smaller ones in debug too. `bash cert_m39.sh E D T m39f_gap` runs just these.
GAP_SETS="star_bias wisdom_bias f17_pg_cov_nocash f17_stall_nocash f17_multi_full
  dbg_wisdom_bias f17_dbg_pg_cov_nocash f17_dbg_stall_nocash f17_dbg_multi_full"
# The diff and self-play sets, in the table's order.
TABLE_SETS=(
  full star $GAP_SETS options skill_dir forced2 forced bias forced3 options2 inducement inducement_same
  scenes wisdom_forced setup bc1 rg1
  t_bnc t_bnc2 t_feed t_options t_fo t_lashout t_lashany t_lashmate t_zapwisdom t_zap2 t_mercvi t_mercvll
  t_bncrush t_live46031 t_skill_dir_m36 t_forced2_m36 f17_stall $F17_SETS t_legal_skill_dir t_dialog_skill_dir t_dialog_k1
  t_eng_k1 t_eng_f1 selfplay t_selfplay_f1
  debug_scenes debug_wisdom_forced t_dbg_zap2 t_dbg_lashmate t_dbg_mercvi t_dbg_forced2 t_dbg_bncrush
  t_dbg_eng_f1 t_dbg_selfplay_f1 debug_selfplay f17_dbg_oldprofoul
)

free_gb() {
  kb=$(powershell -NoProfile -Command "(Get-CimInstance Win32_OperatingSystem).FreePhysicalMemory" | tr -d '\r ')
  echo $((kb / 1048576))
}

report() {
  name="$1"
  grep -h -E '^(FASTDIFF|STOPS|OUTS|CACHE |FASTPATH .*checked|SELFPLAY games|SELFPLAY-END|LEGAL-COVERAGE|LEGAL-UNLISTED|LEGAL-TRUNCATED|FAIL|test result|UNPORTED|ACCEPTED|UNIT_LEDGER|test_only_fns|games .* no engine inverse|REPORTS |REPORTPREGAME |REPORTFAIL)' \
    "$O/$name.log" "$O/$name/summary.txt" "$O/$name/engine_selfplay.txt" "$O/$name/selfplay.txt" "$O/$name/reports.txt" 2>/dev/null | sort -u | head -40
}

# run NAME ARGS...: the word THREADS in ARGS becomes the thread count of the moment.
run() {
  name="$1"; shift; why=""
  if [ -e "$O/$name.done" ]; then echo "SKIP $name (done)"; return; fi
  if [ -e "$O/$name.fail" ]; then echo "SKIP $name (failed before; delete $O/$name.fail to re-run)"; return; fi
  g=$(free_gb)
  t=$T
  if [ "$g" -lt 6 ]; then t=2; fi
  args=()
  for a in "$@"; do
    if [ "$a" = THREADS ]; then args+=("$t"); else args+=("$a"); fi
  done
  echo "START $name $(date +%H:%M:%S) free_gb=$g threads=$t"
  start=$(date +%s)
  "${args[@]}" > "$O/$name.log" 2>&1
  code=$?
  echo "END $name $(date +%H:%M:%S) exit=$code seconds=$(( $(date +%s) - start ))"
  report "$name"
  if [ $code -eq 0 ]; then
    why=$(verdict "$name")
    if [ -n "$why" ]; then code=99; echo "VERDICT $name: $why"; fi
  fi
  if [ $code -eq 0 ]; then echo done > "$O/$name.done"; else echo "exit $code ${why:-}" > "$O/$name.fail"; fi
}

# (m38) verdict NAME: empty when the set's output is clean, else why not. Exit 0 is not enough
# (the m38 debug sets panicked and exited 0): any difference or panic, any FAIL line, any OUT,
# and any STOP outside the stated ones fails the set. The stated STOPs (CERTIFICATION.md
# section 4): the engine random agent's skill loops in lane T's sets (t_*, no skill echo), and
# fo's no-prompt endings (t_fo). `bash cert_m39.sh E D T rescan` applies it to every .done set.
verdict() {
  name="$1"; s="$O/$name/summary.txt"; why=""
  if grep -q -E '^FAIL' "$O/$name.log" 2>/dev/null; then why="$why FAIL-line-in-log"; fi
  if [ -f "$s" ]; then
    if grep -q -E '^FASTDIFF .*(differences=[1-9]|panics=[1-9])' "$s"; then why="$why differences-or-panics"; fi
    if grep -q -E '^FAIL' "$s"; then why="$why FAIL-line"; fi
    if grep -q -E '^OUTS total=[1-9]' "$s"; then why="$why outs"; fi
    allowed='^$'
    case $name in
      t_fo) allowed='no progress: 1000 decisions on one state, prompt SkillUse .* action UseSkill Block|the engine has no prompt and the game is not finished' ;;
      t_*) allowed='no progress: 1000 decisions on one state, prompt SkillUse .* action UseSkill Block' ;;
      # (m39) The F17 sets (no skill echo either): the engine random agent's skill loops (Saboteur,
      # Juggernaut, Kaboom; f17_cov_ttm, _vi, _trap, _rare), and the touchback with no eligible
      # receiver (f17_cov_rare; a Java dead end: StepTouchback waits for CLIENT_TOUCHBACK, the
      # heuristic agent answers Acknowledge, which changes nothing).
      # (m39g) The multi_full sets also: the engine's regeneration re-roll loop (CERTIFICATION.md
      # section 5 item 11). re_roll_regeneration (step_apothecary_multiple.rs:901) marks the
      # player's FIRST result, so a decline with an earlier passed result leaves the casualty
      # before regeneration and asks again; the random agent declines the same state each time.
      f17_multi_full|f17_dbg_multi_full) allowed='no progress: 1000 decisions on one state, prompt (SkillUse .* action UseSkill Block|Touchback action Acknowledge|ReRollOffer action UseReRoll false)' ;;
      f17_*) allowed='no progress: 1000 decisions on one state, prompt (SkillUse .* action UseSkill Block|Touchback action Acknowledge)' ;;
    esac
    if grep -E '^STOP ' "$s" | grep -q -v -E "$allowed"; then why="$why stop-outside-stated"; fi
    # (m39) The report comparison: no REPORTFAIL anywhere, and a REPORTS line with no
    # difference, rebuild failure or copy difference on every --diff set.
    if grep -q -h -E '^REPORTFAIL' "$s" "$O/$name/reports.txt" "$O/$name.log" 2>/dev/null; then why="$why reportfail"; fi
    if grep -q '^FASTDIFF' "$s"; then
      if ! grep -q -h -E '^REPORTS decisions=' "$s" "$O/$name/reports.txt" "$O/$name.log" 2>/dev/null; then why="$why no-reports-line"; fi
      if grep -q -h -E '^REPORTS .*(differences=[1-9]|rebuild_failures=[1-9]|copy_differs=[1-9])' "$s" "$O/$name/reports.txt" "$O/$name.log" 2>/dev/null; then why="$why report-differences"; fi
    fi
  fi
  for f in "$O/$name/selfplay.txt"; do
    if [ -f "$f" ] && ! grep -q '^SELFPLAY-CERT ok' "$f" "$O/$name.log"; then why="$why selfplay-cert-not-ok"; fi
  done
  echo "$why"
}

rescan() {
  for d in "$O"/*.done; do
    [ -e "$d" ] || continue
    n=$(basename "$d" .done)
    why=$(verdict "$n")
    if [ -n "$why" ]; then echo "FLIP $n:$why"; mv "$d" "$O/$n.fail"; else echo "CLEAN $n"; fi
  done
}

# diff NAME EXE ARGS...: a --diff run with --threads and --out added.
diff_set() {
  name="$1"; exe="$2"; shift 2
  run "$name" "$exe" --diff $RPT "$@" --threads THREADS --out "$O/$name"
}

set_line() {
  s="$1"
  case $s in
    # --- source checks ---
    chk_unported) run $s python -I "$TOOLS/unported_sites.py" --check --strict-d ;;
    chk_accepted) run $s python -I "$TOOLS/accepted_codes.py" --check ;;
    chk_ledger) run $s python -I "$TOOLS/unit_ledger.py" --check ;;
    chk_test_only) run $s python -I "$TOOLS/test_only_fns.py" --check ;;
    chk_source) run $s cargo test --release --manifest-path "$REPO/Cargo.toml" --target-dir "$TARGET" -j "$JOBS" \
                  -p ffb-fast --test source_checks ;;
    chk_source_bridge) run $s cargo test --release --manifest-path "$REPO/Cargo.toml" --target-dir "$TARGET" -j "$JOBS" \
                  -p ffb-fast-bridge --test bridge_source_checks ;;
    # --- unit suites: ffb-fast, ffb-fast-bridge, ffb-fast-start, the whole suite ---
    unit_release) run $s cargo test --release --manifest-path "$REPO/Cargo.toml" --target-dir "$TARGET" -j "$JOBS" \
                    -p ffb-fast -p ffb-fast-bridge -p ffb-fast-start -- --test-threads THREADS ;;
    unit_debug) run $s cargo test --manifest-path "$REPO/Cargo.toml" --target-dir "$TARGET" -j "$JOBS" \
                  -p ffb-fast -p ffb-fast-bridge -p ffb-fast-start -- --test-threads THREADS ;;
    # --- lane S: the eleven sets with the skill echo, oracle and early check ---
    full|options|skill_dir|star) diff_set $s "$E" --cache "$C" $ORA --agent both --matchups $MS/m37s_r17e_$s.txt ;;
    bias|forced) diff_set $s "$E" --cache "$C" $ORA $BIAS --agent both --matchups $MS/m37s_r17e_$s.txt ;;
    inducement|forced2|options2|forced3) diff_set $s "$E" --cache "$C" $ORA $BIAS $CASH --agent both --matchups $MS/m37s_r17e_$s.txt ;;
    inducement_same) diff_set $s "$E" --cache "$C" $ORA $BIAS $CASH --hire-same-star --agent both --matchups $MS/m37s_r17e_inducement_same.txt ;;
    # --- lane S: scenes and forced sets ---
    scenes) diff_set $s "$E" --no-cache $ORA --agent both --matchups $MS/m37s_r16_search_probe.txt ;;
    wisdom_forced) diff_set $s "$E" --cache "$C" $ORA --agent both --matchups $MS/m37s_r18_wisdom_forced.txt ;;
    setup) diff_set $s "$E" --cache "$C" $ORA $BIAS $CASH --agent random --matchups $MS/m37s_r18_setup.txt ;;
    bc1) diff_set $s "$E" --no-cache $ORA --agent both --matchups $MS/m37s_r18_bc1.txt ;;
    rg1) diff_set $s "$E" --no-cache $ORA --agent both --matchups $MS/m37s_r18_rg1.txt ;;
    # --- lane T: the twelve forced sets (the options are in the matchup lines) ---
    t_bnc|t_bnc2|t_feed|t_options|t_fo|t_lashout|t_lashany|t_lashmate)
      diff_set $s "$E" --ledger --cache "$C" $ORA $BIAS --agent both --matchups "$MT/m37t_${s#t_}.txt" ;;
    t_zapwisdom|t_zap2|t_mercvi|t_mercvll)
      diff_set $s "$E" --ledger --cache "$C" $ORA $BIAS $CASH --agent both --matchups "$MT/m37t_${s#t_}.txt" ;;
    # --- lane T: constructed scenes (live: a constructed scene has no recording), the 46031 line,
    #     the m36 files under the oracle ---
    t_bncrush) diff_set $s "$E" --no-cache $ORA $BIAS --agent both --matchups "$MT/m37t_bncrush.txt" ;;
    # (12-31) The stalling family (the m38 Steady Footing rock defect, seed 9904092).
    f17_stall) diff_set $s "$E" --no-cache $ORA $BIAS $CASH --agent both --matchups "$MT/f17_stall.txt" ;;
    # (m39) The F17 sets. Scenes play live; the rest read and fill the cache.
    f17_oldprofoul|f17_fk_strip|f17_cov_trapfan) diff_set $s "$E" --no-cache $ORA --agent both --matchups "$MT/$s.txt" ;;
    f17_dbg_oldprofoul) diff_set $s "$D" --no-cache --legal-oracle --cert --agent both --matchups "$MT/f17_oldprofoul.txt" ;;
    f17_fk_overtime|f17_fk_blastit|f17_l5_oldpro|f17_cov_armbar|f17_cov_ttm|f17_cov_vi)
      diff_set $s "$E" --cache "$C" $ORA --agent both --matchups "$MT/$s.txt" ;;
    f17_cov_apo|f17_cov_apo2) diff_set $s "$E" --cache "$C" $ORA $BIAS --agent both --matchups "$MT/$s.txt" ;;
    f17_cov_mascot_nobias) diff_set $s "$E" --cache "$C" $ORA $CASH --agent both --matchups "$MT/$s.txt" ;;
    f17_l5_pregame|f17_pg_cov|f17_pg_cov2|f17_pg_cov3|f17_cov_mascot|f17_cov_rare|f17_cov_trap|f17_cov_trap2|f17_cov_stall)
      diff_set $s "$E" --cache "$C" $ORA $BIAS $CASH --agent both --matchups "$MT/$s.txt" ;;
    t_live46031) diff_set $s "$E" --no-cache $ORA $BIAS $CASH --agent random --matchups $ML/matchups/m37t_c17_46031.txt ;;
    t_skill_dir_m36) diff_set $s "$E" --ledger --cache "$C" $ORA --agent both --matchups $MR/skill_dir.txt ;;
    t_forced2_m36) diff_set $s "$E" --ledger --cache "$C" $ORA $BIAS $CASH --agent both --matchups $MR/forced2.txt ;;
    # Not in ALL_SETS (lane S's star covers the star rosters with the echo): the m36 star file.
    t_star_m36) diff_set $s "$E" --ledger --cache "$C" $ORA --agent both --matchups $MR/star.txt ;;
    # --- lane T: legal (sound and bad codes), dialog, engine self-play ---
    t_legal_skill_dir) diff_set $s "$E" --cache "$C" --legal --cert --agent both --matchups $MR/skill_dir.txt ;;
    t_dialog_skill_dir) diff_set $s "$E" --cache "$C" --legal-dialog --cert --agent both --matchups $MR/skill_dir.txt ;;
    t_dialog_k1) diff_set $s "$E" --no-cache --legal-dialog --cert --agent both --matchups $ML/k1_scope.txt ;;
    t_eng_k1) diff_set $s "$E" --legal-engine-selfplay --cert --no-cache --agent random --matchups $ML/k1_scope.txt ;;
    t_eng_f1) diff_set $s "$E" --legal-engine-selfplay --cert --no-cache --agent random --matchups $ML/f1_matchups18.txt ;;
    # --- fast paths ---
    fastpath_lineman) run $s "$E" --speed --verify-fastpath --matchup lineman,lineman --seeds 1-20 --reps 3 ;;
    fastpath_nurgle) run $s "$E" --speed --verify-fastpath --matchup nurgle_sk,nurgle_sk --seeds 1-20 --reps 3 ;;
    # --- fast self-play on legal codes, release and debug: every game over or an engine stall ---
    selfplay) run $s "$E" --selfplay --cert --reps 0 --threads THREADS --matchups "$MT/m37s_selfplay_wide.txt" --out "$O/$s" ;;
    debug_selfplay) run $s "$D" --selfplay --cert --reps 0 --threads THREADS --matchups "$MT/m37s_selfplay_wide.txt" --out "$O/$s" ;;
    t_selfplay_f1) run $s "$E" --selfplay --cert --threads THREADS --matchups $ML/f1_matchups18.txt --out "$O/$s" ;;
    t_dbg_selfplay_f1) run $s "$D" --selfplay --cert --threads THREADS --matchups $ML/f1_matchups18.txt --out "$O/$s" ;;
    # --- debug build (debug asserts and overflow checks on) ---
    debug_scenes) diff_set $s "$D" --no-cache --legal-oracle --cert --agent both --matchups $MS/m37s_r16_search_probe.txt ;;
    debug_wisdom_forced) diff_set $s "$D" --no-cache --legal-oracle --cert --agent both --matchups $MS/m37s_r18_wisdom_forced.txt ;;
    t_dbg_zap2) diff_set $s "$D" --ledger --no-cache --legal --cert $BIAS $CASH --agent both --matchups "$MT/m37t_zap2.txt" ;;
    t_dbg_lashmate) diff_set $s "$D" --ledger --no-cache --legal --cert $BIAS --agent both --matchups "$MT/m37t_lashmate.txt" ;;
    t_dbg_mercvi) diff_set $s "$D" --ledger --no-cache --legal --cert $BIAS $CASH --agent both --matchups "$MT/m37t_mercvi.txt" ;;
    t_dbg_forced2) diff_set $s "$D" --ledger --no-cache --legal --cert $BIAS $CASH --agent both --matchups $MR/forced2.txt ;;
    t_dbg_bncrush) diff_set $s "$D" --no-cache --legal-oracle --cert $BIAS --agent both --matchups "$MT/m37t_bncrush.txt" ;;
    t_dbg_eng_f1) diff_set $s "$D" --legal-engine-selfplay --cert --no-cache --agent random --matchups $ML/f1_matchups18.txt ;;
    # --- (m39f) the bias variants the cert lacked ---
    star_bias) diff_set $s "$E" --cache "$C" $ORA $BIAS --agent both --matchups $MS/m37s_r17e_star.txt ;;
    wisdom_bias) diff_set $s "$E" --cache "$C" $ORA $BIAS --agent both --matchups $MS/m37s_r18_wisdom_forced.txt ;;
    f17_pg_cov_nocash) diff_set $s "$E" --cache "$C" $ORA $BIAS --agent both --matchups "$MT/f17_pg_cov.txt" ;;
    f17_stall_nocash) diff_set $s "$E" --no-cache $ORA $BIAS --agent both --matchups "$MT/f17_stall.txt" ;;
    f17_multi_full) diff_set $s "$E" --no-cache $ORA $BIAS --agent both --matchups "$MT/f17_multi_full.txt" ;;
    dbg_wisdom_bias) diff_set $s "$D" --no-cache --legal-oracle --cert $BIAS --agent both --matchups $MS/m37s_r18_wisdom_forced.txt ;;
    f17_dbg_pg_cov_nocash) diff_set $s "$D" --no-cache --legal-oracle --cert $BIAS --agent both --matchups "$MT/f17_pg_cov.txt" ;;
    f17_dbg_stall_nocash) diff_set $s "$D" --no-cache --legal-oracle --cert $BIAS --agent both --matchups "$MT/f17_stall.txt" ;;
    f17_dbg_multi_full) diff_set $s "$D" --no-cache --legal-oracle --cert $BIAS --agent both --matchups "$MT/f17_multi_full.txt" ;;
    # --- the table ---
    table)
      targs=()
      for n in "${TABLE_SETS[@]}"; do
        if [ -d "$O/$n" ]; then targs+=("$n=$O/$n"); fi
      done
      python -I "$TOOLS/cert_table.py" "${targs[@]}" > "$O/cert_table.md"
      cat "$O/cert_table.md"
      ;;
    rescan) rescan ;;
    *) echo "unknown set $s" ;;
  esac
}

# Every input must exist before the first set starts.
preflight() {
  bad=0
  for f in "$E" "$D" $MS/m37s_r17e_full.txt $MS/m37s_r17e_star.txt $MS/m37s_r17e_options.txt $MS/m37s_r17e_skill_dir.txt \
           $MS/m37s_r17e_bias.txt $MS/m37s_r17e_forced.txt $MS/m37s_r17e_inducement.txt $MS/m37s_r17e_forced2.txt \
           $MS/m37s_r17e_options2.txt $MS/m37s_r17e_forced3.txt $MS/m37s_r17e_inducement_same.txt \
           $MS/m37s_r16_search_probe.txt $MS/m37s_r18_wisdom_forced.txt $MS/m37s_r18_setup.txt $MS/m37s_r18_bc1.txt \
           $MS/m37s_r18_rg1.txt $MR/skill_dir.txt $MR/forced2.txt $MR/star.txt $ML/k1_scope.txt $ML/f1_matchups18.txt \
           $ML/matchups/m37t_c17_46031.txt "$MT/m37s_selfplay_wide.txt" "$MT/m37t_bncrush.txt"; do
    if [ ! -e "$f" ]; then echo "MISSING $f"; bad=1; fi
  done
  for s in bnc bnc2 feed options fo lashout lashany lashmate zapwisdom zap2 mercvi mercvll; do
    if [ ! -e "$MT/m37t_$s.txt" ]; then echo "MISSING $MT/m37t_$s.txt"; bad=1; fi
  done
  for s in f17_stall f17_multi_full $F17_SETS; do
    if [ ! -e "$MT/$s.txt" ]; then echo "MISSING $MT/$s.txt"; bad=1; fi
  done
  return $bad
}

mkdir -p "$O"
if ! preflight; then echo "STOP: missing inputs"; exit 2; fi
if [ ! -d "$C" ] && [ -n "$SEED_CACHE" ]; then
  echo "SEED $C from $SEED_CACHE $(date +%H:%M:%S)"
  cp -r "$SEED_CACHE" "$C"
fi
echo "CERT m39 exe=$E debug=$D threads=$T repo=$REPO out=$O cache=$C $(date '+%Y-%m-%d %H:%M:%S')"
echo "HEAD $(git -C "$REPO" rev-parse HEAD)"
sets=("$@")
if [ ${#sets[@]} -eq 0 ]; then sets=("${ALL_SETS[@]}"); fi
if [ "${sets[0]}" = m39d ]; then sets=("${M39D_SETS[@]}"); fi
if [ "${sets[0]}" = m39f_gap ]; then sets=($GAP_SETS); fi
# (m39g) The full rerun after the m39f fixes (ffb-fast changed: every set, the gap sets before the table).
if [ "${sets[0]}" = m39g ]; then sets=("${ALL_SETS[@]/table/}" $GAP_SETS table); fi
for s in "${sets[@]}"; do
  set_line "$s"
done
echo "DONE: $(cd "$O" && ls *.done 2>/dev/null | sed 's/\.done$//' | tr '\n' ' ')"
echo "FAIL: $(cd "$O" && ls *.fail 2>/dev/null | sed 's/\.fail$//' | tr '\n' ' ')"
echo "ALL DONE $(date +%H:%M:%S)"
