# Hardening backlog (§Q): close the port's missing pieces and validation holes

Source: the port review of 2026-11-27 (three audits; findings re-checked in code). This file is the
ordered work queue for §Q. The loop works it top to bottom, one item per iteration. Each item has a
done-criterion; tick it only when that criterion is met and the change is committed and pushed.

**Status legend:** `[ ]` open · `[~]` in progress (note who/what below it) · `[x]` done (commit hash) ·
`[!]` blocked (reason + what decision is needed).

## RESUME HERE
**2026-12-02: superseded by [`FINISH_BACKLOG.md`](../FINISH_BACKLOG.md) (§R).** A second port review
found more than §Q holds. Every open §Q item is owned by an R item (carry-over table at the end of
that file); this file takes no new work once cert14 is tallied (R0.1). The loop is
`/loop /finish-iter`.

**User decisions 2026-12-02.** (1) Q4.3: the server hosts BB2025 only, as Java's standalone server
does -- no ruleset setting; the bb2020 / bb2016 re-roll dialogs (Q6.8 rest), UseIgors,
SelectCardToBuy and the bb2016 KICK_TEAM_MATE decode are therefore not needed on the server.
(2) Q4.6: the Rust server gets what the Java server has (persistence / resume, turn timer, DB
login, FUMBBL mode, spectators / replays) plus human v agent and agent v agent. The last two are
done (`bot.rs`: `FFB_BOT=<team>[:agent][,<team>[:agent]]`, `FFB_BOT_GAME`, `FFB_BOT_DELAY_MS`;
`gui_check.py --bot` / `--bots`); the Java features are the open part of Q4.6, port 1:1. (3) Q6.3:
dead code may go where parity with Java does not need it: `net/wire.rs` and `net/wire_prompt.rs`
are deleted (hand-rolled, unused); `ffb-client` stays (it is the port of Java's client logic and
`ffb-parity --network` uses it).

**2026-12-02 16:37: cert14 RUNNING** on the frozen pair `D:/ffb_star/bin/*cert14*` (chains
`D:/ffb_scratch/cert14/cert14_chain.cmd` + `view14_chain.cmd`, logs `../cert14_chain.log` and
`../view14_chain.log`, resumable by re-running the .cmd; about 15 hours). It holds Q6.5, Q6.6, Q6.7,
the mirrored-Java-crash verdict and the AiMain dialog-owner fix. **Until it ends: no Maven, no edits
to `scripts/view_suite.py` / `client_view_check.py`.** Then `python -I scripts/cert_tally.py cert14`,
manifest, README, skill ledger. **Next item: Q6.9** -- engine half done after the freeze (inert until
an agent declares it: bb2016 `StepEndSelecting` MULTIPLE_BLOCK arm, `StepInitBlocking` keeps waiting
on a repeated first target); open = the mirrored agent half (offer MULTIPLE_BLOCK in bb2016 on
`canBlockMoreThanOnce` in `legal_actions/mod.rs` and ParityRunner `computeEligiblePlayers`; first
target as an ordinary block, second target at the second InitBlocking wait excluding the first, no
synchronous multi-block command), gates bb2016 amazon_sk / dwarf_sk / khemri_sk + a Horkon star job,
`skill_ledger.py run --kinds skill`, then cert15.

**TOP PRIORITY (user, 2026-11-29: "We need to work on this asap") — hiring star players and
mercenaries before the game.** **Step (1) engine part DONE 2026-11-29 (see Log), uncommitted:**
`Action::BuyInducements` now carries `star_player_position_ids`, `mercenary_position_ids` and
`mercenary_skills` (the Java `ClientCommandBuyInducements` fields), the three live buy steps hire
and charge them 1:1 (`add_star_players` / `add_mercenaries`), and the buy prompts list the roster's
stars and mercenary slots with their gold. **Step (1) agents + gate DONE 2026-11-29 (see Log, Q2.8
part 7, uncommitted):** under `--coverage-bias` + `FFB_INDUCEMENT_CASH` both agents hire one star and
one mercenary (same rule, `coverage_hires` / ParityRunner `coverageHires`), the rosters of both engines
offer the squad's stars only under that gate (`stars.rs` `hire_gate`; no data file changed), and the
hire path is gated against Java in all three editions: 14 gates × 10 seeds = 140/140 states + reports,
double hire included. **Still open in step (1):** mercenary extra skills, star pairs, infamous staff
(`addStaff`, no action field); the server crate does not forward the GUI client's position ids (no
`serverAddPlayer` / `serverRemovePlayer` for hired players); the cert suites do not run the hire gate.
Steps (2) and (3) below are untouched. Before this: `Action::BuyInducements`
carried only `InducementPurchase { id, count }` (no star-player / mercenary position ids, no mercenary
skill), so the engine's `add_star_players` / `add_mercenaries` were never called from a prompt; parity
fields stars through the team-spec `stars` list instead. Consequences for ml/game_bc: the replay
labels drop these purchases ("(buy: star players and mercenaries, not modelled)" in
`replay/decisions.rs`), `decision_record::buy_options` does not list them, and the model has no such
action. Work, in order: (1) engine, 1:1 from Java `StepBuyInducements.handleBuyInducements` — extend
the action with star-player position ids and mercenary position ids + skills, offer them in the
prompt (roster stars the team may hire, ALLOW_STAR_ON_BOTH_TEAMS, costs), both agents mirrored, gate
with `FFB_INDUCEMENT_CASH`; this is the open part of **Q2.8** (staff too). (2) data — label the
purchases from the replays (`serverAddPlayer` + the inducements-bought report) as buy decisions.
(3) model — add the choices to the buy decision (a star or a position is a player sheet, so it can
be scored like a player) and retrain. Until then the replay-team evaluation takes the coach's stars
and mercenaries from the replay and lets the model spend only the rest.

**cert13 = Q1.7 DONE 2026-11-30** (frozen pair `D:/ffb_star/bin/*cert13*`, 2026-11-29 12:33; game
chain `D:/ffb_scratch/cert13/cert13_chain.cmd`, view chain `view13_chain.cmd`). `scripts/cert_tally.py
cert13`: star 4,012/4,012, skill 121/121, view-cross 4,012/4,012, view-star 4,012/4,012 green; mirror
329/330, cross 4,011/4,012, view-mirror 329/330, the reds being the documented Java crashes only (JD-002
bb2025 goblin mirror, JD-001 underworld_37844 v dark_elf bb2025 seed 3), reports identical in them too;
view coverage OK on all five roots. The cert11 view reds (goblin box slot, Beer Barrel Bash usedSkills)
are gone. `docs/cert_manifest.json` names cert13. **cert13 skill ledger, run 2026-11-30 evening** (`D:/ffb_ledger/cert13`, default kinds plus `--kinds skill`):
`skill_parity_check.py` = 410/411 skills fire; the one missing is bb2016 Multiple Block (Q6.9); its
other open items are the two Java-crash cells. Changed after the
freeze, so for the next cert: Q6.7 (bb2025 foul target) and Q6.6 (JD-010 step stop). **Next (user
2026-11-30):** Q6.5 + Q6.8 together, one re-cert (cert14) at night; Q6.6's tests in the day.
Q1.2c's harness change only touches the classes=none random path no cert suite runs. Day items meanwhile: **Q2.10** rest (Team inducement set for USE_PREDEFINED_INDUCEMENTS; dead-twin edition diffs), **Q4.4** rest (part 1 done: enhancements) (Q4.2 rest waits for the other session's
declaration work; Q4.3 is [!]; Q3.10 needs suite runs: night). Q3.9 code is done; its
bb2016 skill sweep joins the night queue. Q3.3a (card play) waits for another session's
uncommitted card-model work (see Q3.3a); Q3.3b (card draw) is [!] with a question for the user.
Then Q3.6, Q2.8's stars / mercenaries / staff. Gate shape for purchases: `FFB_INDUCEMENT_CASH=600000 --coverage-bias 1`.
Open parts: Q2.4 re-placement design, Q2.6 re-rolls, Q2.9 coverage
squads, Q1.2b punt stall (two repros).
Q2.2/Q2.3 inducement parts wait for Q2.8. Q1.7 (cert10) waits for the night and for Q2.x/Q3.x
that change games; run the Q1 night queue first (mirror 330 + view suites on a frozen exe). Parked with notes: Q1.2b (punt → throw-in
stall), Q1.2c. Night queue: mirror 330 with the Q1.1–Q1.3 verdict + hash (freeze a q1 exe + jar first).
Q1.1's mirror 330 run is queued for the night (expect snotling cells red until Q2.5). Last certified build: cert13, game and client-view suites on one build (`docs/cert_manifest.json`).

## Ground rules (every item)
- Java (`ffb-java/ffb/`) is the oracle. Fix Rust only. The harness (`ParityRunner.java`, `ffb-ai`) may be
  co-edited, always mirrored on both sides in the same commit. Never touch `C:\Users\Admin\niels\ffb`.
- Port 1:1: open the Java class first; tests are ported from the Java tests where they exist.
- Dice order is sacred: no change may add, drop or reorder an RNG call on the default path.
- Gate every change: `cargo test --workspace` green, then the item's own gate (below), then the
  standing smoke gate (`ffb-parity --home human --away human --edition bb2025 --tier 3 --agent heuristic
  --heur-classes all --seeds 1-20 --no-abort`, plus bb2020 orc-skaven and bb2016 dwarf-elf at
  `--heur-scale 1.0`) steps + reports identical. **Always pass `--heur-classes all`**: it is what every
  cert suite runs; without it the heuristic runs with no classes (a config no suite certifies).
- Freeze the exe (`target/release/deps/ffb_parity.exe` → `D:/ffb_star/bin/ffb-parity-qN.exe`) and the jar
  for any suite run. Never two runs of the same edition+matchup at once.
- Heavy suites (mirror 330 / cross 4,012 / star 4,012) only 21:00–07:00, pinned to ≤70 % of the cores
  (`start /AFFINITY 7FF`), run in the foreground in ~8-minute resumable chunks.
- Stage files explicitly (never `git add -u`/`-A`); another session edits ffb-model, ffb-parity
  (`main.rs`, `replay/*`) and ffb-server: leave its hunks unstaged. Push after every green item.
- A new agent choice changes games: after any agent change, re-run the affected suite, not just the gate.

---

## Q1 — Make "identical" mean identical (validation)

- [x] **Q1.1 Per-step verdict.** (501b5ed46, see Log) Mirror 330 on the strict verdict + wider hash:
  329/330 green + goblin bb2025 @1.0 = 4 JD-002 JAVA-CRASH (known, reported separately). It found 3
  real bugs (heat-exhausted reset, bb2016 bombardier, PUNT_TO_CROWD harness loop), all fixed and their
  cells re-gated 100/100 on frozen q1c. Code + tests done (`compare_lines`); smoke gates bb2025/bb2020/bb2016
  20/20 under the new verdict. `ffb-parity/src/comparator.rs`: a game fails on the first per-step
  `state_hash`/turn/half/active mismatch AND on a step-count mismatch, not only on the final hash.
  Keep the final-hash check. Done: unit tests for converge-after-diverge and extra-step cases; smoke gate
  green; mirror 330 re-run green (night).
- [x] **Q1.2 Abort = red.** (see Log) `game_end` now carries `end_reason` (+ Java `loops_cleared`);
  any non-`finished` end or a cleared dialog loop fails the game; Java exceptions print as JAVA-CRASH.
  cert9 classification (3 suites): SWARMING loop clears 3,106 (harness has no Swarming answer → Q2.5,
  every snotling/swarming game is now red until then), PUNT_TO_CROWD loop clears 8 (harness gap →
  Q2.9), java_crash 5 (JD-002 `armorRoll` null, stock Java), stuck_step 2 → Q1.2a, Q1.2b.
  **Q2.5 and Q2.9 (punt) must land before Q1.7.** Original text: Parse `END_REASON` on both sides; anything other than `finished` is a red
  unless it is a known Java crash recorded in `docs/JAVA_DEFECTS.md` (then reported separately as
  JAVA-CRASH, not as a pass). `DIALOG_LOOP_CLEARED` is a red. Fix `cert_tally.py` to count them.
  Done: the 7 known aborts and 8 loop-clears from cert9 are each classified (Java defect or Rust/harness
  bug fixed).
