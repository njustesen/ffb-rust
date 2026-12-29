#!/bin/bash
# m37 r19: records the shared cache's sets again under the narrowed key (commit 26181e971).
# The jobs come from the old key directories (extract_jobs.py); the flags are each set's
# (they make its key): none; bias (--coverage-bias 1); cash and bias
# (--coverage-bias 1 --inducement-cash 2000000); the same plus --hire-same-star.
# Usage: bash rerecord_cache2.sh EXE THREADS
EXE="$1"
T="$2"
M=D:/ffb_fast/runs_start/matchups
O=D:/ffb_fast/runs_start
run() {
  local name="$1"; shift
  for agent in random heuristic; do
    echo "START $name $agent $(date +%H:%M:%S)"
    "$EXE" --diff --matchups "$M/m37s_r19rec_c2_${name}_${agent}.txt" --agent "$agent" --threads "$T" --cache D:/ffb_fast/cache2 --out "$O/m37s_r19rec_${name}_${agent}" "$@" > "$O/m37s_r19rec_${name}_${agent}.log" 2>&1
    echo "END $name $agent $(date +%H:%M:%S) $(grep -o -E 'key=[0-9a-f]+|recorded=[0-9]+|differences=[0-9]+|panics=[0-9]+|wall_s=[0-9.]+' "$O/m37s_r19rec_${name}_${agent}/summary.txt" | tr '\n' ' ')"
  done
}
run same20 --coverage-bias 1 --inducement-cash 2000000 --hire-same-star
run bias492 --coverage-bias 1
run bias720 --coverage-bias 1
run cashbias1700 --coverage-bias 1 --inducement-cash 2000000
run none7422
run none14612
echo "ALL DONE $(date +%H:%M:%S)"
