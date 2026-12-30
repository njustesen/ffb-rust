#!/bin/bash
# (m38) Interleaved speed comparison of several exes: in each round every exe in turn on each
# measure (self-play --kinds 1 on lineman, k1_scope and one star matchup, one thread; fast-bench
# --speed copy + apply). Logs go to D:/ffb_fast/runs_start/m38s_abc_<label>_<what>_<round>.log;
# speed_median.py reads them.
# Usage: bash speed_abc_m38s.sh ROUNDS LABEL1 EXE1 [LABEL2 EXE2 ...]
ROUNDS="$1"; shift
R=D:/ffb_fast/runs_start
STAR=$R/matchups/m37s_r19_star1.txt
labels=(); exes=()
while [ $# -gt 1 ]; do labels+=("$1"); exes+=("$2"); shift 2; done
for round in $(seq 1 "$ROUNDS"); do
  for cfg in "lin lineman:lineman 1-20 5" "k1 D:/ffb_fast/runs_legal/k1_scope.txt 64001-64200 1" "star $STAR 1-20 5"; do
    set -- $cfg
    for i in "${!labels[@]}"; do
      L=${labels[$i]}; E=${exes[$i]}
      out=$R/m38s_abc_${L}_sp_${1}_$round
      "$E" --selfplay --matchups "$2" --seeds "$3" --reps "$4" --kinds 1 --out "$out" > "$out.log" 2>&1
      echo "done selfplay $L $1 round $round"
    done
  done
  for m in lineman,lineman nurgle_sk,nurgle_sk "human+star.morg_n_thorg,orc+star.varag_ghoul_chewer"; do
    tag=${m%%,*}; tag=${tag%%+*}
    for i in "${!labels[@]}"; do
      L=${labels[$i]}; E=${exes[$i]}
      out=$R/m38s_abc_${L}_speed_${tag}_$round
      "$E" --speed --matchup "$m" --seeds 1-20 --reps 3 > "$out.log" 2>&1
      echo "done speed $L $tag round $round"
    done
  done
done