- [x] **Q1.2a Stuck step: bb2016 ogre mirror** (seed 73, scale 0): both agents' TTM target rule
  (thrower ±3 squares, clamped) produced a square with no TTM passing distance; StepInitThrowTeamMate
  waits for another command in both engines, the harness re-sent the same square → STUCK_STEP / no_prompt.
  Fix: both agents deselect (CLIENT_ACTING_PLAYER null = Action::Acknowledge) when the target is out of
  range; Rust bb2016 StepInitThrowTeamMate gained Java's missing deselect → END_PLAYER_ACTION branch (+test).
  ogre bb2016/bb2020/bb2025 scale 0 100/100 each, goblin-underworld bb2016 30/30.
- [x] **Q1.2c classes=none divergences** (see Log): harness-only. A FOUL picked from the turn-start
  snapshot with no victim left: Rust's agent re-picks inside its own loop (no step), Java declared it,
  logged a no-op step and deselected in phase 2, shifting every later step index. ParityRunner now
  skips that pick before `recordStep` (as it already did for unhandled actions). ogre bb2016 scale 0
  classes none 100/100; random orc-human bb2016 40/40; smoke 3×20 green. Original: ogre bb2016 scale 0 *without*
  `--heur-classes` diverges on seeds 7, 18, 30, 82 (Java activates a FOUL whose step changes nothing,
  Rust a Move; reports differ). Same with the frozen cert9 exe+jar, so it is old. Not a certified config,
  but a real Java/Rust agent-contract difference: root-cause and fix.
- [x] **Q1.2d Java harness: FOUL_APPEARANCE on a Furious Outburst path** (see Log): the harness's
  FURIOUS_OUTBURST arm cleared the dialog unconditionally after injecting the target, wiping the
  team re-roll offer a failed Foul Appearance roll had just shown; now clears only the answered
  dialog (the RE_ROLL arm's guard). All 49 Swiftvine star gates 20/20. Original: (found 2026-11-28 while
  gating the JD fix flags): wood_elf+Swiftvine vs nurgle+Glart bb2020 @1.0 seed 12 -- Swiftvine's
  Furious Outburst targets a Foul Appearance player; ParityRunner prints `UNHANDLED_STEP:
  FOUL_APPEARANCE` until `stuck_step` (step 30), Rust plays on. Same on the frozen cert11 pair, so
  old; the cert star suite runs seeds 1-2 and never reached it. Add the FOUL_APPEARANCE answer to the
  harness (mirrored), re-gate the Swiftvine star cells at 20 seeds.
- [x] **Q1.2b Stuck step: underworld_37844 vs dark_elf bb2025** -- **resolved: it is JD-001** (see Log):
  the re-rolled punt distance leaves outOfBounds on, the throw-in square is interior, Java throws
  after rolling the direction (rng 105) and swallows the exception. Rust now spends that die; the
  harness names the stuck step JAVA_CRASH JD-001. Original: (cross, seed 3, scale 1.0, classes all;
  reproduces on head). Dark elf Away2 PUNTs: PuntDirection d6 (rng 102) + re-roll offer declined,
  PuntDistance 6 (103) → TRR accepted → 3 (104), ball out of bounds → THROW_IN. **Java** then rolls one
  more `rollThrowInDirection` (105) and sits in CATCH_SCATTER_THROW_IN with no dialog (only path:
  `getReRolledAction() != null` → CONTINUE, line ~389); **Rust** sits in CatchScatterThrowIn at rng 104
  with no prompt. Final hashes equal (both stuck). Next: trace which Java step rolled 105 (throwInBall's
  distance roll is not in the JAVA_DIE trace — check `DiceRoller.rollThrowInDistance`), find where the
  catch step's reRolledAction comes from (a stale ClientCommandUseReRoll?), then decide Java defect
  (JAVA_DEFECTS.md) vs harness/Rust fix. Second repro: dark_elf vs wood_elf_sk bb2025 seed 20 with
  `--coverage-bias 1` (STUCK_STEP CATCH_SCATTER_THROW_IN; green without the bias).
- [x] **Q1.3 Wider state hash.** (mirror 330 green with it, see Q1.1.) Part 1 done (see Log): every player part now ends `,<PlayerState id>,<PA>`
  (all state flags + exact off-pitch state + effective PA), both engines identical; smoke 3×20 green.
  Part 2 done: acting player part ends `,<declared action>,<10 flags>` (blocked, passed, fouled, moved,
  fed, goingForIt, standingUp, bloodLust, animosity, jumping); smoke 3×20 green.
  Part 3 done: player parts end `,td/cmp/cas/int/defl/land/blk/foul/rush/pass/awards` (game result),
  identical incl. non-zero values; smoke 3×20 green.
  Part 4 done: ` o<apothecaries home,away> k<bomb x,y,moving | ->` segments; smoke 3×20 green, goblin
  bb2025 mirror 29/30 (seed 4 = JD-002 JAVA-CRASH, expected).
  Part 5 done: player parts end `,t<N>` (temporarily granted skills); Grombrindal star gates bb2020 +
  bb2025 10/10, 527 steps with t>0 identical. **Code complete**; inducement-set hashing moves to Q2.8
  (no gate buys inducements before it). Waiting: mirror 330 (night). Original: Add to BOTH `ffb-model/src/util/state_hash.rs` and
  `ParityRunner.java` (same string format): PA; full player state incl. flags (rooted, confused,
  hypnotised, used-Pro, …) and the exact off-pitch state (banned, KO, BH, SI, RIP, missing, …);
  granted/temporary skills and properties; SPP and per-player game-result stats; inducement set and
  apothecaries left; bombs; acting player's declared action + has-blocked/passed/fouled/moved flags;
  TTM/KTM-used. Done: a cross-engine test that hashes the same fixture JSON in both engines; smoke gate
  green; mirror 330 green.
- [x] **Q1.4 Client view in the certification.** (see Log) `scripts/view_suite.py` (resumable, chunked,
  `--scale`, `--jar`), post-game view dump in both harnesses, `cert_tally.py` counts
  `D:/ffb_view_<cert>_{mirror0,mirror1.0,mirror1e6,cross,star}/summary.txt`. 3 jobs (bb2025/bb2020/bb2016)
  end-to-end OK. Left for later: order-sensitive comparison of scalar lists (Q1.4b). Original: Move the scratchpad view runner into
  `scripts/` (job lists → `FFB_CLIENT_VIEW_DIR` dumps → `client_view_check.py`), add a dump after game end
  (SPP, MVP, winnings, fan factor), compare ordered lists in order where Java's order is meaningful, and
  make `cert_tally.py` require `CLIENT VIEW n steps, n identical`. Done: one suite cell end-to-end.
  **Q1.4b probe (2026-11-28, 9,033 kept games, not yet applied — `client_view_check.py` is frozen while
  the cert11 view chain runs):** scalar lists that differ in order only = `team*.specialRules`,
  `team*.playerArray.<p>.temporaryModifiersMap.Dodgy Snack`, `team*.roster.positionArray.<n>.skillCategoriesDouble`
  (confirm each is a set in the Java source, then exempt); 291 other multi-element paths are always in
  the same order, so compare in order by default. The set compare also passed 54 TRANSPOSED
  `fieldModel.playerDataArray.<p>.playerCoordinate` ([5,2] v [2,5]; 18 consecutive steps in each of
  `D:/ffb_viewsweep3/bb2020_amazon_sk` seed 4, `ffb_viewsweep4/bb2016_chaos_sk` seed 1,
  `ffb_viewsweep4/bb2020_amazon_sk` — old sweeps only, none in later dumps): re-run those three gates
  on the current build with the ordered compare before ticking Q1.4b.
- [x] **Q1.5 Enforce coverage.** (see Log) Each gate writes `FFB_COVERAGE_JSON`; `ffb-parity
  --coverage-merge <root>` sums them and applies the tier-3 checklist with no small-run exemption
  (exit 1 on MISSING); view_suite.py writes `<root>/coverage.txt` at DONE and cert_tally.py requires it.
  3-job test: merge works, flags `throw-ins` MISSING over 9 games. Left: skill ledger counting a skill
  only when it fired, not when offered (Q1.5b). Original: The coverage checklist runs for every gate (aggregate per suite, not per
  50-game gate); MISSING required items are reds at suite level; the skill ledger counts a skill only when
  it changed the outcome path (fired), not when offered. Done: suite-level coverage report in the cert.
- [x] **Q1.6 Determinism gate.** (see Log) `scripts/determinism_check.py` (bench mode, no JVM, two
  fresh processes, byte-compare every Rust log): bb2025 human, bb2020 snotling-skaven, bb2016
  goblin-underworld, bb2025 nippon-ogre + stars, 100 seeds each → 4×200 files identical. Left (Q1.6b):
  make the `player_at` arrival-counter tie and `util_server_cards.rs:245` deactivation order explicit
  (`field_model.rs` is being edited by another session — do it when that lands). Original: Run Rust twice on the same seeds (fresh process each) and diff the
  JSONL; replace hash-ordered iteration on RNG/report paths with ordered maps (`player_at` tie,
  `util_server_cards.rs:245`). Done: 100 seeds × 3 editions identical across two runs.
- [x] **Q1.7 Re-certify.** (see Log; reached at cert13 after cert10-cert12) Freeze one exe + jar; mirror
  330, cross 4,012, star 4,012, skill sweep with the strict verdict, wider hash, client view, aborts as
  reds. Fix every red 1:1. Done: `docs/cert_manifest.json` names cert13, every suite green on one build
  but for the two documented Java-crash cells. Left: cert13's skill ledger (night).

## Q2 — Exercise the branches the agents never take (both agents, mirrored)

All behind `--coverage-bias` (default off keeps cert behaviour); Rust `heuristic_agent.rs` /
`random_agent.rs` and `ParityRunner.java` changed together; zero extra draws where possible, else the
same draws on both sides. Each item: a 20-seed gate per edition where the mechanic exists, then a
coverage suite (`--coverage-bias`, mirror 330) at night.

- [x] **Q2.1 Apothecary accept** (see Log). Under `--coverage-bias` > 0 both agents use the apothecary
  and take the new result at the choice (zero draws). It exposed two Rust bugs, both fixed 1:1: the
  no-choice branch never added Java's ReportApothecaryChoice, and that report serialised playerState as
  null; and the choice dialog's answer went through "use / do not use" instead of Java's
  handleApothecaryChoice(old|new). Gates with `--coverage-bias 1`: bb2025 human, bb2020 orc-skaven,
  bb2016 dwarf-elf 20/20 steps + reports; apothecary rolls present in all three.
- [~] **Q2.2 Regeneration re-roll / Igor / Mortuary Assistant accept.** The single failed-Regeneration
  TRR offer is already a heuristic re-roll decision (sampled, both branches live). Igor, Mortuary
  Assistant and RE_ROLL_REGENERATION_MULTIPLE all need a bought inducement → **do with Q2.8**
  (accept rule: first offered player under `--coverage-bias`, both agents).
- [x] **Q2.3 Argue the call: decline branch** (see Log): under `--coverage-bias` both agents decline
  (Java no-arg ClientCommandArgueTheCall, Rust empty list); goblin bb2025 30/30 with 74 declines,
  orc-skaven bb2020 + goblin-dwarf bb2016 20/20. Bribes' use branch needs bought bribes → Q2.8.
