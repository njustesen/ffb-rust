#!/bin/bash
# m37 r19: the self-play timings of the early stop and the cuts, one thread, back to back.
# A = before the cuts (m37s_r19a.exe), C = with them (m37s_r19c.exe); "off" the default,
# "on" --early-unchecked. Prints per run the self-play ns/decision and the legal_hot rows
# of TOTAL, BlockRoll, InitSelecting, InitMoving and InitBlocking.
# Usage: bash timing_r19.sh MATCHUPS SEEDS REPS ROUNDS TAG
R=D:/ffb_fast/runs_start
M="$1"; S="$2"; N="$3"; ROUNDS="$4"; TAG="$5"
for round in $(seq 1 "$ROUNDS"); do
  for cfg in "A off" "A on" "C off" "C on"; do
    set -- $cfg
    exe=$R/m37s_r19a.exe; [ "$1" = C ] && exe=$R/m37s_r19c.exe
    flag=""; [ "$2" = on ] && flag="--early-unchecked"
    out=$R/m37s_r19t_${TAG}_${1}${2}_$round
    "$exe" --selfplay --matchups "$M" --seeds "$S" --reps "$N" --kinds 1 $flag --out "$out" > "$out.log" 2>&1
    speed=$(grep -o -E 'ns/decision=[0-9]+' "$out.log")
    rows=$(grep -E '^KINDS (TOTAL|BlockRoll|InitSelecting|InitMoving|InitBlocking|InitThrowTeamMate)' "$out.log" | awk -F'\t' '{printf "%s=%s ", $1, $21}')
    echo "$TAG round $round $1 $2 $speed $rows"
  done
done
