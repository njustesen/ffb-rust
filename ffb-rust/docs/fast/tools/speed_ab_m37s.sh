#!/bin/bash
# Interleaved A/B of two exes, the early stop on by default: in each of three rounds, A then B
# on each measure (self-play legal_hot rows and ns per decision, one thread; fast-bench --speed
# copy + apply), on lineman, k1_scope and one star matchup.
# Usage: bash speed_ab_m37s.sh LABEL_A EXE_A LABEL_B EXE_B
LA="$1"; EA="$2"; LB="$3"; EB="$4"; R=D:/ffb_fast/runs_start
STAR=$R/matchups/m37s_r19_star1.txt
for round in 1 2 3; do
  for cfg in "lin lineman:lineman 1-20 5" "k1 D:/ffb_fast/runs_legal/k1_scope.txt 64001-64200 1" "star $STAR 1-20 5"; do
    set -- $cfg
    for side in A B; do
      if [ $side = A ]; then L=$LA; E=$EA; else L=$LB; E=$EB; fi
      out=$R/m37s_ab_${L}_sp_${1}_$round
      "$E" --selfplay --matchups "$2" --seeds "$3" --reps "$4" --kinds 1 --out "$out" > "$out.log" 2>&1
      speed=$(grep -o -E 'ns/decision=[0-9]+' "$out.log")
      rows=$(grep -E '^KINDS (TOTAL|BlockRoll|InitSelecting|InitMoving|InitBlocking|InitThrowTeamMate)' "$out.log" | awk -F'\t' '{printf "%s=%s(%s,%s) ", $1, $21, $3, $5}')
      echo "SELFPLAY $L $1 round $round $speed $rows"
    done
  done
  for m in lineman,lineman nurgle_sk,nurgle_sk "human+star.morg_n_thorg,orc+star.varag_ghoul_chewer"; do
    for side in A B; do
      if [ $side = A ]; then L=$LA; E=$EA; else L=$LB; E=$EB; fi
      line=$("$E" --speed --matchup "$m" --seeds 1-20 --reps 3 2>&1 | grep -E 'fast_ns_per_decision' | tr '\n' ' ')
      echo "SPEED $L $m round $round $line"
    done
  done
done