- [~] **Q2.4 Kick-off placements:** Quick Snap, Solid Defence, High Kick, Perfect Defence, Charge pick
  real players. Tried (reverted): selecting one Solid Defence player (min x,y) under the bias boxes it;
  if it stood on the line of scrimmage the setup is then illegal, Java clears INVALID_SOLID_DEFENCE and
  spins to max_iterations, Rust stalls (6/60 biased human-orc bb2025 games). **Design needed:** both
  harnesses must re-place every selected player before END_TURN — remember each selected player's
  original square at choice time (Java: a ParityRunner field; Rust: the agent cannot see it, so the
  KickoffEventPlacement prompt should carry the selected players + their squares) and send
  ClientCommandSetupPlayer / the Rust setup action back onto that square. Same pattern then serves
  Quick Snap / High Kick / Perfect Defence moves.
- [x] **Q2.5a Swarming dialog loop** (see Log): the harness clears DialogSwarmingPlayers at once
  instead of looping 500× on a CONFIRM StepSwarming ignores; same state (zero swarmers), no abort.
  snotling bb2020/bb2025 20/20 each, loops_cleared 0.
- [x] **Q2.5b Swarming placement** (remove the engine's hard-coded "place nobody" in
  `bb2025/kickoff/step_swarming.rs`, ask the agent as Java asks the client; both harnesses place
  swarmers with seeded draws). **bb2025** (c9ec0d5c0) and **bb2016/bb2020** (see Log) done:
  StepSwarming waits like Java in every edition; bb2020 caps the allowance at the swarmers on the
  pitch and leaves at once when it is 0; both harnesses place by one zero-draw rule (bb2025
  LINEMAN, else the Swarming skill). bb2016 has no Swarming roster: unit-tested + goblin gate only.
  Night: re-run the snotling cells of mirror/cross.
  Finding: bb2025 StepSetup / ApplyKickoffResult / BlitzTurn call the MIXED SetupMechanic where
  Java uses the bb2025 one (same verdict without swarmers; check when swarmers can be on the pitch).
- [x] **Q2.9a PUNT_TO_CROWD loop** — does not reproduce on head: dark_elf bb2025 scales 0 and 1.0
  seeds 1-100 and 1e6 seed 14 all `loops_cleared 0`, 100/100 (fixed between cert9 and head). Original: (dark_elf bb2025, 8 loop clears in cert9): the harness DOES answer
  `sendPuntToCrowd(false)`, yet the dialog re-fires; find why in Java `StepInitPunt` and fix the harness
  answer (or Rust, if Rust differs). Seeds: `mirror_cert9/scratch/sw_dark_elf_bb2025_*.log.err`.
