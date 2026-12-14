# Full-game policy by behavioural cloning (ml/game_bc)

One network, three heads (defense formation, offense formation, play), trained on human decisions
inferred from FUMBBL replays. Builds on `ml/setup_bc` (player encoder, FiLM ResNet, coach split,
formation data). Plan and architecture figure: see the plan file of this work; findings of the
formation-only model: `ml/setup_bc/FINDINGS.md`.

**Compute window: long jobs run 20:00-08:00 only.** Every long job here takes `--stop-at`
(default 08:00), stops itself cleanly and resumes when rerun. During the day only the fixture
tests and compile checks are run.

## Pipeline

```bash
# 0. checks that take seconds (any time)
python -m pytest ml/game_bc -q
cargo check -p ffb-parity

# 1. decisions from the replays: one gzip'd JSON-lines file per replay (resumable)
cargo build --release -p ffb-parity
target/release/ffb-replay decisions D:/ffb_game_bc/decisions D:/ffb_replays

# 2. training shards (coach-level split, resumable)
python ml/game_bc/build.py --decisions D:/ffb_game_bc/decisions --out D:/ffb_game_bc/shards

# 3. train (resumable; one checkpoint per epoch)
python ml/game_bc/gtrain.py --shards D:/ffb_game_bc/shards --out ml/game_bc/runs/g1 --epochs 3 \
    --setup-data ml/setup_bc/data/setups_h.jsonl --init-encoder ml/setup_bc/runs/v4_coach_split/best.pt --resume

# 4. play a checkpoint against the scripted agent, with the uniform floor and scripted ceiling
python ml/game_bc/arena.py --ckpt ml/game_bc/runs/g1/epoch_03.pt --games 20
```

## Files

| File | What |
|---|---|
| `crates/ffb-parity/src/replay/decisions.rs` | `ffb-replay decisions`: infers decisions from reports and model changes |
| `crates/ffb-parity/src/decision_record.rs` | roster + state JSON, shared by the extractor and the model agent |
| `crates/ffb-parity/src/model_agent.rs` | `ModelAgent` (asks `serve.py`, falls back to the scripted agent) and `ffb-parity --arena` |
| `gfeatures.py` | records -> compact arrays; the action space; canonical mirroring |
| `build.py` | decision files -> `.npz` shards |
| `gmodel.py` | `GamePolicy`: static encoder, state mixer, trunk, three heads |
| `gtrain.py` | joint training of play and formation heads |
| `serve.py` | inference server for `ModelAgent` |
| `arena.py` | games + behaviour probes table |
| `night.py` | the compute window |
| `test_game.py` | fixture tests |

## Decision kinds (milestone 1)

`turn` (activate a player as Move / Block / Blitz / Pass / Hand-off / Foul, or end the turn),
`move` (a reachable square or end the action; a player's path is cut at every step that needs a
roll), `block_target`, `block_die` (chosen by face), `push`, `follow_up`, `handoff_target`,
`foul_target`, `pass_target`. Everything else (re-rolls, skill use, apothecary, kick-off target,
inducements, ...) is answered by the scripted agent when the model plays.

## Buying before the game: inducements, star players, mercenaries

Kind `buy`: one purchase per decision until "done". The inducement types are fixed actions
(`BUY_<TYPE>`, `BUY_DONE`). A star player or a mercenary is offered as a **player**, not as an
action of its own: the decision has its own roster line, the team plus one sheet per candidate
(the sheet the hired player will have; a mercenary is its position with Loner), and its state has
one more row per candidate, in reserve and standing on a square of its own (column by column from
the buyer's own end zone). The policy picks a candidate as it picks any player it is offered
(`choose_player`): `SPECIAL_TARGET` on that square. So a candidate goes through the static player
encoder like every player, and nothing but its sheet tells one from another. No new action, no new
parameter; `x.gold` is the gold left, `hire` lists the candidates' record indexes,
`y = {"hire": index}` is a hire.

One definition for labels and play: `decision_record::hire_options` (the engine's own offer,
`offered_players`, less what the gold left and the game's maxima rule out), `hire` (puts a hired
player on a working copy of the game so the next decision of the same prompt sees him), `market`
(roster line + state). Labels (`decisions.rs`, `buy_done`): the players a `serverAddPlayer` added
between the buy dialog and the report of what was bought, stars first, then the inducement types.
Play (`model_agent.rs`): only with `FFB_MODEL_HIRE` set -- a checkpoint trained without these
labels must run without it and then never hires. Mercenaries are hired without an extra skill.

## Moves and routes

A move decision picks a square, not a path. One search (`mde::find_routes`) serves the labels, the
legal set and play: for every square it keeps the routes no other route beats on both squares
used and success probability (dodge and rush rolls). A square with the loose ball ends a route.

Two actions per square:

- `MOVE_TO`: the safest route (the shortest among equally safe ones).
- `MOVE_SHORT`: the shortest route (the safest of that length); legal only where it is shorter
  than the safest one.

Labels: a stretch a coach walked without a roll becomes one `MOVE_TO` on its last square; every
step with a roll is its own decision, `MOVE_TO` when the direct step is also the safest route and
`MOVE_SHORT` when a longer way round would have been safer. Replaying a label therefore never
uses more movement and never takes more risk than the coach did, so the coach's next target is
always still within reach. `find_all_paths` (the Java port, one route per square by probability
alone) is not used here: its routes wander across open pitch and waste movement.

## Known limits of the first version

- Labels are inferred, not recorded: follow-up and end-of-action in particular can be wrong.
- This engine build only blitzes an opponent that is already adjacent, and the model agent passes,
  hands off and fouls without a run-up. Humans in the replays do all of these with movement.
- Pass / hand-off / foul targets asked before the activation use a patched state (acting player
  set by hand), which the training data never shows exactly.
- The uniform agent does not finish every game (one stalls on a kick-off placement prompt, two hit
  the step limit); those games are left out of its column.