- [~] **Q2.6 Multiple Block / block dice:** part 1 done (see Log): under `--coverage-bias` both agents
  pick the LAST die (bb2025 Properties dialogs; Rust reads the shown dialog's block_rolls) — undead_sk
  bb2025 30/30 with 10 multi-block choices. Open: use Pro / Consummate / single-die re-rolls in the
  multi-block dialogs; bb2020 multi-block dialogs are still auto-decided by the Rust engine (Q2.10).
- [x] **Q2.7 MVP via Java's random path** (see Log): under `--coverage-bias` both agents nominate the
  dialog's full maxSelects (MVP_NOMINATIONS = 6 in the parity options) so randomPlayerId picks among
  them; fixed Rust bb2025 StepMvp, which kept only the first nominee of CLIENT_PLAYER_CHOICE (Java takes
  getPlayerIds()). Biased bb2025/bb2020/bb2016 20/20 each; default smoke 20/20.
- [~] **Q2.8 Pregame purchases:** buy inducements, star players, mercenaries, cards, prayers within the
  petty cash / treasury; enable Underdog prayers. Worked together with Q3.2 (purchases are needed to
  exercise in-game use). **Part 1 bb2025 done** (see Log): `FFB_INDUCEMENT_CASH=<gold>` sets
  FREE_INDUCEMENT_CASH in both harnesses (the drafts sit within 50k, so petty cash alone never buys
  anything); under `--coverage-bias` both agents buy one of each COVERAGE_INDUCEMENTS type in list order
  while gold lasts. **Parts 2 (bb2020), 3 (bb2016) and 4 (state hash + prayers) done** (see Log).
  **Part 5 done** (see Log): bought bb2025 prayers 1:1 — `prayers` is now FIRST in
  COVERAGE_INDUCEMENTS (both harnesses); human-halfling / undead-nurgle / dark_elf-wood_elf / human-orc
  seeds 1-10 = 40/40 states + reports, biased bb2020 orc-skaven + bb2016 goblin-dwarf 10/10.
  **Part 6 engine done 2026-11-29** (see Log, uncommitted): star players and mercenaries can be hired
  through the buy action in all three editions (Java addStarPlayers / addMercenaries 1:1, unit-tested).
  **Part 7 done 2026-11-29** (see Log, uncommitted): both agents hire one star + one mercenary under
  `--coverage-bias` + `FFB_INDUCEMENT_CASH`; 14 biased gates × 10 seeds (bb2025 6, bb2020 4, bb2016 4,
  one double-hire game per edition) = 140/140 states + reports. Gate shape:
  `FFB_INDUCEMENT_CASH=600000 --coverage-bias 1` (+ `FFB_HIRE_SAME_STAR=1` for the double hire).
  Still open: mercenary extra skills, star pairs, more than one star / mercenary per team, infamous
  staff (position choice, no action field), the server crate forwarding the client's position ids,
  cards (Q3.3), and adding the hire gate to a cert suite.
- [~] **Q2.9 Remaining fixed answers:** part 1 (see Log): under `--coverage-bias` both agents take the
  other branch of PUNT_TO_CROWD (punt), PICK_UP_CHOICE (pick up) and KICK_SKILL (use Kick), zero draws.
  None of the three fired in 60 biased games (dark_elf vs wood_elf_sk, human vs orc bb2025) — needs a
  squad/star that reaches them (Punt on a boundary, Trickster, Kick kicker) before it counts as covered.
  Original: Blood Lust choices, Trickster pick-up, punt to crowd, Kick,
  Diving Catch, player-choice dialogs (High Kick, Arm Bar…), Piling On / Pile Driver decline, select
  skill by value, touchback choice, concession (needs Q3.8). List each dialog kind in the heuristic's
  scorer or document why it stays fixed.
- [~] **Q2.10 Engine-side inline decisions** ("headless auto-…", 81 sites in 38 files): each one either
  becomes a prompt (as Java asks the client) or is documented as Java's own server-side behaviour.
  Includes Grab always used, bb2016 bribes skip argue, `USE_PREDEFINED_INDUCEMENTS`.
  **Audited 2026-11-27** (35 comment sites + the 3 extras, liveness from `driver.rs` dispatch):
  25 sit in DEAD twins (bb2016 Mvp/Bribes/Intercept/Apothecary, bb2020 Mvp/KickoffResultRoll/Jump/
  ApothecaryMultiple/BlockRollMultiple/Apothecary/KickoffScatterRoll: the live step is the shared
  bb2025 struct, which asks); stale comments fixed (bb2025 StepPass, ApothecaryMultiple,
  GettingEven, Grab -- all already ask); "bb2016 bribes skip argue" is resolved (the shared
  StepBribes asks both). **Fixed** (see Log): bb2025 StepMoveDodge Dodge-skill answer, bb2020
  AssignTouchdowns dialog, bb2016 TTM Pass skill re-roll. **Open:** `USE_PREDEFINED_INDUCEMENTS`
  (bb2016 applies then still shows the buy dialog; bb2020/bb2025 apply server-side) needs Java's
  `Team.getInducementSet()` modelled on the Rust `Team` (option off by default) and
  `InducementSet.add(other)`: **waits** for the other session's uncommitted `inducement_set.rs`
  (as Q3.3a); no suite or GUI setup turns the option on. Dead-twin edition diffs **audited**
  (bb2016 Pass/Mvp/Intercept/Apothecary, bb2020 Pass/Mvp/Jump vs the shared steps): Pass and
  Intercept match; Mvp and bb2020 StepJump fixed (see Log). **Open (bb2016 Apothecary):** Igor offer after a failed
  Regeneration (Java :245, needs bought Igors, Q2.8), ReportInducement + curePoison on Igor use;
  Getting Even runs ungated in `finish_tail` (latent: no bb2016/bb2020 keywords).

## Q3 — Port what is missing from the engine (1:1 from Java)

- [x] **Q3.1 Overtime / sudden death / golden goal** (see Log). `FFB_OVERTIME=1` / `FFB_GOLDEN_GOAL=1`
  switch the options on in both harnesses. Gate met: human bb2025/bb2020/bb2016 seeds 1-30, 30/30 steps +
  reports with overtime, and again with golden goal (bb2025: 10 games reach half 3, 8 end on a
  golden-goal touchdown); standing smoke gates 20/20.
- [x] **Q3.2 In-game inducement use:** route Wizard, Throw a Rock, Weather Mage, Master Chef, Fan Factor
  in `step_init_inducement.rs` (bb2025, bb2020, bb2016 card play). Gate: each inducement fires.
  **bb2025 done** (see Log): StepInitInducement routes SPELL / CHANGE_WEATHER / THROW_ROCK, both agents
  use under the bias (Fireball on the min-(x,y) opponent, weather by first constant name); Master Chef
  in Q2.8 part 1. Throw a Rock is routed but not buyable in bb2025 (Java availability = INDUCEMENT_DUMMY
  = 0; it comes from a prayer). bb2020 done with Q2.8 part 2 (SPELL only at end of turn, as Java).
  bb2016 done with Q2.8 part 3 (SPELL at END_OF_OWN_TURN / START_OF_OWN_TURN, the Blitz! turn's
  END_OF_OWN_TURN window, chef rolled in startHalf). Cards move to Q3.3; Fan Factor is the end-game
  step, not an inducement (already live).
- [ ] **Q3.3 Cards (bb2016/bb2020):** build decks, buy, draw, play, deactivate (`handle_card`,
  `step_buy_cards_and_inducements.rs:249-343`, `PlayCard`). Gate: card play in both editions.
  Findings 2026-11-27: Java **bb2020 `Cards` is an empty set** (`inducement/bb2020/Cards.java`), so
  no bb2020 card can be bought or played in Java — bb2020's card paths are vacuous by construction.
  bb2016 has 24 cards. Split:
  - [ ] **Q3.3a play/deactivate (bb2016):** a harness switch `FFB_CARDS=<name,...>` (both harnesses)
    hands both teams those cards as available before kick-off; port the window's playable cards, the
    Card sequence, StepPlayCard, the 8 handlers and duration deactivation 1:1; cards in the state hash.
    **Waiting** (2026-11-27): another session has UNCOMMITTED card-model work in
    `model_change_processor.rs` (`java_card_enhancements`, `java_add_card` = FieldModel.addCard +
    activation enhancements), `field_model.rs`, `player.rs`, `inducement_set.rs`, `card_factory.rs`
    (replay JSON). Engine card play needs exactly that; resume once it is committed, and reuse it.
    Survey of what the engine still lacks (all else exists but is unreachable): `Card.phases` +
    Gikta's `remains_in_play`; bb2016 `findPlayableCards` in the LIVE
    `bb2025/inducements/step_init_inducement.rs` (+ `card_id` in handle_command, push
    `generator::mixed::card`); `AgentPrompt::UseInducement.cards` + one card/target rule in both
    agents (ParityRunner PLAYER_CHOICE has no CARD/BLOCK arm); activation/deactivation enhancements
    in `util_server_cards::activate_card`/`deactivate_card` + a real `keep_deactivated_card`;
    `ReportCardDeactivated` into the report list; until-used deactivation by property source (Lucky
    Charm, `InjuryResult.java:189`); `step_referee.rs:96` Blatant Foul via `game.is_active`;
    StepPlayCard CLIENT_SETUP_PLAYER (Illegal Substitution) + choice-mode split; Witch's Brew roll.
    Java card phases: START_OF_OWN_TURN, END_OF_OWN_TURN, AFTER_KICKOFF_TO_OPPONENT,
    BEFORE_KICKOFF_SCATTER, AFTER_INDUCEMENTS_PURCHASED, BEFORE_SETUP (per card in bb2016 Cards.java).
  - [ ] **Q3.3b buy/draw — DECIDED 2026-11-27 (user): option (b), see `docs/JAVA_DEFECTS.md` JD-003.**
    Port the draw 1:1 over the `bb2016/Cards.java` declaration order; gate the buy step up to the
    draw (dice, costs, card type, `cardsBought` report), not which card; card play is gated by
    Q3.3a's fixed hands. Do after Q3.3a (same card-model files). Background: Java's draw is NOT reproducible. `CardDeck.build` adds `allCards()` in
    `HashSet<Card>` order and `Card` has no `hashCode`, so the order is JVM identity hashes:
    three fresh `bb2016.Cards` in one JVM printed three different orders
    (`scratchpad/cardorder/CardOrder.java`). `drawCard` takes index `die(deckSize) - 1` of that
    order, so the same die gives a different card run to run; no Rust port can match it.
    **Question for the user:** gate the buy step by (a) running the oracle JVM with a deterministic
    identity hash (`-XX:+UnlockExperimentalVMOptions -XX:hashCode=2`, all identity hashes = 1 →
    one bucket, a fixed (insertion/treeify) order Rust can mirror; changes every identity-hashed collection in the JVM, so a full re-cert
    follows), (b) logging it as a Java defect (JD-003: deck order = identity hash; Rust draws from
    the card-list order, behind no flag) and gating only "a card of the bought type was drawn", or
    (c) leaving buy/draw ungated (unit tests only)?
- [x] **Q3.4 Solid Defence player selection** — review false positive: bb2025's player-choice flow is
  already ported (`handle_solid_defence_bb2025`, Java's DialogPlayerChoiceParameter + validSolidDefence);
  the "DEVIATION" comments sat in the bb2016/bb2020 path, where Java itself does a free re-setup. Stale
  comments corrected (see Log).
- [x] **Q3.5 bb2016 dodge/leap hooks** — review false positive: Java bb2016 StepMoveDodge handles no
  command of its own and applies Break Tackle automatically (already ported, no dialog); Arm Bar is
  `skill/mixed/ArmBar` = BB2020/BB2025 only; the only bb2016 StepJump hook is LeapBehaviour (inlined),
  bb2016 DivingTackleBehaviour hooks StepDivingTackle only. Stale comments corrected (see Log).
- [x] **Q3.6 bb2020 `is_wisdom_available`** (`ffb-mechanics/src/bb2020/game_mechanic.rs:152`) and the
  bb2025 grantable-skill check (`bb2025/game_mechanic.rs:167`). Both ported 1:1 with a new
  `ffb_model::constant::grant_able_skills` (Java `Constant.getGrantAbleSkills`). The engine's live
  check was already 1:1 (`legal_actions::is_wisdom_available`); the mechanic copies are only read by
  the dead ffb-client crate, and a test now pins mechanic == legal_actions for both editions.
- [x] **Q3.7 Approximations:** Riotous Rookies shuffle (`bb2025/game_mechanic.rs:80`), bb2016
  `armour_is_broken` modifier total (`bb2016/stats_mechanic.rs:25`), `isValidMove` path validation
  (`step_init_moving.rs:79`), stalling rock-hit branch (`stalling_extension.rs:32,105`), Swoop hooks and
  blitz acting-player change (`step_swoop.rs:168,347`). Done (see Log): Riotous Rookies shuffles on
  the Collections Random (bb2020/bb2025) and bb2016 looks the position up by `riotousPositionId`
  (Java null for every parity roster); isValidMove in ffb-server; Swoop's BlitzTurnState change and
  the GUI's CLIENT_SWOOP decode. Stale (already live): stalling pathfinder + rock hit, Swoop hooks.
  Dead twin, comment only: the mechanics `armour_is_broken` (live path sums the modifiers).
- [x] **Q3.8 Game options Java reads but Rust ignores:** ASK_FOR_KICK_AFTER_ROLL, ALLOW_KTM_REROLL,
  ALLOW_CONCESSIONS, CHECK_OWNERSHIP, the 8 INDUCEMENT_*_MAX, INDUCEMENT_IGORS_COST. Re-measured
  (`scratchpad/opt_read.py`: Java `GameOptionId.X` reads vs any Rust mention): the inducement
  maxima/costs were wired by Q2.8 part 1; the other four are now read (see Log). Not gated: both
  harnesses leave ASK_FOR_KICK_AFTER_ROLL / ALLOW_KTM_REROLL at their default (off), and bb2016
  StepKickTeamMate is unreachable (no bb2016 parity roster has Kick Team-Mate) — unit tests only.
- [~] **Q3.9 Skill-behaviour structure:** bb2016 must not reuse bb2025 hooks where Java has its own
  bb2016 behaviour (Stab, Wrestle, Animosity, Shadowing, …: `skill_behaviour/registry.rs:247-310`); port
  the per-edition Java behaviours that differ. Gate: bb2016 skill sweep.
  **Code done** (see Log): the 11 registry entries are inert for bb2016 (no step dispatches those
  hooks; the logic is inline per edition). Java bb2016 vs bb2025 compared for all 11: 8 already
  follow bb2016 Java (Animosity, Blood Lust, Bombardier, Dump-Off, Shadowing, Stab, Take Root,
  Tentacles); fixed Foul Appearance (failure branch), Wrestle (cancel check), Jump Up (entry
  marks). nurgle/dark_elf/norse/slann bb2016 mirrors 20/20 each. **Open: the bb2016 skill sweep
  (night).**
- [ ] **Q3.10 Re-measure dead steps** with the heuristic agent + coverage bias; update
  `DEAD_STEP_INVENTORY.md`; every still-dead step is either driven live or documented as unreachable in
  Java too.

## Q4 — Server and protocol (GUI tier)

- [x] **Q4.1 Lossy decodes:** `ClientUseApothecaries` keeps `injuryDescriptions`, `ClientUseReRoll`
  keeps the source, `ClientInterceptorChoice` keeps the interceptor (`server_command_handler_factory.rs`
  ~990-1066). Done (see Log). Open with Q2.6: the engine has no path for the Team Mascot / Mascot TRR
  / Pro TRR sources, so those CLIENT_USE_RE_ROLLs are refused (logged) instead of spent as a TRR.
- [~] **Q4.2 The 33 undecoded ClientCommands** — re-counted 27. **Part 1 done** (see Log): the 13
  with an existing engine Action. **Part 2 done**: CLIENT_FIELD_COORDINATE mapped by the waiting
  prompt (`field_coordinate_action`). **Part 3 (engine work, not a decode):** Java's client sends
  these as a declaration + a second command, Rust folds them into one `ActivatePlayer`:
  THROW_KEG (bare declaration ends the activation in Rust: the parity bridge), USE_TEAM_MATES_WISDOM,
  KICK_TEAM_MATE (bb2016 only; numDice; the server forces Bb2025 until Q4.3). Port the two-command
  shape as for FOUL_MOVE/GAZE_MOVE. **Waiting:** another session has these declaration forms
  UNCOMMITTED (FoulMove/GazeMove/ThrowTeamMateMove/KickTeamMateMove in `action/mod.rs` and the
  three `step_init_selecting.rs`); Keg, Wisdom, Fumblerooskie and Set/UnsetBlockTargetSelection all
  land in those files — resume once that is committed. **Part 3 done** (see Log): PileDriver,
  UseChainsaw, IllegalProcedure, and the two Java no-ops (DebugClientState, Journeymen). **With Q4.3
  (bb2020 on the server):** UseIgors (bb2020 StepApothecaryMultiple only), SelectCardToBuy (bb2020;
  vacuous — no bb2020 cards in Java).
  Original list: (BuyCard, SelectCardToBuy, PettyCash, Journeymen,
  SelectWeather, WizardSpell, UseBrawler/Chainsaw/Hatred/Igors/Fumblerooskie/TeamMatesWisdom,
  UseProReRollForBlock, UseConsummateReRollForBlock, UseSingleBlockDieReRoll, UseMultiBlockDiceReRoll,
  UseReRollForTarget, SynchronousMultiBlock, Set/UnsetBlockTargetSelection, SkillSelection,
  IllegalProcedure, KickTeamMate, ThrowKeg, PileDriver, FieldCoordinate, …).
- [x] **Q4.3 (decided 2026-12-02: BB2025 only, as Java's standalone server; nothing more to do)** Per-edition games on the server (drop the forced `Bb2025` in `join_approved.rs:415`).
  1:1 part done (see Log): the ruleset now comes from the `rulesVersion` option (Java
  `initializeRules`). But Java's standalone `UtilServerStartGame.addDefaultGameOptions` hard-codes
  `rulesVersion = BB2025` too (BB2020 line overwritten, BB2016 commented out), so Java's own
  standalone server cannot host a BB2020/BB2016 game either. **Question for the user:** should the
  Rust server get a ruleset setting Java's standalone server lacks (e.g. `rulesVersion` in the
  server ini, or per game at creation), so the GUI can play BB2020/BB2016? If yes, UseIgors and
  SelectCardToBuy (Q4.2) and the bb2016 KICK_TEAM_MATE decode follow.
- [~] **Q4.4 Missing dialogs and ModelChange kinds** (31 never produced: cards, prayers/enhancements,
  hatred, chomp, acting-player dodging/jumping/leaping/strength, blitz state, …; dialogs
  BlockRollPartialReRoll, BuyInducements, Journeymen, PilingOn, TeamSetup, UseIgors,
  UseMortuaryAssistant). Done: whole-game fallbacks 0 on a coverage-bias GUI run.
  **Part 1 done** (see Log): enhancements (the player's temporary maps) travel as Java's
  add/remove-enhancement changes; the only fallback in recent GUI runs (Dodgy Snack) is gone.
  Open: Incorporeal / Baleful Hex `getEnhancements()` in the processor (`java_skill_enhancements`
  still Err; that file carries the other session's uncommitted card work), `actingPlayerSetHasJumped`
  (the Rust `has_jumped` is not in the JSON the diff reads), cards, chomp,
  acting-player flags, the listed dialogs. A coverage-bias GUI run needs Q4.5's scripted client.
- [~] **Q4.5 gui_check hardening:** fail on ignored commands; all three editions; all teams (add setups);
  a scripted "human" client path that answers every dialog kind. **Part 1 done** (see Log): an
  ignored command now fails the game, except Java's own two (a re-sent CLIENT_START_GAME, anything
  after GAME FINISHED: `java_ignored_commands`); today's 12 gui_check games had 0 others. Open: all
  three editions (blocked on Q4.3 [!]), all teams (setups), the scripted human path.
- [~] **Q4.6 Server features (decided 2026-12-02: all of them, 1:1 from Java; agents done in `bot.rs`; the rest is FINISH_BACKLOG R5.3–R5.9)** (was: ask before starting): persistence/resume, turn timer, DB login,
  FUMBBL mode, spectators/replays check. **Question for the user:** which of these do you want the
  Rust server to have (the Java server has all of them; the standalone GUI games work without)? The
  turn timer would also make CLIENT_ILLEGAL_PROCEDURE live (Q4.2 part 3 ported it, inert without it).

## Q5 — Rules-level replay parity (§N)

- [ ] **Q5.1** Drive the Rust engine from FUMBBL replays: dice tape + decision tape → Rust engine →
  compare per-sync state with the recorded game (bb2025 first). Plan in `docs/REPLAY_PARITY_PLAN.md`.
- [ ] **Q5.2** Extend to bb2020 replays; count rules-level identical replays.

## Q6 — Hygiene

- [x] **Q6.1** (see Log) Regenerate `TRANSLATION_TRACKER.md` from the filesystem (77 ✓ rows name missing files;
  dead bb2020/bb2016 step files marked as such). `scripts/gen_translation_tracker.py` rewritten: reads
  `ffb-java/ffb/<module>` (the old path had been empty since the repo cleanup), locates each Rust file
  on disk (predicted path, else same name in the crate, else in any crate), `○` whenever no file exists
  (overrides old hand marks: 79 rows demoted, 44 of them ✓ -- mostly skill behaviours inlined into
  steps), and a Driver column: 228 live step files, 122 dead twins (per `step/driver.rs`).
- [x] **Q6.2** (see Log) Remove stale "not ported" comments found by the review (InducementTypeFactory, CardDeck,
  BlitzTurnState, ArmorModifierFactory, Saboteur, EndGame generators, …). All 15 sites naming these
  were checked against the code: stale ones corrected, the truly open ones re-pointed at their item
  (predefined inducements → Q2.10), dead twins marked DEAD TWIN, bb2020 cards documented as empty in
  Java. ~150 other generic "not ported" mentions (mostly ffb-client, ffb-server, dialogs) were not
  part of the review list and are left for Q6.1's tracker regeneration.
- [x] **Q6.3 (2026-12-02: `wire.rs` / `wire_prompt.rs` deleted in `04df4536c`, the uncompiled `step/engine.rs` deleted in §R0.2; `ffb-client` stays; remaining stubs = FINISH_BACKLOG R4.6)** Dead code: `ffb-client` (old protocol, wrong URL), `ffb-server/src/net/wire.rs` and
  `wire_prompt.rs`; either wire them to the real protocol or delete (ask first).
- [ ] **Q6.4** Port the missing Java unit tests for steps/generators without tests (38/120 generators,
  ~50 steps).
- [x] **Q6.5** (done 2026-12-02, see Log; needs cert14) (found 2026-11-29 by the game_bc turnover counter) `legal_actions::eligible_players_for_activation`
  (= ParityRunner.computeEligiblePlayers) offers any player not in `acted_player_ids`, while Java's
  client (`SelectLogicModule`) selects only players whose state is active. A player knocked prone
  after the turn-start refresh (at the kick-off) is inactive all turn, yet the arena's agents may
  activate it: a move no FUMBBL coach can make. Decide with the harness owner whether the agent list
  should follow the client (it changes both agents' pick lists, so it is a mirrored change + re-cert).
  **Re-read 2026-11-30:** no agent change is needed. Both parity agents already skip inactive
  players (random: SKIP_INACTIVE; heuristic: `handle_activate*`), and the model agent's
  `decision_record::turn_options` filters `is_active()`. The gap is in the ENGINE: Java bb2020 /
  bb2025 `StepInitSelecting` runs CLIENT_ACTING_PLAYER only if the player is on the acting team AND
  `playerState.isActive()`, else SKIP_STEP (bb2016 checks the team only, and ends the action);
  Rust bb2020 / bb2025 `step_init_selecting.rs` have no such check. Port: in the
  `Action::ActivatePlayer` arm, an inactive or opposing player re-issues the activation prompt and
  changes nothing. Many unit tests activate a `PlayerState::new(PS_STANDING)` player (check
  whether that state is active before adding the guard). (The "not started" of 2026-11-30 is
  superseded: ported 2026-12-02, in the cert14 build.)
- [x] **Q6.6** (both tests exist since `04df4536c`: `jd010_bb2020GettingEvenHatredThrowsNpeAfterRecordingIt`, `java_defects/jd010_getting_even.rs`; in the cert14 build) (found 2026-11-29) `StepGettingEven` panicked in a bb2020 arena game on FUMBBL replay
  1832851's teams ("addHatred: no canBeGainedByGettingEven skill in Bb2020 (NPE)"). Java NPEs the
  same way (`Game.addHatred` -> `FieldModel.addHatred`, only bb2025 has the skill): listed as JD-010
  in docs/JAVA_DEFECTS.md, flag `getting_even_survives_missing_skill`; the step now stops the game as
  Java does instead of panicking. Open: the Java test in JavaDefectsTest.java and a Rust flag-off /
  flag-on step test.
- [x] **Q6.7** (found 2026-11-29 by the game_bc turnover counter) bb2025/bb2020 `StepInitMoving` /
  `StepEndMoving`: a foul sent from the move prompt (FOUL_MOVE declared, then `Action::Foul{target}`)
  started the Foul sequence without its target (`FoulParams::default()`), so StepInitFouling rolled no
  armour and StepReferee read "no injury result" as a spotted foul: the fouler was sent off every
  time. Only the model agent sends fouls this way (the parity agents declare the target up front),
  so no gate saw it. Fixed: the target travels as the block's does; test
  `foul_command_passes_its_target_to_init_fouling`. bb2016 re-delivers the command
  (`next_and_repeat`) and was right. Needs the next cert to confirm parity is untouched.
- [ ] **Q6.9** (found 2026-11-30 by the cert13 skill ledger, `D:/ffb_ledger/cert13`) bb2016
  Multiple Block is fielded (star Horkon Heartripper, skill squads) but never used in any cert13
  game: `skill_parity_check.py` reports 410/411 where cert9 had 411/411. Find what changed between
  cert9 and cert13 in the agents' bb2016 Multiple Block declaration (both agents, mirrored) or in
  the squads / seed hunts (`data/teams_skills/seed_hunts.json`), fix, confirm with a ledger run of
  the skill kind (`skill_ledger.py run --kinds skill`, 121 jobs, minutes). Note: the ledger's
  default kinds leave out `skill`; the check needs it.
- [~] **Q6.8** (re-measured 2026-12-02, see Log: bb2025 shows the dialog on every offer the suites
  reach; bb2020 / bb2016 `DialogReRollParameter` open, waits for Q4.3) (found 2026-11-29) Most re-roll offers reach agents as `AgentPrompt::ReRollOffer`
  without Java's `DialogReRollPropertiesParameter` (only `util_server_re_roll`'s helper shows it;
  ~40 steps emit the prompt directly, e.g. bb2025 dodge, block roll, pass). The model agent rebuilt
  the question from the roll's report (model_agent.rs) as a workaround; the engine should show the
  dialog wherever Java does, which the GUI server needs too. Mirrored change: re-cert after.

---

## Log
(newest first: date · item · commit · one line)

- 2026-12-02 · §P P6 built-in agent · uncommitted · `ffb-server` seats an agent as the second coach
  (`crates/ffb-server/src/bot.rs`, `FFB_BOT=<teamId>[:heuristic|random|model]`, model command in
  `FFB_BOT_MODEL_CMD`): it joins through the ordinary JoinApproved path on a session nobody listens
  to and answers every prompt addressed to its side. `bot::addressee` is the Java client's rule per
  dialog (all 64 `Dialog*Handler.showDialog()` conditions read: owner of the player, the team, the
  choosing team, acting / non-acting coach, both). `ffb-parity` now also builds as a library
  (`src/lib.rs`) so the server can use `model_agent::ModelAgent`. Harness fix found by it: AiMain's
  `isOurDialog` answered INTERCEPTION, TOUCHBACK, USE_INDUCEMENT and RE_ROLL_REGENERATION_MULTIPLE
  for the wrong coach (the two-client check passed only because the other AiMain answered and the
  server does not check the sender). Gates: `gui_check.py --bot heuristic` 6/6, `--bot model`
  (g17_seed2 epoch 117) 2/2, two-client check 3/3. `scripts/play_bot.py` starts the server with the
  agent and one Java client for a human.
- 2026-12-02 · Q6.5 · uncommitted · bb2020 / bb2025 `StepInitSelecting`: CLIENT_ACTING_PLAYER for a
  player that is not active or not on the acting team is Java's SKIP_STEP (nothing changes, the
  activation prompt is shown again); test `an_inactive_or_opposing_player_cannot_be_activated`.
  Workspace tests green. Gates on `ffb-parity-q65.exe` + the cert13 jar, 10 seeds each, steps +
  reports identical: all 31 bb2025 mirrors, bb2020 orc-skaven / goblin / vampire / human /
  underworld / nurgle, bb2016 dwarf-elf (38 gates, `D:/ffb_scratch/q65_m25`).
- 2026-12-02 · Q6.8 re-measured · uncommitted · `FFB_REROLL_AUDIT=1` (driver) prints every re-roll
  offer with the dialog shown. In the 31 bb2025 mirror gates every offer carries
  `DialogReRollPropertiesParameter` or the block-roll dialog (BlockRoll, BoneHead,
  CatchScatterThrowIn, GoForIt, MoveDodge, Pass, PickUp, RightStuff, ThrowTeamMate ...): nothing to
  port for bb2025 on the paths the suites reach. bb2020 and bb2016 offers show no dialog (Java's
  `DialogReRollParameter`; 14 steps listed by the audit): needed only once the server hosts those
  editions (Q4.3, blocked on a user decision).
- 2026-12-02 · Q6.9 diagnosed · — · the cert9 "411/411" was vacuous for bb2016 Multiple Block: its
  130 touches were `StepEndBlocking` looking the unused skill up after an ordinary block, and
  `1ea6d0f07` swapped that lookup for an uninstrumented helper, so cert13 shows 0. No bb2016 game in
  either cert has a `playerAction:multipleBlock` report: neither agent offers the declaration in
  bb2016 (`legal_actions/mod.rs` and ParityRunner both gate on `!bb2016`), and Rust bb2016
  `StepEndSelecting` has no MULTIPLE_BLOCK arm (Java: `case BLOCK: case MULTIPLE_BLOCK:`). Fix =
  port the arm, offer the declaration on `canBlockMoreThanOnce` in both agents, second target
  through the second InitBlocking wait.

- 2026-12-02 · Q1.2 / JD tests · uncommitted · user: Java-defect tests are not parity tests, and
  parity must be all green. (1) The Rust `jd00N_*` tests moved to `ffb-engine/src/java_defects/`
  (one file per defect, included by the step's test module as `mod java_defect`; `cargo test -p
  ffb-engine java_defect`); JD-010 got its Rust test. (2) `comparator.rs`: a game where stock Java
  throws and Rust stops at the same state (`java java_crash` with `rust stalled` or `rust
  no_prompt`) is a match when every step agrees; an unmirrored Java crash still fails. Workspace
  tests green. The three cert13 Java-crash cells re-run with `ffb-parity-jdgreen2.exe` + the cert13
  jar: goblin bb2025 @1.0 100/100 (4 mirrored), underworld_37844 v dark_elf bb2025 3/3 (1 mirrored),
  view goblin 10/10 + 1301/1301 steps (logs `D:/ffb_scratch/jdgreen2_*`). cert14 must run on a build
  with this verdict; Q6.6's test half is done by the JD-010 test (Java test still missing).

- 2026-11-30 · Q1.7 · (this commit) · cert13 tallied: all game and client-view suites green on one
  frozen build but for the JD-001 / JD-002 Java-crash cells; manifest, README, RESUME HERE updated.
  This commit also brings in the uncommitted work since 05296c8da (star/mercenary hires, cert11 view
  fixes, Q6.6, Q6.7, ml/game_bc engine tooling); Q6.6 and Q6.7 postdate the freeze.

- 2026-11-29 · TOP PRIORITY steps 2 + 3 (data, model: hiring star players and mercenaries) ·
  uncommitted · done except the retrain. **Representation:** a player for hire is a PLAYER of the
  buy decision, not an action: the decision has its own roster line (the team + one sheet per
  candidate, the sheet the hired player will have) and its state one more row per candidate, in
  reserve on a square of its own; the policy picks it as `choose_player` picks a player
  (`SPECIAL_TARGET` on that square). No new action, no new parameter, no change to gmodel / gtrain /
  build / serve; `gfeatures.encode` reads two new optional record fields (`hire`, `y = {"hire": i}`).
  **Shared code** (`decision_record.rs`): `hire_options` (the engine's `offered_players`, cut down
  as the Java dialog does: gold, a star once, INDUCEMENT_STARS_MAX / MERCENARIES_MAX, a free place
  among the sixteen, two stars that only come together = ONE hire), `hire` (the hired player on a
  working copy), `market` (roster line + state), `hire_of_reply`, `buy_action`. **Labels**
  (`decisions.rs` `buy_done`, new `SyncHook::player_added`): the players `serverAddPlayer` added
  between the dialog and the report, stars first, then the types; the buy state no longer shows the
  stars and Riotous Rookies a replay's end-of-game team already holds. **Play** (`model_agent.rs`):
  only with `FFB_MODEL_HIRE` set; without it requests and action are what they were.
  **Measured** (D:/ffb_game_bc/decisions12, 2,224 replays, vs decisions11): 436 star players
  reported = 436 labelled (433 decisions, 3 pairs), 27 mercenaries = 27 labelled (1 had an extra
  skill, labelled without it), 0 dropped by the extractor; buy 7,039 -> 7,662 (+460 hires, +163
  types: prayers are now told apart in buys with hires), 3,700 buy decisions offer players; every
  other kind identical record for record. At encoding 458 of 460 hire labels survive (2 lost, and
  21 records lose candidates, to the 32 table rows of a team); 7 star-only skills are not in the
  shards12 vocabulary. Tests: 14 Rust (7 extractor, 7 play side incl. the engine applying the
  action), 8 Python (`ml/game_bc/test_hire.py`). **Open:** the retrain (new shards + run; a new
  vocabulary changes the skill embeddings' size, so no warm start from g13 unless `--vocab` reuses
  the old one); `--replay-game` evaluation still fields the coach's own hires (strip them and zero
  `buy_spent` once a hiring checkpoint exists); a pair's second star is not shown as a player;
  mercenary extra skills; infamous staff; bb2016 / bb2020 buy dialogs are not extracted;
  the capability is an env flag, not stored in the checkpoint; `test_game.py` has two stale tests
  (`pstate` missing in the setup fixture, `len(KINDS) == 9`) that failed before this change.

- 2026-11-29 · Q2.8 part 7 (TOP PRIORITY step 1, agents + gate) · uncommitted · the hire path of
  part 6 run against Java. **Rule** (Rust `random_agent.rs` `coverage_hires`, Java `ParityRunner`
  `coverageHires`; only under `--coverage-bias` AND `FFB_INDUCEMENT_CASH`): (1) one star -- of the
  roster's STAR positions in position-id order (the away team in REVERSE order, so two squads with
  the same stars hire different ones; `FFB_HIRE_SAME_STAR=1` makes both read from the start = the
  double hire), the first that is not half of a pair (`teamWithPositionId`), costs no more than the
  gold and finds a free roster slot (16 − available players − rows ticked, the client's
  `getFreeSlotsInRoster`); (2) one mercenary without extra skill -- of the client's MercenaryTableModel
  rows in position-id order, the first whose position cost + INDUCEMENT_MERCENARIES_EXTRA_COST fits
  the gold left and finds a free slot; (3) COVERAGE_INDUCEMENTS as before with the gold left. Java
  sends what the client sends: `ClientCommandBuyInducements` with the star ids, the mercenary ids,
  `Skill[]{null}`, and the STAR / LONER usage types with their counts in the InducementSet (bb2016:
  available gold = gold left after everything). **Roster data:** no data file and no stock XML
  changed, `gen_java_parity_data.py` not run. Under the hire gate only (`stars.rs` `hire_gate`),
  Rust appends the squad's eligible single-player catalogue stars (`data/star_players/<ed>.json`) to
  the roster the team carries (`offer_stars`), and the runner writes the star-suite's private Java
  server dir (`<matchup>/java_server`) with the same `position_xml` spliced into the squads' roster
  XML; star pairs are not offered. **Harness:** `report_compare::normalise_id` maps hired ids
  (`teamXParity25HomeS1` / `home_<roster>S1` → `homeS1`; before, the Rust id collapsed to `home`).
  **Rust bugs found (none in the hire code itself; both reached through the new games):**
  (a) `step/action/foul/step_referee.rs` -- bb2025 Under Scrutiny spotted every foul; Java bb2025
  `SneakyGitBehaviour`:104 is `refereeSpotsFoul |= (underScrutiny && isArmorBroken())` (bb2020 :104
  is unconditional) -- now per edition (human v human bb2025 seed 5, i=45). Same file: the Biased
  Referee loop (:107-119, `opponentInducementSet.value(Usage.SPOT_FOUL)` × rollSkill, 5+ spots,
  ReportBiasedRef) was a stub with 0 referees -- ported (not hit by a gate: no game bought one and
  fouled unspotted; unit-tested). (b) `step/mixed/step_end_then_i_started_blastin.rs` -- Java :82
  `UtilServerPlayerMove.updateMoveSquares` was treated as view-only, so Zzharg Madeye rolled a Dodge
  to leave the player he had just stunned (KO + apothecary under the bias) off stale move squares
  (human v orc bb2020 seed 2, i=3) -- ported. **Gates** (`--tier 3 --seeds 1-10 --no-abort --agent
  heuristic --heur-classes all --coverage-bias 1`, cash 600000, all on the final exe, states +
  reports): bb2025 human-orc, dark_elf-wood_elf, undead-nurgle, human-human, chaos-amazon (cash
  1000000), human-human SAME_STAR; bb2020 (`--heur-scale 1.0`) orc-skaven, human-orc, dwarf-goblin,
  elf-elf SAME_STAR; bb2016 (`--heur-scale 1.0`) dwarf-elf, goblin-orc, human-skaven, undead-undead
  SAME_STAR = 14 gates, 140/140 + 140/140. Hires seen in both report streams (`nrOfStars:1,
  nrOfMercenaries:1`, gold 540-605k), hired players activate in both engines (`...HomeS1`, `...AwayM1`)
  and are in the state hash. Double hire: bb2025 / bb2020 `doubleHiredStarPlayer` + `nrOfStars:0`
  for both teams; bb2016 the first buyer keeps the star (`nrOfStars:1`), the second gets none (the
  Java quirk of part 6) -- identical in both engines. Default path: human bb2025, orc-skaven bb2020
  @1.0, dwarf-elf bb2016 @1.0, seeds 1-20, 20/20 + 20/20 each. Tests: 6 `coverage_hires`, 2
  referee + 1 rewritten, 1 blastin move squares, 1 `offer_stars`, `normalise_id` cases. **Not
  covered:** mercenary extra skills (skill cost, the skill on the player), more than one star or
  mercenary, star pairs, BIG_GUY mercenary cap in play, infamous staff, a full roster (no free
  slot) in a game, the overspend exception, non-parallel bb2020/bb2025 buying only where the drafts'
  TV differs (it does in the cross gates), the GUI server path, ALLOW_STAR_ON_BOTH_TEAMS on.
  Java's parallel mode buffers the buy commands until leaveStep while Rust applies them at once;
  no hash is taken in between and the gates agree, but the intermediate state differs.

- 2026-11-29 · Q2.8 part 6 (TOP PRIORITY step 1, engine) · uncommitted · hiring star players and
  mercenaries at the buy prompt, 1:1 from Java. `Action::BuyInducements` gains
  `star_player_position_ids`, `mercenary_position_ids`, `mercenary_skills` (Java
  `ClientCommandBuyInducements`; empty = nobody hired, serialised form unchanged when empty);
  `AgentPrompt::BuyInducements` / `BuyPrayersAndInducements` gain `star_players`, `mercenaries`
  ((position id, gold) rows as the client's StarPlayerTableModel / MercenaryTableModel build them off
  the roster) and `mercenary_skill_cost`. Live steps: bb2016 StepBuyInducements, bb2020
  StepBuyCardsAndInducements, bb2025 StepBuyInducements. Rules ported: a star costs its position cost,
  a mercenary position cost + INDUCEMENT_MERCENARIES_EXTRA_COST (30k) + INDUCEMENT_MERCENARIES_SKILL_COST
  (50k) with an extra skill; ids `<team>S<n>` / `<team>M<n>`, "Merc <position> <k>", Loner, type
  MERCENARY (a star takes the position's type), RESERVE + boxed; team value and treasury untouched
  (the report's team value = team value + gold used); a star the other team has, with
  ALLOW_STAR_ON_BOTH_TEAMS off, is hired by NEITHER (removed from the other team, one off both STAR
  inducements, ReportDoubleHiredStarPlayer, cost still charged); bb2020/bb2025 throw on gold used >
  gold available (Rust: panic with Java's message when players were hired). Java quirks ported as
  found: bb2016 prices nothing and checks nothing server-side (gold = the client's), and on a double
  hire it only tells the CLIENTS to remove the other star -- the server game keeps him (bb2016 :364-373;
  a JAVA_DEFECTS candidate, not yet listed). The hire methods now build the player with
  `Player::from_position` off `team.roster` (else the roster cache). Not done: any agent hiring, the
  ParityRunner mirror and a gate (step 5 of the task -- no harness change was made); staff; the server
  crate passes empty lists (no serverAddPlayer for hired players). Tests: 24 new unit tests (9 bb2025,
  7 bb2020, 7 bb2016, 1 action round-trip) + 2 rewritten; the two old bb2016 duplicate-star tests,
  which asserted the bb2020 removal, are replaced. No parity run: by construction an action with
  empty lists takes the old path, but that was not measured against Java here.

- 2026-11-28 · Q6.1 · (this commit) · TRANSLATION_TRACKER regenerated from the Java sources + Rust tree:
  2,100 ✓ / 12 ~ with a Rust file, 379 no Rust file, 458 excluded layers; step files 228 live / 122 dead
  twins. 79 rows that claimed a missing file demoted to ○ (44 were ✓).

- 2026-11-28 · Q1.2d · (this commit) · bb2020 wood_elf+Swiftvine v nurgle+Glart s12 STUCK_STEP
  FOUL_APPEARANCE was the Java harness: its FURIOUS_OUTBURST arm cleared the dialog after the target
  injection, wiping the re-roll offer the failed Foul Appearance roll (d6=1, rng 85) had shown.
  Same-object guard as the RE_ROLL arm. All 49 Swiftvine star gates × 20 seeds green; smoke 3×20.
  Q1.7 view suites re-seeded (sampled, see RESUME HERE).

- 2026-11-28 · JAVA_DEFECTS flags · (this commit) · user request: every JD has a Rust fix flag + tests.
  New `defect_fixes` flags JD-004 `leap_reroll_spent_once`, JD-005 `arm_bar_choice_keeps_failed_dodge`,
  JD-006 `furious_outburst_survives_missing_target` (and JD-006's crash is now ported as the default,
  as JD-002), JD-007 `modified_injury_interprets_alternate_context`, JD-008
  `pitch_invasion_applies_chain_injury`; one `jd00N_*` Rust test each (flag off = Java, on = rules).
  ffb-engine 7,690/0; smoke 3×20 green; Swiftvine star gates bb2025 ×2, bb2020 elf-undead 20/20; the
  one red (bb2020 wood_elf-nurgle s12) is a pre-existing Java-harness gap, logged as Q1.2d.

- 2026-11-28 · Q1.7 cert11 · 351d0c7bc · game suites done on one frozen pair: star 4,012/4,012, skill 121/121,
  mirror 329/330 + 4 JD-002 JAVA-CRASH games, cross 4,011/4,012 + 1 JD-001 JAVA-CRASH game. A view trial
  (human-orc bb2025) showed 0/252 identical: client_view_check's SETUP key `*.roster` only matched the
  roster node, not its fields, so the order the harnesses list roster positions failed every step.
  Fixed (subtree match, mid-game change still flagged): 252/252. Full view suites launched.

- 2026-11-28 · Q6.2 · (this commit) · 15 review-named stale comments checked and fixed in 9 engine files:
  Throw a Rock handler (ported), Saboteur + attacker DeferredCommands (ported), bb2025 EndTurn header
  (argue/bribes/SW bans/deactivation/re-roll removal/fainting/EndGame push all ported), Swoop
  BlitzTurnState (ported §Q3.7), DropDodge Arm Bar, bb2020 cards (Java's bb2020 Cards is empty),
  bb2020 InitInducement/ApothecaryMultiple = dead twins, predefined inducements → §Q2.10. Comments
  only; engine builds.

- 2026-11-28 · Q1.2c · (this commit) · ogre bb2016 scale 0 classes none seeds 7/18/30/82: Java's random
  pick declared a FOUL whose victims had all stood up/moved (turn-start snapshot), logged a no-op step,
  then deselected in sendFoulAction; Rust folds the target into the pick and re-picks with no step
  (RUST_FOUL_DESELECT). ParityRunner now checks the same target rule before recordStep and skips the
  pick (no draw), as for unhandled actions. 100/100 steps + reports; random orc-human bb2016 40/40;
  smoke 3×20 green. Harness-only (Rust unchanged, so no cargo test needed).

- 2026-11-28 · Q1.7 cert10 cross · — · cross 4,012 on frozen cert10 (strict verdict): 4,011 green +
  underworld_37844 v dark_elf bb2025 (s3 = JD-001, classified since 50f268a26). Since cert10 predates
  that change, the certification restarts on ONE frozen pair: cert11 (exe+jar from 50f268a26), chain
  star → skill → mirror → cross (scripts/cert_chain.ps1 -name cert11 -maxRun 2 -anytime, user's
  weekend compute), log `../cert11_chain.log`.

- 2026-11-28 · Q1.2b · (this commit) · cert10 cross red underworld_37844 v dark_elf bb2025 s3 is JD-001
  (stale punt outOfBounds → interior throw-in → swallowed IllegalStateException after the direction
  die). Rust spends the direction die before stopping (Java rng 105); the harness reports a STUCK_STEP
  CATCH_SCATTER_THROW_IN with the JD-001 signature as JAVA_CRASH, so the verdict classifies it.
  Seed 3 now `ABORT (JAVA-CRASH)`; cargo test engine+parity green; smoke 3×20/20.

- 2026-11-28 · Q1.1 + Q1.3 · (this commit) · mirror 330 on frozen q1b (strict per-step verdict, wider
  hash, aborts red): 325 green; 4 reds fixed this night (heat-exhausted reset 9397c84a4, bb2016
  bombardier 89840c492, PUNT_TO_CROWD harness 501b5ed46) and re-gated 100/100 on frozen q1c; goblin
  bb2025 @1.0 = 4 JD-002 JAVA-CRASH (stock Java). Q1.1 and Q1.3 done.

- 2026-11-27 · Q2.9a reopened + fixed · (this commit) · the PUNT_TO_CROWD loop does reproduce
  (mirror q1b dark_elf bb2025: s49 @0, s74/s95 @1.0, s14 @1e6): Java StepInitPunt keeps
  DialogPuntToCrowdParameter set after the answer (it then waits for the punt square), and the
  harness's dialog arm out-ranks the INIT_PUNT step arm, so it re-answered until the loop guard.
  Harness now clears the dialog after answering (as a client closes it; same precedent as
  SETUP_ERROR). dark_elf bb2025 @1.0 1-100 100/100 with 0 loop clears, s49 @0 and s14 @1e6 green;
  smoke 3×20/20. goblin bb2025 @1.0 4 reds = JD-002 JAVA-CRASH (known, reported separately).

- 2026-11-27 · Q1.1 mirror q1b red · (this commit) · goblin bb2016 @1.0 s54: the shared StepPass
  recorded an original bombardier in bb2016 games, where Java's bb2016 StepPass never does and the
  bb2016 InitSelecting never resets it; InjuryResult.applyTo then deactivated a home player stunned
  by a later foul (Java keeps him active). Gated to bb2020/bb2025 (dead bb2016 twin aligned). Test
  added; goblin bb2016 @1.0 1-100 100/100; cargo test 12,817 green; smoke 3×20/20. q1b keeps the
  old exe: re-gate this cell after the run.

- 2026-11-27 · Q1.1 mirror q1 (first reds) · (this commit) · the per-step verdict found its first
  real bug: a Weather Change kick-off to Sweltering Heat resets EXHAUSTED → RESERVE for EVERY player
  (Java `game.getPlayers()`); Rust (bb2016 and the shared bb2025 step) walked only the players on
  the pitch, so heat-exhausted players in the box stayed EXHAUSTED and active until the next drive
  end (final state equal, so the old final-hash verdict never saw it). amazon @1.0 s20, nurgle @1.0
  s75, undead @1.0 s20, khemri_fumbbl @1e6 s40 (all bb2016) now match. Test added; cargo test
  12,816 green; smoke 3×20/20. The running q1 mirror keeps the old exe: re-gate its reds after.

- 2026-11-27 · Q2.10 part 3 · (this commit) · bb2020 StepJump ported into the shared step as one
  unit: the game's own JumpMechanic; ActingPlayer `has_jumped` (reset on player change) and Leap
  marked used after every bb2020 leap; bb2020 canStillJump reads hasJumped (was `!jumping`) and the
  activation's used skills; no JUMPED publish in bb2020 (it ended Shadowing); no Diving Tackle
  re-roll offer in bb2020; DT candidates = findAdjacentOpposingPlayersWithProperty(.., true) +
  filterThrower (+ DUMP_OFF filter), no leaving-TZ-only option; ReportJumpRoll on every bb2020
  leap(); no updateMoveSquares on a bb2020 roll-1 failure; Java's second useReRoll after the DT
  answer ported as JD-004. Tests: 2 new; cargo test 12,815 green; slann_fumbbl mirror and wood_elf
  v slann_fumbbl bb2020 20/20 each; smoke 3×20/20.

- 2026-11-27 · Q2.10 part 2 · (this commit) · shared StepMvp per edition: bb2016 eligibility is
  Java's (killed / recovering injury / Nurgle's Rot only -- stars, mercenaries and MISSING stay
  eligible; Rust used the bb2025 filter), bb2020 illegal concession gives the other team no extra
  MVP. Tests: 2 new; khemri_fumbbl+Bryce vs human bb2016 10/10; smoke 3×20/20.

- 2026-11-27 · Q2.10 part 1 · (this commit) · audit of the inline decisions (see Q2.10); three live
  gaps fixed 1:1: bb2025 StepMoveDodge takes CLIENT_USE_SKILL(canRerollDodge) as Java (the Dodge
  skill becomes the source; the Diving Tackle offer had pre-set TRR, so a GUI coach picking Dodge
  spent a team re-roll); bb2020 StepAssignTouchdowns shows DialogPlayerChoice(ASSIGN_TOUCHDOWN) and
  waits with a prompt (it waited with neither: a post-concession stall); bb2016 TTM offers the
  unused Pass skill re-roll (DialogSkillUse) before the team re-roll, PassBehaviour's answer sets
  the source, and the team ask passes fumble=false as Java. Tests: one per fix; cargo test 12,811
  green; smoke 3×20/20; goblin bb2016 20/20.

- 2026-11-27 · Q4.4 part 1 · (this commit) · model-change diff: a player's changed enhancement
  source becomes the Java change that reproduces it (removeSkillEnhancements; addSkillEnhancements,
  addPrayer, addHatred, addEnhancements, addIntensiveTraining, addWisdom, in that order, each proven
  by a processor replay; gainedHatred rides on addHatred); `Prayer::VALUES` (Java `values()`) for
  bb2020/bb2025. The q42b games 07/08 had fallen back on Dodgy Snack; re-run 07/08 + 10 more GUI
  games 12/12 pass, 0 fallbacks (no Dodgy Snack rolled; the unit test replays the engine's exact
  writes). cargo test green; smoke 3×20/20.

- 2026-11-27 · Q2.5b (bb2016/bb2020) · (this commit) · StepSwarming waits for placements in every
  edition (Java SwarmingBehaviour shows the dialog for all); bb2020 allowance = min(swarmers on the
  pitch, d3), 0 → leave at once; no setup check outside bb2025; too many placed → error dialog.
  Both harnesses pick swarmers by LINEMAN (bb2025) or the Swarming skill. Gates: snotling bb2025,
  snotling bb2020, snotling-orc bb2020, goblin bb2016 20/20 each (steps + reports); 16 bb2020
  placements in 3 traced games; smoke 3×20/20; cargo test green.

- 2026-11-27 · Q2.5b (bb2025) · (this commit) · bb2025 StepSwarming waits for placements like Java
  (prompt `SwarmingPlacement`, PlacePlayer re-asks, ConfirmSetup = CLIENT_END_TURN) and checks with
  the edition mechanic + `rolledAmount`; the bb2025 setup check counts LINEMAN players as swarmers
  (was everyone regular: 13 on the field always failed); `leave` now returns NEXT_STEP. Agents:
  `swarming_placement_action` (lowest-nr LINEMAN reserve -> deepest free non-wide non-LoS square,
  mirrored for the away coach, zero draws) = ParityRunner.placeSwarmers. Server: CLIENT_END_TURN in
  the swarm sets coordinates + ConfirmSetup. snotling bb2025 mirror + snotling-human 20/20 (steps +
  reports), snotling bb2020 20/20, smoke 60/60, tests green.

- 2026-11-27 · Q4.5 part 1 · (this commit) · `scripts/gui_check.py` fails a game on a mid-game command
  the engine ignored; the two kinds Java ignores too (re-sent CLIENT_START_GAME, commands after GAME
  FINISHED) are reported as `java_ignored_commands`. Re-scored today's 12 games: 0 failures.

- 2026-11-27 · Q4.3 (1:1 part) · (this commit) · join_approved reads the ruleset from the
  `rulesVersion` option (Java `initializeRules`) instead of forcing BB2025; behaviour unchanged
  (Java's standalone defaults hard-code BB2025 too). Per-edition GUI games are [!] (needs a setting
  Java lacks). Server tests green.

- 2026-11-27 · Q4.2 part 3 · (this commit) · CLIENT_PILE_DRIVER -> `SelectPlayer` (StepEndBlocking's
  Pile Driver answer, empty declines); CLIENT_USE_CHAINSAW -> `UseSkill(Chainsaw)` (StepPileDriver);
  CLIENT_ILLEGAL_PROCEDURE ported from AbstractStep (timeoutPossible -> ReportTimeoutEnforced +
  flags + sync; else nothing); CLIENT_DEBUG_CLIENT_STATE / CLIENT_JOURNEYMEN ignored as Java does.
  Server tests green, gui_check 3/3 (pairs 9-11).

- 2026-11-27 · Q4.2 part 2 · (this commit) · CLIENT_FIELD_COORDINATE decoded by the waiting step:
  HitAndRun / TricksterMove / PlaceBallSquare / RaidingPartyTarget / FuriousOutburstSquare get the
  canonical square, Punt the square as sent (StepInitPunt un-mirrors it); no waiting step -> dropped
  like Java's UNHANDLED_COMMAND. Server tests green, gui_check 3/3 (pairs 6-8).

- 2026-11-27 · Q4.2 part 1 · (this commit) · 13 client commands decoded to their existing engine
  Actions: UseBrawler, UseHatred, UseProReRollForBlock, UseConsummateReRollForBlock,
  UseSingleBlockDieReRoll (Java source name), UseMultiBlockDiceReRoll, UseReRollForTarget,
  SynchronousMultiBlock, PettyCash, BuyCard, SelectWeather (`Weather.valueOf` constant),
  WizardSpell, PrayerSelection (SelectSkill). gui_check 3/3 (pairs 3-5), server tests green.

- 2026-11-27 · Q4.1 · (this commit) · CLIENT_INTERCEPTOR_CHOICE decodes to the chosen interceptor
  (`SelectPlayer`, or `InterceptWithSkill` with a Yoink!) instead of a yes/no that took the first
  candidate; CLIENT_USE_RE_ROLL keeps its source (Team ReRoll -> TRR, a skill -> `UseSkillReRoll`,
  none -> decline, engine-unsupported sources refused). CLIENT_USE_APOTHECARIES was already 1:1
  (Java never reads `injuryDescriptions`). gui_check 3/3, server tests green.

- 2026-11-27 · Q3.9 (code) · (this commit) · bb2016 Foul Appearance failure = Java bb2016 (only
  hasBlocked/turnStarted + goto: no PRONE revert, no END_PLAYER_ACTION, defender kept); bb2016
  Wrestle skips the defender prompt when a blitzer cancels Wrestle (silently); bb2016 Jump Up marks
  the skill used + hasMoved on entry for any action and rolls only for BLOCK/MULTIPLE_BLOCK. The
  other 8 reused behaviours already follow bb2016 Java. 4 bb2016 mirrors 80/80, smoke 60/60, tests
  green. bb2016 skill sweep queued for the night.

- 2026-11-27 · Q3.8 · (this commit) · ALLOW_CONCESSIONS gates `concede_game` (Java
  AbstractStep.handleConcedeGame); ASK_FOR_KICK_AFTER_ROLL swaps bb2025's KICKOFF_SCATTER_ROLL for
  the ask-after step in every bb2025 kickoff push (`sequences::apply_ask_for_kick_after_roll`);
  CHECK_OWNERSHIP read from the game in ffb-server `start_game` (was a hard-coded `true` argument);
  ALLOW_KTM_REROLL in a full port of bb2016 StepKickTeamMate (KICK_TEAM_MATE re-roll + the
  ScatterPlayer push from the kicker's square, both stubs before: a successful kick never flew the
  player). Smoke 60/60, tests green.

- 2026-11-27 · Q3.7 · (this commit) · Riotous Rookies: bb2020/bb2025 `Collections.shuffle` on
  `game.collections_rng` (trait takes the Random; every parity roster has one candidate, so no game
  changes), bb2016 by `riotousPositionId` (Java null -> no rookies; Rust used to create them).
  ffb-server: `is_valid_move` drops an out-of-sync CLIENT_MOVE/BLITZ_MOVE like Java;
  CLIENT_SWOOP decodes to `Action::Swoop` (was `Action::Pass` -> StepSwoop NEXT_STEP with no
  direction roll for a GUI swoop). StepSwoop calls `blitzTurnState.changeActingPlayer()`; its dead
  Pass/re-roll arms removed. Stalling + mechanics-armour notes were stale. Smoke 60/60, goblin
  bb2020/bb2025 mirrors 40/40, tests green.

- 2026-11-27 · Q3.6 · (this commit) · `ffb_model::constant` (Java Constant.getGrantAbleSkills);
  bb2020 GameMechanic.isWisdomAvailable ported (was `false`), bb2025's gains the grantable-skill
  test; the engine's Wisdom step reads the shared list. Test: mechanic == legal_actions for both
  editions. Smoke 60/60, tests green.

- 2026-11-27 · Q3.5 · (this commit) · review false positive: bb2016 has no Arm Bar, Break Tackle is
  automatic and ported, Leap has no Diving Tackle hook in Java bb2016; stale "headless skips" comments
  in bb2016 step_move_dodge.rs / step_jump.rs rewritten. No code change.

- 2026-11-27 · Q2.8 part 5c · 9094ec6a8 · bb2025 Throw a Rock use 1:1: StepThrowARock consumes the
  throwARock use + the THROW_A_ROCK prayer, picks the target with Collections.shuffle and rolls the
  animation x (die 26). InjuryResult gets Java object identity (`uid`): the driver writes a step's
  result back into every stack step holding the same one, so the inducement window's DEFENDER
  StepApothecary no longer re-reports the rock's injury (was 2 extra reports, seed 7 in all four).
  `prayers` moved FIRST in COVERAGE_INDUCEMENTS. Prayer gate 40/40 + reports; smoke 60/60; tests green.

- 2026-11-27 · Q2.8 part 5b · 7bbdf076e · bb2025 Iron Man and Knuckle Dusters are select-player
  dialogs (were random picks; Iron Man keeps its armour < 11 selector for the dialog); Intensive
  Training raises its skill dialog (the step stalled without one); the Throw a Rock prayer adds a
  throwARock use (was a no-op); parity team names match the Java XML (`<Roster> Parity25 Home`, the
  bb2025 prayerRoll report carries the name). Bought-prayer probe 32/40 (was 0/5); gates green.
- 2026-11-27 · Q2.8 part 5a · 42bb8ae72 · bb2025 prayers: StepPrayers shuffles the rolls with
  java.util.Collections' Random (it drew game dice); a bb2025 PrayerHandlerFactory; the bb2020 Rust
  StepPrayer now serves bb2025 too (factories + ReportPrayerRoll by edition; the bb2025 twin was a
  stub); bb2025 Blessed Statue handles BLESSED_STATUE_OF_NUFFLE as a select-player dialog (it handled
  a non-existent BLESSING_OF_NUFFLE at random). Gates green with prayers last; reds listed in Q2.8.
- 2026-11-27 · Q2.8 part 4 · bd794fc9d · each team's turn InducementSet in the state hash
  (` i` part, `name:value:uses` sorted, both engines); `prayers` added to the coverage purchase list
  (last). Gate (FFB_INDUCEMENT_CASH=600000, bias): 4 matchups × 10 × 3 editions = 120/120; smoke
  20/20 ×3; bb2020 prayer purchases verified with 800k. bb2025 bought prayers diverge → part 5.
- 2026-11-27 · Q2.8 part 3 + Q3.2 bb2016 · 0092d013d · bb2016 inducement types (roster-name
  discounts, igor without apothecary, riotous position); StepBuyInducements charges what the client
  deducts; chef rolled in startHalf (rollForChefAtStartOfHalf); bb2016 use windows (SPELL at own
  turn start/end) and the Blitz! turn's END_OF_OWN_TURN window; dump-off passing yards not inverted
  in bb2016. Gate (FFB_INDUCEMENT_CASH=600000, bias): bb2016 8 matchups × 10 = 80/80, bb2020/bb2025
  spot 40/40; smoke 20/20 ×3; 10,731 tests.
- 2026-11-27 · Q2.8 part 2 + Q3.2 bb2020 · 8b744cdcc · bb2020 inducement types with Java's
  option ids; StepBuyCardsAndInducements prices/applies like handleBuyInducements; Master Chef rolled
  at the end of the bb2020 kick-off scatter (StepKickoffScatterRoll:183); bb2020 use routing (SPELL
  only); bb2020/bb2016 Fireball injures directly (no SteadyFooting); crowd-push injury types named so
  an apothecary revives a crowd-pushed KO into Reserve, not Stunned. Gate (FFB_INDUCEMENT_CASH=600000,
  bias): 8 matchups × 10 in bb2020 and bb2025 = 160/160; smoke 20/20 ×3; 10,730 tests.
- 2026-11-27 · Q3.2 part 1 · 249646de0 · bb2025 in-game use: StepInitInducement 1:1 (dialog,
  SPELL → Wizard, CHANGE_WEATHER → WeatherMage, THROW_ROCK → ThrowARock); StepWizard now prompts and
  takes Java's fireball square order; Weather Mage replace/restoreWeather (activeEffects old weather,
  restored by StepEndTurn bb2020/bb2025) and the dialog modifier in its report; harness arms
  USE_INDUCEMENT / WIZARD_SPELL / SELECT_WEATHER and the mage's INFORMATION_OKAY confirm. Gate
  (FFB_INDUCEMENT_CASH=600000, bias): 8 bb2025 matchups × 10 = 80/80 (5 human-halfling games: 10
  fireballs, 10 weather mages); smoke 20/20 ×3; 11,604 tests.
- 2026-11-27 · Q2.8 part 1 · b149ed8fc · bb2025 purchases 1:1: InducementTypeEntry carries Java's
  cost/max option ids + per-type overrides (reduced costs, availability rules); StepBuyInducements
  prices/applies like handleTeamInducements (no treasury write, set into the turn's InducementSet);
  missing ReportInducement for extra training / wandering apos; MASTER_CHEF added to the bb2025 kickoff
  tails (never ran); Team Mascot cheering-fans re-roll; roster apothecary/undead carried into Roster;
  parity teams keep their roster. Gate (FFB_INDUCEMENT_CASH=600000, bias): human-halfling 10/10,
  human-orc, undead-nurgle, goblin-snotling, necromantic-khemri, underworld-orc 10/10; smoke 20/20 ×3.
- 2026-11-27 · Q3.1 · 6c1bb428d · overtime ported: StepEndTurn starts half 3 on a drawn half 2 with
  OVERTIME (coin + receive choice first), `touchdownEndsGame` per edition; a touchdown now takes the ball
  off the pitch (all editions, hidden by the next kickoff until a sudden-death TD); bb2016 routed to its
  own StepPenaltyShootout (was the mixed one); harness confirms the mixed shootout for both coaches.

- 2026-11-27 · Q2.9 part 1 · (next commit) · punt-to-crowd / pick-up / Kick flipped under coverage bias;
  not yet reached in 60 biased games; second Q1.2b repro recorded.
- 2026-11-27 · Q2.7 · (next commit) · full MVP nominations under coverage bias; StepMvp now keeps all
  nominees (Java getPlayerIds); 3×20 biased + default smoke green.
- 2026-11-27 · Q2.6 part 1 · (next commit) · multi-block last-die choice under coverage bias; undead_sk
  bb2025 30/30, 10 choices.
- 2026-11-27 · Q2.4 · (next commit) · attempt reverted; Solid Defence selection needs both harnesses
  to re-place the boxed player (design noted). Biased human-orc bb2025 60/60 without it.
- 2026-11-27 · Q3.4 · (next commit) · no code gap: bb2025 Solid Defence choice already 1:1; stale
  DEVIATION comments in the bb2016/bb2020 path corrected.
- 2026-11-27 · Q2.3 · (next commit) · argue-the-call decline under coverage bias (74 declines, goblin
  bb2025 30/30). Q2.2 single-regen already sampled; inducement parts → Q2.8.
- 2026-11-27 · Q2.1 · (next commit) · apothecary accept under coverage bias; fixed missing
  ReportApothecaryChoice, its null playerState, and the choice-dialog answer path; 3×20 biased gates green.
- 2026-11-27 · Q1.6 · (next commit) · determinism_check.py; 4 matchups × 100 seeds byte-identical over
  two processes.
- 2026-11-27 · Q1.5 · (next commit) · suite-level coverage: per-gate JSON, --coverage-merge, coverage.txt
  required by cert_tally; merge unit test.
- 2026-11-27 · Q1.4 · (next commit) · view_suite.py in the repo, post-game view dumps, cert_tally counts
  the view suites; human-orc bb2025, dwarf-elf bb2020, skaven-undead bb2016 all identical incl. end view.
- 2026-11-27 · Q1.3 part 5 · (next commit) · temporary-skill count per player in the hash; Grombrindal
  bb2020/bb2025 10/10 with 527 non-zero steps identical. Q1.3 code complete.
- 2026-11-27 · Q1.3 part 4 · (next commit) · apothecaries and bomb square/moving in the hash.
- 2026-11-27 · Q1.3 part 3 · (next commit) · per-player game-result counters in the hash, both engines;
  smoke 3×20 green, non-zero counters identical on a live game.
- 2026-11-27 · Q1.3 part 2 · (next commit) · acting player's declared action + 10 activation flags in
  the hash, both engines; smoke bb2025/bb2020/bb2016 20/20 (classes all).
- 2026-11-27 · Q1.3 part 1 · (next commit) · state hash player parts + full PlayerState id + PA, Java and
  Rust byte-identical (checked on a live step); smoke bb2025/bb2020/bb2016 20/20 with classes all.
- 2026-11-27 · Q1.2a · (next commit) · out-of-range TTM target → both agents deselect; bb2016
  StepInitThrowTeamMate deselect branch ported; ogre ×3 editions 100/100. Q2.9a closed (no repro on head).
- 2026-11-27 · Q2.5a · (next commit) · harness clears the Swarming dialog at once (was a 500× loop on
  an ignored CONFIRM); snotling bb2020 + bb2025 20/20, loops_cleared 0.
- 2026-11-27 · Q1.2 · (next commit) · end_reason/loops_cleared in both logs; aborts fail; cert9 aborts
  classified; snotling bb2025 seeds 1-3 now fail (4 Swarming loop clears each); smoke 3×20 green.
- 2026-11-27 · Q1.1 · (this commit) · verdict now fails on any per-step hash/post-hash/turn/half/active
  difference, a step-count difference or a different start state; 5 unit tests; smoke 3×20 green.
