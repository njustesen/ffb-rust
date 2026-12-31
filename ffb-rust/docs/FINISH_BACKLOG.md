# Finishing backlog (§R): what is left before the port is complete and verified

Source: the port review of 2026-12-02 (three read-only audits: the project ledgers, the Rust code
against the Java tree, the verification coverage). This file is the ordered work queue for §R. A
Claude loop works it top to bottom (`/loop /finish-iter`, see `.claude/commands/finish-iter.md`),
one item per iteration. Each item has a done-criterion; tick it only when that criterion is met and
the change is committed and pushed.

**Goal of the port:** the Java FFB engine and server in Rust, function by function, with the Java
Swing GUI kept and run against the Rust server.

**Verdict of the review.** The BB2025 rules engine is ported and verified for what the parity
agents play. Four things are not finished:

1. BB2020 and BB2016 mostly run BB2025 step code behind edition gates; about 110 translated
   edition step files are never dispatched.
2. The server plays games, but most of Java's server features are written and not connected.
3. Whole mechanics are reached by no cert suite (cards, bought inducements, overtime, kick-off
   placements, concession, timeouts), and some state is in no comparison.
4. Replay parity is model-level only; no replay is re-simulated through the rules engine.

**The port is done when R8 is met.**

**Status legend:** `[ ]` open · `[~]` in progress (note what is left below it) · `[x]` done (commit
hash) · `[!]` blocked (the question for the user).

**Findings marked *(verify)*** came from scans (regex, file names, line counts), not from reading
the code path. The first step of such an item is to confirm the finding in code against the Java
class. If the audit was wrong, close the item with the evidence.

## RESUME HERE

**Update 2026-12-22 evening: the backlog is closed.** The cert40 / cert40h clean run certified
the port (U8.1 in `docs/UPSTREAM_BACKLOG.md`): every suite once on one frozen pair and the seed
map, all green; R9.1 and U5.1 closed with the BC set 1,000 / 1,000. Open: only R8.1's human
two-window game (the user's). Next: the next phase, planned with the user (the speed backlog §S
only on the user's go).

**Update 2026-12-14 ~20:35 (R8.1): the 2,224 replays at model level are 2,224 / 2,224
identical** (states and actions, 1,128,000+ records, 0 errors; Java = frozen cert24 jar, Rust =
frozen `ffb-replay-r61.exe`; four lanes `D:/ffb_scratch/replay8/lane.cmd`, logs
`D:/ffb_replay_parity/rust8_p*.log`). The first pass showed 29 DIFF lines, all "0 java lines":
the Rust checker ran beside the Java parser and reached those replays first; re-checked against
the finished Java output (`rust8_r*`) all 29 are identical. Lane fix for next time: start the
Rust checker after the Java part is done. R9.1's 1,000-game set and cert25 run on the frozen
cert25 binaries; cert25's star suite, the first with the U6.2 ACTIONS compare, has dialog /
legal-choice reds (being fixed; the next cert carries the fixes).

**Update 2026-12-13 ~18:45: R6.1 closed; R8.1 running (cert24); R9.1 being built.**
- R6.1: last full run 440/791 to the whistle, tapes 1,582/1,582; stops classified in
  `docs/REPLAY_STOPS_BB2025.md` (223 named K + 124 tail in classes T1-T4; no Rust fix among them).
- R8.1 = cert24 on the frozen pair `D:/ffb_star/bin/*cert24*` (head 0c25b915b), smoke 15/15.
  Launchers `D:/ffb_scratch/cert24/`: chain A cross (6 workers), chain B mirror, skill, options,
  star (6), view chain; all any-hour. Tally: `python -I scripts/cert_tally.py cert24`. At 18:25
  mirror 330/330 green, cross 679/4012 no red. Still to do for R8.1 after the suites: the 2,224
  replays at model level (`scripts/replay_parity_check.py`), rules level = R6.1's result,
  `gui_check` all scenarios, census zeros, tracker, R4.1 allow-list, manifest/README/HISTORY,
  merge to main; the human two-window game (user).
- R9.1: built in a separate worktree (Rust server bot-vs-bot `model` games with `FFB_TAPE_DIR`,
  replayed by Java TapeReplay and Rust tape_replay; teams from replay init.json).

**Rule change 2026-12-13 (user):** suites, replay runs, cert chains, R8.1 and R9.1 no longer
need the user's go: "Remove that rule and use your own judgement, considering what makes sense
at the time". Later the same day: "remove the compute window rule. We can use the pc now 24/7":
no time window and no 70 % cap. Still: fixed sizes, no seed sweeps, never to look for work. R8.1's two-window GUI game is played by the user. Older "when the user says go" lines
below are history.

**Update 2026-12-13 ~15:00 (R6.1g, follower reach):** the step-overs of today (K1 both sides,
K2, K7, K8; R6.1g notes) and the Rust StepPushback fix took the 791 from 165 to **425 to the
whistle** (062730aa6), tapes 1,582/1,582 OK on every full run. 362 stops left
(`D:/ffb_scratch/classes_1213b.txt`): named limits with no step-over K3 51, K8 36, K5 32,
K7-with-Leader 21, K14 18, K17 12, K12 10, K16 5, K15 4, K4 4, K18 4 (about 200); the rest
(about 160) is the tail, mostly carried from an earlier wrong partial pick (1963683: "enforce
timeout" taken at sync 1522 in a plain block, then "choose PICK_ME_UP"; the stop at 1715 is
far downstream). **Next:** classify the tail by its first carry (partials.txt per replay, the
first line whose `left` grows), name each origin, fix what is the follower's.

**Update 2026-12-12 ~17:00 (R6.1): every Rust tape replays to its end on `c17470ebe`.**
Results: c01 194, c02 200, c03 200, c04 200, c05 200, c06 200, c07 177, c08 200, c09 193,
c10 188, c11 84 = **2,036/2,036 BB2025**, and bb2020_39 **39/39**. The tape half of R6.1 has no
open red. What R6.1 still needs is the follower's reach, item R6.1g: 791 stops, of which about
330 are named Ks so far.

**Update 2026-12-12 ~16:30 (R6.1 BB2025 c09..c11):** c09 186/193, c10 185/188, c11 82/84 on the old
build; on `94c3dc3d9` only 1965609, 1965676 and 1965764 stayed red, and `c17470ebe` takes all three
to the end:
- Stunty is read from the injury modifiers as in Java RollMechanic (×3 editions), and Bitten uses
  the edition mechanic. A bitten Stunty player rolls the normal table.
- Shadowing redraws the dice decorations (×3).
- A bb2025 GUI declaration keeps `game.defenderId`.

Gates were 5/5 on 13 cells. **Next:** tally the full re-run of c01..c11 + bb2020_39 on the
`c17470ebe` release `tape_replay` (job started ~16:30, pinned, 8 workers), fix any red, then the
bb2020 seven and the follower stops.

**Update 2026-12-12 ~15:15 (R6.1 BB2025 c03..c08):** `rust_tapes_many.py` (job started on
`95eb48376`) gave c02 200/200, c03 196/200, c04 197/200, c05 199/200, c06 195/200, c07 176/177,
c08 198/200. Every one of those 17 reds replays to the end on the head (debug tape_replay):
`c8ed14cb6` (touchback out-of-bounds; EndFeeding clears the acting player; REMOVE_CONFUSION
publishes no dispatch and owes no Blood Lust move-stack discard; Really Stupid good conditions not
for the TTM/KTM _MOVE forms, ×3 editions; DropFallingPlayers' changeRooted(false) local only) and
`904e78127` (GUI KICK_EM_BLOCK / STAB park; a failed leap asks when only the after-roll skill is
there). The rest went green on earlier commits. Tools: `tape_diff.py` takes `TAPE_EXE=` (use the
debug exe while a job holds the release one); a "before the end" red is diffed with `n = last+1`;
a tape line's `hash` is the state BEFORE that command. **Next:** tally c09..c11 when the job ends,
re-run all chunks on a fresh release `tape_replay`, then the bb2020 seven and the follower stops.

**Update 2026-12-12 ~12:40 (R6.1 BB2025 chunk reds):** today's fixes, each with a Java-derived
test and a 5-seed gate: regeneration refreshes the state-dependent properties (`670a5275d`);
Niggling counted from NI lasting injuries + the edition's InjuryModifierFactory (`9fbff8bfe`,
`1af934628`); the blitz block takes the CLIENT_BLOCK defender (`5aa8ddca6`); a parked declaration
runs the timeout / end-turn branches first (`e32ae8269`); the feed offer clears the defender
(`23ef36d0e`); Trickster redraws the dice decorations + TRICKSTER forces the rebuild
(`483cd4580`); a zapped player's used skills (hash `-`, kept over the unzap; FUMBBL 1963882).
(`44c5ce336`); bb2020 GUI commands CLIENT_FOUL after FOUL_MOVE, CLIENT_ACTING_PLAYER mid-move
(Leap toggle), CLIENT_THROW_TEAM_MATE in a TTM move (`8f9b0a397`). **c01 194/194** on
`44c5ce336` (the "193" was `rust_tapes.py` counting a tape whose WARN lines precede its `OK`;
fixed to read the last line); every c02 red replays to the end; the bb2020 seven all replay to
the end on `8f9b0a397`. The chain (`bb6zbbrag`) is producing c09. **Next:** rust_tapes over
bb2020_39 and c02..c08 on the head, fix the reds, then classify the follower stops.

**Update 2026-12-12 ~13:00 (R6.1 bb2020 + BB2025 chunks; weekend, machine open all day):**
(a) bb2020_39: Java tapes 39/39; Rust tapes 19 -> **32/39** over five commits (`7eb9aee05`
Solid Defence as Java + blitz follow-up track number; `91cb13b85` GUI CLIENT_BLOCK block-kind
flags in bb2020 InitSelecting / InitMoving; `37f19cf67` Horns on the bb2016/bb2020 blitz
decoration + the GUI Throw Team-Mate pair; `bf755cc5d` GUI GAZE_MOVE opens the gaze target
selection for a prone gazer too, and the gaze's second pass waits for CLIENT_GAZE, which the
agents now send, `agent::bb2020_gaze_second_pass`). Left: 1964276 (cmd 364), 1964381 (398),
1964464 (247), 1964816 (145: the clientMove after a Pro-re-rolled dodge is not taken, Rust keeps
`dodging`; `FFB_TAPE_TRACE=1` added to `tape.rs` to name the waiting step), 1965058 (502),
1965515 (360), 1966013 (436). Follower: 2 whistle, 37 stops (not yet classified; many are old
sample_strata replays stopping at `end setup`). Tools: `D:/ffb_scratch/rust_tapes.py <set> 3`,
`tape_diff.py <dir> [n]`, `tape_trace.py <dir> ENV=1 <regex> [max] [start-regex]`,
`tally_chunk.py <set>...`.
(b) BB2025 chain `D:/ffb_scratch/bb25_chain.py` (11 chunks of ~200, frozen jar `b96c29709` +
tape_replay `7eb9aee05`; resumable, `D:/ffb_scratch/bb25_STOP` stops it): c01 follower 193
(129 END, 64 stopped), tapes Java 194/194, Rust 182/194; c02 200 (133 END), Java 200/200, Rust
192/200. Rust tapes of both being re-run on the head build. **Next:** the Rust tape reds of c01/c02
on the head, then the bb2020 seven, then classify the stops.

**Update 2026-12-12 07:50 (R6.1f):** follow60 re-run **46/60 to the whistle, 14 on named K,
120/120 tapes**; with follow40 (35 + 5 K) the 100 replays are 81 whistle + 19 K, every tape OK.
`scripts/replay_suite.py` + `docs/replay_suite.json` written (checker GREEN on today's runs, RED
on a doctored copy); its first run (07:35, 665 s pinned) GREEN 100/100 -> **R6.1f closed.**
Run it: `cmd //c D:/ffb_scratch/pinned.cmd python -I scripts/replay_suite.py run <outdir>`.
**Next (16:00):** R6.1's remaining stages: (a) the 39 bb2020 replays (14 in the 2,224 + 25 in
sample_strata; `refollow_set.py bb2020_39 6`; tape 1875891 already equal to Java for its 482
commands since 12-09, so the follower's reach is the first limit); (b)
every BB2025 replay of the fixed 2,224 through the follower in resumable night chunks, new stops
classified as in R6.1f (fix Rust, or name a K with the Java line). The 113 files on disk
outside the 2,224 run are answered (12-12 08:40: the `sample_strata` ruleset-mix sample, see R6.1).

**Update 2026-12-12 06:10 (R6.1f):** follower drift **D13**: the order of a dialog's
reRollProperties (this engine adds TRR before MASCOT, bb2025 StepBlockRoll :333-345; the newer
server lists MASCOT first) -- compared sorted, both sides, in withoutBrilliantCoaching.
1966075 83 -> 2285 (tapes OK). 1964527 (file 106-109) and 1965904 (file 107-110) = **K1**
(Java's blitz move rolls Foul Appearance, the replay does not).
1966117 = **K7** (new, below: Break Tackle a modifier here, a post-roll skill use there).
Follower: a Chainsaw foul candidate (ClientCommandFoul usingChainsaw) and one bribe per named
player when the dialog has fewer bribes than players (DialogBribesParameter maxNrOfBribes):
**1964620 565 -> 2604 (93%) = K1**, Java + Rust tapes OK (1,246 commands).
Classified 07:00: 1966075 (2285, 73%) = K6 (re-declared gaze, Blood Lust), 1965136 (2042,
51%) = K1, 1965769 (2007, 72%) = K3 (crowd push), 1966155 (1299, 38%) = **K8** (new: Grab vs
Sidestep in a Blitz, below). Follower: the re-declaration candidate is skipped when the next
syncs name a defender (a FOUL_MOVE player's foul click: StepInitMoving :192-197 turns the
action into FOUL, then the victim; the re-declaration left Java in StepInitMoving where
CLIENT_FOUL needs FOUL_MOVE) -> **1963638 to the final whistle** (1,177 commands, tapes OK).
Follower drift **D14** (newer server unsets actingPlayerSetGoingForIt before releasing the
acting player, 1965813 file 1117 after a failed Take Root; compared without the unset, both
sides): carried 1,600 syncs it spoilt a chain push into a Sidestep player ->
**1965813 to the final whistle** (1,274 commands, tapes OK). **No open follow60 stop left:**
every follow60 replay ends at the whistle or on a named K. **Next:** a follow60 re-run for
the tally (night), then the 100-replay `replay` suite (R6.1f done-criterion).

**Update 2026-12-12 05:45 (R6.1f):** follow60 **44/60 to the final whistle** (39 at 03:00).
Follower: CLIENT_CONFIRM for DialogConfirmEndAction (StepInitSelecting :103-106/:149-154) ->
**1963807 to the whistle** (Java + Rust tapes OK); 1964352 to the whistle (Trickster). The
follow60 re-run exposed a Rust divergence in 1963638 (command 243, a deselect at
StepInitFouling with no foul made): (1) bb2025 StepInitFouling with no victim / already fouled /
unfoulable victim WAITS (Java :137-154 sets no next action); Rust went NEXT_STEP into the foul
sequence -- the old test that asserted NextStep without an acting player contradicted the Java
and now asserts Continue; (2) StepEndFouling's move-after-foul Select (Java :95-101, fouled or
not) is marked with a Rust-only `ActingPlayer.move_after_foul` so StepInitSelecting's Rust-only
`acted` gate keeps the Quick Foul player acting (it keyed on has_fouled alone). Tests red
first; ws 20/20, smoke 15/15, vampire + goblin mirrors x3 30/30; Rust tape 1963638 OK.
Remaining follow60 stops (16): K-named 1963680 K5, 1963846 K4, 1965989 K2, 1964011 K2,
1965299 K2, 1964574 K1; open 1963638 (2026 PUSHBACK), 1965769, 1964527, 1965813 (2720
PUSHBACK), 1966075, 1966117, 1964620, 1965136, 1965904, 1966155.

**Update 2026-12-12 05:30 (R6.1f):** follower: a Trickster candidate (bb2025 StepTrickster
:128-139/:186-191, the defender's coach picks one of the put-up squares) and a Kick Team-Mate
candidate (CLIENT_THROW_TEAM_MATE with kicked, StepInitMoving :226-229). 1965813 748 -> 2720
(Trickster; Rust tape OK). 1963807 711 = the Trickster carry-in is gone, a deselect at a
DialogConfirmEndAction (2 items) remains. **1964394 reaches the final whistle** (stopped at
1406, the kick), and its Rust tape needed three server/engine fixes, all tests red first:
(1) the GUI decoder parks THROW_TEAM_MATE / KICK_TEAM_MATE re-declarations (no forceDispatch
action; StepInitSelecting :137-138 then executeStep's else branch; command 695);
(2) bb2025 StepInitSelecting's CLIENT_THROW_TEAM_MATE sets no defender (Java :290-308; the
defender comes in StepInitThrowTeamMate after Really Stupid -- a failed Really Stupid waited
for its re-roll with Rust's defender set; command 696); the agents' no-defender deselect no
longer applies when the thrown player came in the command;
(3) KICK_TEAM_MATE_MOVE parks like THROW_TEAM_MATE_MOVE (Rust rolled Bone Head at the
declaration; command 922). 1965299 = K2 (vomit blitz, file 108-118). ws 20/20, smoke 15/15,
goblin + halfling mirrors x3 30/30.
Next stops: 1963807 (confirm-end-action deselect), 1964352, 1964527, 1964620, ...

**Update 2026-12-12 04:30 (R6.1f):** 1964011 183 -> 672 = **K2** (vomit blitz). Follower: the
coach re-declares the acting player's action (CLIENT_ACTING_PLAYER with a player while a step
takes it, e.g. bb2025 StepInitThrowTeamMate :114-118; the replay shows two throwTeamMateMove ->
throwTeamMate toggles) -- candidate "redeclare" from the sync's actingPlayerSetPlayerAction.
Its Rust tape then diverged at command 94: all three StepInitThrowTeamMate twins set the
THROW_TEAM_MATE action field alone where Java calls UtilServerSteps.changePlayerAction (bb2025
:165, bb2020 :171, bb2016 :169), so the THROW_TEAM_MATE_MOVE squares stayed up. Fixed in all
three, tests red first (bb2016 fixture now has an acting player, as Java's step always does);
TTM tests 419 ok, ws 20/20, smoke 15/15, goblin + halfling mirrors 3 editions 30/30, Rust tape
1964011 OK. Next stops: 1965299, 1965813, 1963807, ...

**Update 2026-12-12 03:30 (R6.1f):** `70b67dac2` end-of-drive dice by field (secret-weapon 2d6
inverted from its total, knock-out recovery) -> 1964574 604 -> 785 = K1. 1963724 1808 -> 2864:
(a) follower D8 only when the bit arrives as the player goes down (a failed Blood Lust bite
confuses an already-PRONE vampire in both engines: 3 -> 515); (b) Rust engine: on the GUI path
the first move is delivered at StepInitSelecting before Blood Lust, so its failure's `MOVE_STACK
null` discards a real path at StepEndSelecting -- the Rust-only discard debt
(`blood_lust_discards_move_stack`) is now settled there (StepEndSelecting.set_parameter_in_game;
tests red first), else the coach's resent move was thrown away too (Rust tape diverged at
command 880). Rust tape 1963724 OK; ws, smoke 15/15, vampire mirrors 3 editions 15/15
(`602dee58d`). 1963724 now ends on **K6** (failed Blood Lust before a gaze: Java still gazes,
the replay server moves; sync 2820, the follower's partial picks reach 2864).
**1964479 reaches the final whistle** (stopped at 1116, carry from 196): the follower offers a
move onto the mover's own square when the replay shows a track number there (isValidMove checks
only the from-square; a Bone Head player stepped "in place"). Its Rust tape then diverged at
command 961: the Pass Block window handed the pass back to the thrower without
ActingPlayer.setPlayerId's strength (mixed and bb2016 StepPassBlock :194 / :208 `setPlayer`) --
fixed in both twins, tests red first; ws, smoke 15/15, high elf mirrors 3 editions 15/15.
Next stops: 1964011, 1965299, 1965813, 1963807, ...

**Update 2026-12-12 03:00 (R6.1f):** harness `a1eccdb85` (timeout enforcement, D12 net move
squares, shadow check, K4/K5) -> follow60 **39/60 to the final whistle** (36 before; 1963936 and
1964229 were the D12 touchdown drift too), tapes Java 60/60 Rust 60/60; follow40 41,511 down 0.
bb2025 `can_raise_dead` now compares `strength_with_modifiers` (Java InjuryMechanic :51-55;
bb2020 :45-49 stays base); test red first, ws + smoke 15/15. Open stops (21): K-classified
1963680 (K5), 1963846 (K4), 1965989 (K2); unclassified 1963724 1963807 1964011 1964352 1964394
1964479 1964527 1964574 1964620 1964885 1965136 1965299 1965769 1965813 1965904 1966075
1966117 1966155. Tool: `FFB_FOLLOW_NO_PARTIAL_AT=sync:<r>` stops at a sync and dumps every
candidate's miss -- it found 1963680's cause at once; use it first.

**Update 2026-12-12 01:45 (R6.1f):** Kick + Swarming follower committed (`d6b7b94bf`, follow40
41,511 down 0, Java 40/40 Rust 40/40); follow60 re-run: **36/60 to the final whistle**, Java
60/60 tapes, Rust 58/60. Both Rust reds were engine bugs, now fixed: (1) a GUI
THROW_TEAM_MATE_MOVE was taken as the folded engine declaration and stood the prone thrower up
at once (has_moved one command early, 1964184 cmd 531): the server now parks it (Java
StepInitSelecting :479-486) and the bb2025 InitSelecting takes CLIENT_THROW_TEAM_MATE
(:290-311, it had no arm); (2) `FieldModel::add_move_square` replaced a square on a taken
coordinate, Java's HashSet.add keeps the first (FieldModel :679-685, MoveSquare.equals :54-60;
1965769 cmd 774, Ball and Chain). Tests red first: `a_gui_acting_player_parks_while_init_selecting_waits`
(+TTM_MOVE), `a_parked_throw_team_mate_move_takes_the_throw_command`,
`a_move_square_on_a_taken_coordinate_keeps_the_first`; ws + smoke 15/15 green; both tapes OK.
Gotcha: `tapes40.cmd` ran the stale DEBUG tape_replay (now release); `rust_tapes100.cmd` replays
all 100 Rust tapes. Committed `9252a34ac` (Rust 100/100 tapes). Then: 1965689 reaches the final
whistle (686/687, Java + Rust tapes OK) once the follower sends CLIENT_ILLEGAL_PROCEDURE (a coach
enforcing the timeout, AbstractStep.handleIllegalProcedure :287-300) and the headless sessions
know their coaches (the report names one; TapeReplay takes them from meta.json as tape.rs does).
Classified: 1963846 = new **K4** (concession out of turn), 1965989 = K2 (vomit in a blitz).
1963680: the item multiset let a wrong path through (tape 759-763: a block by 18154571 the
replay never has) -- `FFB_FOLLOW_SHADOW=1` now prints the first player whose square or state
differs from the replay's own game after a carry-free decision. Refuted: dropping
fieldModelRemoveSkillEnhancements from the comparison (1965689 unchanged). **Next:** the 24 follow60 stops (pushes 1963680 / 1963936 / 1964229 /
1964574; 1965689 sync 326; apothecary 1965989; MVP hidden die 1963846; block reports 1964527 /
1965136 / 1965904 / 1966075; pushbacks 1964479 / 1964885 / 1966155 …).

**Update 2026-12-11 23:40 (R6.1f):** follow60 picked (`D:/ffb_scratch/make_follow60.py`, 60
replays spread over fumbbl_night_20261122, none from follow40) and run once
(`refollow_set.py follow60 6`): **34/60 to the final whistle, Java 60/60 tapes, Rust 59/60**.
The Rust red (1965012) was two engine bugs, fixed in `57dbdd361`: the Zap! frog got No Hands in
every edition (Java ZappedPosition :41 `forProperty(preventHoldBall)`: bb2025 No Ball), and
StepEndTurn never unzapped (Java bb2025 :592-599, all editions): tests
`the_frog_gets_the_editions_prevent_hold_ball_skill`,
`a_zapped_player_gets_his_original_player_back_at_the_half_end`, both red first; ws + smoke
15/15 green; 1965012 tape now OK to the end. Follower (uncommitted until the follow40 gate):
the Kick dialog (DialogKickSkillParameter -> CLIENT_USE_SKILL with the kicker's
canReduceKickDistance skill, DialogKickSkillHandler :44, :79-81; 1964479 44 -> 1116) and the
Swarming placements (turn mode SWARMING takes CLIENT_SETUP_PLAYER / CLIENT_END_TURN, bb2025
StepSwarming :79-85; 1965689, 1964184, 1965858 and probably 1964394 stop on it). Follow-up
noted: Rust's GUI sync logs "teamHome.playerArray (order)" at a zap and an unzap and sends the
whole game (tapes unaffected). **Next:** follow40 gate on the Kick + Swarming jar, commit,
re-run follow60, then the rest of the 26 stops (pushes 1963680 / 1963936 / 1964229 / 1964574,
apothecary 1965989, MVP hidden die 1963846, 1965136 / 1965904 / 1964527 block reports …).

**Update 2026-12-12 00:45:** R6.1 working set DONE: follow40 **41,511 decisions; 35/40 replays
reach the final whistle in Java and Rust**, the other 5 stop on named known limits (K1 1963744,
1963805, 1964702; K2 1964366; K3 1964763 -- K3 new: a Ball and Chain player knocked down by a
block rolls injury twice in this engine). Java 40/40, Rust 40/40 tapes. Follower: Sweltering Heat
picks inverted from the turnEnd heatExhaustionArray (1965266 565 -> 602, to the end); a
hidden-die stop names the Java frames that asked. **Next: R6.1f** -- the 100-replay set and a
`replay` suite (pick 60 more BB2025 replays from D:/ffb_replays/fumbbl_night_20261122, follow,
classify every stop as a fix or a named limit).

**Update 2026-12-12 00:20:** R6.1: follow40 **40,791 -> 41,474**; 1965971 to the final whistle
(349 -> 1032), Java 40/40 and Rust 40/40 tapes. Follower: the block-defender scans look two
syncs further (a declined Bloodlust re-roll whose dialog the replay server clears late, after a
dice-decoration refresh), and the Bloodlust action dialog is answered (CLIENT_BLOODLUST_ACTION,
StepBloodLust :69-74). 1964702 is K1 (added to K1's list, 24%). **Next:** 1965266, 1964763,
then a fresh census of the 40 stops.

**Update 2026-12-11 23:55:** R6.1: follow40 **40,567 -> 40,791**; 1963617 now reaches the
final whistle (808 -> 1032) in Java AND Rust; Java 40/40, Rust 40/40 tapes; smoke 15/15.
Two Rust engine bugs the replay exposed (Hail Mary): bb2025 StepInitMoving's HAIL_MARY_PASS arm
did not set the pass coordinate / thrower / thrower action (Java mixed StepInitPassing
:125-139), and the bb2025 PassBehaviour Hail Mary hook never set the ball (or bomb) moving
(Java :91-100); tests `handle_command_hail_mary_pass_sets_the_pass_coordinate_and_thrower`,
`a_hail_mary_sets_the_ball_moving_before_the_pass_skill_dialog`, both red first. Follower: the
Hail Mary toggle is a CLIENT_ACTING_PLAYER (bb2025 client PassLogicModule :137-147: HMP from a
pass, PASS back from HMP; a wider version cost 1966096 half its game). smoke.cmd now uses the
in-repo jar (the cert18 jar it named was cleaned up). **Next:** 1964702 / 1965971 blocks,
1965266, 1964763.

**Update 2026-12-11 23:30:** R6.1: follow40 **40,195 -> 40,567** (1963617 436 -> 808, now
stops at sync 2116, a pushback), Java 40/40 and Rust 40/40 tapes. 1964366 stops on new **known
limit K2** (Projectile Vomit in a blitz; see the R6.1 notes beside K1). Follower: a placement a
partial pick left in the carry is a setup candidate, and a partial pick may come from the carry
alone without taking the next sync (`fromCarry`; 1963617 sync 1123: two placements and the
setup error in one sync). Lesson: follow_one.cmd runs the old jar when the build fails; grep
mvn_jar.log for ERROR after every build. **Next:** 1963617 sync 2116, 1964702 / 1965971
blocks, 1965266, 1964763.

**Update 2026-12-11 23:00:** R6.1: follow40 **39,729 -> 40,195** (1964366 364 -> 830, now
stops at sync 1720, a block kind), Java 40/40 and Rust 40/40 tapes. Follower only: D8 extended,
the newer server clears the confusion it set on a player gone down PRONE (which this engine never
sets) at his next activation; that state change is dropped from the replay. A first version that
dropped every confused-bit-only change measured 15 replays down (this engine clears a confusion
both set, StepInitActivation :35): narrowed to the PRONE origin. A coach switching a plain Move to
another action before acting (a sync holding only the action change, squares and dice
decorations) is a new candidate, the acting player re-sent; a first version also replaced a
blitz's own blitzMove -> blitz (1964366 n=72). **Next:** 1964366 sync 1720, 1963617 setup,
1964702 / 1965971 blocks, 1965266, 1964763.

**Update 2026-12-11 22:30:** R6.1: follow40 **39,330 -> 39,729** (1964053 529 -> 928, to the
final whistle; **32 of 40 finish**, 2 stop on K1), Java 40/40 and Rust 40/40 tapes. Follower
only, no engine difference found: D11 also cancels a refresh split over two syncs (in the carry);
a Cheering Fans report's re-rolled team gets its hidden first die, a 1 (bb2025
StepApplyKickoffResult :478-487); a defender named beside an `animalSavagery` report is the
lash-out victim, no block target (AnimalSavageryBehaviour :218-221, :269-275); a move is tried
first at the length where the replay's server waited (move squares put up after a step). **Next:**
1964366 push, 1963617 setup, 1964702 / 1965971 blocks, 1965266, 1964763.

**Update 2026-12-11 22:00:** R6.1: follow40 **37,813 -> 39,330** (1966096 158 -> 1,675, to the
final whistle; **31 of 40 finish**, 2 stop on K1), Java 40/40 and Rust 40/40 tapes; 1966096's
tape went 24 -> 1,675 commands. Two newer-server drifts, handled in the follower only:
**D11** a move-square refresh (both servers re-send the squares once, at different points; a
remove and an identical re-add in one sync cancel, both sides), **D12** the re-roll dialog
`reRollModifierChoice` (unknown here, decoded to null): with no modifiers offered it is read as
`reRollProperties`, one offering modifiers still stops. A loaded team setup is now a tape event
(`setupLoad`, the setup as TeamSetup.toJsonValue; TapeReplay and Rust tape::apply_event apply
it as UtilServerSetup.loadTeamSetup :40-43), so a tape no longer ends there. Debug aid:
`FFB_FOLLOW_NO_PARTIAL_AT=sync:<r>` (D:/ffb_scratch/follow_at.cmd). Still open in the code:
bb2025 canRaiseDead base strength vs Java getStrengthWithModifiers (:53). **Next:** 1964053
kick, 1964366 push, 1963617 setup, 1964702 / 1965971 blocks, 1965266, 1964763.

**Update 2026-12-11 21:15:** R6.1: follow40 **37,219 -> 37,813** (1965773 910 -> 1,235 and
1965906 216 -> 398 to the end; 1965971 262 -> 349; **30 of 40 finish**, 2 stop on K1), Java
40/40 and Rust 40/40 tapes. Rust bug 38: four sites read the roster from the data files by id
where Java reads team.getRoster(), the roster a JSON-decoded team carries (bb2025 raisePositions,
handleRaiseDead, Riotous Rookies, bb2016 Stakes). Follower: Hypnotic Gaze (CLIENT_GAZE), Safe
Pair of Hands (StepPlaceBall CLIENT_FIELD_COORDINATE), raise-dead position
(CLIENT_POSITION_SELECTION). Open in the code: bb2025 canRaiseDead reads base strength, Java
getStrengthWithModifiers (:53). **Next:** 1966096, 1964053 kick, 1964366 push, 1963617 setup,
1964702 / 1965971 blocks, 1965266, 1964763.

**Update 2026-12-11 20:27:** R6.1: follow40 **36,280 -> 37,219** (1963990 387 -> 1,326, to the
final whistle; 28 of 40 finish, 2 stop on K1), Java 40/40 and Rust 40/40 tapes. Follower: a sync
holding only a coach's field marker (ServerCommandHandlerSetMarker, outside the step stack) is
not compared, like player markers; the turn timer flushed in one sync with a coach's command is
set unsynced (`timerWithCommand`) and the command answers the same sync. Target stays R6.1f:
100 replays, each at the final whistle or on a named known limit (K1, ...). **Next:** 1965773
wizard, 1966096, 1964053 kick, 1964366 push, 1963617 setup, 1964702 / 1965971 / 1965906.

**Update 2026-12-11 20:45:** R6.1: follow40 **35,970 -> 36,280** (1965025 746 -> 1,056, to the
final whistle; 27 of 40 finish), Java 40/40 and Rust 40/40 tapes. Follower: the block kind is
read up to 20 syncs ahead (to the next block roll or activation) and tried before the plain block
(a Stab after a Rush re-roll and a Dump-Off; the plain block matched until the throw);
`FFB_FOLLOW_NO_PARTIAL_AT=<n>` (D:/ffb_scratch/follow_at.cmd) stops at a decision a partial pick
hid. **Next:** 1965773 wizard, 1966096 (728 items), 1963990 end turn (54 items), 1964053 kick,
1964366 push, 1963617 setup, 1964702 / 1965971 / 1965906 blocks and blitzes.

**Update 2026-12-11 20:30:** R6.1: follow40 **34,600 -> 35,970** (4 up, none down: 1963679
1,162 -> 1,406 and 1965389 379 -> 1,163 to the final whistle, 1964896 131 -> 255 to the end of its
conceded game, 1965266 347 -> 565), Java 40/40 and Rust 40/40 tapes. Rust bug 37 (StepPlayerLoss
took the position's skills from starting_skills, empty for a JSON-decoded player; now the team
roster's position). Follower: drift D10 (a self-hit Breathe Fire / Projectile Vomit injury names
the user as attacker on the newer server); Getting Even keyword answers; concession request /
confirm / deny; MVP nominations in report order; Throw a Rock's Collections.shuffle target found
by trying shuffle seeds. **Tape format:** every follower line carries `shuffleSeed`, and both tape
replayers (TapeReplay, ffb-server tape.rs) reseed the shuffle stream before that command, as the
follower always did. **Next:** 1965025 Java NPE, 1965773 wizard, 1966096 (728 items), 1963990
end turn (54 items).

**Update 2026-12-11 20:00 (2):** R6.1: follow40 **33,907 -> 34,600** (1966030 142 -> 835, to the
final whistle; 23 of 40 there), Java 40/40 and Rust 40/40 tapes. Follower: argue for all ejected
players in one command (ClientCommandArgueTheCall(String[]) :32), the bribe from the bribing
team's turn data, a command that sends exactly the carried rest of a shared sync is a match.
1963805 and 1963744 stop on known limit K1 (R6.1 notes: a blitz against Foul Appearance rolls in
the Move sequence here, only at the block on the newer server). **Next:** 1963679 Breathe Fire
re-roll, 1965389 Projectile Vomit re-roll, 1964896 Throw a Rock inducement, 1965025 Java NPE.

**Update 2026-12-11 20:00:** R6.1: follow40 **31,131 -> 33,907 decisions** (3 up, none down;
1964247 397 -> 1,159 and 1965328 290 -> 1,372 to the final whistle, 1964834 389 -> 1,321), Java
40/40 and Rust 40/40 tapes. Follower only: the rock thrown at a staller starts at
(rollXCoordinate(), 0|14) (StallingExtension :87-96, DiceRoller :262-264 d26 - 1), served from the
THROW_A_ROCK animation's startCoordinate; a pregame prayer this engine version does not know (a
newer server's Blessing of Nuffle, dropped by FumbblReplayParser.dropUnknownValues) has its
temporary skills carried in from the replay's game state (Pro; Rust reads them from init.json).
**Next:** 1963805 -- an earlier command takes the foulAppearanceRoll 3, so the blitz block serves
Foul Appearance from the block roll (follow_one with the probe, look at the served-dice log).

**Update 2026-12-11 19:00:** R6.1: follower answers the Charge player choice (complement
candidate when the next sync deactivates others), takes the locked pushback square first, maps
the end-of-game fan rolls; 1963805 479 -> 1,075, 1965516 550 -> 1,112, 1965086 to the final
whistle. Two Rust tape divergences fixed, tests red then green: **bug 35** bb2025/bb2020
StepInitBlocking ended the turn itself on a Putrid Regurgitation / Maximum Carnage / publish-
defender re-block with no defender, copying ParityRunner's UNHANDLED_STEP answer; Java waits
(:186-243), so a tape's deselect (1963805 cmd 816) ended the half in Rust. Now `cont()` with the
new `AgentPrompt::ReBlockTarget`, answered `EndTurn` by the three agents (ParityRunner :1279-1281)
and dialog-less on the server; bb2020 InitBlocking also gained Java's CLIENT_BLOCK flags and
CLIENT_ACTING_PLAYER arms (:129-170). **Bug 36** UtilServerPlayerMove's jump rush read the bare
`has_acted` flag where Java's hasActed() is computed (ActingPlayer :461-464; 1965516 cmd 1060).
A first theory (StepEndBlocking keeps CONTINUE) was wrong and is refuted: executeStep sets
NEXT_STEP at :211; the StepEndBlocking tests now assert that. Gate: follow40 **29,867 -> 31,131
decisions** (4 up, none down; 1963805 479 -> 1,075, 1965516 550 -> 1,112, 1965328 185 -> 290,
1965086 to the final whistle), Java 40/40 and Rust 40/40 tapes, workspace green, smoke 11/11,
the two re-block star cells 10/10 each (Bilerot bb2025 black_orc v renegades, Scyla bb2020
skaven v chaos_chaostroll). **Next:** `rank_stops.py follow40.log`: 1963805 (blitz move took the
replay's foulAppearanceRoll), 1964896 Throw a Rock, 1965025 Java NPE, 1966030 argue the call;
then R6.1f.

**Update 2026-12-11 17:45:** R6.1: follow40 **29,867 decisions** (3 up, none down), **17 replays
to the final whistle**, Java 40/40 and Rust 40/40 tapes, workspace green, smoke 11/11. Follower
answers the apothecary choice dialog (DialogApothecaryChoiceHandler :46-54); **Rust bug 34:** the
apothecary commands and steps used Rust variant names for the serious injury where Java writes and
reads `getName()` ("Seriously Hurt (MNG)", SeriousInjuryFactory.forName :20-27; `c0ddab373`).
1965838 337 -> 1,219 (final whistle), 1965452 920 -> 1,124, 1965086 934 -> 1,088. **Next:**
`rank_stops.py follow40.log` -- 1963805 (Charge kick-off scatter die), 1964896 (Throw a Rock
armour), 1965025 (Java NPE on a move in DUMP_OFF), 1966030 argue the call; then R6.1f.

**Update 2026-12-11 07:45 (end of the night window):** R6.1: follow40 **28,627 decisions** (8 up,
none down), **15 replays to the final whistle**, Java 40/40 and Rust 40/40 tapes. Committed the
05:45 list below plus: Leap switched off again before moving (1966030, 1964498 had dropped while
only "on" existed), and **Rust bug 33:** BLITZ_MOVE re-sent with Leap after the blitz target was
decoded as a plain MOVE activation (Java bb2025 StepInitSelecting :113-140, `fcf94f2c4`). Smoke
11/11, workspace green. **Next:** `rank_stops.py follow40.log` -- 1963805 (Charge kick-off scatter
die d8 not served), 1964896 (Throw a Rock armour), 1965025 (Java NPE on a move in DUMP_OFF),
1965452 / 1965838 apothecary "no sync" pushes, 1966030 argue the call; then R6.1f.

**Update 2026-12-11 05:45:** R6.1: follow40 **25,019 decisions** at the last green re-follow (12
replays to the final whistle), Java 40/40 and Rust 40/40 tapes. Since 00:45: follower probes
cloned the InjuryTypeServer instead of sharing it (a probe's armour roll stood in the real game,
`3f9d47cd5`); drift D9 (Pass Block's actingPlayerSetOldPlayerState); a **tape event line**
`{"event":"timeoutPossible"}` for the turn timer running out (ServerGameTimeTask :25-30; 24
expiries in 10 of the 40 replays; Java TapeReplay.applyEvent + Rust `tape::apply_event`,
`ec57a8858`); Weather Mage answers; Ball & Chain as one click on an offered square; **Rust bug 32:**
Ball & Chain never marked its scatter square as a move square (Java mixed StepMoveBallAndChain :190,
`4d940ed4c`). Uncommitted, re-follow running: Unstoppable Momentum single-die block re-roll
(bb2025 StepBlockRoll :137-144), Leap switched on for the acting player (clientActingPlayer with
leaping), the timer sync without its whistle -- these take 1964635 from 64 decisions to the final
whistle (1,324, both tapes OK). **Next:** commit when the re-follow is green (none down); then
`rank_stops.py follow40.log` (1963805 Charge scatter die, 1964896 Throw a Rock armour, 1965025
Java NPE in DUMP_OFF, apothecary "no sync" pushes); then R6.1f.

**Update 2026-12-11 00:45:** R6.1: follow40 **22,362 decisions** (7 replays to the final
whistle), Java 40/40 and Rust 40/40 tapes. Rust fixes 12-10/11: option defaults (stalling),
Secure the Ball deselect, Dump-Off deselect, interceptor choice from either coach (`f2702bff7`,
`00909b7bb`, `43ee451c7`, `bdcdb6b00`). Follower: Steady Footing armour, Pitch Invasion, block
re-roll commands, MVP, Hit and Run, Dodgy Snack (the last four commit after the running
re-follow). **Next:** the Steady Footing carry (1964114), the Hatred drift (1965516), the stop
classes in `rank_stops.py follow40.log`; then R6.1f (100 replays, a `replay` suite). Rust resume
of SD-002 / SD-003 still unchecked. Bug chart: `D:/ffb_scratch/replay_bugs.png` (31 Rust bugs
from the replays now).

**Update 2026-12-10 08:15 (end of the night run, user's 09:00 stop):** R6.1: follow40 **11,665
decisions** (7,627 at 02:45; never down), **Java 40/40 and Rust 40/40 tapes identical**, and the
**first replay followed to the final whistle** (1963933, 1,230 commands). Engine fixes tonight
(Rust, tests from the Java): dodge/rush skill re-roll in BLITZ mode, Side Step choice + waiting,
Drunkard on move squares, CLIENT_USE_RE_ROLL known non-skill sources, FieldModel.remove keeps the
state. Follower: chain pushes, D6 stalling report, MVP, end of game, target-selection status,
combined Mascot/Pro sources. **Open, next:** 1965586 still offers MASCOT after the replay spent it
on a block re-roll (file sync 452: the follower took plain TRR; the Mascot TRR candidate fails --
refuted: the 0-valued reRoll roll was not the cause, rejecting dice < 1 changed nothing); 1964702
armour dice served from the wrong report; top stop classes INIT_SELECTING (12) / INIT_MOVING (6) /
BLOCK_ROLL (5) in `rank_stops.py follow40.log`. Then R6.1f (100 replays, a `replay` suite).

**Update 2026-12-10 02:45:** **R6.1e on 40 new replays: Java 40/40, Rust 40/40 tapes identical
to the end** (follow40; four engine fixes + one follower fix, see the R6.1e entry). The six April
tapes and the smoke stay green. Next for R6.1: follower reach (`rank_stops.py follow40.log`; the
top classes are INIT_SELECTING select/block mismatches and FOLLOWUP), so tapes cover whole games;
then R6.1f (100 replays, a `replay` suite). Rust resume of SD-002 / SD-003 still unchecked.

**Update 2026-12-09 23:45:** **R6.1e: all six April tapes replay on Rust to their end, every state
equal to Java's**, the bb2020 1875891 included (482 commands): bb2020 GUI declaration, pushback,
blitz target, BLITZ_MOVE -> BLITZ, pushback squares + Stand Firm / Side Step / Grab dialogs, the
block roll dialog (its choosing team is the addressee), the named block re-roll. Next for R6.1:
follower reach (R6.1c/d) so the tapes cover whole games (the follower stops are the limit now,
not Rust), then R6.1f (100 replays, a `replay` suite).

**Update 2026-12-09 23:25:** **cert23 complete** (frozen pair `D:/ffb_star/bin/*-cert23`): mirror
330, cross 4,012, star 4,012, skill 116, options 113, view-mirror 3x330, view-cross 4,012 green;
view-star 4,011/4,012 -- its red (bb2025 chaos_dwarf vs halfling, Rashnak / Grombrindal, seed
1162610: Wisdom offered to a team-mate hidden on a shared square) fixed on the head and the seed
re-run green with identical reports. R6.1e bb2020: tape 1875891 now at cmd 360 (was 95) after the
bb2020 GUI declaration, pushback, blitz-target, BLITZ_MOVE -> BLITZ and skill-dialog ports.

**Update 2026-12-09 22:30:** **R6.1e: all four BB2025 April tapes replay on Rust to their end,
every state equal to Java's** (1887697 414, 1887698 163, 1887699 142, 1897800 395 commands; head
after the last R6.1e commit, smoke 11/11 after every engine change). Twelve Rust differences fixed
this evening, each with a test from the Java (see the R6.1e entry). Open for R6.1: the bb2020 tape
1875891 (bb2020 StepInitSelecting has no GUI DeclarePlayer arm; bb2020/bb2016 StepPushback do not
take the GUI `Action::Pushback`); follower reach (R6.1c/d stop causes) so tapes cover whole games;
then R6.1f (100 replays, a `replay` suite). cert23 view-star / view-cross still running.

**Update 2026-12-09 evening:** **R6.1a closed** (`tape_replay` + Java `TapeReplay`; Java follows a
recorded GUI game to the end, 942 commands; six Rust differences fixed on the way). Next: R6.1b,
the Java `ReplayFollower` building the GameState at the first kick-off of a FUMBBL replay, then
R6.1c-d. cert23 (frozen from the head) at night.

**Update 2026-12-09 afternoon (user 13:07 "Finish the backlog", machine free; supersedes the
paragraphs below):** the six DB rows are done -- every server DB write now goes through Java's
DbUpdater as a DbTransaction (ordered, rolled back whole; was inline per caller), the first blob
is the blank pre-join game. GUI clients run muted (user rule 12-09; gui_check `--sound` only for
recording). **User decision 12-09:** the remaining Java client logic is out of scope (the Java
Swing client is kept; `ffb-client` stays partial); the 128 rows read "not ported: the Java Swing
client is kept" (`gen_translation_tracker.py` CLIENT_KEPT). Tracker 0 `○`, 0 `~`, 0 dead twin:
**R4.6 closed.** R3.4 and R3.8 closed (inducement option cells; every cert21 census zero
classified and tested). **R5.10 closed** (all scenarios pass on a local MariaDB; the Java
server compared; SD-001). Open: R6.1 (rules-level replay parity), R8.1 (needs the user's go;
includes the human two-window game), R9.1 (BC-model set; its 1,000-game run needs the user's go).
Next: R6.1.

**Update 2026-12-09 07:10:** cert22 game suites complete
(frozen `d305a66f9`): mirror 330, skill 116, cross 4,012, star 4,012 green; options 112/113,
its red fixed on the head (Spiked Ball bounce). Views not run (no time before 08:00). Head at
07:08: workspace green, full smoke 11/11 cells (55 games) green; options suite on the head exe
(07:10-07:30, fresh seeds, 10 per cell) 113/113 green (the usual 13 no-squad skips). The head carries fixes cert22 has not run: Spiked Ball,
zap/unzap + TOUCHDOWN sound + updatePlayerMarkings (server flags on Game, not hashed), status /
join null fields, DB fixes; mirror smoke cells were green after each engine touch. The next cert
(cert23) should be frozen from the head. TRANSLATION_TRACKER `~`: 13 rows left -- DbQueryFactory,
DbTransaction, DbUpdateFactory, DbPlayerMarkersInsertParameter (the unused trait path, R5.4f),
DbGamesSerializedInsert + Parameter (the first blob is empty by design, so no TRACE size line),
and the six Rust-client f3 rows (not on any parity path). Then R5.10 (b) (spectator / timer /
resume / replay / admin scenarios; a spectator client needs an AiMain change -> jar rebuild, not
during a cert), R6.1, R8.1.

**Update 2026-12-09 04:50:** **cert21 complete** (frozen
`cfcbb361e`): mirror 330, cross 4,012, star 4,012, skill 116, view-m 3x330, view-s 4,012 green;
options 112/113 and view-c 4,011/4,012 -- both reds fixed on the head and their seeds re-run green
on the head exe: bb2016 overtime human_sk 10/10 (reports identical, `e9b17c221`), bb2025 nurgle vs
slann_fumbbl seed 1116352 (Nurgle's Rot read `is_big_guy` where Java reads the position's BIG_GUY
keyword: a FUMBBL Kroxigor of type Big Guy without the keyword is raised; fixed, smoke 55/55,
match-up 10/10). R3.8 census regenerated from the cert21 view roots (8,684 games). **cert22**
(mirror only, frozen `d305a66f9` exe + the cert21 jar, `D:/ffb_scratch/cert22.cmd`, log
`../cert22_chain.log`) started 04:50, stops 08:00, resumable. Since 04:00 also closed: e4 Update /
Upload / SaveReplay on the processor, e1 (no difference), d2 rollback + log, d5 (extra), f1
ReportSkillRoll read + UtilXml, f2 S3 fallback (SigV4), LoadTeam skeleton + FumbblGameChecked
inflation. **f1a closed, the filter stays:** with ReportList writing every null key, the Java
wire fixtures (`any_server_command` test, 52 commands recorded from the Java server) differ in 8:
Java's wire leaves unset keys out (blockRoll defenderId, extraReRoll teamId, injury's roll /
injury keys, turnEnd playerIdTouchdown) where Rust's reports write `null`; with the filter all 52
match. (A strict null compare against the harness's Java report dump found no difference over
8,813 pairs -- that dump is not the wire form, so it cannot decide this.) cert22 mirror 330/330
green (frozen `d305a66f9`, 04:55); skill 116/116; options 112/113 -- the red (bb2020 human_sk
spikedBall seed 1119902) is fixed on the head: a Spiked Ball drop on an unconverted deflection
must bounce once (the re-pushed catch step consumes dropPlayer's SCATTER_BALL), both editions;
red seed matches, spikedBall human_sk 30/30 in three editions. Cross and star running
(`cert22b.cmd`, log `../cert22b_chain.log`). Also since 05:00: d6 DbInitializer seeds team
setups, isStandalone from the server mode + initDb modes; R5.10 (a) gui_check --generate-setups
(518 teams gain a setup; the 3 client-coach teams without one 2/2), human v agent 2/2, agent v
agent 1/1. **d6 DB review (12-09 05:50, read-only side-by-side of the 35 DB classes):** 24 rows
✓ (21 no difference; DbUserSettingsQuery keyed by the property and DbGamesInfoUpdateParameter's
NULL binds fixed; DbGamesSerializedQuery's TRACE line exists at its caller). Still listed: the
DbTransaction / DbPlayerMarkersInsertParameter trait path returns Err (unused at run time: the
server runs its statements inline, R5.4f) and DbQueryFactory never sets autocommit (the factory
is not built at run time either); DbGamesSerializedInsert's TRACE size line (the first blob is
empty by design); DbGamesInfoInsertQuery binds a game's empty strings as NULL and an unparsable
date as NULL; DbUserSettingsInsert binds the command's name as sent (check the decode
canonicalises it); DATETIME as UTC (equal when the server runs in UTC); DbPlayerMarkersQuery's
empty-team early return (the callers return first: matches). **ServerCommunication send* review
(12-09 06:00, read-only):** fixed -- serverZapPlayer / serverUnzapPlayer were never sent (the
sync now sends them when a player's zapped flag changes), bb2025 StepEndTurn's TOUCHDOWN
serverSound (engine `server_sounds`, sent once before the step's sync), GameState
.updatePlayerMarkings (SI / player-changing prayers / sendAddPlayer -> ApplyAutomatedPlayerMarkings
per auto-marking session), null status messages (same team, not your team, game in use,
unknown game id) and the game join's null name. Still open from it: missing DEBUG
logServerCommand lines on sendTeamList / sendGameList / sendPasswordChallenge / sendVersion and
four sendStatus sites, the replay sends' `logReplay` lines, sendStatus(GameState) without its
commandNr at FumbblGameChecked / handleInvalidTeam, and send() to a closed session not
closing it (Java `close(session)` + SocketClosed; Rust drops the text). cert22 cross 4,012/4,012
green (06:35). Open: f3 client stubs, R5.10 (b) scenarios (timer, resume, spectator, replay, admin,
the Java server's command stream compared), R6.1, R8.1.

**Update 2026-12-09 04:00:** cert21 tally: mirror 330, cross
4,012, star 4,012, skill 116, view-m 3x330, view-s 4,012 green; options 112/113 (overtime cell,
fixed on the head); view-c 946/4,012 at 03:20 (~10 cells/min, `view21.cmd`, will not finish by
08:00 -- resume it the next night). R4.6g (g) 03:00-04:00 closed: talk `/roll` `/box` `/prayer`
before the start (server Fortuna; queued test rolls carry into the game), `/prayer` BB2016 and a
missing argument fail to chat, emote cooldown parse; markings loaders log to the DebugLog with the
game id; `updateSearchMode` ported; FileServlet Content-Type (Jetty 9.4.0 mime table generated
from the jar) + TRACE line; FUMBBL error statuses logged at DEBUG (commandNr already matched).
Checked, no difference: UploadTalk charset, FumbblGameState.toXml (both done earlier); ReportList
`copy()` has no Java server caller (Rust's empty `Clone` is a Rust-only snapshot, nothing to port).
**New sub-item (f1a):** ReportList's null keys stay filtered until a null-aware report compare
exists -- both the report parity (`report_compare.rs:113`) and the replay recorder
(`replay_record.rs:35`) treat null as absent, so no report's null keys are verified against Java;
removing the filter alone could add `"key":null` where Java omits the key. Next: d2, e1, e4
Update / Upload on the processor, LoadTeam skeleton (+ FumbblGameChecked inflation), f1a, UtilXml,
f2 S3, f3 client.

**Update 2026-12-09 02:00:** **cert21** (frozen `cfcbb361e`):
mirror 330, cross 4,012, star 4,012, skill 116, mirror views 3x330 all green; options 112/113 (the
bb2016 overtime cell, fixed on the head in `e9b17c221`); star views running, cross views after
(`view21.cmd`). **R4.6g** worked through the night as review batches (a read-only agent per
group, every DIFF verified in code before a fix, tests from the Java): talk (c), handlers + DB (d),
net + requests (e), reports / xml / factories / admin / skill behaviours / steps / client (f). Most
important fixes: BB2016 `/injury -pa` panicked the server; replay sends were dropped; a handler
panic stopped the whole dispatch (now shuts down that game only); a fresh session's last ping was
0 (timeout task); truncated coach password hashes; FileServlet path traversal; bb2016 KTM report
key; engine: bb2016 Leap, Swarming, multi-block re-roll dialog, Weather Mage (fresh-exe smoke and
cells green each time). Tracker `~` rows 255 -> ~110, each remaining one reviewed with its
differences listed in R4.6g (c)-(f). Note: the 7 internal-command rows marked in (e2) still lack
`initFrom`. **Lesson:** `smoke_one.cmd` does not build -- run `rel_one.cmd` first (one smoke tonight
ran a 23:02 exe). Next: the open sub-items (d1 ScheduleGame first), cert21 views tally, R5.10, R6.1.

**Update 2026-12-08 night:** the user answered the open
questions (R5.6f: Java's behaviour plus extras on top; suites and certs at night need no asking).
Closed tonight: R5.11 animations (a `fdbeb6d56`, b `cfcbb361e`), R5.6 (R5.6f name mapping),
R5.1 (R5.1b: Java JSON for every command; the GUI's clientFieldCoordinate square and
serverAddPlayer's player were broken), R4.6f (nine factories, IXml traits; tracker 0 non-GUI ○).
**cert21** frozen from `cfcbb361e` (`D:/ffb_star/bin/*cert21*`, launcher `D:/ffb_scratch/
cert21.cmd`, log `../cert21_chain.log`): options 107/107 + the 6 cells the squad-match fixes
added (resuming into D:/ffb_options/cert21), mirror 330/330 (one verdict line was lost by the
worker with no `.lost` file -- the cell was re-run by its worker, green; cause not found yet),
skill 116/116, star and cross running. Next: tally cert21 + views; R3.8's census from cert21;
R4.6g ~-review batches; R5.10; R6.1; R8.1.

**Update 2026-12-08 evening:** **cert20 complete** (frozen
`20dc5c4be`, run at full speed by the user's word): mirror 330/330, skill 116/116, star
4,011/4,012, cross 4,011/4,012, views mirror 3x330, star 4,012, cross 4,012 all green, coverage
complete. The two game reds are fixed on the head (Strip Ball per edition `cc5345869`; the agent's
plan cleared on a new turn key `8d9555397`), so a cert21 frozen from the head would be the
all-green one. Closed today besides: GUI audit item 5 (parking StepInitSelecting +
StepSelectBlitzTarget, gui_check 2/2 + 1/1), R4.6 engine todo!()s, R5.5b5d step / generator /
step-written lines, R1.1 census, R1.2, R1.3, R4.2, R4.4, R5.1b, R5.7, R4.6c; R5.1 client fixtures
(found the GUI inducement-purchase bug); R5.6d FUMBBL: password challenge by mode, result upload,
gamestate updates; R3.8's options suite built (`cert_chain.ps1 -suites options`, 1,070 games) --
**its first run needs the user's word**. Next: R5.6d's join-flow FUMBBL branches, R5.5b5d's
server-side lines, R5.10 scenarios, R6.1, then cert21 + R8.1 when the user says go.

**Update 2026-12-08 07:00:** partial cert19 (mirror, skill, star on head `d0850a323`) ended:
mirror 330 / 330, skill 115 / 116, star 4,010 / 4,012; all three reds latent and fixed on the
head (heuristic phase-2 deselect in kick-off windows, x2; pick-up re-roll read the acting player).
R5.5b5d: the JoinApproved lines done. Also closed this morning: the default tier-2 lineman gate
(synthetic team value + Java's tier-2 pick loop; 4 / 4 identical), GUI audit 11's
`ballAndChainRrSetting`, audit items 6 and 8 re-read (only Team-Mate's Wisdom left, item 5),
R4.6's DeferredCommandFactory `todo!()`s. **Next: cert20 frozen from the head (full chain incl.
cross and views, when the user says go)**; then GUI audit item 5 (the declare-then-use-skill
specials), R5.5b5d's rest, R4.6's server `todo!()`s (DB, entropy, admin), R5.1, R5.10, R6.1,
R3.8, R8.1.
**Partial cert20** (frozen head `20dc5c4be` = all of the above; `D:/ffb_star/bin/*cert20*`,
launcher `D:/ffb_scratch/cert18/cert20_chain.cmd`), 06:53-07:04: **mirror 330 / 330, skill
116 / 116, 0 red** (fresh seeds). Owed for a full cert20: star, cross and the three views.
**cert20 star** (user 12-08 "full speed": 7 workers on all 16 cores, launcher
`D:/ffb_scratch/cert18/cert20_star_full.ps1`, 08:24-08:48): **4011 / 4012**, 1 REPORTS-only red
(bb2016 dark elf v khemri seed 1065936: Rust reported Strip Ball `stealBall` where Java reported
Sure Hands `cancelStripBall`). Cause: `util_block_sequence::init_pushback` used bb2025's
`canPreventStripBall` (= hasTacklezones) in every edition; bb2016 SkillMechanic.java:34 returns
true. Fixed on head (edition mechanic + unit test), the red cell is 2 / 2 identical on the fix,
smoke 15 / 15. Still owed for a full cert20: cross and the three views.
**cert20 cross** (full speed, 6 workers, `cert20_cross_full.ps1`, 16:00-16:33): **4011 / 4012**,
1 red: bb2020 lizardman v imperial nobility seed 1078616 step 117, a STATE red with identical
reports. Not an engine bug: the Running Pass thrower's post-pass Move prompt. Java's harness
`ActivationDriver.refreshTurn` (:89) sets `plan = null` on a new turn key, and the Pass Block
window's defending-team prompt changes the key, so Java re-planned a move (3 squares); Rust's
`refresh_turn` kept the fired pass plan and ended the action. Fixed in the Rust agent (test
`a_new_turn_key_drops_the_plan`); the red cell is identical on the fix; smoke + flow gate 55 / 55
(human, orc v skaven, dwarf v elf, vampire + ogre mirrors × 3 editions, lizardman v imperial
nobility, imperial nobility mirror). **cert20 mirror views** (full speed): mirror1.0, mirror0,
mirror1e6 each 330 / 330, coverage all present. Star and cross views running.

**Current state, 2026-12-08 04:40 (supersedes the dated paragraphs below it, kept as history):**
- **cert18** (frozen at `50706ee0f`, persistent-JVM fast mode): game suites all green (mirror
  330, cross 4,012, star 4,012, skill 116), mirror views 330 / 330, star views 4,012 with 2 reds
  both fixed on the head (Foul Appearance multi-block event; the chomped-gazer endless loop),
  cross views running from 02:24. Replays at model level 2,224 / 2,224 on the head
  (`docs/replay_manifest.json`). S1, R2.4, R6.0 closed.
- **The head is ahead of cert18** by about 20 commits: GUI fixes (Hail Mary / keg declarations,
  chainsaw foul, marking commands, per-session logging, server URLs, /gamestate/result), the
  Hail Mary Strong Passing Game port (both editions), the start-game gate, the two star-view
  fixes, can_gaze 1:1, the census counters. The next cert (cert19) certifies them; the census
  (`scripts/coverage_census.py` over its views) closes R1.1.
- Answered questions: suite sizes are the TEST_STRATEGY ones (skill **116**); the machine is the
  user's 16:00-08:00 at <= 70 % (mask 7FF); JD-011 (mirrored Java hang = match) and R5.6e
  (server.ini settings) decided 12-07 (Decisions).
- **Next concrete steps:** cert19 when the user says go (launchers as `D:/ffb_scratch/cert18/`,
  freeze a new pair); GUI audit item 5 (a parking StepInitSelecting for the GUI: Team-Mate's
  Wisdom and the declare-then-use-skill specials; a flow change, gate vampire + negatrait in all
  three editions); `CLIENT_MOVE.ballAndChainRrSetting` (bridge variant routed only while
  StepInitMoving waits); R5.5b5d DebugLog lines; the default tier-2 lineman gate (0/2 on cert18
  and head: a harness logging mismatch in the unused tier-2 mode); R4.6 marker sweep; R5.1
  protocol fixtures; R5.10 gui_check over every team; R6.1 rules-level replays; R3.8 options
  suite; R8.1.

Rewritten 2026-12-04 23:30 after the user's decisions of that evening. The Log has the history;
this section says only what holds now.

**Read `docs/TEST_STRATEGY.md` first. It is binding.** In short: three tools and no fourth.
Rust unit tests, each derived from the Java class it ports, prove a change. The parity match
suites compare behaviour across teams at the user's sizes. The replay parity tests compare the
engines on the 2,224 FUMBBL replays. No seed sweeps; no suite, replay run or cert chain without
the user's word; progress is backlog items closed.

**Suite sizes (user):** mirror 330 cells x 2 seeds, cross 4,012 x 2, star 4,012 x 2, skill 121
squads x 10 (17,918 games); views mirror x 2, cross and star x 1. They are the defaults of the
worker scripts. After each backlog item: a 15-game smoke (3 match-ups, one per edition, 5 seeds)
plus the match-up the item touches.

**Machine:** weekdays 16:00-09:00. The weekend of 12-05 / 12-06 is free round the clock by the
user's word ("continue until monday 8 am"); everything is stopped by Monday 2026-12-07 08:00.
Work in small pieces, each green, committed and pushed (usage may run out). Delete scratch
output that is no longer needed. `D:/ffb_scratch/progress_status.json` feeds the progress
window (`scripts/progress_window.py`); rewrite it when the task changes.

**State of the code (branch `cert13`, pushed):**
- cert14 (`04df4536c`) is the published certification. cert15 (`5ec1da263`) had its four game
  suites green at the old sizes and was never closed. **No suite has run on the head**, which
  has about 35 engine and agent fixes more, the per-edition dispatch (R4.2) and the blitz
  bridge removed. Only the user starts the next run; launchers are ready in
  `D:/ffb_scratch/cert16/` (freeze `ffb-parity-cert16.exe` and `ffb-ai-cert16.jar` first).
- The 20-seed star pass (`star_seeds.py`) is stopped for good at 2,744 of 4,012 cells. Every
  red it found is fixed except the three of the question below.
- Source checkers, run after any change to a generator, a step or a skill:
  `check_generator_ports.py` (77 of 77 equal), `check_step_parameters.py --java-only` (0 open,
  25 known), `check_skill_behaviours.py` (94 behaviours, 0 differ, 3 known; it follows a thin
  edition class into the shared body it runs),
  `check_skill_properties.py --rust-only` (0 / 0).

**Waiting for the user:**
1. Run the four suites and the replays on the head (the only way to know whether it is green)?
2. Does a Java HANG that Rust mirrors at the same step and state count as a match, like a
   mirrored Java crash? Three cells (goblin at home, seed 11): a foul on a prone Ball and Chain
   player whose team has an apothecary, the JD-002 situation without the exception
   (Log, "OPEN 2").

3. R5.6e: should the Rust server read `db.*`, `server.log.*`, `timer.*`, `backup.*` from
   Java's server.ini (switching the DB on when run from ffb-java/ffb/ffb-server)?

**TOP PRIORITY (user, 2026-12-07 20:30: "Add it to the backlog and make it high priority as it
will speed up all the test runs"): S1 below, a persistent JVM per suite worker.** Then the
documentation, so every later run is correct and fast (user: "update the documentation so we
always run the test and parity runs correctly and fast in the future").

**Next concrete steps, in order:**
1. ~~Rust unit tests for the gate-only fixes~~: R7.4, closed.
2. ~~R0.2, R0.2b, R0.3~~ (ledgers and the carry-over table): closed 2026-12-04.
3. R4.2c's line-by-line reading of the gate-resolved twins is the one R4.2 leftover. Done
   2026-12-05: R4.2a's gate, StepBalefulHex's commitTargetSelection (`fba02088d`). The "bb2020
   Blood Lust path" is R4.3: Java's two StepBloodLust classes are identical, the edition
   difference is in `BloodLustBehaviour` (bb2020 lists BLITZ_MOVE / GAZE_MOVE, bb2025
   SECURE_THE_BALL / PUNT), today a `game.rules` branch in the shared Rust step, tested.
4. ~~R4.3~~ closed 2026-12-05 (R4.3a / b / c; the last rows `9736ecf81`, `3255a8674`): every
   Java skill behaviour with step hooks now has its class per edition and every hooked step
   dispatches. R4.4 [~] (owners named), R4.5 closed 2026-12-05 (E1-E4, E11, Treacherous,
   the jump flag; E13 / E15 / Secure the Ball moved to R3). R4.6 under way (a done; b, c
   mostly; d closed; e: e2a and e3 closed 12-05, e1 and e2b open). R2.1, R2.2, R2.3 closed
   12-05 (wider hash, event stream, step-stack digest in the gate); R2.4 waits for the user's
   suite run. 12-05: R5.3 (timer), R5.2 (all), R5.9 (dice), R5.5a (PasswordChallenge),
   R5.5b1 (/admin mounted) closed; R5.8 at 55 of 65 talk handlers. **Next concrete step:**
   R5.5b2 (`/gamestate/*`, `/backup/*` mounted; schedule's game-id listener), R5.7 pieces
   that need no DB (spectator join and sync), R4.6e1's plugin actions.
   `check_step_parameters.py` without `--java-only` lists 146 keys only Rust
   accepts and 192 only Rust publishes (R4.6). The union skill table: `SkillId::properties()`
   is the union over the editions and wrong where the classes differ; 86 such triples are
   printed by the ignored test `print_union_only_properties`; use `properties_for(rules)`.
5. R7 (unit tests), then R2.1 (state hash), then R1 and R3 as far as they need no large runs.
   **R3 on 12-05 afternoon** (all under `--coverage-bias`, default runs unchanged): R3.1
   bb2016 Multiple Block, R3.2 a/c/d/e/f (E13, Diving Catch, Pile Driver declined, Blood Lust
   change), R3.3 a/c/d (Charge chosen, kick-off Blitz turns played, Quick Snap played). Each
   reached latent Rust engine bugs, all fixed 1:1 with tests (Log 2026-12-05 "R3 afternoon").
   **12-05 evening:** R3.1, R3.2 (a-j), R3.3 (a-g) and R3.7 are closed (Log "2026-12-05 R3
   evening"). R3.4 a-e closed 12-05 night (last: R3.4e5 Riotous Rookies, `7d5b1d757`; jar
   `D:/ffb_star/bin/ffb-ai-r60.jar` matches the head). R3.5 cards closed 12-05 night (a-f,
   last `64ecd41ac`; jar `D:/ffb_star/bin/ffb-ai-r63.jar` matches the head; card gates use
   `FFB_CARDS=<home>;<away>`, the buy check `FFB_BUY_CARDS=1` + `scripts/card_buy_prefix.py`).
   R3.6 a-e closed 12-05 night (last `4c86ebb52`: overtime tie, predefined inducements; jar
   `D:/ffb_star/bin/ffb-ai-r66.jar` matches the head). **Next concrete step:** R3.8 (the options
   suite) needs the user. R3.4f's remaining option cells go there.
   **R5.4 (12-06):** a (dump + step base) and b (every step id's JSON, three editions) closed;
   `FFB_GAMESTATE_DIR` + `scripts/gamestate_check.py` compare the engines' server game state at
   each activation (jar `D:/ffb_star/bin/ffb-ai-r67.jar` has the dump). R5.4d closed (top-level
   GameState keys) but R5.4d2 (PassState kept between passes). R5.4c closed (every step reads
   Java's JSON back, 507/507 samples). **R5.4 closed 12-06:** R5.4e (a game reloaded from
   Java's JSON at every decision, `FFB_RESUME_CHECK=1`, plays on as the original: 24/24 on six
   rosters + the smoke in all three editions), R5.4d2 (Java's PassState on the Game;
   `gamestate_check` OK on 12 games), R5.4f (DB / backup / team setups in Java's format).
   **12-06 / 12-07 night (server, Log "server features"):** R5.5b2 (`/gamestate`, `/backup`,
   `/admin/backup`, `/admin/redeploy`), R5.5b3 (one game status), R5.5b4 (DebugLog),
   `/admin/logfile`, R5.7b5 (close as Java), R5.6a (request processor runs), R5.6b / c
   (markings applied), R5.6d1 (server properties from the ini), R5.6d2 (server mode, test
   games), R5.8 (`/reset_state`, `/redeploy`: every listed talk handler wired), GUI audit
   items 9 and part of 11.
6. **Next concrete steps:** answer R5.6e (ini settings for DB / logs / timers) and the
   `/gamestate behaviours` question (R5.5b2); then R5.6d (the FUMBBL requests; StepEndGame's
   tail is done, R5.6d3); R5.5b5's outgoing `logServerCommand` (needs a lock-safe "game
   started" view: the send sites hold the game cache; incoming commands are logged); GUI
   audit items 5, 6 (THROW_KEG / Team-Mate's Wisdom = R5.1b), 7, 10, and 11's rest
   (`usingChainsaw` through StepInitMoving's dispatch, `neverUse`, `ballAndChainRrSetting`
   as a step parameter, `reRolledAction`). gui_check 2/2 + bots 1/1 on 12-07 06:00.

### 2026-12-07 evening (user: clear the backlog, all green; suites authorised 16:00-08:00)

- Open questions answered for correctness (Decisions): JD-011 mirrored hang, R5.6e, behaviours
  (`27e2c4e89`). GUI audit 11 neverUse (`2d937a4e2`), 10 coach check + pushback addressee
  (`1f63f2d89`). Web lobby proposal revised (`aa1b06ed0`, docs/WEB_LOBBY_PROPOSAL.md).
- cert16 (frozen 16:10) stopped at 16:50: its first view mirror showed `action Foul` 0 over
  220 games while the games foul ~2.6 times each -- the coverage counter lumped FOUL_MOVE with
  Move (`5c184b8a8`, instrument only). **cert17** frozen at `5c184b8a8`, started 16:53:
  launchers `D:/ffb_scratch/cert17/`, logs `cert17_chain.log` / `view17_chain.log`. The stale
  cert16 outputs (`starjobs_cert16`, `D:/ffb_star/cert16`, `D:/ffb_view_cert16_mirror0`,
  `..._mirror1.0`) could not be deleted by the loop (top-level D: folders need the user).
- All builds and probes now run pinned to mask 7FF (`D:/ffb_scratch/pinned.cmd`), so the
  machine stays within the user's 70 %.
- **cert17 red 1** (star, 18:00): skaven v halfling bb2016 [headsplitter|puggy] seed 1013727,
  first diff at step 1 (dice). Root cause: bb2016 StepApplyKickoffResult.handlePitchInvasion
  published the whole StepParameterSet `stunPlayer` returns; Java (:564, :578) discards it
  (only the Ball & Chain INJURY_RESULT, published inside dropPlayer :340, reaches the stack).
  A stunned player on the square of a touchback kick made CatchScatterThrowIn bounce it with a
  d8 Java never rolls. bb2020 / bb2025 had the same fix already. Fixed, test; the cell 2/2 on
  the fixed build, smoke 15/15. cert17 keeps this red (frozen build); the next cert carries it.
  Probe lesson: the harness's `--seeds N` is a COUNT; one seed is `--seeds S-S`.

## Decisions (user)

- 2026-12-02 **Edition twins: do what Java does.** Each edition dispatches its own step and
  skill-behaviour class, as Java's `@RulesCollection` annotations say, and the behaviour of all
  three rulesets is verified. This replaces the earlier practice of gating editions inside shared
  BB2025 steps.
- 2026-12-02 **`ffb-ai` is out of scope** (MCTS, simulation, strategy): experimental and tied to
  the language. The parity harness in `ffb-ai` stays.
- 2026-12-02 **Server:** BB2025 only, as Java's standalone server; it gets what the Java server
  has (persistence and resume, turn timer, DB login, FUMBBL mode, spectators, replays), ported
  1:1, plus the built-in agents (done, `bot.rs`).
- 2026-12-04 **Test strategy** (`docs/TEST_STRATEGY.md`): Rust unit tests, the parity match
  suites, the replay parity tests; nothing else. "I like unit tests; fine if we keep them only
  in Rust, and the parity match suites for comparing behavior across different teams." "And,
  the replay parity tests too."
- 2026-12-04 **Suite sizes:** "Mirror, 2 seeds, Cross All 2 seeds, Star All 2 seeds, Skills, 10
  seeds"; client views follow the same line. Before: 100 / 3 / 2 / 20 (55,480 games).
- 2026-12-04 **No sweeps:** the 80,240-game star pass on 20 seeds was "the reason why we aren't
  making progress". Suites, replays and cert chains run when the user says so.
- 2026-12-04 **Housekeeping:** temporary files are removed when no longer needed.
- 2026-12-07 15:35 **Clear the backlog and reach all green on the tests and the parity suites**
  by 12-08 08:00; "feel free to make your own judgements as long as your decisions align with the
  overall goal of this project and prioritize correctness". The suites (fixed sizes) and the
  replays run tonight inside 16:00-08:00 on a frozen pair (cert16). Taken under it:
  - A Java HANG that Rust mirrors at the same step and state counts as a match like a mirrored
    crash ("java stuck_step, rust no_prompt"; JD-011; `comparator.rs`). Rust `stalled` against a
    Java hang still fails.
  - R5.6e: yes, the Rust server reads `db.*`, `server.log.*`, `timer.*`, `backup.*` from the
    server.ini as Java's server does (a 1:1 port of the server's configuration).
  - `/gamestate behaviours` (R5.5b2): answered as Java does it, see that item.
- Standing: Java is the truth; no exempt list; a Java defect is ported and recorded in
  `JAVA_DEFECTS.md` with a fix flag; JD-003 (card deck order) is not reproduced.

## Ground rules (every item)

- Java (`ffb-java/ffb/`) is the oracle. Fix Rust only. The harness (`ParityRunner.java`, `ffb-ai`)
  may be co-edited, always mirrored on both sides in the same commit. Never touch
  `C:\Users\Admin\niels\ffb`.
- Port 1:1: open the Java class first. Unit tests are written in Rust from the Java method,
  branch by branch, citing the Java file and line (`docs/TEST_STRATEGY.md`).
- Dice order is sacred: no change may add, drop or reorder an RNG call on the default path.
- **A finding is closed by a Rust unit test** derived from the Java class and shown to fail
  without the change. A parity match beside it (the smoke, the match-up concerned) is a check,
  not the proof.
- A mechanic made reachable is fielded in an existing suite or in the "options" suite (R3.8),
  inside the suite's fixed size.
- A change that measures worse is not reverted on the number alone: diff the failing seed sets and
  root-cause. A half-fix has measured worse than no fix.
- Check every item: `cargo test --workspace` green, the source checkers unchanged or better,
  then the smoke: `python -I scripts/gate.py --seeds 1-5 bb2025:human bb2020:orc:skaven
  bb2016:dwarf:elf` plus the match-up the item touches (15 to 25 games), steps and reports
  identical.
- Freeze the exe (`target/release/deps/ffb_parity.exe` → `D:/ffb_star/bin/`) and the jar for any
  suite run. Never `mvn package` the in-repo jar during a cert. Never two runs of the same
  edition + matchup at once. `--reuse-java` is for iteration only, never for a verdict.
- Suites, replay runs and censuses at milestones, on my judgement, any time of day on the whole
  machine (user, 2026-12-13: "use your own judgement" and "We can use the pc now 24/7"; the old
  weekday 16:00–09:00 window and the 70 % / mask 7FF cap are gone). Resumable chunks that stop
  by themselves; watch memory (one JVM per worker). No seed sweeps.
- Stage files explicitly, never `git add -u` / `-A`. Push after every green item.
- A new agent choice changes games: after an agent change, run the smoke and name the suites
  it affects for the next approved run.
- Remove scratch output when it is no longer needed.

---

## S — Speed of the test and parity runs (HIGH PRIORITY, user 2026-12-07)

- [x] **S1 A persistent JVM per suite worker.** **Closed 12-07 23:45:** cert18 ran every game
  suite in persistent mode, all green (`cert_tally.py cert18`: mirror 330, cross 4,012, star
  4,012, skill 116); wall time star 58 min (cert17 2h10m), cross 81 min (cert17 ~2h25m), mirror
  8 min. One mirror verdict line was lost by the worker's Add-Content (the cell's own log is
  green on all four verdicts) and restored from that log, marked. Measured on cert17 star (12-07): a cell's Java
  side takes 4.5-7.3 s for its 2 games, the Rust side under 1 s, and a Java game itself about
  0.5 s. About 80 % of every cell is JVM start, fat-jar class loading, the Scanner's reflection
  and the data load, repeated for every one of the ~14,500 cells of a cert (the 2-seed cells make
  it worse than the old 100-seed ones). Plan:
  - **a. ParityRunner `--serve`** (harness, ours): reads one request per line on stdin (the
    batch arguments it takes today, incl. the per-cell environment the Rust side now passes
    through env vars: stars, coverage bias, server dir, cards), runs the batch in the same JVM,
    answers `DONE <id> <rc>`. Any static state a batch leaves behind (factories, caches, the
    Scanner, Fortuna, ReportSink, the star server dir) is reset per request; listed and tested.
  - **b. Rust runner** keeps one Java child per ffb-parity process (`FFB_JAVA_SERVE=1`):
    spawns it on the first cell and reuses it.
  - **c. ffb-parity `--cells <file>`**: plays a list of cells in one process, printing the same
    verdict line per cell as today; the worker scripts (`star_worker.ps1`, `cross_worker.ps1`,
    `sweep_worker.ps1`, `sksweep.py`, `view_suite.py`) pass a chunk of cells instead of one.
  - **d. Proof of sameness:** one chunk of each suite run both ways on one build with the same
    seeds gives identical verdict lines, reports and step logs (byte-identical JSONL), and a
    measured speed-up. A difference is a leaked static: fix it, never paper over it.
  - **e. Docs** (user): `docs/TEST_STRATEGY.md`, `docs/PARITY_PROCESS.md`, the worker script
    headers and `.claude/commands/finish-iter.md` say how to run every suite and a single cell
    correctly and fast (the persistent mode, `repro_cell.py`, the 70 % pinning, the seed rules).
  - **12-07 21:00, a + b done** (code; the jar is not rebuilt while cert17 runs): ParityEnv
    replaces the harness's 40 `System.getenv` reads; `ParityRunner --serve-port N` (ParityServe)
    plays one request per TCP connection, relaying System.out / System.err; ffb-parity sends the
    batch there when `FFB_JAVA_SERVER=<port>` is set (not with a trace flag, those are JVM
    options), falling back to a JVM of its own. First check, 3 mirror cells x 2 seeds, same
    seeds both ways (new classes before the cert17 jar): verdicts, step logs and Rust files
    byte-identical; one Java report differs only in a modifier array's HashSet order, which
    report_compare already sorts. Java time per warm cell 3.5 s against 8.7 s; the 3 cells 19 s
    against 32 s. Next: c (the workers start one server each), d (a chunk of every suite both
    ways), e (docs).
  - Done: the next cert runs in persistent mode with identical results and its wall time is
    recorded next to cert17's (star 2h10m, cross ~2h25m).
  - Not during a running cert: the Java side needs `mvn package` of the in-repo jar, which the
    ground rules forbid while a cert runs; code and Rust-side tests first, the jar build after.
  - **12-07 21:00:** c done (`9fda17a83` the automatic per-folder server, `16c8943fc` the
    workers); cert17 stopped at 20:52 by the math (its views would have run to ~05:00 on a build
    without tonight's fixes), **cert18** started 20:55 on head + fast mode (star ~60 cells/min,
    cert17 ~31). e done: TEST_STRATEGY 2c, PARITY_PROCESS run commands. d is cert18 itself plus
    the 14 games checked both ways. Left: **S1f** the Rust spawn passes the cell's inheritable
    handles to the detached server (a pipe-reading driver would hang; sksweep.py now uses a
    file) -- clear the inherit flag on the parent's std handles before the spawn, next build.
  - **12-07 21:30: S1f done** (runner.rs `no_inherit_std_handles` / `restore_std_handles`
    around the spawn): a `capture_output` driver on a fresh serve dir returned in 6.6 s, no
    hang. Workspace 16,071 tests green. Goes into the next frozen build (cert18 runs without it;
    its workers write to files, so it is not exposed).

### 2026-12-08 night (cert18 results)

- cert18 game suites all green (mirror 330, cross 4,012, star 4,012, skill 116), mirror views
  330 / 330, replays 2,224 / 2,224 (R6.0). S1, R2.4, R6.0 closed.
- **Star views 4,012, 2 red, both fixed on the head** (cert18 keeps them; the next cert carries
  the fixes): (1) bb2020 norse v necromantic [Grim Ironjaw | Akhorne] seed 1048290, EVENTS
  foulAppearanceRoll 5 reports / 4 events: the multi-block Foul Appearance hook wrote no event
  (now bridged from the report, `foulAppearanceRoll event bridged`); (2) bb2025 vampire v
  chaos_ogre [Skrull | Guffle Pusmaw] seed 1048385, an endless Rust loop (a chomped Vampire's
  MOVE: Java's EndSelecting Select wait, re-dispatched by StepInitSelecting.start()); fixed, and
  UtilPlayer.can_gaze got Java's declareGazeActionAtStart term. Both cells green on their seeds.
- Cross views running from 02:24 (~05:50).

### 2026-12-08 early morning (partial cert19, two latent reds fixed)

- Partial **cert19** (frozen `ffb-parity-cert19.exe` = head `d0850a323`, jar = cert18's;
  `-suites mirror,skill,star`, started 05:20): mirror 330 / 330 green; skill 115 / 116; star
  running. Both reds reproduce on the cert18 exe: latent, exposed by fresh seeds, not
  regressions. Both fixed on the head, each seed now PARITY + REPORTS + EVENTS + STACK identical:
  1. **bb2020 ogre_sk seed 1054135** (skill), step 38, a Kick Team-Mate declared in a Kick-off
     Return. Java's ParityRunner phase 2 deselects in any non-REGULAR window
     (`tier <= 2 || (turnMode != REGULAR && !kickoffBlitzPlayed)`) before `sendConcreteAction`,
     so no thrown player is picked and no actionRng drawn; the heuristic folded the KTM target
     anyway and Rust kicked. Agent fix: `heuristic_agent::phase2_deselects`, used by the Move
     prompt and both activation folds (wide and deep); test
     `phase_two_deselects_in_every_non_regular_window_without_coverage_bias`.
  2. **bb2020 gnome v dwarf [Deeproot | Ivar] seed 1055111** (star), Raiding Party moved a Sure
     Hands team-mate onto the ball; his failed pick-up took a team re-roll in Rust and Sure Hands
     in Java. Java `StepPickUp` :198 / bb2025 :250 `UtilCards.getRerollSource(player, PICK_UP)`
     reads the PICK-UP player, and :204 / :256 use the PLAYER overload of
     `askForReRollIfAvailable`; Rust read the acting player. Engine fix in both editions' step;
     test `a_moved_team_mate_re_rolls_his_pick_up_with_his_own_sure_hands`.
- Gate: workspace tests green; smoke + flow gate 45 / 45 identical (parity, reports, events,
  stack) on fresh seeds: human, orc v skaven, dwarf v elf, and vampire + ogre mirrors in all
  three editions.
- **cert19 final (partial chain, ended ~06:30): mirror 330 / 330, skill 115 / 116, star
  4,010 / 4,012.** All three reds were the cert19 exe, all latent, all fixed on the head:
  3. **bb2016 high_elf v renegades [Soaren | Morg] seed 1060600** (star), step 37: a planned
     pass declared in a Kick-off Return carried the heuristic's receiver, so Rust threw where
     Java's phase 2 deselects. `phase2_deselects` now also clears any planned target (not only
     the folded ones) at both activation sites. The three seeds re-run identical on one build;
     workspace tests green; smoke + flow gate 50 / 50 identical (the 45 above plus high_elf v
     renegades bb2016).
  Cross and the views were not in this partial chain; the next full cert (cert20, frozen from
  the head) certifies all three fixes.
- **Default tier-2 lineman gate, half done.** (a) Fixed: the harness's synthetic lineman team
  hard-coded team value 1,000,000; Java's `GameCache.updateRoster` → `UtilTeamValue.findTeamValue`
  gives 800,000 (3 x 50k re-rolls + FF 5 x 10k + apothecary 50k + 11 x 50k), so every tier-2
  game split at step 1 on the state hash. Now `lineman_team_value`, test
  `the_synthetic_lineman_team_carries_the_java_team_value`; step-1 state identical; tier-3
  lineman x3 editions + human 20 / 20 identical. (b) Left: the step-record shape. Java tier 2
  records one `Activate(pid,ACTION)` step per turn at the pick (`ParityRunner` :992-993, post
  hash = pre hash, then phase-2 deselect :1215 and EndTurn unlogged); Rust tier 2
  (`runner.rs` T2 arm, `pick_t2_activation` + EndTurn) logs the turn boundary as `EndTurn` with
  the post-EndTurn hash. Port Java's tier-2 recording (pick, action draw incl. the
  `isHandledActingAction` / foul-target skips, label, hash) into the Rust T2 arm. Tier 2 is in
  no suite. Measured 12-08 (seed 1062848): the game states agree (Rust's post-EndTurn hashes
  run in Java's sequence 56f08e1d…, 21674b01…), but Java logs a VARYING number of picks per
  turn before its EndTurn (away turn 1: four `Activate(..,MOVE)` steps on the same pre-hash,
  then home), Rust one `EndTurn` step. **Closed 12-08:** Java records each pick before its
  CLIENT_ACTING_PLAYER, which StepInitSelecting :111-112 refuses for an INACTIVE player (the
  kick-off's pitch invasion had stunned three), so it re-picks; the accepted pick is a real
  activation (its playerAction report) deselected at phase 2, and the next phase 1 ends the turn.
  Rust's T2 arm now does the same (pick loop with one decisionRng per pick, a step per pick,
  ActivatePlayer(actions[0]) → EndPlayerAction → EndTurn). Default gate (`ffb-parity --seeds`)
  4 / 4 fresh seeds identical (parity, reports, events, stack); test
  `pick_t2_index_is_one_decision_draw_mod_n`; smoke 15 / 15; workspace green.

## R0 — Close what is running

- [x] **R0.1 cert14.** Done 2026-12-03 evening: ledger run on the cert14 exe (8,354 + 121
  jobs), `skill_parity_check.py` 410 / 411 (bb2016 Multiple Block, R3.1), manifest and README
  name cert14. Original text and the tally notes:
  `python -I scripts/cert_tally.py cert14`, `docs/cert_manifest.json`, README
  results table, skill ledger (`skill_ledger.py run`, default kinds plus `--kinds skill`).
  Done: every number in the README comes from one frozen exe + jar named in the manifest (today
  the README says 330 / 4,012 and the manifest 329 / 4,011).
  **Tally 2026-12-03 05:15** (frozen pair `D:/ffb_star/bin/ffb-parity-cert14.exe` +
  `ffb-ai-cert14.jar`, 2026-12-02 16:34; parity chain finished 04:21): **mirror 330 / 330,
  cross 4,012 / 4,012, star 4,012 / 4,012, skill 121 / 121, 0 red** (cert13's two Java-crash
  reds are gone). Client view: mirror 330 / 330 and star 4,012 / 4,012 green with coverage
  OK; **cross 1,667 / 4,012 judged, 0 red, still running** (about 12 jobs a minute; it is
  resumable). Left: the rest of view-cross (a night job), the skill ledger for cert14
  (`D:/ffb_ledger/cert14` does not exist yet), then the manifest and the README table in one
  commit. The manifest still names cert13 on purpose until all of that is in.
  **07:11:** view-cross 3,165 / 4,012, 0 red, about 29 jobs a minute, so it should end by
  itself before 08:00 (left running; `D:/ffb_view_cert14_cross/STOP` stops it if it does not).
  Re-run `cert_tally.py cert14` to confirm 4,012 / 4,012 and the coverage line.
  **09:13: confirmed.** view-cross ended by itself, 4,012 / 4,012 green, coverage OK;
  `cert_tally.py cert14` prints "ALL SUITES GREEN (incl. client view)": mirror 330, cross
  4,012, star 4,012, skill 121, view-mirror 330, view-cross 4,012, view-star 4,012, 0 red.
  Left: the skill ledger, then manifest + README table in one commit.
- [x] **R0.2 Ledger hygiene, one pass.** Done: no doc contradicts the code or another doc.
  Closed 2026-12-04: README results are cert14's manifest; HISTORY runs to 12-04; the
  stale docs carry banners pointing to their successors (DEAD_STEP_INVENTORY,
  PARITY_STATE_HASH, PROGRESS_REPLAY_PROCESSING, MILESTONE_FULL_PARITY); the 86 non-GUI
  `○` tracker rows are owned by R4.3, R4.4 / R3.4 / R5 and R0.2b.
  **Done 2026-12-02 (see Log), all but:** the README results table and manifest (R0.1, after
  cert14), and classifying the 86 non-GUI `○` rows of the tracker (owned by R4.3 for the 34 skill
  behaviours, R4.4 / R3.4 / R5 for the 7 others, R0.2b below for the 45 `ffb-common` rows).
- [x] **R0.2b** The `ffb-common` and `ffb-client-logic` rows with no Rust file. Closed
  2026-12-04 in `scripts/gen_translation_tracker.py`:
  - `ffb-common`, 47 rows: 28 `REPLACED_BY` a named Rust item (27 factories are the enum's
    `for_name` / `from_name` or `game_mechanic_for`; `InducementDuration` is in
    `enums/card.rs`); 6 `NOT_NEEDED` (`stats/*`: `IReport.addStats`, their only user, has no
    caller in ffb-java); 13 stay `○` with their owner in `OWNED_BY` (10 factories R5.1,
    `ISkillBehaviour` R4.3, `IXmlWriteable` / `IXmlSerializable` R5.4 / R5.6).
  - `ffb-client-logic`, 297 rows, by a rule that reads each class's imports: 172 import
    `java.awt` or `javax.swing` and are GUI, not ported (`—`); 125 are client logic and stay `○`,
    owned by the GUI audit / R5.
  - `ffb-server`: the 38 `○` rows are 34 skill behaviours and `UtilSkillBehaviours` (R4.3),
    `InjuryTypeServerFactory` (R4.4), `UtilServerHttpClient` (R5.6), `UtilServerReplay` (R5.7).
  Tracker: missing 382 -> 176, every one owned by R4.3, R4.4, R5 or the GUI audit.
  - `HISTORY.md`: the 411 / 411 skills claim (bb2016 Multiple Block was a lookup, not a use);
    timeline stops at 2026-11-27; "replays every replay exactly as Java does" → model-change
    processing.
  - `README.md`: Java-defects table lacks JD-010; "re-simulated" replays; "latest certification"
    points at cert9's milestone doc.
  - `TRANSLATION_TRACKER.md` (generated; fix the generator): four `step/generator/**/Move.java`
    rows are marked missing though `move_.rs` exists; add `ffb-ai` as "not translated by design";
    the 36 `ffb-common` factories, `stats/*`, `xml/IXml*`, `ISkillBehaviour`,
    `NetCommandIdFactory` each get "replaced by <Rust item>" or stay ○.
  - Delete or regenerate: `DEAD_STEP_INVENTORY.md`, `PARITY_STATE_HASH.md` (omits all of Q1.3),
    `T3_COVERAGE.md`, `FULL_MECHANIC_COVERAGE.md`, `PROGRESS_REPLAY_PROCESSING.md`,
    `MILESTONE_FULL_PARITY.md` (11-player hash), `COVERAGE_REPORT.md` ("advisory" reports),
    `REPLAY_PARITY_PLAN.md` header.
  - `HARDENING_BACKLOG.md`: Q4.3 / Q4.6 / Q6.3 still ask decided questions; Q6.5 ticked but "not
    started"; the "waiting on another session's uncommitted work" blockers (Q3.3a, Q4.2, Q4.4,
    Q2.10, Q1.6b) are stale; Q6.6's tests exist.
  - `CLAUDE.md`: says `engine.rs` is deleted and the tracker lives at the crate root; check both.
- [x] **R0.3 Carry-over table.** Closed 2026-12-04: both tables are in the appendix. Append a table to this file: every open §Q item and every open
  item of `BACKLOG.md` (lists D / E / F last confirmed open at §H.41, §K, §L, §M, §O, §P) → the R
  item that owns it, or "closed" with the evidence. A first mapping is in the appendix; complete
  it. Done: no open item exists outside this file.

## R1 — Measure

- [x] **R1.1 One census.** (closed 12-08: `docs/COVERAGE_CENSUS.md` from cert20's five view
  roots, frozen `20dc5c4be`, 8,684 games: bb2016 1,798, bb2020 3,360, bb2025 3,526; report kinds
  produced 62 / 102 / 103 of Java's 162, StepIds 110 / 159 / 163, unhandled prompts 0.) From the logs of the next suite run the user approves (no run of its
  own), generate `docs/COVERAGE_CENSUS.md`: report kinds, GameEvent kinds, StepIds, player actions, ModelChange kinds, dialogs, client
  commands, skills fired; per edition; both engines; with counts. It replaces the stale
  inventories and Q3.10. Known start (cert13 and older): 33 of 164 report kinds never produced
  (list in the appendix), 33 of 200 steps (August, random agent), about 25 player actions, about
  40 of 129 event kinds (November), 31 ModelChange kinds, 7 dialogs.
  Done: the file is produced by one script from one frozen build.
  **12-07 23:50, R1.1a:** `scripts/coverage_census.py --name certN <view roots>` writes the file
  from the view suites' per-cell coverage JSON, per edition: actions, GameEvent kinds, skills,
  kick-off results, re-roll sources, unhandled prompts, and (new in ffb-parity,
  `CoverageReport::tally_game_logs`, test) BOTH engines' report kinds, dialogs and choice
  kinds at the logged decisions, with the Java report ids never produced. cert18's views
  predate the new fields, so its census has no report columns; the next cert's will. StepIds
  are not countable from the logs (steps are logged at activations only): a driver counter
  is the remaining piece (R1.1b). **R1.1b done 12-08 03:30:** `driver::take_step_counts` (a
  thread-local count of every StepId the driver runs), summed per game into
  `step_ids_rust` and listed by the census. Checked on one fresh bb2025 game: 29 report kinds,
  Java and Rust counts equal, 110 StepIds. Dialogs at the logged decisions are empty at tier 3
  (decisions are logged at activations); the dialog census needs a per-prompt counter if wanted.
  R1.1 itself closes when the next frozen cert's views are run through the script.
- [x] **R1.2 Unhandled dialogs.** **Closed 12-08:** cert20 (frozen `20dc5c4be`) mirror 330 / 330
  with `unhandled-dialogs 0`, and 0 in skill, star and cross too (`cert_tally.py cert20`).
  `cert_tally.py` counts `UNHANDLED` dialog lines and fails on any
  (cert13: `SELECT_KEYWORD` 273 / 164 / 89 in mirror / cross / star, `SELECT_POSITION` about 20
  per suite, `USE_APOTHECARIES` 2). Both agents get a mirrored rule for each.
  Done: 0 unhandled in the mirror suite of the next approved run. **12-05:** the three are
  explicit cases in ParityRunner (RandomStrategy's own answers, which draw no random number:
  first position, first keyword, decline every apothecary; the Rust agents already answer the
  same), so no behaviour changes; the workers append `unhandled=N`, `cert_tally.py` fails a suite
  on any, `gate.py` turns a gate red on any. Jar `D:/ffb_star/bin/ffb-ai-r24.jar`. The smoke on
  it found two older gaps on new seeds, both fixed: the bb2020 / bb2025 StepBlitzTurn re-pushed
  itself without its BLITZ_TURN label (STACK, amazon bb2020 seed 1000178), and the bb2016 rock
  report bridged to one event per victim (EVENTS, dwarf bb2016 seed 1000206). Left: the count in
  the next approved mirror run.
- [x] **R1.3 Classify the never-reached.** (closed 12-08: `docs/NEVER_REACHED.md` classifies all
  219 never-produced report kinds of the cert20 census -- 113 not registered for the edition
  (ReportFactory / `report_factory_table.rs`), 21 with no producer in the edition (every
  `new ReportX(` is in another edition's class, or none exists: gameOptions, nervesOfSteel), 85
  with an owner (R3.2 / R3.3 / R3.4 / R3.5 / R3.6 / R3.7 / R7.3) or a Java-headless reason
  (fumbblResultUpload: FUMBBL mode only; timeoutEnforced: wall-clock timer). The census lists
  never-reached items for report kinds; those are what is classified.) Every zero in the census gets one of: the R3 item that
  will reach it, or "Java cannot reach it" with the Java line that proves it (vestigial steps,
  rosters that field nothing, client-only kinds).
  Done: no unclassified zero.

## R2 — Widen the comparison

- [x] **R2.1 State hash.** DONE 2026-12-05: a-h below plus **R2.1g1 FieldModel rules state**
  (` fm`: ballMoving, outOfBounds, trap doors, multi-block targets and squares, Trickster squares,
  chomped, per-player cards / card effects; the three private fields read by reflection),
  **R2.1g2 FieldModel markers** (` fx`: move / pushback squares, track numbers, dice decorations;
  measured empty at every compared step, since steps are activation boundaries, so it bites with
  R2.3), **R2.1h Player** (`,k`: permanent / used skills, lasting and recovering injuries,
  enhancement sources), smoke 30/30 each; **Q1.6b** (card deactivation in roster order as Java,
  `player_at` tie by id) and **Q1.4b** (`client_view_check` ordered scalar lists except three Java
  sets; amazon_sk bb2020 496/496 and chaos_sk bb2016 600/600 view steps). Split 2026-12-05 into one sub-item per group below, each a new part
  in both `state_string` and `ParityRunner.stateString` / `stateHash` in one commit, a unit test
  on the part, the smoke on a freshly built harness jar (copied to `D:/ffb_star/bin/`):
  **R2.1a TurnData done** (` td` part, jar `ffb-ai-r21a.jar`, smoke 30/30); **R2.1b
  TeamResult done** (` tr`, `ffb-ai-r21b.jar`, 30/30); **R2.1c PlayerResult done** (`,r` on each
  player part, `ffb-ai-r21c.jar`, 35/35; send-to-box-by id left out, ids differ); **R2.1d
  cards / stars / prayers done** (` ic`, 35/35); **R2.1e Game fields done** (` g`, jar
  `ffb-ai-r21e.jar`): found Rust's `home_first_offense` default `true` vs Java's `false`
  (every start hash differed), fixed, 30/30; **R2.1f ActingPlayer done** (` aq`, `ffb-ai-r21f.jar`,
  commit `R2.1f`): found Rust's deselect kept the old player's strength / hasJumped / wasProne
  (0/30), ported `setPlayerId(null)` 1:1, 30/30 + 20/20. Next R2.1g FieldModel, then R2.1h Player. Add what it omits, both sides (`crates/ffb-model/src/util/
  state_hash.rs`, `ParityRunner.java` `recordStep`):
  - TurnData: ttm / ktm / bomb / punt / secureTheBall / reRoll used, coachBanned, turnStarted,
    firstTurnAfterKickoff, singleUseReRolls, the one-drive re-roll buckets, wandering
    apothecaries, plague doctors, leader state.
  - InducementSet: cards (available / active / deactivated), star-player ids, prayers.
  - TeamResult, all of it. PlayerResult: SPP, turns played, serious injury and decay, send-to-box
    fields, defecting, used secret weapon.
  - Game: pass coordinate, defender and thrower ids and actions, last turn mode, setup offense,
    conceded, timeout flags.
  - ActingPlayer: used skills, strength, dodging, hasJumped, wasProne, heldInPlace,
    mustCompleteAction, fellFromRush, forgone.
  - FieldModel: move and pushback squares, track numbers, card effects, trap doors, chomped,
    outOfBounds, ballMoving.
  - Player: permanent skills, used skills, lasting injuries, enhancements by name.
  - Carries Q1.4b (order-sensitive scalar lists) and Q1.6b (`player_at` tie, card deactivation
    order made explicit).
- [x] **R2.2 Event stream.** DONE 2026-12-05. The `GameEvent` stream is compared by the gate, as
  reports are (a bb2016 `heatExhaustion` event fell from 39,407 to 0 with every gate green).
  Carries BACKLOG E6, E7, E14 (all three closed).
  **R2.2a:** `crates/ffb-parity/src/event_compare.rs` pairs event kinds with the Java report id
  each is emitted once per (a `|` entry sums kinds); ffb-parity prints `EVENTS: n/n games
  consistent`, gate.py and view_suite.py count it like REPORTS. **R2.2b:** every kind with a
  same-named report is paired (57 pairs) or recorded in `NOT_PAIRED` as not 1:1 by design
  (block, pushback, secretWeaponBan, animalSavagery, winningsRoll: per action / push / banned
  player / roll / team against Java's coarser report). Each pairing found real gaps, fixed at the
  report site or by bridging the kind from its report (driver `drain_report_events`) and deleting
  the hand-built emits: argueTheCall, skillUse (~20 hand sites; E6), confusionRoll (Take Root had
  none; E14), dodgeRoll (Diving Tackle re-evaluation), right stuff / regeneration / special
  effect / Blitz / pitch invasion, injury (bb2025 apothecary return), scatter (gust, missed pass,
  bomb), scatterPlayer (TTM, Ball & Chain), deviate, Always Hungry / escape, the bb2016 skill
  re-roll events, the `apply` dedup (multiset), bb2016 playerMoved (E7). Event-only kinds with no
  report counterpart (playerMoved, touchdown, mvpRoll, ballPickedUp, ...) are Rust's GUI /
  census channel and are not compared. Smokes 50-80 games each, parity / reports / events equal.
- [x] **R2.3 Step stack.** DONE 2026-12-05. A digest of the step stack (step ids and labels) is
  compared at each decision. It is what makes R4's re-routing visible. Both harnesses write a
  `stack` field per step line (current step, then the stack top first, ids and labels normalised
  to lowercase without `_`); `STACK: n/n games identical` is counted by gate.py / view_suite.py.
  First run found the bb2025 kick-off sequences missing Java's labels, jump and BLITZ_TURN (and
  carrying two APOTHECARY steps Java's bb2025 Kickoff lacks); fixed. Smoke 80/80 on all four
  verdicts. Jar `D:/ffb_star/bin/ffb-ai-r23.jar`.
- [x] **R2.4 The wider verdict in the suites.** **Closed 12-07 23:45 by cert18** (frozen at
  `50706ee0f`): mirror 330 / 330 green with the wider hash, the event stream and the stack
  digest in the verdict, and cross 4,012 and star 4,012 green on the same four verdicts; skill
  116 / 116; the mirror client views 330 / 330 (one cell rechecked after the prayers-as-set
  checker fix: 454 / 454). R2.1–R2.3 are proved by unit tests on the
  hash, the event comparison and the digest; the smoke runs on them. The mirror suite (660
  games) runs on the wider verdict when the user approves a run; every red gets a unit test and
  a fix. Done: mirror green with R2.1–R2.3 in the verdict; cross and star in R8.

## R3 — Reach the unreached

All cert workers run the heuristic agent with no coverage bias and no option switches. Each item
below ends as part of a new cert suite, **"options"** (coverage bias, inducement cash, overtime,
cards, option switches), with the mechanic counted in both engines.

- [x] **R3.1 bb2016 Multiple Block** (closed 12-05 in code; the ledger's count by use comes
  with the next approved run). Done, mirrored in one commit: the offer (both agents, the
  bb2020 slot, canBlockMoreThanOnce); the declaration folds its first target with ONE
  actionRng draw (`RandomAgent::fold_block_target` = `ParityRunner.pickBlockTarget`; the
  heuristic folds the same at both its take sites; ParityRunner's `case MULTIPLE_BLOCK` sends
  bb2016 through `sendBlockAction`), and bb2016 StepInitSelecting dispatches it as BLOCK
  (StepInitSelecting.java:152-160); the second target is draw-free (first sorted candidate
  other than the first defender, `second_multi_block_target` / `sendSecondMultiBlockTarget`,
  the first defender carried by `AgentPrompt::BlockTarget.multi_block_defender_id` / the
  harness's `multiBlockFirstDefenderId`), none deselects. Found on the way: bb2016
  StepInitBlocking had no CLIENT_ACTING_PLAYER deselect arm (Java :120-128 ends the player
  action through the end label; Rust fell to NEXT_STEP) -- ported. Tests: the offer and the
  second pick, the folded dispatch, the prompt and the deselect. Jar
  `D:/ffb_star/bin/ffb-ai-r25.jar`. Gates (fresh seeds): bb2016 amazon_sk / dwarf_sk /
  khemri_sk 30/30 with 4 MULTIPLE_BLOCK declarations, a full two-block one in amazon_sk seed
  1000377 (both blocks at -2 dice, identical); vampire in all three editions, the smoke and
  bb2020 human_sk / bb2025 khemri_sk 40/40, all four verdicts. Left: the Horkon star job.
  Original: the mirrored agent half (offer MULTIPLE_BLOCK on
  `canBlockMoreThanOnce` in `legal_actions/mod.rs` and ParityRunner `computeEligiblePlayers`),
  gates bb2016 amazon_sk / dwarf_sk / khemri_sk and a Horkon star job, skill ledger 411 / 411 by
  use. **Read 12-05 (design, no code yet):** the engine is ported (bb2016 StepEndBlocking
  :127-143 re-pushes Block with MULTI_BLOCK_DEFENDER_ID and clears the defender; StepInitBlocking
  refuses that defender and re-asks with `AgentPrompt::BlockTarget`). Java bb2016 flow:
  ACTING_PLAYER(MULTIPLE_BLOCK) waits in StepInitSelecting, the first target comes as an ordinary
  CLIENT_BLOCK there (like BLOCK), the second as CLIENT_BLOCK at the re-pushed StepInitBlocking.
  Pieces, each mirrored: (1) the offer, client rule `LogicModule.isMultiBlockActionAvailable`
  :302-316 (canBlockMoreThanOnce uncancelled, active, no preventRegularBlockAction, >1 adjacent
  blockable), at the bb2020 MULTIPLE_BLOCK slot; (2) the declaration follow-up: ParityRunner's
  `case MULTIPLE_BLOCK` sends `sendSynchronousMultiBlock` (a bb2020+ command) -- bb2016 must go
  to `sendBlockAction` (heuristicTarget or one actionRng `pickBlockTarget` draw), and the Rust
  random / heuristic agents must fold the same target into `ActivatePlayer(MultipleBlock,
  Some(t))` with the same draw (the heuristic's default arm already gives MULTIPLE_BLOCK one
  untargeted 0.40 candidate on both sides); (3) the second block: ParityRunner's INIT_BLOCKING
  handler falls to UNHANDLED_STEP -> EndTurn, the Rust agents answer BlockTarget with
  EndTurn / EndPlayerAction -- both need the same pick (draw-free proposal: the first
  coordinate-sorted adjacent blockable opponent other than the first defender; the harness
  remembers the first defender, the Rust prompt gains `multi_block_defender_id`), else the
  same deselect. Gate the three bb2016 squads plus the Blood Lust re-block cells (vampire
  bb2016), which share the BlockTarget prompt.
- [x] **R3.2 The other branch of every fixed answer** (all sub-items done 2026-12-05, each under
  `--coverage-bias`; joins the options suite in R3.8) (Q2.9, Q2.6, Q4.1): apothecary use and
  choice; re-roll sources other than the team re-roll (Leader, Mascot, Pro, Consummate, single
  die, in the multi-block dialogs too); declining argue the call; punt to crowd; pick-up choice;
  Kick; Blood Lust; Diving Catch; Piling On / Pile Driver; touchback choice; MVP choice; the
  dump-off with no receiver answered as a real client would (`JAVA_DEFECTS.md:402`). From R4.5:
  Secure the Ball offered by an agent rule (the parked 11-21 client-rule patch is not in the repo;
  both agents already list SECURE_THE_BALL); no ThrowTeamMate declaration on a roster with no
  throwable player (BACKLOG E13, both agents, goldens re-blessed).
  - [x] **R3.2a Branches that exist** (read 2026-12-05 in both agents): under `--coverage-bias`
    (Rust `heuristic_agent::coverage_bias()`, Java `HeuristicDriver.COVERAGE_BIAS`) both sides
    take the new apothecary result, use the apothecary, decline argue the call, pick up, punt to
    the crowd, use Kick, nominate `maxSelects` MVPs, use the inducement / wizard spell and buy
    inducements, cards and prayers. Re-roll offers already name the source (`reRollSourceFor`,
    single-die skill re-rolls). Smoke with the bias on: 15/15 green on the head (seeds
    1000446-1000460), apothecaryChoice and apothecaryRoll fired in both engines.
  - [x] **R3.2b Branches still missing** (read 2026-12-05; each is a sub-item below, all done).
    Leader needs no rule of its own: Java spends it inside the team re-roll path (bb2020
    `RollMechanic.useReRoll` :293-295, bb2016 likewise, when `LeaderState.AVAILABLE`); gate with
    the bias bb2016 / bb2020 / bb2025 human_sk 45/45, the Leader re-roll reported 53 times in all
    15 bb2016 games (the bb2020 / bb2025 human squads carry no Leader). Consummate Professional
    is a single-die skill re-roll (`usesSingleDieSkillReRoll`, R3.2a); the multi-block dice are
    §Q2.6's last-die rule.
  - [x] **R3.2g Re-roll source chosen** -- bb2025 done 2026-12-05. The engine already had the
    plumbing (`Action::UseNamedReRoll` sets `game.command_re_roll_source`, which `use_reroll`
    spends instead of the recorded "TRR"; `use_pro_or_skill_re_roll` rolls Pro), and bb2025's
    DialogReRollPropertiesParameter lists Pro and Mascot like Java's. Under `--coverage-bias`
    both agents answer a dialog listing Pro with the Pro source, else one listing the Team
    Mascot with the Mascot source, draw-free, after the single-die skill check
    (`agent::bias_re_roll_source`, Java RE_ROLL_PROPERTIES arm). Found on the way: bb2025
    StepApothecaryMultiple dropped a regenerated casualty instead of keeping it (RESERVE, no SI,
    NO_APOTHECARY) and applying it with the others (Java :646-650, :388-417), so its
    send-to-box reason / turn / half were never recorded (state hash, khemri_sk seed 1002432);
    ported, test `a_regenerated_casualty_is_still_applied`. Gate with the bias 105/105 (khemri_sk,
    necromantic, undead, vampire, human_sk, orc_sk, imperial_nobility bb2025), Pro / Mascot taken
    in most games; without the bias 105/105 on the same rosters.
    bb2016 / bb2020 done 2026-12-05: Rust showed no DialogReRollParameter there at all (the GUI
    got no re-roll question); `show_re_roll_dialog` now shows Java's (bb2016 RollMechanic
    :219-249, bb2020 :239-269: team / Pro / single-use LORD_OF_CHAOS / skill), and a Pro-only
    offer is raised with `team_re_roll_option: false`, declined draw-free unless the bias takes
    Pro. The bb2016 catch asked only when the catcher could take a TEAM re-roll (a workaround
    from when the helper used the active team); Java :412 asks unconditionally, ported. Two unit
    tests updated to the Java contract (Pro-only offers in every edition). Gates: with the bias
    150/150 + 90/90 (lizardman_sk, necromantic_sk, nippon_sk bb2016; black_orc_sk, dark_elf_sk,
    orc_sk bb2020; human, orc), Pro taken in most games; without the bias 165/165 (vampire,
    renegades, human, Pro squads, amazon). Single-use source done 2026-12-05: Rust's
    `use_reroll` had no Lord of Chaos branch, so a "Lord of Chaos" answer fell into the skill
    branch and the re-roller (not the lord) had no such skill: no re-roll. Ported from bb2016 /
    bb2020 `RollMechanic.useReRoll` (:261/:281, :277-292/:297-312) with
    `AbstractStepWithReRoll.reRollSourceSuccessfully` (:107-127): report the source (roll 0), mark
    the lord's skill used, recount the single-use re-rolls, Loner roll (`use_lord_of_chaos`; the
    >1-lord player choice is unreachable, a star is hired once). Test
    `a_lord_of_chaos_re_roll_spends_the_lords_single_use`. Under the bias both agents take the
    listed single-use source after Pro. Gate with the bias 45/45 (bb2020 chaos v chaos, chaos_dwarf
    v human, chaos v orc, Lord Borak home): the Lord of Chaos re-roll reported in 42 games;
    without the bias 15/15.
    Original text: Java's dialog lists Pro (`isProReRollAvailable`) and
    a single-use source (bb2020 `LORD_OF_CHAOS`, `RollMechanic:245-265`) beside the team
    re-roll; Rust's offer records "TRR" for all of them (`util_server_re_roll.rs:497-503`,
    BACKLOG §H.10) and `Action::UseReRoll` carries no source. Port: the prompt carries the
    options, the answer names the source (`ClientCommandUseReRoll(action, source)`), every
    re-rolling step's `use_reroll` consumes that source. Then both agents take Pro / the
    single-use source under the bias. Leader / Mascot: verify how each edition spends them
    (team-re-roll bucket or own source) as the first step.
  - [x] **R3.2h Secure the Ball** -- done under the bias 2026-12-05: both eligibility lists
    use the client's rule (`LogicModule:332-343`: loose ball, unused, no prevent property, no
    Big Guy keyword, no opponent with tackle zones within two squares of the ball) plus "the walk
    has a first square"; SECURE_THE_BALL is a handled action whose first move is a greedy walk
    to the ball (Rust `secure_the_ball_path`, Java `secureTheBallPath`: closest free neighbour,
    ties by (x, y), up to MA), later prompts as INIT_MOVING. An empty walk had Java deselect at
    phase 2 (no-op) while Rust's EndPlayerAction ran StepEndMoving's Secure the Ball turnover,
    hence the first-square rule. Test `secure_the_ball_path_walks_greedily_to_the_ball`. Gate
    with the bias 120 games, red ranges re-run 75/75 after the rule; pick-ups with
    `secureTheBallUsed` and the "could not secure" turnover fire in nearly every game; smoke
    15/15 without the bias. Default runs keep the on-the-ball rule. Original text: Both harnesses offer it only to a
    player standing on the ball; Java's client offers it when the ball is in play and moving,
    the action is unused, the player is neither a Big Guy nor barred, and no opponent with tackle
    zones is within two squares of the ball (`LogicModule.isSecureTheBallActionAvailable:332-343`).
    Mirrored in both eligible lists, it changes every bb2025 game's action list (re-gate all
    bb2025 cells) and the declaration then needs a movement phase to the ball in both agents.
  - [x] **R3.2i Piling On declined** (2026-12-05). The premise was stale: bb2016 amazon_sk,
    chaos_dwarf_sk and khemri_fumbbl_sk field it (bb2020 Piling On registers no
    canPileOnOpponent, so Java never offers it there). Both agents always used it; under
    `--coverage-bias` both now decline. That reached two Rust bugs in the bb2016 / bb2020
    `StepDropFallingPlayers` hook, both fixed: (1) a declined Piling On still spent a team
    re-roll (Java bb2016 :79-80 `usingPilingOn && (!usesATeamReroll || useReRoll(..))`; test
    `a_declined_piling_on_spends_no_team_re_roll`); (2) the defender's `dropPlayer` parameters
    (Java :104, published before the dialog) were held in a local that the dialog's early
    return dropped, so a ball-carrying defender's ball never bounced, whatever the answer; now
    kept on the step and published first on the answer (test
    `the_defenders_ball_bounces_after_the_piling_on_answer`). Gates: with the bias first 37/45
    red, after both fixes the red ranges 135/135 (seeds 1003706-1003750 × the three squads);
    Piling On declined 28 times in 25 games; without the bias 75/75 (the three squads, vampire,
    renegades bb2016).
  - [x] **R3.2j Dump-off answered as a client would** (2026-12-05; `JAVA_DEFECTS.md:402`). With
    no team-mate in range both agents now throw the client's only move, a Quick Pass at the
    first free in-range square in (x, y) order (`legal_actions::dump_off_empty_square`, Java
    `dumpOffEmptySquare`), instead of the CLIENT_ACTING_PLAYER(null) no client can send; the
    heuristic's no-receiver decline pin is lifted under `--coverage-bias` (both agents), so the
    path is played there and default runs are unchanged. Gate with the bias 135/135 (the nine
    Dump-Off squads, 3 editions); Dump-Off offered in 91 games (the skill counter does not tell
    the no-receiver case apart).
  - [x] **R3.2f Blood Lust: change to the alternate action** (2026-12-05): under
    `--coverage-bias` both agents answer the action-change dialog with change = true. It
    reached two Rust engine bugs, both fixed: (1) a changed action owed the deferred move-stack
    discard, so the path the vampire walked after the change was eaten (Java jumps to the
    failure label and the follow-up Move sequence takes a fresh path): the shared
    BloodLustBehaviour owes it only for a kept action (test
    `a_changed_action_owes_no_move_stack_discard`); (2) bb2025 StepEndBlocking handed the
    blood-lust action to the follow-up Move sequence, Java `:241` passes none. Harness: Java's
    BloodLustBehaviour never hides its dialog, so a changed bb2020 blitz reached INIT_MOVING with
    it set and the runner looped (DIALOG_LOOP_CLEARED, states identical); the runner now clears
    it after answering, like the PILE_DRIVER arm. Red seeds 1000781-1000810 green (bb2025
    15/15, bb2020 15/15); fresh gate with the bias 90/90 (vampire, renegades × 3); without the
    bias 135/135 (vampire, renegades, human × 3). (Touchback: the heuristic already scores the receiver, `heuristic.touchback`; the
    random rule picks nearest to the centre; no fixed answer left.)
  - [x] **R3.2e Pile Driver declined** (2026-12-05): under `--coverage-bias` both agents answer
    the Pile Driver dialog with no player (zero draws), so StepEndBlocking `:81` sets
    usePileDriver = false and pushes no foul. The bias is read once per process
    (`FFB_COVERAGE_BIAS`), so the gate is the check for this agent-only rule. Gate 60/60 (khemri_sk,
    nippon_sk, slann_sk bb2020; black_orc_sk, ogre_sk, old_world_alliance_treeman_sk bb2025);
    the skill counter has Pile Driver in 44 games and no Pile Driver foul was reported.
  - [x] **R3.2d Diving Catch** (2026-12-05): under `--coverage-bias` both agents declare the
    first eligible diver (player-nr order in both engines) and pick the first when two divers
    remain. The engine's CLIENT_PLAYER_CHOICE handler in bb2020 / bb2025 StepCatchScatterThrowIn
    is now Java's `:143-164`: every selected id is added, and when both teams declare the ACTING
    team controls (`:158`; Rust kept home). Found on the way: the bb2020 / bb2025 Hail Mary hook
    (PassBehaviour) reported each roll but emitted no `GameEvent::PassRoll` (EVENTS red elf_sk
    bb2025 seed 1000620); fixed like bb2016's hook. Tests
    `diving_catch_both_teams_declare_acting_team_controls` (×2),
    `every_rolled_hmp_die_emits_a_pass_roll_event`. Gate with the bias on: 80/80 (slann × 3,
    elf_sk, slann_sk, halfling_sk, elf bb2020 / bb2025), Diving Catch fired in 15 games in all
    three editions; seed 1000620 green. Left open: the bb2016 step shows no DIVING_CATCH
    dialog to the GUI (Java `:329-333` `showDialog`), R5.2.
  - [x] **R3.2c E13** (2026-12-05): both heuristics drop a Throw / Kick Team-Mate from a
    player's live actions when the contract's target pick has nobody (standing, adjacent,
    `canBeThrown`): Rust `has_team_mate_to_throw`, Java `eligibleFor` over the new
    `throwTeamMateTargets`. Test `throw_team_mate_needs_an_adjacent_throwable_team_mate`. Gate 120/120
    (chaos_pact, ogre, wood_elf, halfling × 3 editions, 10 fresh seeds each, steps, reports,
    events, stack identical); throwTeamMateRoll still fires in chaos_pact / ogre / halfling in all
    three editions; wood_elf has none (nothing throwable).
- [x] **R3.3 Kick-off placements and non-regular turns** (Q2.4; all sub-items a-g done
  2026-12-05, each under `--coverage-bias`; joins the options suite in R3.8): Quick Snap, Solid Defence, High
  Kick, Perfect Defence, Charge, and real movement in Blitz! / Pass Block / Kick-off Return turns
  (today: one player activated, then deselected). Live stub *(verify)*:
  `step/bb2025/kickoff/step_apply_kickoff_result.rs:38-64` has no player-choice dialogs. Both
  harnesses must re-place each selected player before END_TURN (an earlier attempt stalled Rust
  on a boxed line-of-scrimmage player).
  Verified 2026-12-05: the step is ported with its dialogs (Charge / Solid Defence player
  choice, Quick Snap placements, High Kick); the "not ported" header of
  `step_apply_kickoff_result.rs` is stale. What is missing is in the agents.
  - [x] **R3.3a Charge! chosen** (2026-12-05): under `--coverage-bias` both agents select the
    dialog's `maxSelects` players, first in list order (StepApplyKickoffResult :686-695), zero
    draws; default stays "nobody". Gate with the bias 75/75 (human, orc, elf, dwarf, skaven
    bb2025, 15 fresh seeds each); Charge with chosen players reached in about 20 games
    (blitzRoll after kickoffResult Charge). The kick-off Blitz turn then ends without an
    activation in the sampled game: that is R3.3c.
  - [x] **R3.3b Solid Defence chosen** (2026-12-05): under `--coverage-bias` both agents pick
    the dialog's `maxSelects` players (list order), remember their squares, set each up again on
    its square once it is in the box (CLIENT_SETUP_PLAYER, coach's view) and then end the turn
    (Rust `solid_defence_squares`, Java `solidDefenceSquares`). Java's handleSolidDefense never
    hides the choice dialog; the harness re-answered it, re-recorded the box squares and hit
    max_iterations, so it now clears the answered dialog like a client. The Rust step needed no
    change. Gate with the bias 90/90 bb2025 (red ranges re-run green, Solid Defence played in 18
    games) and 45/45 bb2020 (no choice dialog there); smoke 15/15.
  - [x] **R3.3c Movement in kick-off Blitz! / Charge / Quick Snap / Kick-off Return turns.**
    Blitz! / Charge (TurnMode BLITZ) done 2026-12-05: the contract's two turn guards (`turn < 1`
    ends the turn; a non-REGULAR mode allows one activation, deselected at phase 2) closed every
    kick-off Blitz turn. Under `--coverage-bias` both are lifted for BLITZ in ParityRunner's
    INIT_SELECTING arm (both phases), the Rust random agent and both heuristic copies
    (`agent::kickoff_blitz_open`); the Rust runner logs turn-0 activations then, as Java does.
    Default runs keep the guards. The played turns reached three engine bugs, fixed: bb2016
    StepBlitzTurn re-pushed itself without its BLITZ_TURN label (Java :108); StepEndMoving in all
    three editions passed its field where Java passes the literal `endPlayerAction = true`
    (bb2020 :176/:220, bb2025 :231/:287, bb2016 :159/:186), so a turnover hid the activation from
    StepInitFeeding's Blitz! count (test `end_turn_alone_pushes_end_player_action_true`). Gate
    with the bias 135/135 (human, orc, elf × 3 editions); activation counts reported in 5 bb2020
    games; without the bias 135/135 (vampire, renegades, human × 3). Kick-off Return played too
    (2026-12-05): under the bias the `turn < 1` guard and the phase-2 deselect are lifted for
    TurnMode KICKOFF_RETURN as well (`agent::kickoff_window_played`, Java
    `kickoffWindowPlayed`); the window keeps its single activation. Gate with the bias 135/135
    (amazon, lizardman bb2020 / bb2025, high_elf_sk, khemri_sk, lizardman_sk, human, orc bb2016),
    windows played in most bb2020 / bb2025 games; smoke 15/15. Pass Block window played
    (2026-12-05): under the bias `kickoff_window_played` covers TurnMode PASS_BLOCK too (both
    phase-1 guards and the phase-2 / Move-prompt deselect of the heuristic, Java INIT_SELECTING
    both phases); the window keeps its single activation and the mover walks the squares the
    engine publishes (Java `UtilServerPlayerMove` :110-114). The random contract keeps its
    INIT_MOVING deselect on both sides. No engine change. Gate with the bias 135/135 (Pass Block
    / On the Ball squads: necromantic_sk, khemri_fumbbl_sk, human_sk bb2016; ogre_sk, gnome_sk,
    amazon bb2020; norse_sk, halfling_sk, amazon bb2025): 129 windows, a mover moved in 81 of
    them (54 games); smoke without the bias 15/15.
    Found on the way: R3.3d's Quick Snap rule hung bb2016 (its Quick Snap takes no one-square
    command; NO_PROGRESS khemri_sk seed 1001997); the rule is bb2020 / bb2025 only now, bb2016
    Quick Snap is R3.3e.
  - [x] **R3.3g bb2016 Perfect Defence / bb2020 Solid Defence played** (2026-12-05): both
    re-set-up turns (TurnMode PERFECT_DEFENCE / SOLID_DEFENCE, no choice dialog in these
    editions) ended with the setup untouched. Under `--coverage-bias` both agents now move one
    active player off the line of scrimmage one square, to the first free square in (x, y) order
    that stays in his setup half and wide-zone band, so `checkSetup` keeps passing (Rust
    `defence_reset_move`, Java `defenceResetMove`), then end the turn; the bb2025 Solid Defence
    arm (R3.3b) is bb2025-only now. No engine change (bb2016 :154-158, bb2020 :188-190 place the
    player). Test `defence_reset_move_keeps_the_setup_legal`. Gate with the bias 90/90 (human,
    orc, elf bb2016 / bb2020); traced moves: Perfect Defence in 8 of 15 bb2016 elf games, Solid
    Defence in 3 of 6 bb2020 elf; smoke without the bias 15/15.
  - [x] **R3.3e bb2016 Quick Snap** (2026-12-05): the Rust bb2016 StepApplyKickoffResult ignored
    CLIENT_SETUP_PLAYER (a comment where Java :154-158 places the player and SKIP_STEPs), so a
    Quick Snap / Perfect Defence move was dropped -- the GUI path too. Ported (test
    `quick_snap_setup_player_moves_and_keeps_waiting`); the agents' Quick Snap rule is on in
    bb2016 again. Gate with the bias 90/90 bb2016 (human, orc, elf, skaven, khemri_sk,
    high_elf_sk; Quick Snap in 23 games), the stalled khemri_sk range 45/45.
  - [x] **R3.3f High Kick played** (2026-12-05): under `--coverage-bias` both agents move the
    first active on-pitch player (roster order) onto the ball's square when it is free
    (CLIENT_SETUP_PLAYER; Rust `high_kick_move`, Java `highKickMove`), then end the turn. No
    engine change. Gate with the bias 135/135 (human, orc, elf × 3 editions), High Kick in about
    34 games.
  - [x] **R3.3d Quick Snap played** (2026-12-05): under `--coverage-bias` both agents move the
    first active on-pitch player (roster order) one square, to the first free (x, y) square in
    his own half (Rust `random_agent::quick_snap_move`, Java `quickSnapMove`), until the step ends
    it. The move handling in bb2025 and bb2020 StepApplyKickoffResult was a reduced port, now
    Java's `handleQuickSnap` 1:1 (bb2025 :577-677, bb2020 :548-640): same-square and
    occupied-square waits, the step re-pushed under TRAP_DOOR + APOTHECARY(TRAP_DOOR) with
    PLAYER_ENTERING_SQUARE, both ActivationsExhausted reports (also on the no-active branch); the
    ActivationsCount report had amount and available swapped in both editions. Tests
    `quick_snap_move_pushes_trap_door_and_re_enters`, the bb2020 exhausted test extended. Gates
    with the bias: bb2025 90/90 (human, orc, elf, dwarf, skaven, lizardman; Quick Snap moved in
    about 20), bb2020 60/60 (human, orc, elf, skaven); without the bias 90/90 (human, vampire,
    renegades × bb2025 / bb2020).
- [x] **R3.4 Bought inducements in a suite** (closed 12-09 with R3.4f; Q2.8, Q2.2, Q2.3, Q2.10; a-e closed 2026-12-05, f
  moved to the options work of R3.6 / R3.8): stars, star pairs, more
  than one hire per team, mercenaries and their extra skills, infamous staff, wizard, bribes,
  Igor, Mortuary Assistant, Master Chef, Weather Mage, Riotous Rookies, biased ref, mascot,
  `USE_PREDEFINED_INDUCEMENTS`, BIG_GUY mercenary cap, full roster, overspend,
  `ALLOW_STAR_ON_BOTH_TEAMS`. Not ported *(verify)*: `step/mixed/StepWeatherMage`,
  `inducement/InducementDuration`; the bb2016 double-hire quirk is a `JAVA_DEFECTS` candidate.
  Verified 2026-12-05: both are ported (`step/mixed/inducements/step_weather_mage.rs`,
  `InducementDuration` in `ffb-model`); the audit note is stale. Already in place from §Q2.8
  parts 1-7 (HARDENING_BACKLOG :272-289): under `--coverage-bias` + `FFB_INDUCEMENT_CASH` both
  agents buy one of each COVERAGE_INDUCEMENTS type (prayers, Throw a Rock, Weather Mage, wizard,
  Master Chef, bribes, Babes, extra training, wandering apothecaries, part-time coach, temp
  cheerleader, mascot, biased ref, Bugman's, Mortuary Assistant, Plague Doctor) and hire one star
  and one mercenary. Left from Q2.8: star pairs, more than one hire per team, infamous staff.
  - [x] **R3.4a Mercenary extra skill** (2026-12-05): the coverage mercenary now takes an extra
    skill the client's table offers (`MercenaryTable` :31-40: a normal-roll category, not on the
    position): the first of Block / Dodge / Guard / Accurate that qualifies, when
    INDUCEMENT_MERCENARIES_SKILL_COST still fits (Rust `coverage_merc_skill`, Java
    `coverageMercSkill`); the engine already charged and added it (`addMercenaries` :403-407).
    Test `coverage_merc_skill_is_offered_by_the_mercenary_table`. Gate `FFB_INDUCEMENT_CASH=600000
    --coverage-bias 1` 60/60 (human v orc, dwarf v elf bb2025; human v orc, skaven v dwarf bb2020
    / bb2016); traced: Block / Guard mercenaries in bb2020 and bb2016 (the bb2025 picks were a
    goblin and a halfling, whose Agility pick Dodge they already have).
  - [x] **R3.4b Star pairs** (2026-12-05): after the single star both agents hire one pair
    together, the client's rule (`StarPlayerTableModel` :75-98: both rows, summed gold within the
    gold left, more than one free slot, room under INDUCEMENT_STARS_MAX, a pair counting once;
    Rust `coverage_hires`, Java `coverageHires`). The hire gate now offers both halves of a pair
    whose positions name each other (`stars.rs offered_stars`; only bb2020's Grak & Crumbleberry
    and Swift Twins do; bb2025's catalogue pairs name no partner and stay out). Tests
    `a_star_pair_is_hired_together_after_the_single_star`, `offer_stars_adds_...` extended.
    Traced: Grak & Crumbleberry hired by both dark_elf and black_orc bb2020. The 1M-gold gate
    reached two engine bugs, both fixed: (1) bb2025 StepPickUp asked through the acting-player
    overload, so under Secure the Ball (skill re-roll skipped, Java :251) the thrower's Sure Hands
    raised an offer with no team re-roll left; Java :256 uses the PLAYER overload (test
    `secure_the_ball_with_sure_hands_and_no_team_re_roll_asks_nothing`; human v orc bb2025 seed
    1004056, two extra sampler draws); (2) bb2016 DauntlessBehaviour treated a used Dauntless as
    gone, so the Frenzy second block skipped its roll; Java :54 `UtilCards.hasSkill(actingPlayer,
    skill)` ignores usage (test `a_used_dauntless_still_rolls_on_the_second_block`; skaven v
    dwarf bb2016 seed 1004202). Gates `FFB_INDUCEMENT_CASH=1000000 --coverage-bias 1`: bb2020 pair
    cells 50/50, bb2025 human v orc 10/10 (red range re-run 10/10), others 50/50; bb2016 red range
    10/10; without the bias 105/105 (bb2025 orc, human; bb2016 dwarf, skaven v dwarf, vampire,
    renegades, norse). A first "flaky" reading of seed 1004056 was refuted: the direct runs lacked
    gate.py's `--heur-scale 1.0`; with it the red was deterministic.
  - [x] **R3.4c More than one hire per team** (2026-12-05): after the single star and the pair,
    a second single star while INDUCEMENT_STARS_MAX has room (a pair counts once); then up to
    two mercenaries, the second of another position and no Big Guy (the client's big-guy cap on
    its rows is never in question), each within the gold, a free slot and
    INDUCEMENT_MERCENARIES_MAX, each with the R3.4a skill rule. Both agents (Rust
    `coverage_hires`, Java `coverageHires`); tests `hires_stars_then_mercenaries_by_position_id`,
    `away_reads_the_star_list_from_its_end` updated. Gate `FFB_INDUCEMENT_CASH=1000000
    --coverage-bias 1` 90/90 (3 cells × 3 editions, fresh seeds); traced: two stars and two
    skilled mercenaries per team in bb2016 (human, orc) and bb2025 (orc).
  - [x] **R3.4d Infamous Coaching Staff** (2026-12-05). Data: `gen_java_parity_data.py` writes
    `data/infamous_staff/<edition>.json` (per squad, the roster's undrafted staff as roster JSON +
    Java roster XML, from the same `position_xml_lines` the roster files use; `--check` covers
    it); the hire gate splices them into both engines' rosters next to the stars (bb2020 /
    bb2025 only: Java's bb2016 buy step hires no staff). Engine: the buy prompts list the staff
    (`offered_staff`, Java `InfamousStaffTableModel`: INFAMOUS_STAFF positions by cost, shown with
    INDUCEMENT_STAFF_MAX > 0); bb2020 `StepBuyCardsAndInducements` never hired staff from the
    action and looked staff up in the static roster's `positions` (staff live apart): now Java
    :166-171 order (stars, staff, mercenaries) on the team's own roster (:565/:580). Agents: one
    staff member by position id (away from the end) within the gold the hires left, then the
    STAFF inducement entry (`getSelectedInducements` :430-435); Rust `coverage_staff`, Java
    `coverageStaff`. The gate reached one engine bug and two comparator gaps, all fixed: (1)
    bb2025 `re_roll_offer` raised nothing for a Team Mascot alone; Java :255-282 lists MASCOT (an
    actual re-roll) when `isMascotAvailable`, which uses a dummy team re-roll amount (test
    `a_mascot_alone_raises_the_re_roll_offer`; human v norse bb2025 seed 1004379, 9/10 red);
    (2) `report_compare::normalise_id` knew `S<n>` / `M<n>` hired ids but not staff `I<n>`, nor a
    raised hired player `M1R1` (tests extended). Tests `one_infamous_staff_member_is_hired_by_
    position_id`, `offer_stars_adds_...` extended. Gates `FFB_INDUCEMENT_CASH=1000000
    --coverage-bias 1`: red ranges re-run 10/10 + 150/150 + 10/10, fresh 60/60 (norse, nurgle,
    high_elf, wood_elf, halfling cells bb2020 / bb2025); staff act in 17 games' reports; without
    the bias 45/45.
  - [x] **R3.4e The special-rule inducements** (closed 2026-12-05, e1-e5 below): appending
    `igor`, `briberyAndCorruption`, `riotousRookies` to COVERAGE_INDUCEMENTS (both lists, last)
    and gating with `FFB_INDUCEMENT_CASH=2000000 --coverage-bias 1` gave: bb2016 vampire v
    necromantic 7/10 and undead v goblin 9/10 with `UNHANDLED_DIALOG: USE_IGOR` and
    `UNHANDLED_STEP: APOTHECARY` in ParityRunner (Igor needs a harness arm on both sides, then the
    engine path); bb2020 / bb2025 goblin v snotling 0/10 with `UNHANDLED_STEP: SWARMING` (more
    reserves after Riotous Rookies make Swarming reachable where the harness has no step arm);
    underworld v ogre 0/10 in both editions, parting at step 0 (the rookies' setup). Work order:
    Igor (dialog + apothecary arms, then reds), Riotous Rookies (setup of the added linemen in
    both canonical setups, the Swarming arm), Bribery and Corruption (argue re-roll). The list
    change was reverted to keep the head green. Then the options suite's inducement cells (R3.8).
    - [x] **R3.4e1 bb2016 Igor** (2026-12-05): the Rust bb2016 StepApothecary never raised the
      Igor offer after a failed Regeneration ("no parity team carries an Igor"): ported Java
      :245-255 (DialogUseIgorParameter unless a star, WAIT_FOR_IGOR_USE), the CLIENT_USE_INDUCEMENT
      answer :125-137 (USE_IGOR when it names the defender, else DO_NOT_USE_IGOR) and the missing
      ReportInducement + curePoison of the USE_IGOR branch :226-238. Prompt
      `RegenerationReRolls` (one player); the agents use it under the bias, decline otherwise
      (Rust random agent, ParityRunner's new USE_IGOR arm). `igor` joins COVERAGE_INDUCEMENTS
      (both lists, last). Test `a_failed_regeneration_offers_the_igor_and_its_answer_is_applied`.
      Gates `FFB_INDUCEMENT_CASH=2000000 --coverage-bias 1`: the red seeds 40/40, fresh 45/45
      (necromantic, undead, vampire bb2016); the Igor used in 11 of 40 games; without the bias
      30/30. Next: bb2020's Mortuary Assistant / Plague Doctor offer (bb2020 StepApothecary
      :232-275 differs: any REGENERATION type by priority, mercenaries excluded, the Plague
      Doctor count, DialogUseMortuaryAssistantParameter), then Riotous Rookies, Bribery and
      Corruption.
    - [x] **R3.4e2 bb2020 Mortuary Assistant / Plague Doctor** (2026-12-05): the bb2020
      StepApothecary offer and answer ported like R3.4e1 but to bb2020's Java (:260-270 any
      REGENERATION inducement, not for a star or a mercenary, DialogUseMortuaryAssistantParameter;
      :238-252 the lowest-priority type, ReportInducement, curePoison, the Plague Doctor count);
      ParityRunner gains a USE_MORTUARY_ASSISTANT arm; the random agent keys its use on the open
      dialog (Igor / Mortuary Assistant), so the multi-block dialogs stay declined. The 2M-gold gate
      reached two more bugs, fixed in all three editions' apothecary steps: (1) `Action::
      UseApothecary` carries no apothecary type and the steps took TEAM, where Java takes the
      command's type and the harness sends the dialog's first one: a mercenary (WANDERING only)
      spent a team apothecary (`dialog_apothecary_type`; vampire v necromantic seed 1004696, test
      `a_mercenary_spends_the_wandering_apothecary`); (2) Java `useApo` (bb2020 :285-292, bb2025
      :449-459) also spends a use of the Plague Doctor inducement on a PLAGUE apothecary
      (`use_apo`; nurgle v human seed 1004691, test `a_plague_apothecary_spends_the_plague_doctor_
      inducement`). Test `a_failed_regeneration_offers_the_mortuary_assistant`. Gates
      `FFB_INDUCEMENT_CASH=2000000 --coverage-bias 1`: red ranges 135/135, fresh bb2020 30/30,
      bb2016 15/15; bb2025 at 1M 45/45; without the bias 60/60.
    - [x] **R3.4e3 bb2025 at 2M gold** (2026-12-05): bb2025 nurgle v human 13/15, vampire v
      necromantic 11/15, undead v nurgle 4/15 all came from one gap: bb2025 StepApothecary's
      pre-regeneration block offers the team's REGENERATION inducement before the team re-roll
      (Java :286-292, DialogUseInducementParameter, WAIT_FOR_IGOR_USE) and applies the
      CLIENT_USE_INDUCEMENT answer inline (:155-189: spend, Plague Doctor apothecary, ReportInducement
      value 1, Regeneration again, DO_REQUEST / NO_APOTHECARY on failure); Rust had neither.
      Ported (`regeneration_inducement_type`; `Action::Acknowledge` is the null-type decline,
      the existing USE_INDUCEMENT agent arms answer it). Test `a_failed_regeneration_offers_the_
      regeneration_inducement`. Gates with 2M gold and the bias: red ranges 135/135 (the step-0
      seed included), fresh 45/45; without the bias 30/30.
    - [x] **R3.4e4 Bribery and Corruption** (2026-12-05): `briberyAndCorruption` joins
      COVERAGE_INDUCEMENTS (both lists, after `igor`). Gate 2M gold + bias: goblin v snotling,
      underworld v orc bb2020 / bb2025 59/60, the red one a bias path: bb2025 StepApothecary
      re-rolls a failed Regeneration only for a TEAM_RE_ROLL answer (Java :193); a Mascot answer
      (the bias takes the dialog's Mascot) passes, where Rust spent the Mascot (test
      `a_mascot_answer_does_not_re_roll_regeneration`; underworld v orc seed 1005050, re-run
      15/15). The re-roll is granted in every game (`briberyAndCorruptionReRoll ADDED`); using it
      needs an Argue the Call, which the bias declines (§Q2.3) -- the default runs argue but buy
      nothing, so the use stays for the options suite with the default argue (R3.8).
    - [x] **R3.4e5 Riotous Rookies** (2026-12-05). The probe's "no SWARMING arm" was a misread:
      ParityRunner's SWARMING arm places the swarmers and its UNHANDLED_STEP default then ends
      the turn by design. The step-0 split was an engine bug, fixed: Java `riotousPlayer`
      (StepRiotousRookies :73-74) rolls `rollGender()` (a d4) per rookie and Rust rolled nothing,
      shifting every later die; the fallback name is Java's `RiotousRookie #<n>` (test
      `each_rookie_rolls_a_gender`); `normalise_id` learned the `Riotous<n>` suffix. With
      `riotousRookies` in both purchase lists (2M gold + bias): underworld v ogre, goblin v
      snotling red ranges 20/20; fresh ogre v underworld bb2025, underworld v ogre and snotling v
      goblin bb2020, goblin v orc bb2016 60/60; but bb2025 snotling v goblin 12/15 (seeds
      1005071 activation choice at report 65, 1005072 a bomb catch vs a spell effect), so the
      list entry is reverted until those are root-caused (next step); without the bias 30/30.
      Second engine bug, fixed: the hand-built rookie lacked its position's keywords (Java
      `updatePosition`), so the bb2025 Swarming rule (LINEMAN keyword) skipped a rookie Java set
      up (seed 1005071, h16); now `Player::from_position` (test assertion `is_lineman`); the red
      range 15/15. A fresh gate with the entry then gave 87/90: bb2025 goblin v snotling seed
      1005201 (the goblin star S1's GFI in Java, a different move in Rust at report 402) and two
      event-count-only differences (`scatterPlayer` 15 vs 16, bb2020 ogre v goblin seed 1005246;
      bb2025 snotling v goblin). **Closed `7d5b1d757`:** seed 1005201 was a foul by a goblin
      Looney whose Dirty Player came from the Intensive Training prayer. Java bb2016 / bb2025
      DirtyPlayer register a STATIC +1 (`bb2025/DirtyPlayer.java:29,35`), only bb2020 is variable;
      the bb2025 class has no default value, so the granted skill carries "0" and Rust's variable
      modifier added 0 (injury 9 Badly Hurt for a Stunty rookie, where Java has 10 and rolls the
      casualty). Both factories now variable for bb2020 only (tests
      `find_injury_modifiers_dirty_player_is_static_in_bb2025`,
      `find_armor_modifiers_dirty_player_is_static_in_bb2025`; the older bb2020 test now builds a
      bb2020 game). The `scatterPlayer` count: StepMoveBallAndChain (mixed and bb2016) reports the
      scatter before the in-bounds check, and the crowd-push GOTO dropped its event (tests
      `off_pitch_scatter_keeps_its_scatter_event`, `off_the_pitch_is_a_crowd_push` extended).
      `riotousRookies` is back in both purchase lists. Gates (jar r60, 2M gold + bias): both red
      seeds green; fresh 90/90 (snotling v goblin, goblin v snotling, underworld v ogre bb2025;
      ogre v goblin, underworld v snotling, goblin v ogre bb2020), rookies hired in 71 of 90;
      smoke without the bias 75/75 (human, goblin bb2025; goblin bb2020; goblin, human bb2016).
  - [x] **R3.4f The inducement options** (**closed 12-09:** usePredefinedInducements,
    allowStarOnBothTeams and allowStaffOnBothTeams are options-suite cells, green in cert21 /
    cert22 and on the head. The BIG_GUY mercenary cap, the full roster and overspending are rules
    of Java's client buy dialog -- `MercenaryTableModel` (BIG_GUY), the free slots, the gold left
    -- not of the server: StepBuyInducements / StepBuyCardsAndInducements take what the client
    sends, so there is no server branch to gate; both agents obey the client's rules (R3.4a-c).)
    (split 2026-12-05 from the R3.4 list): the
    `USE_PREDEFINED_INDUCEMENTS`, BIG_GUY mercenary cap, full roster, overspend and
    `ALLOW_STAR_ON_BOTH_TEAMS` cells are game-option variations. They belong to the options suite
    with R3.6, so they are worked there and gated in R3.8.
    2026-12-05 `4c86ebb52`: `usePredefinedInducements` bb2016 was red. Rust returned early under
    the option, while Java StepBuyInducements :160-190 skips only the minimum-gold check and still
    asks for the dialog. Fixed with test `predefined_inducements_still_ask_for_the_buy_dialog`;
    the red seeds 1006416-1006420 are now 5/5. Left for R3.8: the BIG_GUY cap, full roster,
    overspend and star-on-both-teams cells.
- [x] **R3.5 Cards** (closed 2026-12-05, a-f below; Q3.3a, Q3.3b; JD-003 stands): bb2016 card effects (`inducement/bb2016/
  Cards` is 96 lines against 266), buy, draw over the declaration order, play, deactivate, a
  `FFB_CARDS` harness switch, cards in the hash. Stubs *(verify)*:
  `step/bb2020/start/step_buy_cards_and_inducements.rs:189,394`,
  `step/bb2016/step_init_inducement.rs:143`, `step/bb2020/inducements/step_init_inducement.rs:81`.
  Verified 2026-12-05: Java bb2020 `Cards` is an empty set (`inducement/bb2020/Cards.java`, 17
  lines), so the bb2020 stubs are Java-faithful; the work is bb2016. Present already: the 24
  cards' names / targets / durations, `java_card_enhancements` + `java_add_card` (activation
  skills, properties, stat modifiers), the card roll modifiers (`card_roll_modifiers.rs`), the 8
  handlers, StepPlayCard, `util_server_cards`. Split (HARDENING Q3.3a survey, JD-003 decision):
  - [x] **R3.5a Card model** (2026-12-05): `Card` gains Java's short name, type, phases and
    description (`inducement/Card.java` fields, serde-defaulted for the replay JSON); the 24
    bb2016 cards carry their constructor arguments in declaration order, and Gikta's Strength
    of da Bear is now `remainsInPlay` (Rust had false). Tests `only_gikta_remains_in_play`,
    `types_phases_short_names_and_descriptions_match_java` (phase census 8/9/6/4/2/1). Smoke
    15/15.
  - [x] **R3.5b Playable cards** (2026-12-05): the live bb2016 StepInitInducement ports Java
    :128-187: `findPlayableCards` before `findUseableInducements` (a TURN card, or one with an
    allowed player, offered when one of its phases is the window, END_OF_OWN_TURN not after a
    touchdown / end of half); the dialog and `AgentPrompt::UseInducement` carry the `cards`;
    CLIENT_USE_INDUCEMENT's card (`Action::UseInducement { card_id }`) pushes the Card sequence
    and leaves with END_INDUCEMENT_PHASE false. Agents still decline cards (R3.5d). Tests
    `an_available_card_is_offered_in_its_phase_only`, `a_chosen_card_pushes_the_card_sequence`.
    Smoke 20/20.
  - [x] **R3.5c Activation and deactivation** (2026-12-05): `activate_card` goes through
    `java_add_card` (FieldModel.addCard + the activation enhancements); `deactivate_card` adds
    ReportCardDeactivated (Java :107) and calls the new `java_keep_deactivated_card` (Java's
    `addEnhancement` no-op while the card's source is active: Gikta keeps +1 ST) or
    `java_remove_card` (the enhancements removed). Lucky Charm is used up by the card named by
    the property's source (`Player::get_source`, Java InjuryResult :187-189), in both InjuryResult
    copies; Rust found it through a handler and Lucky Charm has none. Duration expiry already
    ran through `deactivate_cards`. Tests `a_played_card_grants_its_skills_and_deactivation_
    removes_them`, `gikta_keeps_its_card_and_its_strength_after_deactivation`,
    `lucky_charm_is_used_up_by_the_first_armour_break`. Smoke 20/20.
  - [x] **R3.5d Harness fixed hands** (2026-12-05; all 24 cards green): `FFB_CARDS=<home
    cards>;<away cards>` hands each team its cards before
    the start sequence in both harnesses (`HeadlessGameSetup.create`, runner `fixed_card_hands`
    + `GameState::new_full_pregame_prepared`; disjoint hands, Java's own-team lookup asks the
    home set first). Agents: the first playable card by name when no inducement is picked; the
    CARD / BLOCK player choices take the min-(x,y) candidate, zero draws (random_agent.rs,
    ParityRunner). bb2016 StepBuyCards reports `getAllCards()` and their cost. Engine bugs the
    card gates reached, all fixed 1:1 with tests: (1) Lucky Charm in
    `UtilServerInjury.handleInjury` :88-92 (PRONE, card used up; the deactivation waits for the
    injury report since `handle_injury` reads an immutable game) -- `lucky_charm_turns_a_broken_
    armour_into_prone_and_is_used_up`; (2) bb2016 StepEndTurn deactivated the turn / drive cards
    after the Secret Weapon send-off, Java :359-365 before it -- `drive_cards_are_deactivated_
    before_the_secret_weapon_ban`; (3) the card effects (Witch's Brew, Distract, Illegal
    Substitution) skipped `FieldModel.addCardEffect`'s temporary skills (new
    `java_remove_card_effect`) -- `activate_roll_3_gives_sedative` extended; (4) Custard Pie's
    `allowsPlayer` checked the target's own team, Java the card owner's --
    `the_target_must_stand_next_to_the_card_owners_player`. Gates (jar r61): red seeds re-run
    green; fresh 11 pairs x 5 bb2016 match-ups 55/55, 22 cards played in every game of their
    pair (Force Shield 3/5: needs the ball carrier), Lucky Charm 6/6 earlier; smoke 20/20.
    Illegal Substitution (closing commit): StepPlayCard ports Java :116-137 -- CLIENT_SETUP_PLAYER
    (`Action::PlacePlayer`) only remembers player and square, CLIENT_END_TURN gives the player
    ILLEGALLY_SUBSTITUTED and sets him up (`UtilServerSetup.setupPlayer`), REGULAR again; the
    wait raises `AgentPrompt::IllegalSubstitution`; both agents set up the first acting-team
    RESERVE (roster order) on the first free square of the own end zone (y order), then end the
    turn (`illegal_substitution_setup`, ParityRunner PLAY_CARD arm). Test `illegal_substitution_
    sets_up_the_reserve_at_the_end_of_the_turn`. Gate (jar r62) "Illegal Substitution;Rabbit's
    Foot" bb2016 human + orc 10/10 (substitute placed, effect in the state); smoke 20/20.
    Left for later: the Poisoned card effect (non-card path) still uses the plain
    `field_model.add_card_effect` (Java also creates the "Poisoned" source key).
  - [x] **R3.5e Buy and draw** (2026-12-05): `CardDeck` ports Java's type check in `add` and
    `build` (the ruleset's cards of the type, declaration order per JD-003, minus the cards a
    team holds); bb2016 StepBuyCards ports the purchase (:121-145): decks rebuilt each pass, the
    persistent minimum price over non-empty decks, CLIENT_BUY_CARD(type) deducts the price and
    draws `die(deckSize) - 1`, the open dialog raised again. Agents, opt-in `FFB_BUY_CARDS`: a
    team holding no card that can afford a Magic Item buys one (random_agent.rs, ParityRunner
    BUY_CARDS arm). Tests `build_takes_the_type_and_leaves_out_the_held_cards`,
    `buying_a_card_deducts_its_price_and_draws_from_the_deck`. Gate per the JD-003 decision,
    up to the draw (`scripts/card_buy_prefix.py`): `FFB_BUY_CARDS=1 FFB_INDUCEMENT_CASH=200000`
    bb2016 human + dwarf, 10/10 games bought on both sides with identical reports up to the last
    cardsBought (the games then part on the drawn card, as expected); default smoke 20/20.
  - [x] **R3.5f Cards in the state hash** (closed 2026-12-05, no change): already done by R2.1d
    -- `state_hash.rs` `card_part` (available / active / deactivated cards per team) and the
    per-player cards + card effects, byte-identical with `ParityRunner.cardPart`, test
    `cards_stars_and_prayers_are_part_of_the_state`; the R3.5d card gates compared them in every
    step (the Witch's Brew Sedative and Custard Pie reds were found through them).
- [x] **R3.6 Game options and endings** (closed 2026-12-05, a-e below; Q3.1, Q3.8): overtime, golden goal, penalty shoot-out,
  concession, timeout and illegal procedure, `ASK_FOR_KICK_AFTER_ROLL`, `ALLOW_KTM_REROLL`,
  `EXTRA_MVP`, petty cash that transfers gold, end-game steps (winnings, fan factor, player loss)
  in the hash via R2.1. Split 2026-12-05:
  - [x] **R3.6a Any option in both engines** (`3b71a9324`, `a027c3e6f`): `FFB_GAME_OPTIONS=
    <name>=<value>,...` (HeadlessGameSetup.create via GameOptionIdFactory + setValue; runner
    `game_option_overrides`). `scripts/options_gate.py` flips one option per cell on a skill
    squad that fields the option's skill (squad file or race roster), 5 fresh seeds per cell;
    `--extra` / `--set` for the hire gate and other lists. Batch 1 (36 options x 3 editions,
    74 cells run) + rerun of the skipped ones (37 cells): 3 reds, all engine bugs fixed with
    tests -- StepApothecaryMultiple (bb2020 / bb2025) raised no ApothecaryRoll events
    (`a_declined_apothecary_reports_with_its_event`), the bb2025 ask-after kick-off scatter raised
    no KickoffScatter event (`the_scatter_report_has_its_event`), bb2025 Saboteur re-read the live
    defender state (`a_defender_the_attacker_sabotaged_is_not_asked_in_the_same_pass`). Not
    reachable for want of a squad: Piling On (bb2020 / bb2025), Brawler (bb2016), Kick Team-Mate,
    Ball & Chain, Animal Savagery (bb2016), Throw Team-Mate (bb2020) -- R1.3 material.
  - [x] **R3.6b Concession** (`3b71a9324`): `FFB_CONCEDE=<half>:<turn>:<home|away>` (with
    allowConcessions) concedes at that activation choice in both harnesses, logged as a "Concede"
    step; ASSIGN_TOUCHDOWN choice rule (lowest shirt number) both sides. Engine bug fixed:
    `end_game_sequence_for` was hand-written without bb2020's ASSIGN_TOUCHDOWNS, so a concession
    awarded no touchdowns -- now the edition generators (`bb2020_end_game_assigns_the_conceded_
    touchdowns`). Gates 25/25 (home turn 3 half 1 and away turn 2 half 2, three editions).
  - [x] **R3.6c Overtime, golden goal, penalty shoot-out** (closed 2026-12-05, `4c86ebb52`):
    the R3.6a batch's overtime cells (bb2016 seeds 1006431 / 1006433, bb2025 1006445) were red:
    all three `StepEndTurn::is_end_of_game` ended the game at the end of half 2 on a tie with
    OVERTIME on (Java bb2025 :369-381, bb2020 :369-377, bb2016 :309-318 go to overtime and set
    fRemoveUsedSecretWeapons), so Rust skipped the Secret Weapon ban. Fixed with test
    assertions "tie with overtime" / "end of overtime" in each edition. Gates (bias, 1M gold):
    red seeds 10/10; `overtime=true` bb2020 human 10/10, shoot-out in 4 games, report counts
    equal in both engines (bb2016 2 games, bb2025 2 games in the red-seed reruns);
    `overtime=true,overtimeGoldenGoal=true` bb2025 + bb2020 human 20/20, six games reached
    half 3, two ended on a golden goal (bb2020 1006482 / 1006483) and four in a shoot-out.
  - [x] **R3.6d Timeout / illegal procedure** (closed 2026-12-05, no change): Java sets
    `timeoutPossible` only in `UtilServerTimer` (:38, wall-clock turn time), so the deterministic
    parity harness cannot reach CLIENT_ILLEGAL_PROCEDURE (R1.3: Java-unreachable headless). The
    Rust side is ported and tested: `util_server_timer.rs` (R5.3), the ffb-server
    CLIENT_ILLEGAL_PROCEDURE handler (ReportTimeoutEnforced, `timeout_enforced`, Java
    AbstractStep.handleIllegalProcedure), and the enforced-timeout turn end in both
    StepInitSelecting ports (`an_enforced_timeout_ends_the_turn*`).
  - [x] **R3.6e EXTRA_MVP, petty cash, end-game state**: extraMvp, pettyCash=false,
    pettyCashAffectsTv, inducements=false, wizardAvailable=false green in the R3.6a batch; the
    end-game results are in the hash since R2.1 (TeamResult / PlayerResult).
- [x] **R3.7 Squads for what nothing fields or fires** (closed 2026-12-05, no code change).
  Read against the decisions already taken: the eight bb2016 skills below are on no bb2016
  roster or star in this repo's data (checked again), and the user ruled on 2026-11-20/21
  (BACKLOG.md :10212-10252) that they are not bb2016 (LRB6/CRP) skills, so they are not counted
  and no roster is invented; this also makes the four bb2016 KTM steps Java-unreachable (R1.3).
  bb2020 Piling On is on no bb2020 roster or star (and registers no property); bb2016 Piling On
  is fielded and both branches are played (R3.2i). The Ballista and Unsteady are green by the
  2026-11-21 ruling ("if the two engines agree on the skill, it is green"). Gate with the bias
  (fresh seeds, all green): snotling, underworld, necromantic, undead bb2025 60/60, amazon v
  human with Karla Von Kill 15/15, chaos v chaos_pact with Bilerot 15/15. Eye Gouge fires in 23
  of 30 necromantic / undead games, 74 uses, identical in both report streams (the "reserve
  zombie" note was stale: six zombies are fielded; the skill counter does not key it);
  Indomitable fired (1 game), Putrid Regurgitation in 15 of 15. bb2025 Insignificant has no
  property and no behaviour in Java (`skill/bb2025/Insignificant.java` only), so it is green
  fielded (house rule), and snotling / underworld field it. Positionals: a script over every
  team spec shows every roster position fielded by some squad in all three editions; the only
  gaps are mutually exclusive Big Guys, each covered by its variant squad
  (`ROSTER_PROVENANCE_BB2020.md` §5.1 is out of date). Original text:
  bb2016 Disposable, Fan Favourite, Kick
  Team-Mate (makes the four KTM steps reachable), Monstrous Mouth, Swarming, Swoop, Timmm-ber,
  Weeping Dagger; bb2020 Piling On; bb2025 The Ballista, Unsteady, Insignificant; Q3.9's bb2016
  skill sweep; bb2020 squads that skip positionals (`ROSTER_PROVENANCE_BB2020.md:190`). The ledger
  counts a skill only when it fired (Q1.5b). Rare star specials reached: Treacherous, Look Into My
  Eyes, Swoop, Throw a Rock, Quick Bite. From R4.5: bb2025 Eye Gouge (BACKLOG E15, the only
  carrier is a reserve Zombie that never blocks), Indomitable and Putrid Regurgitation's vomit
  block (fielded on Karla Von Kill / Bilerot, never used in 5-seed gates).
- [x] **R3.8 The "options" suite joins `cert_chain`** (**closed 12-09:** in the chain since
  12-08, run in cert21 and cert22, reds fixed, 113/113 on the head; the census regenerated from
  cert21; every cert21 zero is classified in `docs/NEVER_REACHED.md` -- three kinds cert20 reached
  and cert21 did not (bb2020 cloudBurster, bb2025 pumpUpTheCrowdReRoll / ...Lost) added with their
  tests -- and `never_reached_tests.py` shows every reachable zero tested from the Java but the two
  Java cannot reach headless.) At about 1,000 games. The census is
  regenerated from the next approved run. Done: every zero left in the census is Java-proved
  (R1.3).
  **12-08 evening, the suite exists:** `cert_chain.ps1 -suites options` runs
  `options_gate.py --n 10` over its 107 cells (36 single options plus overtime, the inducement
  options usePredefinedInducements / forceTreasuryToPettyCash / allowStarOnBothTeams /
  allowStaffOnBothTeams, and the overtime + golden goal set; `OPTION_SETS` for multi-option
  cells; `--list` prints the cells) = 1,070 games, resumable; `cert_tally.py` tallies it
  ("option", expected count from `--list`). Checked on one cell, run and resumed.
  **12-08 night, first run (cert21, user: "of course"):** at 65 / 107 cells, 51 ok and 0 red;
  14 SKIP because no squad of that edition fields the option's skill (Piling On x5 options in
  bb2020 and bb2025, Brawler bb2016, Kick Team-Mate in all three). To close: per SKIP either
  a squad that fields the skill (if the edition's Java roster or star has it) or the Java line
  showing the edition has no such skill. **Done the same night:** Kick Team-Mate bb2020 / bb2025
  is Grak's (with Crumbleberry): `options_gate.py` `STAR_CARRIERS` fields him (`--home-star`,
  pairings the star suite plays); allowKtmReroll bb2020 vampire+Grak 10/10, bb2025 undead+Grak
  10/10 on the cert21 pair, KTM in the Java report stream in 1 and 4 games, streams identical.
  The other 12 SKIPs are Java-proved: no bb2025 PilingOn class and no bb2016 Brawler class
  (`ffb-common/.../skill/{bb2016,bb2020}/PilingOn.java`, `skill/{bb2020,bb2025}/Brawler.java`
  only), bb2016 KTM is no bb2016 skill (user ruling 11-20/21, R3.7) and bb2020 Piling On is on
  no bb2020 roster or star (R3.7).
  **Full run, 12-08 22:16:** 107 / 107 runnable cells ok (1,070 games, parity / reports / events
  / stacks identical). Its 19 SKIPs held 5 more: `options_gate.py` matched skill names exactly,
  and the rosters spell "Ball and Chain" and "Throw Team-mate" -- a spelling-tolerant fallback
  (after the exact match and the star carriers, so no earlier pick moved) now fields them:
  allowSpecialBlocksWithBallAndChain bb2016 / bb2020 / bb2025 goblin_sk and
  endTurnWhenHittingAnyPlayerWithTtm bb2020 black_orc_sk, 10/10 each (D:/ffb_options/
  cert21_more). Animal Savagery bb2016 is Java-proved (`skill/mixed/AnimalSavagery.java`
  @RulesCollection BB2020 / BB2025 only). Every remaining SKIP is Java-proved. Left: regenerate
  the census from cert21 once its chain ends.
  **cert21 red, fixed on the head:** overtime=true bb2016 human_sk seed 1097088, REPORTS only
  (state, events, stacks identical): at the start of overtime Java writes ReportLeader (the
  leader re-roll lost, no leader on the pitch) before ReportTurnEnd, Rust after it. Cause: the
  bb2016 and bb2020 StepEndTurn ports hard-coded bb2025's `StateMechanic::start_half`, where
  Java takes the edition's from the factory (mixed for BB2016 / BB2020), whose startHalf calls
  updatePlayerStateDependentProperties (:81) -- and the half-3 leader state is not reset first.
  Both now use `mechanic::state_mechanic_for(rules)` (this also drops bb2025's reset_inducements
  from their half starts, as Java). Test from the mixed StateMechanic (:64-81); the ten red seeds
  10/10; fresh overtime bb2016 / bb2020 / bb2025 human_sk 30/30; smoke 55/55.

## R4 — Editions as Java dispatches them

Decision 2026-12-02. Today *(verify counts)*: `step/driver.rs` has 197 arms and 48 edition
overrides (46 bb2016, 2 bb2020); 77 bb2020, 28 bb2016 and 4 mixed step files and
`action/pass/step_hand_over.rs` are never built; the tracker counts 122 dead twins. Earlier
attempts to route twins measured worse and were reverted, because the twins had never been run.
R2 and R3 come first on purpose: they are what makes a re-routed edition verifiable.

- [x] **R4.1 Dispatch table.** (2026-12-02, see Log) `scripts/gen_step_dispatch_table.py` reads
  `@RulesCollection` and `getId()` from every Java step class and writes
  `crates/ffb-engine/src/step/java_step_dispatch.tsv` (470 rows: 192 step ids × the editions that
  have a class; Java's rule: the edition's own class beats a COMMON one). Test
  `make_step_for_matches_the_java_dispatch_table` (driver.rs) builds every row with `make_step_for`
  and compares the folder under `step/` and the type name (new `Step::type_name`). The rows that
  differ are `step/java_step_dispatch_open.txt`; the test fails when that file is not exactly
  today's differences. **118 open rows at the start: 76 bb2020, 28 bb2016 edition classes served
  by the bb2025 (or mixed) file, and 14 where Java's shared class (`action/`, `mixed/`) is served
  by a file in `bb2025/`.** After routing a step:
  `python -I scripts/cargo_quiet.py FFB_WRITE_DISPATCH_OPEN=1 test -p ffb-engine --lib -- make_step_for`
  and read the diff of the open file.
- [x] **R4.2 Route one step family per item** (closed 12-08: every sub-item done, the R4.1
  allow-list empty, the twin worklist empty), bb2020 first, then bb2016. Families: kickoff ·
  move · block · pass · foul · ttm · multiblock · end (end turn, end game, MVP, player loss) ·
  shared (apothecary, select, blitz target) · inducement / bomb / feeding / special. Split into
  R4.2a… when started. Per family:
  1. Re-port each twin against its Java class, method by method (several are 36–55 % of the Java
     size: bb2020 `StepEndTurn` 294 / 819, `StepRaidingParty` 70 / 245, bb2016 `StepPassBlock`
     62 / 231), with unit tests from the Java.
  2. Route it in `make_step_for`; remove it from the R4.1 allow-list.
  3. Gate that edition's mirror cells, skill squads and options suite; root-cause every red.
  4. Remove the edition gate it replaces from the BB2025 step; BB2025 controls unchanged.
  Done per family: allow-list shorter, gates green, no edition branch for that family left in a
  BB2025 step that Java's BB2025 class does not have.
  **Method that works (found 2026-12-02, replaces step 1 above for every row whose Java diff is
  small).** The stale twin is not repaired; it is rebuilt:
  1. `python -I scripts/java_twin_diff.py <STEP_ID> <edition>`: the Java-to-Java diff between the
     edition's class and the class whose port serves it today, plus every line of the serving
     Rust file that branches on `game.rules`.
  2. `cp` the serving Rust file over the twin. In the twin: apply the Java diff; resolve each
     `game.rules` branch to the edition's side; replace any `bb2025::` mechanic / factory import
     by the edition's (Java gets those through `game.getFactory`, so the Java diff does not show
     them: `bb2025::pass_mechanic` in `step_init_throw_team_mate.rs` was one); fix the header.
  3. In the serving file: delete the branches that existed for that edition (check the third
     edition still has its own route before deleting).
  4. Tests: a test that looped over editions is split, each file keeping its own edition; the
     twin gets a test for every line of the Java diff.
  5. Add the arm to `make_step_for` with the constructor arguments of the `make_step` arm;
     regenerate the open list; `cargo test -p ffb-engine`; parity gate for the edition.
  A row whose serving file has **no** `game.rules` branch for a line the Java diff shows is a
  difference that was never ported; five of the first eleven rows had one (list in the Log).
  - [x] **R4.2a StepPrayer** (2026-12-02, see Log; gate 2026-12-05): the one row where a
    **BB2025** game built another edition's class. Each edition has its own class now. Gate with
    `FFB_INDUCEMENT_CASH=600000 --coverage-bias 1`, human v orc, 5 seeds: bb2025 5/5 (prayer
    reports in all 5 games), bb2020 5/5 (prayers in 2), reports identical, equal counts.
  - [x] **R4.2b The 14 shared-class rows** — done 2026-12-03 (Log 02:00, 02:45, 03:40).
    Original text: (DROP_FALLING_PLAYERS, HAND_OVER: Java `action/`;
    INIT_KICKOFF, KICKOFF, SWARMING, SWOOP: Java `mixed/` for bb2016 + bb2020 next to a bb2025
    class; WEATHER_MAGE: Java `mixed/` for bb2020 + bb2025). For each: is the Rust `bb2025/` file
    a port of the shared Java class or of the bb2025 one, and does a Rust `action/` or `mixed/`
    twin exist (`action/pass/step_hand_over.rs` does)? Diff, port, route.
  - [x] **R4.2c…** (closed 12-08: `twin_similarity.py` shows no twin left -- its last entry,
    bb2016 StepEndTurn, carried bb2025's resetStalling, prayer deactivation, Dodgy Snack removal
    and removeReRollsLastingForDrive, none of which Java bb2016 has; removed, the bb2025-copied
    Dodgy Snack test replaced by `a_bb2016_drive_end_keeps_the_one_drive_re_rolls`; smoke 55/55)
    the 104 edition rows: **all routed 2026-12-03, allow-list empty** (Log
    03:40). Left under this item: the "gate-resolved only" twins listed there are the
    edition's certified behaviour in the shared step's structure, not yet read line by line
    against their Java class; that reading belongs with R4.2g, because what still differs is
    which generator they build. Original text: by family, in the order above. Start with the smallest
    Java-to-Java diffs (classes that, like StepPrayer, differ in a report or a factory): they
    shrink the list fast and prove the method before the large ones (StepEndTurn, StepMoveDodge,
    StepInitSelecting, StepApplyKickoffResult).
  **The blitz in Java's commands (split 2026-12-04).** Java sends a blitz as several client
  commands in every edition; the Rust agents fold them, and Rust's `Action` cannot even say
  CLIENT_BLITZ_MOVE (`Action::Move` stands for both CLIENT_MOVE and CLIENT_BLITZ_MOVE; the
  server maps `ClientBlitzMove` to `Action::Move`, `server_command_handler_factory.rs:1265`).
  Games and reports match today; the step lists do not. Order of work:
  - [x] **R4.2h `Action::BlitzMove { path }`** (closed 2026-12-04, `76a638365` and `6b0ae57eb`:
    the variant, its arms in the three editions' StepInitSelecting and StepInitMoving, the
    server decoding; seven unit tests from the Java arms) = Java CLIENT_BLITZ_MOVE. Handled where Java
    handles it: StepInitSelecting (bb2016 `StepInitSelecting.java:132-141`, bb2020 `:189-198`,
    bb2025 `:207-216`: MOVE_STACK (bb2020 / bb2025 also MOVE_START), dispatch BLITZ_MOVE) and
    StepInitMoving (bb2016 `StepInitMoving.java:139-148` publishes MOVE_STACK only while the
    stack is empty; bb2020 `:146`, bb2025 `:147` add MOVE_START). The server maps
    `ClientBlitzMove` to it. Done: unit tests from each Java arm, the server mapping test, no
    agent change yet, smoke green.
  - [x] **R4.2i bb2016 agents send Java's commands** and **R4.2j remove the bb2016 fold**
    (closed together 2026-12-04, `403c6d017`). Read from the Java first, and it corrected this
    item: an EMPTY CLIENT_BLITZ_MOVE is dropped. Every CLIENT_BLITZ_MOVE arm is gated on
    `UtilServerPlayerMove.isValidMove`, false for no squares (`UtilServerPlayerMove.java:55-58`),
    so the harness's "three commands" are two: ACTING_PLAYER(BLITZ_MOVE), then a CLIENT_BLOCK
    that lands in bb2016 StepInitSelecting and dispatches **BLOCK** (`StepInitSelecting.java:152-160`,
    not BLITZ at StepInitMoving as written here before); the acting player stays BLITZ_MOVE until
    StepInitBlocking makes it BLITZ (`StepInitBlocking.java:162-165`). Java's bb2016 Block and
    BlitzBlock sequences are step-for-step identical. Done:
    - engine: the six `Action::BlitzMove` arms ignore an empty path (a flaw of R4.2h, unreached);
      bb2016 StepInitSelecting keeps a declared blitz as BLITZ_MOVE and waits with its move
      prompt (no folded BLITZ dispatch, no target-less deselect); bb2016 StepInitMoving's
      CLIENT_BLOCK lost a move-stack condition Java does not have; bb2016 StepInitBlocking
      changes BLITZ_MOVE to BLITZ through `change_player_action`.
    - agents, bb2016: the heuristic declares without a target and blocks its planned victim at
      the next move prompt (`bb2016_blitz_declaration`, `Replay::FireTerminal`); the random agent
      draws the target at that prompt (ParityRunner's second phase-2 call, one actionRng draw) or
      deselects; the uniform agent likewise.
    - tests: `blitz_declaration_stays_blitz_move_and_waits`,
      `block_after_a_blitz_declaration_dispatches_block`, the empty-path drop in the three
      StepInitSelecting files, `blitz_move_becomes_blitz` with an acting player.
    - gate (5 seeds, heuristic): bb2016 orc, dwarf, human, chaos, dwarf:elf + bb2020 orc:skaven +
      bb2025 human 35/35, reports identical, blitzMove reports in every bb2016 game with equal
      counts; random control bb2016 orc + human 10/10.
  - [x] **R4.2k bb2020 / bb2025 second command** (closed 2026-12-04, `eb931d5a9`): on a blitz's
    second pass (BLITZ_MOVE, target selected) StepInitSelecting now waits with a move prompt, and
    the ported CLIENT_BLOCK arm (bb2020 `StepInitSelecting.java:210-227`, bb2025 `:229-246`)
    publishes BLOCK_DEFENDER_ID, the block-kind flags and USE_ALTERNATE_LABEL and dispatches
    BLITZ (BLOCK without a selection); `continue_blitz_with_block` is gone. The random agent
    confirms (ends the action) when the selected victim is off the pitch, as ParityRunner.
    Tests from the Java arm; gate 65/65 heuristic over both editions (goblin and Grashnak
    included), random 15/15, equal blitz counts. Gored by the Bull did not fire in the gate; its
    arm is held by unit tests.
- [x] **R4.3 Skill behaviours, one file per edition as Java.** (2026-12-05: R4.3a / b / c done;
  `check_skill_behaviours.py --all` 94 / 0 differ, 3 KNOWN carried to R4.6.) Rust has 11 / 12 / 33 / 8 files
  (bb2016 / bb2020 / bb2025 / mixed) against Java's 34 / 39 / 40 / 14. No file *(verify)*: bb2016
  Leap, SafeThrow, Swarming, Dodge, AgilityIncrease, StrengthIncrease; bb2020 AbstractPass,
  BrutalBlock, CloudBurster, DwarfenScourge, GhostlyFlames, MasterAssassin, Slayer, Swarming,
  ToxinConnoisseur, the stat increases; bb2025 AbstractPass, DwarvenScourge, KrumpAndSmash,
  LoneFouler, MasterAssassin, Slayer, ToxinConnoisseur, the stat increases; mixed
  AbstractStepModifierMultipleBlock, BlindRage, CrushingBlow, OldPro, Ram, SavageMauling. Five
  register an empty container: bb2025 animal_savagery, bullseye, stat_increase,
  unchannelled_fury, mixed juggernaut. Where the logic is inlined in a step, move it to where
  Java has it, or record in the tracker which step carries it and test it there.
  **Read 2026-12-05 (split).** `check_skill_behaviours.py --all`: 94 Java behaviours with step
  hooks, 0 differ, 42 with no Rust file of their own. Only 13 Rust steps call
  `dispatch::execute_step_hooks`; everywhere else the live behaviour logic is inline in the step,
  and the behaviour file, where one exists, is an unexecuted copy that drifts (Blood Lust's marked
  the skill used on the Player, the live step on the acting player). Per row, the method that
  worked for Blood Lust: move the live body into the behaviour (Java's place); the step calls
  `execute_step_hooks` with its StepState; one class per edition where Java has one (a shared body
  with edition lists where the Java classes differ only in lists); tests from each Java class;
  gate the teams that field the skill in all three editions. Java-to-Java size of each row
  (lines differing from the class serving it): bb2016 Animosity 56, BloodLust 42, Bombardier 2,
  Dauntless 88, DivingTackle 84, Dodge 88, DumpOff 30, FoulAppearance 97, JumpUp 11, Pass 183,
  Shadowing 66, SneakyGit 41, Stab 18, Swarming 104, Swoop 95, TakeRoot 32, Tentacles 50,
  ThrowTeamMate 96, Wrestle 31, Leap (own); bb2020 AbstractPass 0, AnimalSavagery 149,
  Animosity 0, BloodLust 4, Bombardier 0, DivingTackle 8, DumpOff 11, FoulAppearance 3, Pass 71,
  Shadowing 33, SneakyGit 4, Stab 6, Swoop 29, TakeRoot 8, Tentacles 2, ThrowTeamMate 31,
  UnchannelledFury 8, Wrestle 3, Swarming (own); bb2025 AbstractPass 0 (vs bb2020); mixed
  BlindRage, JumpUp (own).
  - [x] **R4.3a Blood Lust** (2026-12-05, `03593d16f`): body in the behaviour, bb2016 / bb2020 /
    bb2025 classes registered per edition. Its gate found two regressions of R4.2i / R4.2k
    (fixed in `75bbabd49`, see Log).
  - [x] **R4.3b** (2026-12-05, last row `9736ecf81`) the other rows, one per sub-item as worked, smallest Java diff first within a
    skill; rows whose Java class equals the serving one (0 lines) need the move but no edition
    file. Done: Bombardier, all editions (`2e4d5d5aa`); Tentacles bb2020 + bb2025 (`6aa084208`;
    bb2016 runs its own step, still inline); Wrestle, all editions (`0d2ddf986`); Stab, all
    editions (`62a5f5ae4`); Animosity, bb2016 own class, bb2020 + bb2025 one class
    (`113fcb8ff`; the bb2016 branch was not reached in 30 games, held by its unit test); Sneaky
    Git's referee hook, all editions, with the Blatant Foul and SNEAKY_GIT_BAN_TO_KO stubs ported
    (`4f38456b5`; bb2016's StepEjectPlayer hook is still inline in its step); Take Root, all
    editions (`e1748cb21`; for R4.6: `cancel_take_root_player_action` still stubs Java's
    `updateMoveSquares(false)` for SECURE_THE_BALL / PUNT_MOVE / MOVE in all three step files);
    Dump-Off, all editions (`cf5e3b1a0`; not reached in 90 squad games, held by 35 unit tests);
    Foul Appearance bb2020 + bb2025 (`bd7dec1e7`); Diving Tackle, all editions (`0dbee6c84`; bb2016
    and bb2020 had no registration before); Unchannelled Fury bb2020 + bb2025 (`400a7db84`; also
    R4.3c's bb2025 unchannelled_fury container); Jump Up, mixed class for bb2020 + bb2025 and
    the bb2016 class (`89089d5ba`; the bb2025 stub container removed); Shadowing, all editions
    (`c84dbf867`; bb2020 / bb2016 registered the bb2025 stub before); Swoop, all editions
    (`4825ce8aa`; bb2016's class is new: Rust ran the bb2020 body there, Java swoops square by
    square; no bb2016 team fields Swoop, held by 4 unit tests until R3.7); Throw Team-Mate, all
    editions (`c11de9587`; bb2020 / bb2016 had no registration); Pass, the StepHailMaryPass
    execute hook, all editions (`0dc139f90`; no Hail Mary thrown in the bb2020 cells, held by
    the step tests; its gate also found the bb2016 Kick report order, fixed in `9de98e0f1`);
    Animal Savagery bb2020 + bb2025 (`927b620d3`; also R4.3c's bb2025 container); Dauntless /
    Indomitable / Blind Rage on StepDauntless (`4d9df7a3d`; bb2016 ran the bb2020 / bb2025 body,
    now its own class; Indomitable and Blind Rage newly registered); bb2016 Dodge on
    StepBlockDodge (`08615003b`; with Java's literal-BLOCK Grab test); bb2016 Leap on StepJump
    (`f3b70c29d`); Swarming bb2016 + bb2020 (`97d87a579`; no bb2016 team fields it); bb2016
    Tentacles (`b81d10323`); bb2016 StepEjectPlayer's Sneaky Git hook (`e0201e252`); bb2016
    Foul Appearance (`90e727782`); AbstractStepModifierMultipleBlock with Dauntless's and Foul
    Appearance's multi-block modifiers (`93898e13f`); the Pass command hooks on StepPass /
    StepHailMaryPass / bb2016 StepThrowTeamMate, with The Ballista's StepPass hook (`9736ecf81`).
    Each gated with the skill's teams (or its `_sk` squads at 10 seeds
    with `--coverage-bias 1` when no drafted team fields it) plus vampire / negatrait cells.
    Closing check: `check_skill_behaviours.py --all` = 94 Java behaviours, 0 differ (the
    checker now follows a thin class into the shared body it calls), 5 with no file of their
    own by design (Bombardier bb2016 / bb2020 and Animosity bb2020 are Java classes equal to the
    bb2025 one serving them; AbstractPassBehaviour bb2020 / bb2025 is the parent whose StepPass
    hook each pass_behaviour.rs holds); 3 known entries: the Hail Mary offer of the modifying
    skill (canAddStrengthToPass, getModifyingSkill / ReportModifiedPassResult) is not ported,
    carried to R4.6.
  - [x] **R4.3c** (2026-12-05, `3255a8674`) the empty containers: bb2025 animal_savagery
    (`927b620d3`), unchannelled_fury (`400a7db84`), bullseye (its StepThrowTeamMate command
    hook, `3255a8674`), mixed juggernaut (the StepJuggernaut hook, bb2016 / bb2020 newly
    registered, the bb2025 class runs the same body, `3255a8674`); bb2025 stat_increase needed
    nothing: Java's classes register only player modifiers, which Rust registers.

- [x] **R4.4 Live BB2025 stubs** (closed 12-08: the last entries checked -- the blitz-turn
  timer is ported (bb2025 StepBlitzTurn :73/:75 = step_blitz_turn.rs :87/:89); `skill.rs`'s
  modifier "placeholders" are names by design (the types live in ffb-mechanics, which depends on
  ffb-model; the engine resolves modifiers by SkillId; the struct is the Rust client's), comment
  corrected; `InjuryTypeServerFactory` is `injury::make_injury_type`; InjuryContext's size gap is
  getters / setters as public fields plus read_json / write_json for initFrom / toJsonValue;
  ZappedPlayer is the replay-only known gap owned by R6) *(verify each; header comments are known to be stale)*.
  **2026-12-05 (`0c3e6235e`):** verified in code. Real: the bb2025 StepSetup /
  ApplyKickoffResult / BlitzTurn used the mixed SetupMechanic (fixed, with a Team Captain test).
  Stale notes only (corrected): DispatchScatterPlayer, EndScatterPlayer, StepSwoop, StepTakeRoot
  (its re-roll path is in TakeRootBehaviour), StepMissedPass (Blast It, ReportScatterBall),
  StepHandleDropPlayerContext (Old Pro), StepSwarming, StepSetup. Getting Even in
  `finish_tail`: resolved by R4.2 (bb2016 / bb2020 run their own apothecary steps, tested).
  Left, each with an owner: the blitz-turn timer (R5.3); ~~the player.rs JSON decoders for
  temporary modifiers / properties~~ (12-07: found done, non-empty sets decode, stale comments
  and a dead helper removed) and ZappedPlayer (known gap: Java writes `{"playerKind":
  "zappedPlayer","player":<original>}` and Rust keeps the original in `Game::zapped_players`,
  so the wrapper belongs to the game JSON; Zap is bb2016 cards / bb2020 wizard only, never on
  the BB2025 server; replay only, R6);
  `model/skill/skill.rs` placeholder types, `InjuryTypeServerFactory`, InjuryContext,
  ZappedPlayer and bb2025 RollMechanic sizes (R4.6 sweep). **12-05:** bb2025 RollMechanic
  checked method by method against Java: all 15 present; `askForReRollIfAvailable` and
  `useReRoll` live in `step/util_server_re_roll.rs` (R5.2b), which is the size difference.
  Original list:
  `bb2025/ttm/step_dispatch_scatter_player.rs:36`, `step_end_scatter_player.rs:29`,
  `step_swoop.rs:59`; `bb2025/shared/step_take_root.rs:32` (no re-roll path);
  `bb2025/pass/step_missed_pass.rs:20`; `bb2025/shared/step_handle_drop_player_context.rs:19`;
  `step_blitz_turn.rs:22`; `step_swarming.rs:34`; bb2025 `StepSetup` / `ApplyKickoffResult` /
  `BlitzTurn` call the mixed `SetupMechanic` where Java uses the bb2025 one (Q2.5b);
  ~~`factory/step_id_factory.rs:131` maps `"lookintomyeyes"` to `None`~~ (fixed 2026-12-02 with
  five more names that did not resolve, see Log);
  `model/player.rs:213,217,891` decoders; `model/skill/skill.rs:12-29` placeholder types;
  `InjuryTypeServerFactory`; `injury/context/InjuryContext` (72 / 330), `model/ZappedPlayer`
  (30 / 221), bb2025 `RollMechanic` (53 %); Getting Even ungated in `finish_tail`.
- [x] **R4.5 Old open engine findings.** **Closed 2026-12-05.** Fixed: the prayer set lookup
  (`0469488da`: availablePrayerRolls asked the set by display name, the set holds enum
  names), the XML `<rule>` loader (`461145818`: the matched rule's name, once), the nine
  rng-less `drop_player` sites (`e9069b591`, Java's ApothecaryMode each, Ball & Chain test),
  the client `ClientActingPlayer` jump flag (field `jumping`, the encoder sends DeclareJump as
  MoveLogicModule:84), E1 bare `has_acted` readers → `acted()` (6 sites), E2/E10 Treacherous
  (`hasActedIgnoringNegativeTraits`, `justStoodUp`, `wasProne`, `setStandingUp`, UtilPlayer
  search; Hakflem gate fired, same report line), E3 (one live raw clear: StepSetActingTeam →
  `clear_player_id`), E4 (six `actingPlayer.markSkillUsed` sites → `mark_skill_used`; the other 26
  inserts are `player.markUsed` in Java), E11 (StepInitSelecting `CLIENT_HAND_OVER` arm). Pinned
  the usage types with a test (`38ddc4350`). Verified already done: bb2016
  `removeUsedSecretWeapons`, bb2020 Hail Mary saved fumble, mixed StepKickoff turn mode, bb2020
  `canStillJump` (matches Java: unused Leap, or !hasJumped and a downed neighbour), the dead
  `apply_to` in bb2020 / bb2016 ttm `step_init_scatter_player` (removed by R4.2), Q1.2b (closed
  as JD-001), F8 (halfling Treeman Loner confirmed by FFB's LRB6 `roster_halfling.xml:55`;
  derived keywords are a standing note). Moved to R3 (agent / roster coverage, not engine): Secure
  the Ball rule and E13 → R3.2, E15 Eye Gouge → R3.7.
  Original list: prayer compared by display name
  (`ffb-model/src/factory/prayer_factory.rs:48`); the XML team loader pushes raw `<rule>` text
  where Java uses `SpecialRule.from`; usage-type mismatches (Dodge, Pro, Leader, Sure Feet, Swoop
  in bb2016 / bb2020, Blast It, Two for One); bb2020 Hail Mary saved-fumble cascade; mixed
  `StepKickoff` turn mode; bb2016 `removeUsedSecretWeapons`; about 20 rng-less `drop_player` sites
  that skip Ball & Chain; bb2020 `canStillJump`; `ClientActingPlayer` carries `standing_up` for
  `jumping`; Secure the Ball rework; the dead `apply_to` in bb2020 `step_init_scatter_player.rs`;
  BACKLOG lists D / E / F (E1 bare `has_acted` readers, E2 Treacherous predicate, E3 raw
  `player_id = None` sites, E4 `used_skills` inserts, E10, E11 no CLIENT_HAND_OVER arm, E13, E15,
  F8); the punt → throw-in stall (Q1.2b).
- [x] **R4.6 Stub-marker sweep.** (**Closed 2026-12-09:** a-g done; TRANSLATION_TRACKER 0 `○`,
  0 `~`, 0 dead twin -- 2,542 done, 407 not translated by design, the 128 Java client-logic rows
  by the user's decision 12-09 that the Java Swing client is kept; R4.1 allow-list empty.)
  Every `todo!()` / `unimplemented!()` and every "not ported",
  "stub", "placeholder", "simplified", "deferred", "not yet", "headless skip" comment in non-test
  code is resolved, or deleted where stale. The 20 "Phase ZU" `todo!()` in `ffb-engine`
  (`db_updater`, `dice_roller`, `game_state`, `team_setup_cache`, `deferred_command_factory`,
  `util/rng/*`, `util_server_db`) are ported or the file is removed where `ffb-server` holds the
  real one. 17 "Stub placeholder" step files and 32 re-export model files recorded in the tracker.
  From R4.3b: the Hail Mary offer of the modifying skill (PassBehaviour bb2020 / bb2025
  `showUseModifyingSkillDialog` / `getModifyingSkill`, ReportModifiedPassResult and the
  ADD_STRENGTH_TO_ROLL skill use) is not ported (**bb2025 ported 12-08 01:40**: the re-roll
  block gated on usingModifyingSkill and its dialog-then-roll path :111-127, the modified roll
  :132-144 with the stat in the report, the modification skill in the Pass-skill and team
  re-roll dialogs :162-176, the re-offer after a re-rolled fumble :177-180; test; smoke 15/15,
  elf + elf_sk bb2025 10/10; no star has both Strong Passing Game and Hail Mary Pass, so no
  suite reaches it. **bb2020 ported 12-08 02:00** the same way, its cascade also for
  WILDLY_INACCURATE (:148), sharing the helpers; test; smoke + elf / elf_sk bb2020 + elf
  bb2025 30/30. `check_skill_behaviours.py`'s Hail Mary KNOWN entries can go) (the DEVIATION notes in the Hail Mary body;
  `check_skill_behaviours.py`'s 3 KNOWN entries); Take Root's cancel stubs `updateMoveSquares`.
  Done: tracker 0 ○, 0 ~, 0 dead twin outside the GUI; R4.1 allow-list empty.
  **Count 2026-12-05** (live code, before `#[cfg(test)]`): about 1,000 marker lines in 374 files
  (engine ~350, client ~237, model ~114, server ~45, protocol ~22, mechanics ~17, parity 6);
  many are false positives ("deferred" for a deferred apply). Split by crate:
  - [x] **R4.6a `todo!()` / `unimplemented!()`** (2026-12-05): the engine's
    `fantasy_football_server`, `game_state`, `game_cache` and `team_setup_cache` duplicated the
    live `ffb-server` files and had no user: removed (tracker now points at `ffb-server`). The
    rest name their owner in the message: `dice_roller` and `util/rng/*` R5.9, `db_updater`,
    `util_server_db` and the bb2025 `DeferredCommandFactory` R5.4 (Java fills the commands'
    fields from JSON after the no-arg constructor, so it is persistence), talk injury test R5.8.
    The client's three `unimplemented!()` and bb2016 `AgilityMechanic.minimumRoll(int, Set)`
    are Java's own `UnsupportedOperationException`s.
    **12-08 evening: the last engine `todo!()`s are gone.** `util_server_db` was six invented
    DB methods; Java's UtilServerDb is `convertRollToInt` / `convertIntToRoll`, ported with tests.
    `DbUpdater` moved to `ffb-server` on the real `DbTransaction` (queue, async runner, drain on
    shutdown; tests); the server's DB writes stay inline on their async task, as R5.4f left them
    (same updates, same order per caller, no hand-off thread). `NetworkEntropySource`
    was invented around an EntropyServer; now Java's (endpoint set, clock + probe byte), and
    `ServerNetworkEntropyTask` uses it instead of its private copy. `EntropyServer` ported 1:1
    (ring buffer with its full / empty waits, TCP accept loop; Java never instantiates it).
    Left in non-test code: Java's own UnsupportedOperationExceptions only.
    **12-08, tracker:** 33 ffb-server rows read "no Rust file" although their job is done
    elsewhere -- 16 skill behaviours that only `registerModifier(new XModification())` (Rust's
    registry: `injury::modification::modification_for_skill`, every one present with its edition),
    the 8 stat-increase behaviours (one `stat_increase_behaviours.rs` per edition), Safe Throw and
    Cloud Burster (hook steps, `step_hook::hooked_steps`), bb2020 Animosity (identical Java body,
    the bb2025 file), the two AbstractPassBehaviours, and InjuryTypeServerFactory /
    UtilServerHttpClient / UtilServerReplay / UtilSkillBehaviours. Each checked and recorded in the
    generator's REPLACED_BY (now applied to every module). Tracker ○ 171 -> 137; what is left: 125
    GUI client classes, 9 ffb-common factories owned by R5.1, ISkillBehaviour (R4.3) and the two
    XML-writeable interfaces (R5.4 / R5.6).
  - [x] **R4.6f The last non-GUI ○ rows** (12-08 night): the nine ffb-common factories ported
    with tests from the Java -- InducementPhaseFactory (case-insensitive + the old name,
    getDescription), ReRolledActionFactory (forName, forSkill by name or class),
    SkillPropertiesFactory (the 223 ISkillProperty fields of NamedProperties.java by display
    name, generated; the PassingProperty field left out as Java's type filter does; a test
    checks each has its Rust constant), TemporaryStatModifierFactory (on the model's existing
    decoder), InjuryTypeFactory (the 47 InjuryTypeConstants, generated), and beside their types
    PassResultFactory (ffb-mechanics), ServerStatusFactory (ffb-protocol), GazeModifierFactory
    (ffb-mechanics, with GenerifiedModifierFactory's findModifiers for gaze); IXmlWriteable /
    IXmlSerializable as traits over `util_xml::XmlWriter` (moved from FumbblResult, which now
    implements IXmlWriteable); ISkillBehaviour recorded as replaced (its methods on the engine's
    SkillBehaviour, its caller in registry.rs). Tracker ○ outside the GUI: 0 (missing 137 ->
    125, all GUI client classes). Workspace green.
  - [x] **R4.6g The "~" review** (closed 12-09 afternoon: the DB rows through the DbUpdater
    port, then the client rows by the user's decision). 449 rows had a Rust file not yet marked ✓ (439 outside the
    GUI); each is read against its Java class and marked ✓ by hand, or fixed. Day-sized in
    batches by package. **12-08 night, 439 -> 255:** (a) 174 report classes, by evidence: the
    class's kind (Java `getId()`) is reached in the cert20 census with Java and Rust counts
    equal and every report compared field by field identical, or is named by a Java-derived
    test of R7.3 (`never_reached_tests.py` tested=Y); 17 report rows without either stay ~
    (IReport, ReportList, ReportId, UtilReport, SkipInjuryParts, ReportInjury, ReportSkillRoll,
    NoDiceReport, fumbblResultUpload, gameOptions, timeoutEnforced, nervesOfSteel x2,
    teamEvent, the KTM roll and the two PickupRoll classes); (b) the ten classes ported line by
    line on 12-08 with tests from the Java (the nine factories but ReportFactory / the jump
    factories, IXmlWriteable, IXmlSerializable). Left: talk handlers (70), server handlers (38),
    db (55), fumbbl requests (17), server net (26), the 17 report rows, xml (3), misc.
    **(c) the 70 talk handlers** (read Java vs Rust by a review agent, every DIFF verified in
    code before fixing): 53 matched; 17 differed. Fixed, tests from the Java, workspace green,
    gui_check 1/1: **BB2016 `/injury -pa` panicked the server** (`forAttribute` null was
    `.expect`ed; now None = Live "Removing injuries", Test: recompute + AddPlayer then the
    exception that makes the talk chat -- the sends made before a failure are now delivered,
    `TalkContext::failure`); the zapped-player (non-RosterPlayer) filter in Injury / Stat / Skill;
    the player's own square counts as occupied (move / set player); `/option` reads the value
    only for a known option; the talk split is Java's `split(" +")` (a leading space is chat);
    `/specs` ties in Java's order; the Test `/turn` and `/weather` sync only on valid input.
    65 of 70 marked ✓. Still ~ (5): TalkHandler (a duplicate `move_player_to_coordinate` in
    talk_handler.rs, used only by the undispatched standalone move-player file, prints the
    occupant's id), Box / Roll / Prayer before the engine driver exists (no dice in Rust yet; Java
    acts), Prayer in BB2016 (Java's null prayer factory makes the talk chat; Rust answers "No
    prayer found") and its `commands[2]` index, Emote with an unparsable
    SERVER_SPECTATOR_COOLDOWN (Java: chat).
    **(d) server handlers (38) and db (55)**, same method (12-09 night). Handlers: 13 matched; fixed
    with tests: **replay sends were dropped in production** (only tests registered a replay
    sender; the joining session's socket now reaches the ReplaySessionManager), the sketch
    commands' wire JSON (protocol encoders, Java keys `ids`/`text`/`rgb`/`id`, [x,y]), Clear
    Sketches requires control, SetMarker syncs the model (and counts UTF-16 units), Request
    Version reads the test mode, UploadGame runs the post-step work (sync, end-game tail). 22
    marked ✓. DB: 13 matched; fixed with tests: **the four standalone coach password hashes were
    truncated**, FUMBBL admin lists leave out test games, games-info update binds DATETIMEs from
    the game and `min(turnHome, turnAway)`, user settings in enum order with aligned values, team
    setups as 11 signed padded slots, NULL columns no longer panic, test list status by name. 18
    marked ✓. **Open, sub-items:** (d1) ScheduleGame: Java creates a SCHEDULED game outside the
    cache (DB insert), adds the teams to the empty game, FUMBBL branch loads them by request; Rust
    starts the engine at once -- needs a team-less Game in GameState. (d2) the DbTransaction /
    DbUpdater queue: parameters cannot run through it (Rust runs each statement on a connection);
    DbGamesInfoInsertQuery / DbGamesSerializedInsert have no caller (games-info rows never
    inserted). (d3) ~~AddLoadedTeam / JoinApproved standalone miss `addTeamToGame`'s
    `queueDbUpdate`~~ (both now queue it); AddLoadedTeam ignores `command.getGameState()` -- only
    reachable for an uncached scheduled game, goes with (d1). (d4) JoinReplay sketches lose
    id/rgb/label (two Sketch types); SetPreventSketching sends without a ReplayState; SocketClosed
    queues the PAUSED update after the leave. (d5) PasswordChallenge FUMBBL path runs inline and
    sends a null challenge on failure; Join approves everyone without a DB; RequestVersion's client
    properties are a construction snapshot; DebugLog lines in DeleteGame / RedeployHandler /
    FumbblGameChecked go to `log::`. (d6) DB: DbConnectionManager keep-alive / mariadb dialect /
    commit-on-close, DbInitializer team setups no-op, statement classes without the
    DbUpdateStatement trait, DbUserSettingsQuery `execute(coach, Map)`, DATETIME read as UTC.
    **(e) server net (26) and requests (21)**, same method. Fixed with tests: **a joined session's
    last ping was 0** (the timeout task could close it before its first ping; now the join time,
    both session managers), coach names compare case-sensitively, the ReplayLoaded internal id
    (`internalServerReplayGameLoaded`), UploadResults takes the last `<result>` line, LoadReplay
    LOAD_GAME without a backup sends REPLAY_UNAVAILABLE. 13 marked ✓. **A failing handler shuts
    down its game / replay** as Java's `shutdown` (admin message, close every session); before, a
    panic ended the dispatch task for the whole server (each command now runs in its own task,
    awaited in place; the poisoned locks are cleared). **Open, sub-items:** (e1)
    ServerCommunication: handler-then-`handleByState` order (internal commands never reach the
    game state); the `send*` family lives in handlers / server_game_sync (unreviewed there).
    (e2) internal commands have no JSON (toJsonValue / initFrom), so the debug log lacks them.
    (e3) CommandSocket decodes without the game's rules, no 64 KiB text limit; FileServlet has no
    `..` guard / content type; ServerGameTimeTask's whistle; DbKeepAlive without a pool.
    (e4) requests: I/O errors are swallowed (`.ok().flatten()`) or end the request where Java's
    processor retries every second; non-2xx bodies are errors; Update / Upload / PasswordChallenge
    / Remove do not run on the processor; UploadResults sends the report after Save / Remove and
    on failure; LoadTeam builds the full team at once (no skeleton + XML); ForGameVersion lacks
    the replay auto-marking cache and `updateSearchMode`; CheckAuthorization's wrong-password
    message (client ignores it); FumbblGameState.toXml; processor DEBUG lines; UploadTalk body
    charset (ISO-8859-1 in Java). (e4 partly done: create / remove / resume now retry on an I/O
    failure; ServerGameTimeTask's whistle done.)
    **(f) reports, xml, factories, admin, skill behaviours, steps, command line, client** (55
    rows), same method. Fixed with tests, gated: **bb2016 ReportKickTeamMateRoll wrote
    `kickedPlayerId`** (Java `defenderId`; the client read null); bb2016 Leap marks only Leap and
    publishes nothing; bb2016 / bb2020 Swarming dings and keeps its dialog (only bb2025 hides
    it); the multiple-block re-roll dialog is decided on the skill re-roll (Blind Rage), not
    Consummate; Weather Mage keeps waiting on another command; the admin reset retires the
    acting player as `changeActingPlayer(null)`. Fresh-exe smoke 55/55 after each, Leap / Swarming
    cells 30/30, Dauntless cells 35/35. 33 marked ✓. **Open (f1):** IReport / ReportList have no
    `transform()` (no report in this batch swaps sides), ReportList strips null keys (Java writes
    `"key":null`) and its `Clone` is empty, ReportSkillRoll base JSON / modifier order on read;
    JumpUp / bb2016 Jump / ReportFactory `forName` (enum-constant lookup); UtilXml missing
    readers / writers and lenient int parse, XmlHandler drops CDATA. **(f2)** admin: AdminServlet
    XML without declaration / escaping, AdminListEntry raw-millis dates, BackupServlet `<save>` on
    a bad id and the gzip DEBUG line, GameStateServlet reset without the backup fallback,
    UtilBackup S3 fallback, connector usage texts. **(f3)** client stubs (Component, Dialog,
    Autocomplete, FantasyFootballClient methods, StatusReport modifier signs, ClientStateFactory
    finished date / registry) -- the Java Swing client is what plays; the Rust client is not in
    the parity path.
    **(g) 12-09 02:00-02:40, closing listed differences** (each with a test from the Java unless
    noted, workspace green): d1 ScheduleGame (SCHEDULED game, teams into the team-less game, FUMBBL
    branch on the processor); d4 JoinReplay sketches whole; d5 PasswordChallenge on the processor,
    replay talk (ReplayState check, trim, the replay's sessions), Replay's backup request id (no
    test); e2 internal-command JSON + their debug-log lines; e3 64 KiB socket limit, FileServlet
    `..` guard, whistle; e4 create / remove / resume retry, the HTTP client's body for any status
    + 10 s connect timeout, the result-upload report before save / remove, the session's
    AutoMarkingConfig cache, the processor's DEBUG / ERROR lines in the DebugLog with Java class
    names and its retry until sent; f1 JumpUp / Jump / ReportFactory lookups, XmlHandler CDATA;
    f2 admin XML declaration + escaping, AdminListEntry timestamps, BackupServlet `<save>` + gzip
    line, /gamestate/reset backup fallback, UtilBackup.save false, connector usage texts.
    No-differences found on reading: IReport.transform (the server mirrors the reports' wire form,
    `transform_report`, tested), SocketClosed's PAUSED order (Java only queues), DB commit (on
    close). Still open: d2 (DbTransaction queue, games-info insert), d5 Join without a DB,
    FumbblGameChecked / report_fumbbl_error status commandNr, e1 handleByState order, e4 Update /
    Upload not on the processor, LoadTeam skeleton, updateSearchMode, FumbblGameState.toXml,
    UploadTalk charset, f1 ReportList null keys / Clone / ReportSkillRoll base, UtilXml, f2 S3,
    f3 client.
    **(h) 12-09 03:00-04:00:** closed with tests from the Java (workspace green, gui 1/1): talk dice
    before the start + queued test rolls into the game (TalkHandlerRoll / Box ✓), `/prayer` failures
    as chat (✓), emote cooldown parse (✓), markings loaders' DebugLog + game id (✓ x2),
    updateSearchMode (ForGameVersion ✓), FileServlet Content-Type + TRACE (✓), FUMBBL error status
    DEBUG line. No difference: FUMBBL error commandNr, UploadTalk charset, FumbblGameState.toXml,
    ReportList Clone (Java `copy()` has no server caller). **(f1a)** ReportList null keys: blocked on a
    null-aware report compare (see RESUME HERE). **e4** Update / Upload / SaveReplay now on the
    processor (queued types, retried on an I/O failure; the upload's SaveReplay + RemoveGamestate
    queued after it, Java :87-88). **e1 closed, no observable difference:** Java runs the handler
    and then `handleByState`; Rust returns after a handled command. The 33 Java handler command ids
    and the 68 CLIENT_ ids any step takes do not overlap (scratch script over the Java tree), the
    only internal command a step takes is FUMBBL_GAME_CREATED (StepInitStartGame, routed by
    `handle_fumbbl_game_created`), and the coach's last ping is stamped as handleByGameState does
    (factory :883). **d2 closed:** the games-info insert + serialized blob have their caller
    (`create_game_state_persisted`); the inline update instead of the DbUpdater thread stays (R5.4f
    decision); a failed statement now logs the exception + "*** DbTransaction Content ***" at
    ERROR and rolls back, as DbTransaction.executeUpdate :44-78 (before: unlogged, the open
    transaction went back to the pool) -- no unit test: building a `Conn` needs a DB, which no
    workspace test has. **d5 closed as an extra:** with a DB the join checks the password as Java;
    without one (Java standalone always has a DB) it approves (user 12-08: Java's behaviour plus
    extras). Still open: LoadTeam skeleton (+ FumbblGameChecked inflation), f1a, ReportSkillRoll
    base, UtilXml, f2 S3, f3 client.
  - [x] **R4.6b `ffb-engine` comments** (closed 12-05: the last "not yet" / "stubbed" /
    "placeholder" pass found four real gaps, fixed above -- clearMultiBlockTargets, the
    Multiple Block injury events, Take Root's move squares and sound, three silently skipping
    tests; the other ~70 "not yet" lines describe state, e.g. "0 = not yet rolled", and the
    "Stub placeholder" files are the 17 recorded re-export files. Bribes stay declined by the
    agents: R3.2. The blitz-target special-skill arms stay with R4.4). (~350): each read against its Java line, resolved or
    deleted; the 17 "Stub placeholder" step files; Take Root's `updateMoveSquares`; the Hail
    Mary modifying-skill offer. **2026-12-05, done so far** (each with a test from the Java and
    a 5-seed gate): bb2016 StepWinnings' re-roll dialog; bb2025 StepPickUp's pick-up choice;
    the gaze's hasSkillToCancelProperty; the last two rng-less drop sites (drop helpers now
    cfg(test)); bb2016 StepEndBlocking hideDialog; bb2025 Violent Innovator grantsSpp; the
    Sneakiest of the Lot foul guard; **the driver ignored `StepOutcome::clear_stack`** (fixed,
    80-game wide gate) and had no `cleanupStepStack` (added, used by bb2016
    StepEndKickTeamMate, which now ends the action). About 40 stale notes corrected, two
    duplicate files removed. Left: the blitz-target special-skill arms (R4.4 owns), Take
    Root's `updateMoveSquares` (client-only highlight, no engine reader), the "not yet" /
    "deferred" / "placeholder" classes (~150 lines). **12-05:** both editions'
    `StepEndSelecting` skipped `fieldModel.clearMultiBlockTargets()` at Java's two sites
    (ending the action; the Select fallback in `dispatchPlayerAction`) on a stale "not yet
    translated" note: wired, test from StepEndSelecting.java:246-247 / :205-206. Gate 30 games
    incl. the Multiple Block squads (bb2020 human_sk, bb2025 khemri_sk / undead_sk): parity,
    reports and stacks identical in all; one EVENTS red (below) reproduces on the head without
    the change.
    **12-05, Take Root:** `cancelPlayerAction`'s MOVE arm (bb2025 also PUNT_MOVE and
    SECURE_THE_BALL) skipped `UtilServerPlayerMove.updateMoveSquares(gameState, false)` as "move
    squares not yet tracked" -- they are (`update_move_squares`); now called before rooting in
    all three editions, and bb2020 / bb2016 set the ROOT sound as Java. The step's "re-roll
    stubbed" notes were stale (the behaviour hook offers the re-roll). Test from
    StepTakeRoot.java; gate 45 games incl. halfling and wood elf in all three editions, Take
    Root rolled in all 30 Treeman games, all identical (seeds 1000331-1000375).
  - [x] **R4.6b1 A Multiple Block injury without its event** (found and closed 12-05). bb2020
    human_sk seed 1000262: 29 injury reports, 28 injury events; state, reports and stacks
    identical, pre-existing. Cause: both editions' `StepApothecaryMultiple` called
    `injuryResult.report(..)` and dropped the `GameEvent::Injury` it returns (bb2020: the
    DO_REQUEST and NO_APOTHECARY groups; bb2025: the pre- and post-regeneration passes). The
    step body now collects them and the outcome carries them, prompt returns included. Test:
    a NO_APOTHECARY multi-block injury yields one report and one event. Seed 1000262 green;
    40 fresh games incl. five Multiple Block squads green on the four verdicts
    (1000291-1000330).
  - [x] **R4.6c `ffb-model` and `ffb-mechanics`** (closed 12-08: what was left -- the client-side
    model-change decoders, ZappedPlayer, non-empty modifier / property sets -- is owned by R5.2 /
    R6, as noted below; the skill modifier "String stub" notes were corrected with R4.4) (~130), the 32 re-export model files.
    **2026-12-05:** every dialog parameter's JSON is ported now (UseChainsaw, UseIgor(s),
    UseMortuaryAssistant(s), Journeymen, TeamSetup, ReRollForTargets, ReRollBlockForTargets,
    OpponentBlockSelection, with BlockRoll's codec), each with a round-trip test. Left: the
    client-side model-change decoders (`model_change_processor` enhancements, ZappedPlayer,
    non-empty modifier / property sets: R5.2 / R6 own them), the "String stub" notes on
    skill modifier fields. **`ffb-mechanics` read through 12-05** (17 lines): `RightStuffContext`
    carried the KTM range as a string; now `KickTeamMateRange` as Java, the bb2016 collection's
    predicates compare the enum and bb2016 `StepRightStuff` asks the modifiers through the
    context instead of re-matching them by name (test from RightStuffModifierCollection.java;
    smoke 20/20 incl. bb2016 halfling, Right Stuff rolled in all 5). Six notes stale and
    corrected (variable armour lookup, the bb2020 gaze collection IS used, the injury either/or
    lives in the injury types, jump / pass skill modifiers are `find_skill_modifiers`, property
    names are the Rust representation). `calculatePlayerLevel` (bb2020 / bb2025) is GUI-only
    (player panel) and needs the client's skill evaluators: R5.10. **Model skill notes 12-05:**
    the eleven per-skill files (`model/skill/*`) said their Java postConstruct modifier or
    enhancement was "not yet wired"; each was checked and is live by `SkillId` (A Sneaky Pair,
    Diving Catch, Extra Arms, Two Heads in the mechanics factories; Excuse Me, Frenzied Rush,
    Two for One, bb2020 Incorporeal in the engine; Thick Skull's modifier never applies in
    Java): notes corrected, the two Increase cost notes dropped. `ReportList::add_list` was a
    silent no-op with no caller (Java shares report references, Rust boxes cannot be copied):
    removed. Left in the model: the client-side model-change decoders (R5.2 / R6).
  - [x] **R4.6d `ffb-protocol`, `ffb-parity`, `ffb-server`** (2026-12-05, read through): every
    marker is server or wire scope with an owner: protocol command shapes holding skills /
    injury descriptions / cards as strings or raw JSON → R5.1 (byte-equal fixtures); the
    replay command's commandNr-only form → R5.7; server admin servlets' placeholder hash →
    R5.5; DB queries, games-serialized, setups → R5.4; FUMBBL requests / ServerMode → R5.6;
    timer and `sync_game_model` → R5.3; talk card / option / injury test → R5.8; the parity
    replay-states "handler not ported yet" → R6. No engine-behaviour marker in these crates.
  - [x] **R4.6e `ffb-client`** (closed 12-05: e1, e2a, e2b, e3 all done). (~237, mostly "placeholder" in the logic modules). **Found
    2026-12-05:** `skill_placeholder(SkillId)` (17 logic-module files, ~150 uses) builds a
    `Skill` named by the CLASS name (`SideStep`), and `ClientCommunication::send_use_skill_full`
    sends `skill.get_name()`; Java's `IJsonOption.SKILL` writes the display name of the game's
    edition (`Side Step` / bb2016 `Side Step`, `Sidestep` in bb2020/bb2025), so the Rust client
    names skills wrong on the wire. **Fixed** centrally: `communication_mut()` hands the game's
    rules to `ClientCommunication`, whose skill-carrying sends (use skill, interceptor choice,
    mercenary skills, skill selection) write `SkillFactory::name_in(rules, id)` for a class
    name; test from `ClientCommandUseSkill.toJsonValue`. Read through 2026-12-05 (70 lines): 22
    stale, 36 GUI-only, two real gaps, both in translated but unwired client code (nothing outside
    `ffb-client` drives it today except `connection::ServerConnection`):
    - [x] **R4.6e1** the logic plugins (`client/state/logic/plugin/*`, `logic_plugin_factory.rs`)
      are never resolved. **12-05:** `playerCanNotMove` wired (the edition's base / block plugin,
      as `LogicPluginFactory.initialize` selects; a rooted / pinned player is offered Blitz again,
      test from `LogicModule.isBlitzActionAvailable`). **12-05, move plugin:** `MoveLogicModule`
      delegates to the game's move plugin (`move_plugin_for(rules)`) at Java's three sites
      (`availableActions`, `actionContext`, `performAvailableAction`); the bb2025 plugin offers
      and toggles INCORPOREAL and sends PUNT_MOVE, the mixed one THEN_I_STARTED_BLASTIN. With it
      `LogicModule.isIncorporealAvailable` is whole (`ActingPlayer.hasOnlyStandingUpMove`
      ported; `Player.hasActiveEnhancement(property)` read under the edition's skill name, as
      the server sources it), and five modules that hard-coded "not active" read it (hand-over,
      pass, punt, foul, blitz). Tests: bb2025 offers Incorporeal and marks it active, not after
      moving; the mixed plugin never offers it. **Closed 12-05, block plugin:**
      `BlockLogicExtension` delegates to the game's block plugin (`block_plugin_for(rules)`) at
      Java's five sites (`availableActions`, `actionContext`, `blockActionContext`,
      `performAvailableAction`, `playerCanNotMove`, the last now the BLOCK plugin as in Java,
      not the base one); bb2025 offers CHOMP (`isChompAvailable`) and blocks with chomp, mixed
      offers THEN_I_STARTED_BLASTIN. The base plugin has only `playerCanNotMove` (wired). Test:
      CHOMP in bb2025's block context, not bb2020's. Was: the plugins' `availableActions` /
      `performAvailableAction` / `actionContext`, so bb2025 Chomp and Incorporeal still never
      appear (Java `LogicModule.java:351`, `BlockLogicExtension.java:28-189`,
      `MoveLogicModule.java:34-463`, the bb2025 / mixed plugins).
    - [x] **R4.6e2a Done 2026-12-05:** the client dispatch is wired. `ClientCommandHandler`
      gains `handle_net_command_with_game(Option<&mut Game>, ..)` (default: the plain method);
      `ClientCommandHandlerFactory::handle_net_command` takes the game and
      `FantasyFootballClient::handle_net_command` lends it its own (Java's handlers call
      `getClient().getGame()`). ZapPlayer, UnzapPlayer, UpdateLocalPlayerMarkers implement the
      trait and are registered, all 22 of Java's handlers in Java's order; AddPlayer and
      RemovePlayer now run their `apply_to_game` on it. Tests: the factory holds 22 handlers;
      a zap and an unzap through the factory change the game (ZapPlayer.java:24-36,
      UnzapPlayer.java:24-35).
    - [x] **R4.6e2b** ModelSync and GameState left the game alone. **GameState done 12-05:**
      the handler trait now takes a `ClientContext` (the client's game slot, mode, ClientData,
      manual-marking setting) instead of a bare game, so GameState merges the markers
      (`SubHandlerGameStateMarking`) and adopts the incoming game with `setGame` semantics
      (ClientData cleared); before the first game state the existing game is Java's
      constructor game (id 0, no markers, FantasyFootballClient.java:67). Tests: the game is
      set and ClientData cleared, the first state on a client with no game, and end to end
      `FantasyFootballClient::handle_net_command(ServerGameState)` sets `game_id`.
      **ModelSync done 12-05:**
      `ModelChangeList::apply_to(game, ignore)` ported (ModelChangeList.java:71-79, test);
      the handler sets game / turn time, stops when queuing, applies the list with
      IGNORE_PLAYER_MARKER unless the client is a PLAYER (the trait now also carries the
      client mode), hides ball / bomb before an animation; `findUpdates` reads
      GAME_SET_TIMEOUT_POSSIBLE, GAME_SET_DEFENDER_ID and the pitch-URL option, which the old
      note called missing from the enum (they were not). Tests from :78-88 and :231-245.
      **Left:** GameState's `apply_game_state` (needs `setGame` and the client mode on the
      client, not only the game). **Found:** the processor refused
      GAME_OPTIONS_ADD_OPTION and INDUCEMENT_SET_CARD_CHOICES ("not ported yet") and the data
      type could not decode GAME_OPTION / CARD_CHOICES; **ported 12-05** (ModelChangeProcessor
      .java:349-351, :365-371, GameOptionFactory.fromJsonValue :406-414, `new CardChoices()
      .initFrom`), tests; DIALOG_ID and SKETCH_STATE decoding remain (no model side). Also found: `ServerCommandModelSync::from_json` / `to_json_value`
      used serde for the change list instead of Java's `modelChangeArray` (fixed 12-05, test;
      the server already had its own Java encoder), and still drop the reports and cannot hold
      a null animation; `Animation` lacks Java's thrown-player id and old player
      state (so the TTM / KTM / Trickster animation arms) → R5.1.
    - (history) **R4.6e2** ZapPlayer / UnzapPlayer / UpdateLocalPlayerMarkers handlers exist without an
      `impl ClientCommandHandler` and are not registered (Java `ClientCommandHandlerZapPlayer`
      :23-34). **Checked 12-05:** their game logic is ported and tested (`handle_net_command(&mut
      Game, ..)`); what is hollow is the factory: no registered handler reaches a live `Game`
      either (AddPlayer's trait method only notes `apply_to_game`). The item is therefore the
      client dispatch wiring (`ClientCommandHandlerFactory::handle_net_command` handing the
      client's game to each handler), done together with registering these three. Needed only
      once something drives the Rust client.
    - [x] **R4.6e3** correct the stale client comments. **Done 2026-12-05:** the marker list
      re-derived (95 non-banner lines in live `ffb-client` code) and read against the code; the
      stale ones corrected (factory, logic plugin / module notes, stab, encoder). Two were real
      gaps behind the note: 8 of Java's 22 client handlers translated but never registered (now
      registered; the Zap family stays R4.6e2), and ffb-model's `StringTool.formatThousands` not
      Java's for negatives (ported 1:1, the client's private copy removed). The `PlayerState` /
      `PlayerGender` description notes in the report messages are true (the model lacks them; the
      messages translate locally).

## R5 — Server: Java's features, BB2025, 1:1

*(verify)* for all "not connected" claims: they come from call-site scans.

- [x] **R5.1 Protocol fixtures.** (closed 12-08 night by R5.1b below) Record the JSON the Java server and client produce for every
  one of the 128 net commands; `ffb-protocol` tests decode and re-encode them byte-equal (today:
  Rust round-trips only). Decode the client commands BB2025 needs that fall to `NotImplemented`
  (`server_command_handler_factory.rs:1449`): SetBlockTargetSelection,
  UnsetBlockTargetSelection, ThrowKeg, UseFumblerooskie, UseTeamMatesWisdom, SkillSelection (Q4.2:
  two-command declarations). A server test names each decoded command (about 42 have none).
  **12-08 evening, the client half from the real Java client:** `FFB_CAPTURE_CLIENT_JSON=<file>`
  makes the server append each client command's JSON as the Java client sent it; two gui_check
  games gave 2,530 commands of 25 kinds, of which `ffb-protocol/src/commands/
  java_client_command_fixtures.jsonl` keeps 50 (up to 3 per kind; join and password challenge
  left out). Test `java_client_commands_decode_and_encode_back_unchanged`: decode, encode, equal
  JSON. It found two things: (1) **a GUI bug** -- `clientBuyInducements` read and wrote the
  inducement set through serde's snake_case derive, so Java's `inducementArray` was never read and
  a GUI coach's bought inducements were lost; now InducementSet's Java codec (BB2025, the
  server's edition), test `the_java_inducement_set_json_is_read`; (2) four commands omitted keys
  Java writes as null (acting player's playerId / playerAction, move's ballAndChainReRollSetting,
  use re-roll's reRolledAction / reRollSource, use skill's skill / playerId / reRolledAction);
  now written as Java does. 50 / 50 equal. Left for R5.1: the server commands (need the Java
  server's output) and the client kinds AiMain never sends.
  **12-08 night, the server half from the Java server:** the harness's headless server records
  each command it would send with `FFB_CAPTURE_SERVER_JSON=<file>` (ffb-ai `ServerCommandSink`;
  read-only -- the model sync is built as Java's sendModelSync does, without generateCommandNr;
  gates with it on: parity / reports / events / stacks identical). Six bb2025 games gave 603
  commands (model syncs and sounds: what the headless server sends);
  `scripts/gen_server_command_fixtures.py` keeps 52 covering 97 report / model-change / command
  kinds in `java_server_command_fixtures.jsonl`; test
  `java_server_commands_decode_and_encode_back_unchanged` (FFB_SERVER_FIXTURES=<file> checks a
  whole capture: 603 / 603). Found: `Animation` was half a port with a serde snake_case codec
  (Java's seven keys now, `transform`), ServerCommandModelSync wrote `"animation": null` where Java
  leaves the key out and turned a null sound into "touchdown" (both optional now). Reports are
  compared with their null keys dropped, as the Rust wire writes them (`client_form`: Java's
  `getFrom` reads an absent key as null; several options reject a null Java never writes).
  Left for R5.1: the server commands the headless server does not send (join, leave, game state,
  team / game list, status, talk, ...: need a live Java server), the client kinds AiMain never
  sends, and the nine ffb-common factories R4.6 lists.
  **R5.1b, 12-08 night, every command Java can create:** the harness's `CommandFixtureDump`
  (ffb-ai, compiled with javac against the frozen jar; no Maven during the cert) builds each
  non-internal NetCommandId's command, fills its fields by type (strings, numbers, booleans,
  coordinates, first enum constant, one-element lists, a String map, a Sketch), and writes Java's
  toJsonValue (decoded and re-encoded by Java first where initFrom works without a factory
  source): `java_generated_command_fixtures.jsonl`, 124 commands. Test
  `every_java_command_decodes_and_encodes_back_unchanged`: 119 decode and encode back equal; 3
  kinds are skipped as not a Java fixed point (filler states Java's own initFrom rewrites, Java
  lines cited in the test); `clientPushback` (covered by the real GUI capture) and
  `clientLoadPlayerMarkings` (carries a whole Game; server handler tests) throw in the filler.
  Found and fixed: **`clientFieldCoordinate` lost its square** -- Java writes it with the
  coordinate's own `{"x","y"}` codec (`FieldCoordinate.java:263-276`), Rust read only `[x,y]`,
  and the GUI sends this command for Trickster, punt, keg, Furious Outburst, Hit and Run,
  Raiding Party and ball placement; **`serverAddPlayer`'s player in serde snake_case** -- now
  `RosterPlayer.toJsonValue` / `initFrom` (BB2025), player and state optional as Java;
  `serverGameList` leaves the key out without a list (:46-48); seven client commands wrote
  nothing where Java writes null (re-roll / apothecary / inducement / card / kick-off choice).
  Workspace green, gui_check 1/1.
  12-07: 30 of the 56 decode arms had no test naming them; all 30 now do
  (`decode_carries_the_fields_java_steps_read`, `decode_player_choice_by_mode`). Found on the way: since R5.6a the factory's processor runs, so the
  factory test that read `queue_len()` after a markings request raced the worker (one red
  in ~40 runs); it reads the accepted count (`added_count`) now.
  - [x] **R5.1a Multi-block target selection** (12-05). CLIENT_SET / UNSET_BLOCK_TARGET_SELECTION
    were refused. In Java only bb2020 / bb2025 `StepInitSelecting` takes them, and only to change
    the field model (`addMultiBlockTarget` / `removeMultiBlockTarget`, then
    `updateDiceDecorations`) -- no dice, nothing the engine decides. Ported
    `FieldModel.add/removeMultiBlockTarget` 1:1 (sets: a target once) and the server applies
    them to the waiting InitSelecting step's game and syncs; any other step leaves them
    unhandled. The engine never added targets itself (the harness sends only the final
    CLIENT_SYNCHRONOUS_MULTI_BLOCK, Java as Rust), so parity is unaffected. Tests from
    FieldModel.java:137-159 and StepInitSelecting :514-525, and the step gate.
    UseFumblerooskie and SkillSelection (as clientPrayerSelection) decode already.
  - [x] **R5.1b ThrowKeg and UseTeamMatesWisdom** (closed 12-08: keg 12-07, Wisdom with GUI
    audit item 5's parking StepInitSelecting, `66f52f80a`) are the second half of a two-command
    declaration (CLIENT_ACTING_PLAYER, then the command; StepInitSelecting :425-434). The
    engine folds the pair into one `ActivatePlayer` and treats a target-less THROW_KEG
    declaration as a deselect (to match the harness, which never declares without a target).
    A GUI coach sends the pair, so this needs a two-phase InitSelecting state for the GUI path
    without changing the folded agent path: a flow change (vampire / negatrait gates).
    **12-07 23:10, THROW_KEG half done:** the bridge maps the GUI's THROW_KEG to
    `PlayerActionChoice::ThrowKegDeclare` (the action changes, nothing dispatches, the player
    stays declared, as Java :119-139) and CLIENT_THROW_KEG to `Action::ThrowKegAt` (:430-434,
    bb2020 :395-399), which runs the folded declaration's dispatch with the target. The agents'
    folded path is untouched, so no flow gate is needed. Step + decode tests, smoke 15/15.
    Left: CLIENT_USE_TEAM_MATES_WISDOM, which the GUI offers from the Block, Bomb, Foul, Pass,
    Hand-over, Punt, Keg and multi-block modules, i.e. while the player is parked in
    StepInitSelecting in Java but already dispatched in Rust: that half is item 5's parking
    question (GUI_COMMAND_AUDIT, "a decision of design").
    **12-08 evening, done in code:** a parking StepInitSelecting for the GUI coach
    (`Action::DeclarePlayer`, bridge `gui_declaration`; new arms CLIENT_FOUL, CLIENT_GAZE,
    CLIENT_BLOCK flags, CLIENT_USE_TEAM_MATES_WISDOM). 9 step / decode tests from the Java arms;
    smoke + flow gate 55/55 (agents untouched). StepSelectBlitzTarget's special, Wisdom and
    confirm arms done too (3 tests, 55/55). Left: a GUI play-through (R5.10).
- [x] **R5.2a Sounds.** The server's model sync sent `"sound": null` always; Java's
  `syncGameModel(step)` sends the step result's sound (141 `setSound` sites in 107 server
  files; the Rust engine had ~15, none reaching the wire). **Infrastructure done 12-05:**
  `Game::step_sound` (Java `StepResult.fSound`, transient, not hashed, not in the game JSON);
  the driver snapshots after a step that reported OR set a sound and clears it after every step
  (`getResult().reset()`); `model_sync_json` sends it, a sound-only step is synced, the final
  sync clears the waiting step's sound. `StateMechanic.reportInjury` sets the injury sound
  (with Java's `playSound` rule) and Pump Up the Crowd its sound (test). **Sites closed 12-05**
  (`51cb139e1`, `29008f491`, `c12620b93`, `5bf3a37bc`): every BB2025-reachable `setSound` site,
  i.e. the bb2025 steps and behaviours, the mixed steps, touchback, raise dead (ORGAN), eat
  team-mate (NOMNOM), the bb2025 Bone-head / Really Stupid cancel (DUH), changeActingPlayer
  (CLICK), plus bb2016/bb2020 Bone-head / Really Stupid and bb2020 InitMoving. Smoke 15/15 on
  all four verdicts, seeds 1000021-1000035. Known gaps, each owned elsewhere: TOUCHDOWN is a
  direct `sendSound` (R5.2); the StepInitSelecting Fumblerooskie BOUNCE waits on
  CLIENT_USE_FUMBLEROOSKIE (R5.1); the multi-block Foul Appearance `failedRollEffect` site has
  no game handle (R4.3). The remaining bb2020 / bb2016 twin sites (≈45) go in with each twin's
  re-port (R4.2 / R4.3); the server hosts BB2025 only, so none of them reaches the wire.
- [x] **R5.2 What the GUI is never sent** (Q4.4, Q4.1, Q2.8): live steps that set no dialog
  (`bb2025/shared/step_init_selecting`, punt direction and distance; `server_game_sync.rs:249`
  only logs it); dialogs never produced (BlockRollPartialReRoll, BuyInducements, Journeymen,
  PilingOn, TeamSetup, UseIgors, UseMortuaryAssistant); the 31 ModelChange kinds; Mascot and Pro
  re-roll sources refused; hired stars and mercenaries not forwarded (`serverAddPlayer` /
  `serverRemovePlayer`, factory `:1299`); `ServerCommandModelSync.transform(rules)`. Split
  12-05 after checking each claim:
  - [x] **R5.2b Mascot and Pro sources** (12-05). Not only refused at the server: the engine
    had no Mascot at all ("MASCOT" counted as a team re-roll; no source of that name exists).
    Ported bb2025 `RollMechanic.useReRoll` :306-381 (Team Mascot and Mascot TRR with the
    fallback to the team re-roll, `useMascot` with the Team Captain save, Pro TRR / Pro Mascot
    / Pro Mascot TRR after a failed Pro roll) and `UtilServerInducementUse.useInducement` on
    the set; `useTeamReRoll` is its own function as in Java. The server decodes the five names
    to `Action::UseNamedReRoll`. Tests from the Java (four in `mascot_tests`, the decode);
    smoke 15/15, seeds 1000051-1000065.
  - [x] **R5.2c** StepInitSelecting's deselect (`StepInitSelecting.java:144-190`): the
    committed-selection branch shows `DialogConfirmEndActionParameter` and skips; Rust ends the
    action in every case and has none of the un-committed restores (blitz-used reset, old
    state, Incorporeal). A command-flow change: vampire and negatrait mirrors in all three
    editions as gate. (Punt direction / distance were already in, through
    `show_skill_re_roll_dialog`; the claim was stale.) **Done 12-05:** bb2025 (:144-193) and
    bb2020 (:141-175) ported: a committed blitz / gaze target with no move asks for the
    confirm (dialog + `AgentPrompt::ConfirmEndAction`), CLIENT_CONFIRM (Acknowledge while that
    dialog is up) ends the action; uncommitted: blitz given back, old state restored (PRONE
    after a stand-up only), Incorporeal off (bb2025), move undone; every deselect now ends the
    action through `END_PLAYER_ACTION` as Java does (Rust had stayed in the step). bb2016
    StepEndSelecting's `hideDialog` ported. Found by the gate: the bb2020 / bb2025 block
    chainsaw and the foul chainsaw wrote the report without the `ChainsawRoll` event (goblin
    bb2025 seed 1000085); emitted on every exit now. Tests from the Java for each. Gate: smoke
    15 + vampire, goblin, ogre, khemri, undead × three editions × 3 seeds = 60 games, all four
    verdicts identical (seeds 1000096-1000155).
  - [x] **R5.2d1** hired stars and mercenaries (12-05): the server decodes the command's star
    and mercenary position ids (mercenary skills by name, "" = none, both arrays or neither as
    Java's `initFrom`) into the step's hire lists; the engine already hires them and the sync
    already sent added players as `serverAddPlayer`. New: a player that leaves a team (a star
    the other side hires too, `addStarPlayers` :476-481) goes out as `serverRemovePlayer`
    before the additions, and the clients' copy drops it as `ClientCommandHandlerRemovePlayer`
    does. Tests: the decode, the removal and the diff after it.
  - [x] **R5.2d2** infamous staff: `Action::BuyInducements` has no staff list and bb2025
    `StepBuyInducements.addStaff` (:495-552, `ReportDoubleHiredStaff`, ALLOW_STAFF_ON_BOTH_TEAMS)
    is not ported; the decode drops `staffPositionIds`. Adding the field touches ~25 sites
    (agents, decision records). **Done 12-05:** `staff_position_ids` on the action (absent from
    the JSON when empty, so recorded decisions read as before), `addStaff` ported beside
    `addStarPlayers` (`<team>I<n>`, the double-hire removal, STAFF inducement off both teams,
    `ReportDoubleHiredStaff`), costed into the used gold; bb2016 / bb2020 ignore the list as
    their Java has no staff; the server decodes `staffPositionIds`. Tests: hire then double
    hire, the decode. Smoke 15/15, seeds 1000156-1000170.
  - [x] **R5.2d3** the dialogs never produced, the ModelChange kinds,
    `ServerCommandModelSync.transform(rules)`. **Closed 12-05 on evidence:** `transform` is in
    (`transform_list` for the changes, `transform_report` for the reports, the away coach's
    copy); only the animation is missing, owned by R5.1. Of the seven dialogs, Java's server
    builds DialogPilingOnParameter (bb2016 / bb2020 PilingOnBehaviour), DialogBuyInducements
    (bb2016 StepBuyInducements), DialogUseMortuaryAssistant and DialogBlockRollPartialReRoll
    (bb2020 StepApothecary / StepBlockRoll) only in bb2016 / bb2020 code, and Journeymen,
    TeamSetup and UseIgors nowhere (`grep "new Dialog...Parameter"` over ffb-server): none of
    them reaches a BB2025 game in Java either. The Rust bb2016 / bb2020 twins that should set
    them go with the twin re-ports (R4.2). The never-produced ModelChange kinds are a property
    of the server's diff (`model_change_diff`); a change it cannot express sends the whole game,
    which the client takes as Java's `serverGameState`.
  - R5.2 closed with its four sub-items (a, b, c, d1-d3).
- [x] **R5.3 Turn timer.** `util/util_server_timer.rs` is three no-ops: turn timer, timeout
  possible, illegal procedure, time in the game state. Split 12-05 (25 Java call sites in 17
  files), closed 12-05 (a, b, c):
  - [x] **R5.3a** the timer itself. `UtilServerTimer` start / stop / sync ported
    (UtilServerTimer.java:14-45) on `Game::turn_time_started` (Java `GameState.fTurnTimeStarted`;
    on the Game like the additional assists, because the steps reach only the Game);
    `Game::is_turn_time_enabled` (Game.java:491-494); `java_json::parse_date_millis` for
    `Date.getTime()`. The server's `ServerGameTimeTask` (scheduled every second) and the
    socket-closed handler now run it on the game, so `serverGameTime` carries real times.
    Tests from the Java for each, plus the task's broadcast. Nothing hashes or reports the
    times, so parity is untouched.
  - [x] **R5.3b** the call sites, all 25 now run the timer. **Done 12-05:**
    `UtilServerDialog.showDialog` / `hideDialog` (stop / start); StepEndTurn ×3 (stop +
    `setTurnTime(0)` closing the `!fNextSequencePushed` block, start after `startTurn` unless
    the end-game sequence is pushed: a local `end_game` flag where the tail pushes it);
    StepBlitzTurn ×3 (bb2025's set BLITZ after `startTurn`; Java's order restored, nothing in
    `startTurn` reads the mode); StepPlaceBall ×2; SideStep (bb2016, and the bb2020 body bb2025
    runs); server side `syncGameModel` (`server_game_sync::sync_game`), `startGame`,
    JoinApproved (its "Game has no started field" note was stale; it now reads
    `game.started`). Tests: dialog stop / restart, the Blitz! restart. Smoke 25 games (human v
    orc bb2025, amazon bb2020, dwarf bb2016, vampire bb2025 / bb2020): parity, reports,
    events, stacks 25/25.
  - [x] **R5.3c** timeout and illegal procedure. **Done 12-05:** CLIENT_ILLEGAL_PROCEDURE was
    already handled by the server (AbstractStep.handleIllegalProcedure); what was missing is the
    consumer: no StepInitSelecting read `timeoutEnforced`. Now `if (timeoutEnforced || fEndTurn)`
    in all three (bb2025 also publishes CHECK_FORGO for the timeout, :457-462). The time task
    syncs the model when `timeoutPossible` flips (ServerGameTimeTask.java:29-31). The whistle
    it passes is not sent: the server's model sync sends no sounds at all (R5.2). Tests: the
    enforced timeout ends the turn (bb2025 with, bb2020 without CHECK_FORGO), the task syncs
    after a flip. Smoke 15 games, three editions: parity, reports, events, stacks 15/15.
- [x] **R5.4 Persistence and resume** (closed 12-06: a..f). `GameCache::queue_db_update` is called only from tests and
  writes an empty blob; `query_from_db` returns undecoded gzip; `GameState::init_from` reads
  Rust's own format with no step stack; `load_game_state_by_id` reads the cache only. Port the
  Java game-state JSON with the step stack, DB login, team setups for every team. Split 12-05:
  - [x] **R5.4a The dump and the step base** (12-05): `FFB_GAMESTATE_DIR` in both harnesses.
    ParityRunner writes `GameState.toJsonValue(false, 0)` at each activation ("act") and each
    dialog ("dlg:<id>"); the runner writes `DriverGameState::to_json_value` at each activation.
    The Rust side has the stack top first (`StepStack.push` inserts at 0), each entry as
    `AbstractStep.toJsonValue` (Java step name, IStepLabel value via `labels::to_java`, a fresh
    StepResult) and `Step::json_fields` for the subclass keys (none yet), plus the current step
    and the game. `scripts/gamestate_check.py <dir>` pairs the "act" lines and lists, per step
    id, the keys that are MISSING, EXTRA or DIFFER. First run (bb2025 human, 2 games, 303 pairs):
    0 stack differences, 19 step ids missing their own keys. Java's "dlg" lines are the fixture
    source (86 step ids in one game). Tests `labels_map_to_the_java_istep_label_values`,
    `game_state_json_lists_the_stack_top_first_with_abstract_step_keys`.
  - [x] **R5.4b Step fields to JSON** (closed 2026-12-06, `6f12b7d15`, `da52f7ca0`,
    `81cc687d8`, `d451bf23d`, `b12d11eac`, `423714442`). `Step::json_fields` from each Java
    class's `toJsonValue` for every step id the dumps show: bb2025 94, bb2020 90, bb2016 74
    (the bb2020 / bb2016 edition classes ported by two parallel agents, edition directories
    only, reviewed: no removed lines). Helpers: `step/step_json.rs` (labels, coordinates, player
    states, skills per edition, injury-type and pass-result names), re-roll names
    (`re_rolled_actions::java_name`, `re_roll_sources::java_name`), `InjuryResult::to_json_value`.
    Step results: `push_self` steps and Java's `super(gs, NEXT_STEP)` constructors write
    NEXT_STEP. Test `step_json_writes_the_java_keys` over `java_step_json_keys.json`
    (`scripts/gen_step_json_keys.py`), NOT_PORTED empty; `gamestate_check.py` (ids paired by
    team and shirt number) shows 0 differences on 22 games across the three editions (human, orc
    v skaven, dwarf v elf, undead v amazon with a pass-block kick-off). Engine fixes found on
    the way, each 1:1 with a test: StepKickoffAnimation's parameter key, bb2025 StepBlitzTurn and
    mixed StepPassBlock re-push themselves (push_self), bb2020 / bb2016 StepApothecary no
    passedRegeneration, mixed StepSwarming limitingAmount / -1 defaults, StepMissedPass doRoll
    default. Known gaps, each in the step's doc comment: Java Boolean fields Rust keeps as
    `bool` (written when Java would / when true), StepMoveDodge `rollModifiers` (Rust keeps no
    modifier list), StepJump `status`, Java HashSet orders written sorted, bb2020 blockRoll's
    `proIndex` / `blockDieIndex` from one Rust field.
  - [x] **R5.4b2 The context objects**: `DropPlayerContext` (StepHandleDropPlayerContext) and
    `SteadyFootingContext` (StepSteadyFooting) `toJsonValue`; written by Java only when set, so
    they show only in games where a dropped player is being handled at a decision.
    **Found done 12-07** (came with R5.4c): `drop_player_context.rs` has both `to_json_value`
    (Java :179-200 / :113-128) and `from_json` (:149-176 / :90-110); bb2025 and bb2020
    StepHandleDropPlayerContext and bb2025 StepSteadyFooting write and read them, with tests
    (`step_handle_drop_player_context.rs` :485/:503). Known gap kept in the code: stateful
    deferred commands read back from Java JSON keep only their id.
  - [x] **R5.4c Step JSON back** (closed 2026-12-06, `c7434db37`, `4227c81d3`):
    `Step::init_json_fields` (Java initFrom) for every step id of the samples fixture
    (`java_step_json_samples.json`, `scripts/gen_step_json_samples.py`: 507 Java samples, bb2025
    88 ids, bb2020 96, bb2016 76), `DriverStepEntry::from_json` (StepFactory.forJsonValue +
    AbstractStep.initFrom), `step_json::JsonIn` readers, engine spellings for re-roll names
    (`engine_name`), `InjuryResult::from_json`, SteadyFootingContext / DropPlayerContext JSON.
    Test `step_json_reads_back_the_java_json`: every sample decodes and encodes back to itself,
    NOT_PORTED empty. Three agents in disjoint directories; review: no removed logic. The round
    trip exposed write-side gaps, fixed: scatterBounds, moveDodge rollModifiers (Java HashSet
    order), animalSavagery playerIds order, steadyFootingContext. Known gaps in doc comments:
    playerIdSingleUseReRoll on 8 bb2016 steps without the field, passBlock oldPlayerStates read
    back as the raw array, StepJump status, catchScatterThrowIn reportList, modifiers back with
    value 0, deferred commands back by id only.
  - [x] **R5.4d The rest of GameState** (closed 2026-12-06 but d2): `DriverGameState::
    write_state_json` writes gameStatus, playerIds (zapped), swarmingPlayerActual, passState,
    blitzTurnState, prayerState, activeEffects from the Game (`PrayerState::to_json_value`,
    `BlitzTurnState::to_json_value`, test from the Java class). `gamestate_check.py` compares them
    as `GameState.<key>` (team ids paired too): equal in bb2025 / bb2020 / bb2016 games except the
    PassState below. The game log is left out (Java's dump omits it: `toJsonValue(false, 0)`;
    R5.4f writes it).
  - [x] **R5.4d2 PassState as a shared object** (12-06): `Game` holds the rest of Java's
    PassState (pass_catcher_id, pass_result = PassResult.name(), pass_skill_used,
    pass_thrower_coordinate, pass_deflection_successful), reset where Java's StepPass constructor
    builds `new PassState()` (the driver's pass-sequence push); bb2020/bb2025 StepPass load and
    store result / skill flag around `execute_step`, CATCHER_ID reaches the game through the new
    `Step::set_parameter_in_game` (also for a hand-off, whose StepPass never runs). The GameState
    JSON writes the game's pass state (thrower square as the FieldCoordinate object). Measured:
    `gamestate_check.py` OK on 8 games / 1075 dumps (bb2025 human, undead v amazon, bb2020 human,
    bb2016 dwarf v elf). Was: Java's PassState keeps the last pass's
    catcherId, result, passSkillUsed, throwerCoordinate (and interceptor / deflection /
    bombardier) until the next StepPass builds a new one; Rust carries them as step parameters
    inside the pass sequence, so the saved passState shows Java's fresh values. Mirror Java's
    write sites (StepPass, StepHailMaryPass, StepIntercept, StepDispatchPassing, PassBehaviour,
    the bomb steps) into a Game-level PassState. Seen: bb2020 human seeds 1006517-1006518,
    bb2025 undead v amazon 1006539.
  - [x] **R5.4e Resume** (closed 12-06): with `FFB_RESUME_CHECK=1` (the state saved as
    Java's JSON and reloaded at EVERY decision) the smoke cells are 5/5 in all three editions and
    bb2025 elf / bb2020 elf / bb2025 undead v amazon / bb2020 dwarf v chaos / bb2016 human v orc
    / bb2025 skaven v lizardman are 4/4 each (24/24, fresh seeds). Was: a game saved at a decision and loaded continues as the original
    (parity on the resumed half); `GameState::init_from` on Java's format. 12-06 (`0eac3d284`):
    `DriverGameState::reload_from_json` (Java `GameState.initFrom` :515-575) and the runner switch
    `FFB_RESUME_CHECK=1`, which reloads the state from its JSON before every decision; the runner
    prints a state-string diff when a reload moves the hash. First finds: the Rust game had no
    `rulesVersion` option (fixed in `Game::new`); ActingPlayer strength/dodging/... are not in
    Java's JSON either (carried, as Java's live object keeps them). Open:
    - [x] **R5.4e1 Step JSON of mid-action steps** (`e37d221af`, 12-06): 127 Java step
      classes wrote keys their Rust struct did not (`scripts/step_json_gap.py`: Java `toJsonValue`
      keys vs `fn json_fields`); they were never on the stack at a dumped activation, so R5.4b's
      fixture missed them. Ported in four batches, each with a round-trip test.
    - [x] **R5.4e1b Step JSON readers** (12-06): 44 step files wrote JSON but had no
      `init_json_fields` (`scripts/step_json_reader_gap.py`, now only the false hit
      abstract_step_with_re_roll.rs); R5.4c's read-back test passed only because its Java samples
      held default values (StepKickoffAnimation lost `touchback` -> a touchback ball was caught).
      Each reader in Java initFrom order with a round-trip test.
    - [x] **R5.4e2** smoke green under `FFB_RESUME_CHECK=1` (12-06, see R5.4e). Carried across a reload, as Java's
      live objects would keep them: `Step::unsaved_json` (fields Java's toJsonValue omits:
      StepGoForIt ballAndChainGfi, StepPushback stack/chain defender/mode, the open-dialog bridges
      of pushback / intercept / drop-player-context / ball-and-chain / catch), InjuryContext
      sufferedInjury, ActingPlayer fields Java does not write and the Rust-only bridges. Read back
      as Java does: injury-type answers (is_caused_by_opponent, is_worth_spps) from the type
      (`378e968dc`).
      Measured 12-06 after R5.4e1b (n=4 each): bb2025 4/4 parity + reports, bb2020 4/4 parity,
      bb2016 0/4 (reaches steps 58-68). Remaining bb2025 differences are the extra passRoll event
      = R5.4d2. Next: bb2016 (scratchpad resume_ab.py: one seed with/without the reload under
      FFB_DRIVE_TRACE + FFB_DICE_TRACE, first differing line).
  - [x] **R5.4f DB** (closed 12-06): `queue_db_update` writes the gzip of the JSON, `query_from_db` decodes,
    `load_game_state_by_id` reads the DB; DB login; team setups for every team.
    - [x] **R5.4f1** (12-06): the server GameState writes Java's `toJsonValue()` (the engine's
      game state + fStatus + the game log, `GameLog::to_json_value` / `init_from` ported) and
      `init_from` reads Java's format (`DriverGameState::from_json`; it read Rust's serde Game
      before); `util_json_gzip::gzip` / `gunzip` = Java UtilJson :115-158 (flate2);
      `queue_db_update` writes the real blob (was empty), `query_from_db` returns the GameState
      (gunzip + initFrom); `ServerCommandHandlerReplay` replays a DB game (Java :45-51) and
      `JoinApproved.loadGameStateById` loads, caches and re-queues it (Java :226-248). Tests:
      gzip round trip, blob -> GameState, GameState JSON round trip, GameLog round trip,
      `DriverGameState::from_json`.
    - [x] **R5.4f2** (12-06): `UtilBackup` save / load in Java's format (gzip of
      `toJsonValue()`, gunzip + `initFrom`, DB fallback; S3 needs an AWS client, not ported);
      team setups saved and deleted for any team (Java `UtilServerSetup.saveTeamSetup` /
      `deleteTeamSetup`: the cache that stands in for the table takes them, the DB statements run
      when a pool is configured; they were ignored). DB login was already ported (the join's
      `DbPasswordForCoachQuery` with a DB, BACKLOG §P deviation without one).
- [x] **R5.5 Admin.** (closed 12-08 night: every sub-item done; the two command-line tools
  completed -- AdminConnector and GameStateConnector read their URLs from the server
  properties by ServerUrlProperty (they took hand-made template maps), print Java's lines, the
  message URL-encoded, a missing argument an error, and run as the `ffb-admin` /
  `ffb-gamestate` binaries with Java's `-inifile` / `-override`; tests.) `/admin`, `/gamestate`, `/backup` servlets mounted (only `/command` and a
  file route are, `fantasy_football_server.rs:117,131`) and complete (`AdminServlet` 186 / 673,
  `GameStateServlet` 73 / 224, `AdminConnector` 78 / 222); internal commands `ClearCache`,
  `FumbblGameCreated`. Split 12-05:
  - [x] **R5.5a PasswordChallenge** (12-05). `com.fumbbl.ffb.PasswordChallenge` was an empty
    data holder; six sites (the Admin / Backup / GameState servlets' challenge and check, both
    connectors, `UtilFumbblRequest.createFumbblAuthChallengeResponse`) and the client's
    `LoginLogicModule.createResponse` used "challenge:password" or nothing. Ported 1:1
    (`fromHexString` with `Character.digit`, `toHexString`, `concat`, `xor`, `md5Encode`,
    `createResponse` = MD5(OPAD + MD5(IPAD + CHL))); MD5 written out (no crate offline),
    checked on the RFC 1321 suite; the challenge / response values in the tests were printed by
    Java's own class. The admin password property is the MD5 hex, as Java reads it.
  - [x] **R5.5b1** `/admin/*` mounted (12-05), as Java beside `/command/*` and before the file
    servlet's `/*` (a test builds both routes together); the password and salt are
    `FFB_ADMIN_PASSWORD` (MD5 hex) / `FFB_ADMIN_SALT`. The servlet returns its effects and the
    route carries them out: close (`InternalServerCommandCloseGame`), delete (close, then
    `DeleteGame(id, true)`), upload, concede (`UploadGame(id, team)`), message
    (`sendAdminMessage` to every session), block / unblock (the blocking flag, now on the
    GameCache as Java's server holds it; JoinApproved:77 creates no game while it is set).
    The game-id commands write their element before the error, as Java. Tests: each effect,
    the element order, the flag at the join, the route merge.
  - [x] **R5.5b2** (closed 12-08 night: the backup's follow-up -- "Replay stored in file
    system" and ServerRequestLoadReplay(DELETE_GAME) on the request processor, which the server
    code reaches through `GameCache::request_context` (Java's `getServer()`); test -- and
    FumbblGameCreated, wired with R5.6d.) what is left of the admin commands: ~~list~~ (done 12-05: the route runs
    DbAdminListByStatusQuery / ByIdQuery when the DB is configured; `gameStatus` / `gameId` /
    `size` on the element) / ~~cache~~ / ~~stats~~ / ~~portrait~~ (done 12-05: the coach's
    SETTING_UI_LAYOUT from DbUserSettingsQuery; stats from Fortuna, the cache and the sessions,
    queueLength 0 as tokio's sender cannot read it; purgetest from DbTestGameListQuery with the
    deletes; shutdown stops the process after answering; `initiated` in Java's timestamp form;
    `/backup` save and load and `/gamestate` wait on the request processor, R5.6, and the
    game-state JSON, R5.4, so they are mounted with those) need the
    DB queries and the GameCache view (cache done 12-05: Java's handleCache over the GameCache
    and the session manager), ~~schedule its game-id listener~~ (done 12-05: the
    schedule command carries Java's game-id listener, the handler notifies it, `/schedule`
    validates, refuses while blocked, dispatches, awaits the id and writes `<gameId>`), backup / forcelog /
    loglevel the request processor (R5.6) and a debug log, redeploy and shutdown the process;
    `/gamestate/*` and `/backup/*` mounted; ~~`ClearCache`~~ (12-07: Java has no handler and
    no sender for it, a dead class there; nothing to port), `FumbblGameCreated` (consumed only
    by StepInitStartGame's FUMBBL-mode branch :61/:94-99; it waits for that branch, R5.6 --
    FUMBBL mode IS in scope by the 2026-12-02 decision, the earlier "out of scope" here was
    wrong; the step's start gate itself was ported 1:1 on the way).
    12-06: `/gamestate/*` mounted (GET challenge / get / reset, POST set): get answers the game
    state JSON (cache, else UtilBackup file / DB) with Java's includeLog (bool or log limit),
    reset is the full `GameStateService.resetStepStack` (stack cleared, the edition's Select
    pushed and started, new PassState), set reads posted Java JSON into the cache after closing
    the game's sessions and queues the DB update. Left of `/gamestate`: ~~`result`~~ (done 12-07
    23:55: handleResult :137-152, the cache else UtilBackup, `FumbblResult(game).toXml(true)`,
    404 otherwise; route test) and ~~`behaviours`~~ (done 12-07: the Java names from a table generated per edition
    by `scripts/gen_skill_behaviour_names.py`, Scanner's most-recent-rules choice; test).
    Former question: Java's
    `handleBehaviours` (:210-225) answers `{skill class canonical name: behaviour class
    canonical name}` for the game's skills, a Java class-path detail; drop it from the Rust
    server (404 as an unknown method today), or emit the Java names from a generated table?
    12-06: `/backup/*` mounted (challenge, save, load): save checks the response and runs
    `ServerRequestSaveReplay` (cache, else DB; UtilBackup.save; BACKUPED; queueDbUpdate and the
    player markers) on a task; load answers `UtilBackup.loadGameState`'s JSON, gzipped when
    the request accepts gzip, without a response check as Java. Left: the save's follow-up
    `ServerRequestLoadReplay(DELETE_GAME)` (fetches BACKUP_URL_LOAD, R5.6). `/admin/backup`
    done 12-06 (AdminEffect::SaveReplay, the same request). Found on the way (own item R5.5b3):
    `queue_db_update` writes `game.status.name()` where Java's DbGamesInfoUpdateParameter:51
    writes `gameState.getStatus().getTypeString()` (" " when null).
  - [x] **R5.5b3 One game status, as Java's GameState.fStatus** (12-06). Rust held two:
    `GameState.status` (socket closed PAUSED, replay REPLAYING) and `Game.status` (the engine's
    start / end, UtilServerStartGame's PAUSED check), so a game paused by a closed socket never
    resumed as paused, and the games-info row wrote `name()` where Java writes the type string
    that DbAdminListByStatusQuery asks for (no game was ever found by status). Now
    `GameState::get_status / set_status` are the game's status; the info row writes the type
    string; the admin list reads it back with `GameStatus::from_type_string` (Java
    GameStatusFactory.forTypeString). Tests: the status column, set_status on the game and in
    the JSON, forTypeString.
  - [x] **R5.5b4 DebugLog** (12-06). The Rust DebugLog sat in ffb-engine with a "Phase ZU"
    stub for its writes and nothing held it. Moved to `ffb-server/src/debug_log.rs` (Java's is
    a server class) and ported 1:1: logInternal's header and files (main log, `replays.log`,
    split per-game `<base>/<id/1000>/game_<id>.log`), forceLog, closeResources (zip + delete),
    cleanLogsFromCrash, getLogFiles. The server builds it from `FFB_LOG_FILE` / `FFB_LOG_FOLDER`
    / `FFB_LOG_LEVEL` / `FFB_LOG_FILE_SPLIT` (Java SERVER_LOG_*); `/admin/forcelog` and
    `/admin/loglevel` act on it. ClearCache: Java never sends or handles it (only its class
    and NetCommandId mention it), nothing to port. FumbblGameCreated is FUMBBL mode (R5.6).
  - [x] **R5.5b5 DebugLog call sites.** (closed 12-08 night with R5.5b5d.) Java logs client / server / replay commands
    (`logClientCommand`, `logServerCommand` ×3, `logReplayCommand`, `logCurrentStep`) and
    errors through `getDebugLog()`; the Rust server writes `log::` lines at those places
    (server_communication, the timer tasks, db_transaction, redeploy, delete_game,
    add_loaded_team, file_servlet). Port the command loggers with the session manager and
    route the sites. 12-07: the incoming half done -- `logClientCommand` / `logReplayCommand`
    (ServerCommunication :125-129) at the dispatch loop, before any lock is taken (the
    GameCache carries the DebugLog; internal commands, which Java logs too, have no JSON form
    in Rust and are not logged). 12-07 evening: the outgoing game-state variants done --
    `logServerCommand(level, gameId, command, flag)` at every game-log send (model sync and
    game state `->HS` + ` ->A`, add / remove player, sound and talk `->AC`, spectator talk
    ` ->S`); the GameState carries the server's DebugLog from the GameCache. Test; gui_check
    1/1. Left (R5.5b5c): the per-session variant `logServerCommand(level, command, session)`
    for the `send(session, command, true)` sites (status, join, game list, private talk),
    which needs the session's role and `game.getStarted()`.
    **R5.5b5c done 12-07 22:50:** DebugLog's three `logServerCommand` overloads 1:1 (:165-200;
    the game-id one checks the level only, the old helper also honoured forceLog), and
    `send_session_logged` / `send_sessions_logged` (ServerCommunication.send(.., true)
    :300-314) at every in-game site: private talk, team setup list, game state on a spectator
    join, join, leave, user settings, the three statuses, markings. Pre-join sends (version,
    password challenge, game list, team list) stay unlogged, as Java's per-session variant
    writes nothing for a session in no game. **Found on the way (GUI bugs):** the two marking
    handlers sent hand-built JSON (`{"id": ..}`) the Java client cannot decode; now the
    protocol commands (`ServerCommandUpdateLocalPlayerMarkers`, `ServerCommandAutomaticPlayerMarkings`),
    and `markForPlayer` (:77-96) writes the FIELD MODEL's markers and syncs the model as Java
    instead of sending a local-markers command to the coach. Tests: per-session flags, the
    field-model write + sync, the wire JSON. Workspace green.
  - [x] **R5.5b5d the remaining DebugLog lines** (split 12-07): Java writes ~170 more
    `getDebugLog().log(..)` lines -- every generator's "push sequence" line, AbstractStep
    `logCurrentStep`, the CatchScatterThrowIn traces, StepInitStartGame, and the server
    error paths (UtilBackup, the DB serialized-game classes, the FUMBBL requests, JoinApproved
    ×13). The engine crate has no DebugLog; a hook on the driver (step pushes, current step)
    reaches the generator and step lines in one place. Diagnostic output only: no game state.
    `/admin/logfile` done 12-06 (handleLogfile :252-338 over getLogFiles:
    zipped bytes then the plain lines gzipped, the attachment name, 404 / 400 as setError).
    **JoinApproved done 12-08:** the eleven standalone WARN lines of
    ServerCommandHandlerJoinApproved (:57-151, :230-242, incl. the logWithOutGameId replay line)
    under Java's game ids; test `the_join_trace_lines_are_logged_as_java_writes_them`. The two
    FUMBBL-mode lines (:161 "Kick starting", :170 "Check gamestate") wait for that branch (R5.6).
    Left: the generator / AbstractStep lines (driver hook), CatchScatterThrowIn, StepInitStartGame,
    UtilBackup, the DB serialized-game classes, the FUMBBL requests.
    **12-08 evening, the driver hook:** `DriverGameState::begin_step_log` / `take_step_log` collect
    Java's `logCurrentStep` line ("Current Step is <STEP_ID>", GameState.startNextStep, DebugLog
    :276-281) for every step the driver pops; the server turns it on when its DebugLog logs DEBUG
    and writes the lines in `sync_game`. `StepIdFactory::java_constant` prints Java's enum constant
    (four differ from the name). Tests; smoke 55/55. **The generators' lines too:** every one of
    Java's 73 `pushSequence` DEBUG lines ("push blockSequence onto stack", Special Effect with its
    player) rides on its Rust generator's first `SequenceStep` (`Sequence::build_logged`, the
    `push_log` field) and the driver writes it at the push; bb2016 BlitzBlock carries its own over
    the shared Block steps. Test; smoke 55/55. **Step-written lines too:** `Game::debug_lines`
    (transient, `Some` only while the server collects) + `Game::debug_log(level, text)`; the
    driver moves them into its step log after each step, in Java's order, each with its level.
    Wired: CatchScatterThrowIn's traces in the three editions (catchBall / scatterBall /
    bounceBall / scatterBomb / throwInBall / pushCurrentStepOnStack) and StepInitStartGame's
    "START GAME a vs. b" + "Options ..." / "Default Options" at WARN (`GameOptions::changed_options`
    = Java `isChanged`). Tests; smoke 55/55. Still left: AbstractStep's skill-command modifier
    lines (they print Java's anonymous class names, `PassBehaviour$1`, which have no Rust
    counterpart), UtilBackup, DB, FUMBBL requests (server side, no engine channel needed).
    **12-08 night, the FUMBBL requests' lines:** `HttpClient::debug_log` (Java's requests reach
    the log through their `server`); the live server's client is `ServerHttpClient` (reqwest +
    the server's log, `server_client`). Written now: UtilFumbblRequest :47 (every gamestate
    answer) and :100-103 (challenge request / answer), CheckAuthorization :94-96,
    PasswordChallenge :51-54, UpdateGamestate :41, UploadResults :59-65; the new create / check
    / resume / remove / talk requests wrote theirs already. Test. Left: UtilBackup, the DB
    serialized-game classes, AbstractStep's modifier lines.
    **Then UtilBackup and the DB:** `load_game_state` writes "Replay loaded from file system." /
    "... database." to the server log (was `log::warn!`) and a failed read; a failed backup write
    is logged (UtilBackup :63-65). `DbConnectionManager` carries the server's log (Java's
    statements reach it through `getServer()`): DbGamesSerializedUpdate's TRACE size line
    (`serialized_update_line`, test), DbGamesSerializedQuery's "loaded CurrentStep ..." and
    DbTransaction's exception + "*** DbTransaction Content ***" + failed commit lines.
    **Closed 12-08 night** with two kinds of Java line that cannot be reproduced, both
    diagnostic only: text the JVM makes up (AbstractStep's skill-command modifier lines print
    anonymous class names like `PassBehaviour$1`; publishParameter / consume TRACE lines print
    each value's `toString`, `Object@hashcode` for several step parameter types) and
    DbTransaction's per-statement lines (the JDBC driver's `PreparedStatement.toString()`).
- [x] **R5.6 FUMBBL mode.** (closed 12-08 night with R5.6f) `ServerRequestProcessor::run()` started outside tests, `ServerMode`,
  the request classes (`FumbblResult` 38 / 319), result upload, `UtilServerHttpClient`,
  `ServerCommunication` (75 / 430). Split 12-06:
  - [x] **R5.6a The request processor runs** (12-06). Java starts one processor with the
    server (:247-248), a thread taking requests off its queue and retrying a failed one every
    second (`handleRequestInternal(request, true)`). Rust built two (the markings / replay one
    and a private one for uploads) and never ran either, so a queued markings load, replay
    load or upload did nothing in a live server. Now `ServerRequestProcessor::start` runs
    Java's loop on its own thread (parked while empty, `add` unparks), the factory starts one
    and every handler shares it. With the retry live, the markings requests return Java's
    result: `loadAutomarkingConfig` catches everything (:27-35) and hands back the empty
    config on a failed fetch, a null, empty or malformed body (Rust returned `Err` or `None`
    and skipped the dispatch); FumbblRequestLoadTeam catches a failed load as an invalid team
    (:66-71) instead of retrying. Tests: the started processor takes later requests and
    retries a failure once a second; the empty config on every failure; the team load error.
  - [x] **R5.6b Update player markings as Java** (12-07). FumbblRequestLoadPlayerMarkings
    .process (:25-37) adds the session's auto marking, sets the sort mode and dispatches
    InternalServerCommandApplyAutomatedPlayerMarkings; the Rust adapter fetched and dropped the
    config. The game SessionManager now keeps Java's `autoMarkingBySession` (add / get /
    remove, cleared with the session); the handler removes it on a non-auto request (:38-40)
    and queues the request through MarkerLoadingService with the game, session and the
    command's sort mode. Test: auto stores the config with sort mode NONE and dispatches the
    apply for the game; non-auto removes it.
  - [x] **R5.6c The join's markings** (12-07). UtilServerStartGame queues a markings load for
    a joining spectator (sendServerJoin :80-87) and for each coach at the start (startGame
    :174-204) in both server modes; Rust queued them with no dispatch (loaded and dropped),
    passed no MarkerContext at all on the standalone path (JoinApproved), and dropped the DB
    rows of the non-auto branch. Now MarkerContext carries the dispatch channel and the
    session manager, the load is applied for the spectator's / home / away coach's session,
    JoinApproved passes the context (the factory's one processor, built before it), and the
    non-auto branch puts the stored markers on the game (`apply_player_markers`, Java
    DbPlayerMarkersQuery.execute(gameState, homeTeam)). Test: a queued join load stores the
    session's auto marking and dispatches the apply from that session.
  - [x] **R5.6d1 Server properties** (12-07). Java's server runs on the properties `main`
    loads (:296-324: `-inifile`, default `server.ini`, then `-override`); Rust had none, so
    `server.test`, the spectator cooldown and the `client.*` user settings were fixed values.
    Now `util/java_properties.rs` reads Java's Properties format (comments, `=` `:` and space
    separators, continuation lines, escapes), main loads the ini and the override as Java
    does (it still starts without an ini, the FFB_* environment then configures it; a named
    ini that is missing stops it), the GameCache carries them (`property`, Java
    `isInTestMode`), the talk handler reads the test mode and the cooldown from them, and the
    factory forwards the `client.*` keys in sendUserSettings. Started from
    `ffb-java/ffb/ffb-server` (the scripts do), the server now reads Java's own server.ini
    (`server.test=true`, `server.spectator.cooldown=20000`), as Java's does; the scripts
    pass the address, so the port is unchanged. Tests: the Properties grammar; isInTestMode.
  - [x] **R5.6d2 Server mode; test games as Java** (12-07). Java creates a game by name as a
    test game for a `test:` name, a STANDALONE server or a server in test mode
    (JoinApproved :78-80, `createGameState(START_TEST_GAME)` sets `testing`); Rust's
    `create_game_state` ignored the mode, so a standalone game was never a test game (the
    ownership check, the TEST_GAME talk commands and the close-time DB delete differed). Main
    now reads `ServerMode.fromArguments` (standalone when no mode is given, FUMBBL mode not
    being ported), the GameCache carries it, `create_game_state_testing` sets the flag and
    STARTING. Test: plain / `test:` / standalone names.
  - [x] **R5.6e Server settings from server.ini** (12-07, decided under the user's "prioritize
    correctness": Java-faithful). `util/server_setting.rs`: every setting is Java's
    `getProperty(key)` over the loaded ini + override, a non-empty `FFB_*` variable overriding
    (as `-override` overrides the ini). `FantasyFootballServer::with_properties` builds the
    DebugLog (`server.log.*`) and the DB manager (`db.*`) from them; `run` reads compression,
    admin / backup keys, `server.base.dir`, the timers and the session timeout; the end-game
    backup reads `backup.*`. Tests: the precedence, the period > 0 gate, the DB keys from the
    properties. Original question:
    Java's `ffb-java/ffb/ffb-server/server.ini` sets
    `db.*`, `server.log.*`, `timer.*`, `session.timeoutValue`, `backup.*` and
    `server.base.dir`. The Rust server reads these from FFB_* environment variables and, run
    from that directory without them (as gui_check / play_bot do), has no DB, no log files
    and no timers. Reading them from the ini as Java does would switch the DB on (MariaDB
    must then run) and write logs there. Map them onto the Java keys (Java-faithful), or keep
    the environment for these and read only the keys already wired (test mode, cooldown,
    `client.*`, redeploy)?
  - [x] **R5.6d3 StepEndGame's server tail** (12-07). Java's StepEndGame (:50-65) queues the
    finished game state for the DB and, for a game that is not a test game, the replay backup
    (ServerRequestSaveReplay in standalone; FUMBBL mode's upload is R5.6). The Rust server did
    neither. Now `take_end_game_tail` (once per game; a game loaded after its end counts as
    done) and `run_end_game_tail` run after a coach's command and after a bot's, the DB work
    off the cache lock. Test: taken once, test flag carried, not for a loaded finished game.
  - [x] **R5.6d** (12-07 evening: `FumbblResult` ported 1:1 -- the full `<gameResult>` XML from
    the game, team results, casualties, inducement list with stars / mercenaries' added skill /
    staff / cards, player SPPs and statistics, injuries, gained hatred; the upload request builds
    it from the game as Java :58-59; 4 tests. Left below.) ~~the
    FUMBBL_PLAYER_MARKINGS / BACKUP_URL_LOAD URLs from the properties~~ (done 12-07 23:30:
    `util/server_url_property.rs`, ServerUrlProperty 1:1 with `url(Properties)` :76-100; the
    markings handlers, both MarkerContexts, the replay and upload-game handlers read it from
    the loaded properties instead of ""; tests);
    StepEndGame's server tail (:58-65: a non-test game queues ServerRequestSaveReplay in
    standalone, FumbblRequestUploadResults in FUMBBL mode) and StepEndTurn's
    FumbblRequestUpdateGamestate; handleInvalidTeam, the FUMBBL requests, result upload.
    **12-08 evening:** the password challenge follows the server mode (it was built with FUMBBL
    mode hard-coded off): `password_challenge_handler_for` reads the mode at the command, as Java
    :31, and in FUMBBL mode fetches from fumbbl.auth.challenge; test. All 17 Java FUMBBL request
    classes have their Rust file; what is left is wiring each FUMBBL-mode branch to them.
    **StepEndGame's FUMBBL upload wired** (Java :60-61 + FumbblRequestUploadResults.process):
    `run_end_game_tail` in FUMBBL mode runs `fumbbl_upload_exchange` (the FUMBBL user's challenge
    response, the result XML POSTed to fumbbl.result, `<result>` / `<description>`) and on
    success marks the game UPLOADED, queues the DB update, logs "GAME UPLOADED", saves the replay
    and removes the FUMBBL gamestate; the clients get ReportFumbblResultUpload in a sync. Test of
    the exchange (mock HTTP). **StepEndTurn's gamestate update wired:** the three StepEndTurn
    editions raise `Game::fumbbl_update_pending` where Java calls `updateFumbblGame` (non-test,
    REGULAR / new half / touchdown; transient, unhashed); the server takes it after every coach and
    bot command and, in FUMBBL mode, sends FumbblRequestUpdateGamestate (challenge, id, half,
    turn, score, spectators), a failure being reportFumbblError (ERROR line, FUMBBL_ERROR status
    to the game's sessions). Tests (engine flag, take-once, exchange); smoke 55/55. Left: the
    join flow's FUMBBL branches (authorization, team list / team load, create / resume / check
    gamestate), handleInvalidTeam, the talk upload.
    **12-08 night: the join flow's team half wired, 1:1 with Java.** JoinApproved in FUMBBL mode:
    sendTeamList queues FumbblRequestLoadTeamList (the FUMBBL teams XML read into `TeamList`
    and sent to the session), joinWithTeam queues FumbblRequestLoadTeam (invalid team ->
    UtilServerGame.handleInvalidTeam: ERROR line, FUMBBL_ERROR status, closeGame), joinWithoutTeam
    kick-starts a started game or queues FumbblRequestCheckGamestate (and, standalone, now runs
    `addDefaultGameOptions` as Java :176). The chain behind it: AddLoadedTeam hands
    FumbblTeamLoaded back (non-SCHEDULED game; "GAME SCHEDULED" now a WARN debug-log line),
    FumbblTeamLoaded queues CheckGamestate when both coaches are in, CheckGamestate (OPTIONS URL
    for a test game, CHECK otherwise; reportFumbblError on a bad answer) copies the FUMBBL
    options into the game (`GameOptions::init`, TEST_MODE -> testing) and queues GameChecked,
    GameChecked (rules from the options, FUMBBL_ROSTER_TEAM rosters on a blocking thread --
    its URL was "" before -- handleInvalidRoster, rosters applied) queues the DB update and
    starts the game. Found on the way: `TeamListEntry` was half a port (status, division, team
    value, treasury missing; JSON and XML now Java's 7 keys; `Team` still drops `<division>`);
    the FUMBBL gamestate answer was read by a line scanner that dropped `<options>`
    (now XmlHandler, `GameOptions` reads `<option name value>`); the coach (and password) were
    never URL-encoded into the four FUMBBL URLs Java encodes (`url_encode` = URLEncoder). Tests
    for each step; workspace green, gui_check 1/1. **Then the Join handler:** FUMBBL mode
    queues FumbblRequestCheckAuthorization (OK -> JoinApproved with FUMBBL's account
    properties, else ERROR_WRONG_PASSWORD), and the lobby list is Java's (a player: the coach's
    open games from the database, DbGameListQueryOpenGamesByCoach; anyone else: the ACTIVE games
    of the cache) sent as Java's ServerCommandGameList -- it was every cached game id in a
    serde shape the GUI cannot read; `GameListEntry` / `GameList` ported with Java's 8 keys.
    **Then create gamestate:** StepInitStartGame in FUMBBL mode (transient `Game::fumbbl_mode`,
    set by the server before each command) raises `fumbbl_create_pending` and waits; the server
    takes it after the command (`after_engine_command`, now one tail for every engine command)
    and queues FumbblRequestCreateGamestate (challenge response first; a test game is created at
    once, else FUMBBL_GAMESTATE_CREATE, reportFumbblError on a bad answer), whose
    InternalServerCommandFumbblGameCreated reaches the step as `Action::FumbblGameCreated`.
    Tests (step, take-once, request); smoke 55/55 incl. vampire / ogre x3.
    **Then resume and remove:** `run_start_game` passes Java's `resumed` (the game already had
    its step stack -- it was always false, so a resumed game reloaded every coach's markers,
    which Java skips, :163-168) and the server mode; a resumed FUMBBL game queues
    FumbblRequestResumeGamestate (challenge, id, teams, half, turn, score, spectators;
    reportFumbblError). GameCache.closeGame's tail (:360-366): FUMBBL mode and not
    REPLAYING / LOADING -> FumbblRequestRemoveGamestate (reportFumbblError, then
    closeResources), else `DebugLog::close_resources` at once; the upload tail's inline removal
    now uses the same request (it skipped the error report and closeResources). Tests;
    workspace green, gui_check 1/1. **Then the talk upload** (ServerCommandHandlerTalk :84-99):
    the session mode (HOME / AWAY / ADMIN / DEV / SPEC) and, in FUMBBL mode,
    FumbblRequestUploadTalk (`chat=<Talk JSON>` to fumbbl.talk, every step logged at DEBUG,
    failures logged); `Talk` / `SessionMode` completed in place (ffb-engine; JSON, `name` /
    `valueOf`, Java's variant names). **R5.6d closed 12-08 night:** every FUMBBL-mode branch of
    the Java server is wired to its request; only the R5.6f question is open.
  - [x] **R5.6f Java removes a started game's name mapping.** Answered 12-08 (user: "As long
    as you support everything Java does, you can add this feature on top"). Done: StepInitStartGame
    raises `remove_name_mapping_pending` once started; the server (command handler via a task
    after the cache lock, bot loop under it) calls `GameCache::remove_mapping_after_start`, which
    drops the mapping as Java does for every game except the Rust-only bot game, whose name stays
    for spectators. Tests: step (Java :92-93) and cache; gui_check 1/1. Question as asked:
    StepInitStartGame :93 `gameCache.removeMappingForGameId(id)` once the game has a start date
    (both modes): afterwards a join by that name creates a NEW game. The Rust server keeps the
    mapping, and the Rust-only bot game (`FFB_BOT_GAME`) relies on it ("spectators may join it
    by name"). Port Java's removal (bot-game spectators then join by id), or keep the mapping?
- [x] **R5.7 Replays and spectators.** (closed 12-08: sub-items a, b1-b5 and b all done; the
  last one leaves nothing outside FUMBBL mode, R5.6.) `ServerReplayer::run` started, `ReplayCache` on socket
  close, `UtilServerReplay`, spectator join and sync, `ClientReplayer`. Split 12-05:
  - [x] **R5.7a The game log and the in-game replay** (12-05). Nothing was ever added to a
    game's GameLog, so a CLIENT_REPLAY replayed nothing, and the queued replay was never sent.
    Now every command Java logs (`sendAllSessions` / `sendHomeSessions` /
    `sendSpectatorSessions`: game state, model syncs, add / remove player, talk, sound) goes to
    the log as the home coach and spectators got it (decoded from the sent text; GameLog keeps
    the replayable ones); `start_server_replay` drains the replayer at once (Java's thread wakes
    on `add`); the marking-affecting check reads Java's `modelChangeArray[].modelChangeId`.
    Tests: the log, the replay sent with the logged commands, a marking-affecting sync.
  - [x] **R5.7b1 Reports survive the game log** (12-05). Java's `ReportFactory` ported
    (`report/report_factory.rs` + the generated per-edition table from the 182 concrete classes'
    `@RulesCollection`, `ReportIdFactory.forName` ignoring case), `ReportList.initFrom` /
    `toJsonValue`, `ServerCommandModelSync.initFrom(source, ..)` with the game's edition
    (`AnyServerCommand::from_json_in`); the sync's `toJsonValue` wrote only a report count.
    Test: 303 report JSONs written by Java (`report/java_report_fixtures.jsonl`, 249 edition x
    id kinds from the parity runs, `scripts/gen_report_fixtures.py`) decode to their edition's
    class and encode back identical. Found: `ReportInjury` (bb2016 and mixed) sent
    `injuryRoll` / `casualtyRoll` / `casualtyRollDecay` / `armorRoll` as `[]` where Java's
    array is null and the key absent (the GUI got empty rolls; the parity compare normalises
    `[]` away, so no suite saw it) -- fixed. Smoke 15/15 on the four verdicts, seeds
    1000226-1000240.
  - [x] **R5.7b2 One ReplayCache; socket close as Java** (12-05). Join replay wrote the
    factory's ReplayCache while transfer control, prevent sketching and replay status read a
    second, always-empty map, so a shared replay's state was never found: all five handlers
    (with socket closed) now share Java's one `getServer().getReplayCache()`. Transfer
    control and prevent sketching sent through the GAME session manager (replay sessions are
    not in it, nothing arrived) with hand-built JSON lacking the coach and using
    `preventSketching` for Java's `prevent`; now `sendAllSessions(ReplayState)` /
    `sendToReplaySession` with the typed commands. `ServerCommandHandlerSocketClosed` ported
    1:1: an ACTIVE game losing a coach goes PAUSED and is queued for the DB, the leave is
    `ServerCommandLeave` (the hand-built one sent `mode` and a list where Java sends
    `clientMode`, a count and `spectatorNames`), the last session closes the game
    (`GameCache.closeGame` via the close-game handler); a replay session's close removes its
    sketches for the others, sends the replay leave, hands control to the first coach not
    prevented from sketching (control change + allow sketching), and closes the replay when
    it was the last. Tests for each branch from the Java.
  - [x] **R5.7b3 handleByReplayState** (12-05). Java runs every command's handler and then
    `ServerCommunication.handleByState`; for a replay session (not PING / DEBUG_CLIENT_STATE)
    that sets its last ping and calls `ReplayState.handleCommand`, which stores a
    CLIENT_REPLAY_STATUS (commandNr, speed, running, forward). Neither existed, so the
    replay-status handler compared every status against the defaults and pushed repeats.
    Ported (`ReplayState::handle_command`, the factory's `handle_by_replay_state` after the
    handler). Tests: the state update; the same status twice is pushed to the other viewer once.
  - [x] **R5.7b4 Spectators do not play** (12-05). Java's `handleByGameState` passes a
    command to the game only from the home or the away coach's session (stamping its last
    ping). The factory took every session that was not the home coach for the AWAY coach, so a
    spectator's game command (move, end turn, concession, illegal procedure...) was applied as
    the away team's. Now neither-coach sessions are dropped before the game path. Test: a
    spectator's illegal procedure changes nothing, the away coach's enforces the timeout.
  - [x] **R5.7b5 close() as Java** (12-06). `ServerCommunication.close` (:292-298) is
    `session.close()` + `handleCommand(SocketClosed)` with the session still registered; Rust
    removed the session at once and queued nothing, so the SocketClosed that the socket task
    sent afterwards found no coach and no game: no leave for the others, an ACTIVE game never
    PAUSED, the game never closed by its last session (timeout task, admin close, set game
    state, a coach joining twice). Now `close` drops only the sender
    (`SessionManager::close_socket`, the replay twin) and queues SocketClosed; `GameCache::
    close_game` takes the session list itself (game cache before session manager, no guard
    held over the closes); JoinApproved's closeOtherSessionWithThisCoach goes through
    `communication.close` as Java (it removed the session directly). Tests: close then the
    leave to the other coach and the game PAUSED; the timeout, close-game and join tests on
    the queued close.
  - [x] **R5.7b** the rest: UtilServerReplay is ported (`util/server_replay.rs`, checked
    12-06 against Java :14-23) and the spectator join matches Java's :116-131;
    ClientReplayer is Java client logic (the Java GUI is kept), not server work. Left:
    spectator sync checks (verify what was meant), replays of finished games from the DB
    (R5.4 done; ServerRequestLoadReplay's BACKUP_URL_LOAD fetch is R5.6).
    **Closed 12-07:** the BACKUP_URL_LOAD template the replay and upload handlers fetch now
    comes from the properties (ServerUrlProperty, `2c…` R5.6d); replays of DB games run on
    R5.4's load; spectator sync = Java's sendHomeAndSpectatorSessions, which every model sync
    and game state goes through (`send_home_and_spectators` + the ` ->HS` log line), and the
    spectator join's game state (R5.5b5c). Nothing left that is not FUMBBL mode.
- [x] **R5.8 Talk commands.** (closed 12-07 with R5.8b) The 70 `handler/talk/*` sub-handlers dispatched from
  `server_command_handler_talk.rs`; the `todo!` in `talk_handler_injury_test.rs:56`. Java has
  65 concrete `TalkHandler` classes (the `*Live` / `*Test` twins differ in requirements).
  - [x] **R5.8a** the dispatch and the commands that only read. **Done 12-05:**
    `handler/talk/talk_dispatch.rs` = Java's `TalkHandler.handle` template (parse, requirements,
    run, `syncGameModel` when a privilege is required) over a `TalkCommand` list; the handlers'
    sends as `TalkSend` (sendPlayerTalk / sendTalk / sendSound / sendAdminMessage), carried out
    by `ServerCommandHandlerTalk`. Wired: Specs, Games, GameId, Emote (per-coach cooldown map
    on the server GameState), Sound, Sounds, Message, Options. Found on the way: a spectator's
    regular chat went to every session; Java's `sendSpectatorTalk` sends it to the spectators
    only (STAFF / DEV to all, indicator stripped) -- fixed. The talk handler took the session
    manager before the game cache, the reverse of the time task; now game cache first. No
    SERVER_TEST / SERVER_SPECTATOR_COOLDOWN property store yet (test *games* still meet
    TEST_GAME). Tests: spectator chat, `/specs` to the issuer, `/sound` in and out of a test
    game.
  - [x] **R5.8b** (closed 12-07: every Java TalkHandler command is in `talk_dispatch::handlers`,
    the Test / Live twins through the `TeamCommand` adapter; checked against the 49 concrete
    Java classes) the game-editing commands (Prone, Stun, Standup, Box, Injury, SetBall,
    MoveBall, SetPlayer, MovePlayer, Skill, Stat, ReRoll, Weather, TurnMode, Turn,
    UsedActions, Activated, Card, Prayer, Option, Roll, Redeploy, Playing, ResetState), each
    with its Test and Live twin; the `todo!` in `talk_handler_injury_test.rs`. **12-05:** a
    generic `TeamCommand` adapter (Test = Identity, PLAYER, TEST_GAME; Live = Decorating or
    Identity per the Java twin, SPEC, NONE, EDIT_STATE; the handler's own `syncGameModel`)
    wires Prone, Stun, Standup, Activated, ReRoll, Turn (Test and Live are different
    classes), Weather, UsedActions: 16 handlers. Activated parsed the flag with Rust's
    case-sensitive `parse::<bool>`; Java's `Boolean.parseBoolean` ignores case (fixed). Tests:
    `/prone`, Turn Test v Live and their requirements, `/set_activated TRUE`, `/set_rerolls`
    clamp. **12-05, second chunk:** Stat, Skill, SetBall, MoveBall, SetPlayer, MovePlayer
    (12 more). Stat / Skill send the changed player with `sendAddPlayer`
    (`server_game_sync::send_add_player`, factored out of the Raise Dead path; the clients'
    copy now replaces an existing player as Java's `ClientCommandHandlerAddPlayer` does).
    Skill looked the skill up edition-blind and printed its class name; Java uses the game's
    `SkillFactory.forName` and `Skill.getName()` (fixed: `/skill add Side_Step` is a skill in
    bb2016, not in bb2025). The base talk helpers printed coordinates with `{:?}`; Java's
    `FieldCoordinate.toString()` is "(x,y)" (fixed); SetPlayer's two state lines are two talks
    in Java. Tests: `/stat`, `/skill` per edition, away-coach mirroring, `/set_player`
    messages. **12-05, third chunk:** Option, TurnMode (Test / Live), Playing (Live only).
    `GameOptionIdFactory.forName` was a stub that accepted any string; ported 1:1 (ids ignoring
    case, then the 13 old FUMBBL names, else null). `/option` stored the raw string; Java builds
    the option with `GameOptionFactory`, sets the value and goes through `addOption` (mutual
    exclusions), then syncs once the game has started (fixed, test). **Fourth chunk:** Box
    (Test / Live; the Serious Injury rolled on the engine's dice, lent through the context) and
    Injury (Test / Live). The `todo!` in `talk_handler_injury_test.rs` is gone: Java's
    `updatePosition(position, true, ...)` is the model's `update_position_with_stats` with the
    team roster's position (test: a -MA injury takes MA 6 to 5); a null injury fails as Java's
    NPE does. Tests: `/box ko`, Live `/injury_home ni`. **Fifth chunk:** Prayer, re-ported:
    the old port took the dialog parameters from its caller (none ever came), skipped
    `hideDialog`, matched skills by class name and passed the TEAM id to `apply_selection`,
    whose implementations take the chosen PLAYER. Now 1:1: the dialog `initEffect` set up is
    read back and hidden, skills match the edition's display name, `applySelection` /
    `apply_skill_selection` get the player (and skill), the sync only at the end. Test: Knuckle
    Dusters' player choice answered with `/prayer 5 7`. **Card:** `CardFactory.forShortName`
    ported (`card_for_short_name_in`, short names generated from the 24 `new Card(name,
    shortName, ...)` of bb2016 `Cards.java`; bb2020's deck is empty; BB2025 has no `Cards`, so
    Java throws and the talk is chat), `/card` wired, tests. 54 of 65 handlers wired.
    **Roll** wired 12-05 with R5.9c (55 of 65). **ResetState** wired 12-07 (56 of 65): the
    adapter sets `TalkContext::reset_step_stack`, and the talk handler, which holds the whole
    GameState, runs `GameStateService.resetStepStack` before the talk and the sync (Java's
    order); before the game started it is chat (Java's reset throws). **Redeploy** wired 12-07
    with the server properties (R5.6d1): `/redeploy` (TEST_SERVER, DEV) and `/admin/redeploy`
    (Java :354-381: active games listed and everyone warned unless forced) run
    `RedeployHandler.redeploy` over SERVER_REDEPLOY_DEFAULT_BRANCH / FILE / EXIT_CODE, failing
    where Java throws (a missing property, a bad exit code after the write). All talk
    handlers in the list are wired.
- [x] **R5.9 Dice.** Fortuna, entropy pool and sources, `DiceRoller` as Java (today: wall-clock
  seed). **Closed 12-05** in three parts. **a** (`661cb8af4`): `Fortuna` 1:1 (clock-mixed key,
  rekeying, AES counter over the nonce, byte rejection, the 32 pools and `poolSelector`, the
  `IDiceRoller` delegate); Java's `Cipher("AES")` is ECB/PKCS5, so `doFinal(nonce)` is 32 bytes
  and the second rekey takes both blocks. AES itself written out (no crate offline), checked on
  FIPS-197 C.1-C.3; `EntropyPool` on SHA-256 with the digest's reset. The expected values were
  printed by Java's own classes (scratch program, nonce reset by reflection). **b**
  (`661cb8af4`): `GameRng` is the DiceRoller (test-roll queues per category, `rollDice(int)`
  reading General, an optional die source); the server's games draw from the server's one
  Fortuna from the first pregame die (`GameCache` holds it as Java's holds the server).
  **c**: every client command's entropy byte goes into Fortuna (`ServerCommunication:131-137`;
  `AnyClientCommand::get_entropy`); `DiceCategory` / `BlockDiceCategory` /
  `DirectionDiceCategory` / `DiceCategoryFactory` re-ported (they were a placeholder enum;
  away-team compass mirroring, Java's HashMap print order); the 22 `rollScatterDirection` and
  20 `rollBlockDice` sites read their categories (matched one for one with the Java calls);
  `/roll` wired, so R5.8's Roll is done. Smoke 15/15 on the four verdicts, seeds
  1000036-1000050. Left as Java leaves it: `NetworkEntropySource`'s reachability probes stay
  no-ops in the entropy task (their only effect is timing jitter).
- [x] **R5.11 Animations** (closed 12-08 night: R5.11a `fdbeb6d56`, R5.11b next commit; found 12-08 night by R5.1's server capture). Java's steps set a
  `StepResult` animation in 35 files (kick, pass, kick-off results, bomb, TTM / KTM, wizard,
  breathe fire, keg, swoop, punt, trickster, blastin, furious outburst, stalling throw);
  `UtilServerGame.syncGameModel` sends it in the model sync and the GUI plays it (ball and player
  flights, kick-off result pictures). The Rust engine sets none and the server sends none: the
  GUI shows the result without the animation. Port: a transient `Game::step_animation` like
  `step_sound`, each setAnimation site 1:1, the server's model sync writing it (and its away
  `transform`).
  - [x] **R5.11a** the BB2025 server path: `Game::step_animation` (transient, cleared per step by
    the driver, which snapshots on it), `model_sync_json` writes it (`transform()` for away), and
    every site the BB2025 dispatch reaches: phase StepKickoffAnimation; bb2025
    StepApplyKickoffResult (12 results), StepResolvePass, StepCatchScatterThrowIn throw-in,
    StepPuntDistance, StepResolveBomb, StepBreatheFire, StepTrickster, StepThrowARock,
    StallingExtension, StepThenIStartedBlastin (hitPlayer's last set wins, as Java), ttm
    StepInitScatterPlayer (both) and StepSwoop; mixed StepThrowKeg, StepWizard, First/Second
    MoveFuriousOutburst; PrayerHandler.initEffect (bb2025 + bb2020 StepPrayer). Tests from the
    Java: kick, kick-off results, pass (type, squares, interceptor), server away transform.
  - [x] **R5.11b** (smoke 55/55, workspace green) the bb2020 / bb2016 twins the driver routes
    (server hosts BB2025, so GUI-invisible; ported for 1:1). Known limit: Java syncs the model
    several times inside one step in bb2016 Throw a Rock (kick-off picture, then one rock per
    hit); the Rust driver sends one sync per step, so the step's last animation is what goes out: bb2020 StepApplyKickoffResult, StepResolvePass, shared StepCatchScatterThrowIn,
    special StepInitBomb, StepBreatheFire, block StepTrickster, StepStallingPlayer,
    StepThenIStartedBlastin, ttm StepInitScatterPlayer; mixed ttm StepSwoop; bb2016
    StepApplyKickoffResult, StepCatchScatterThrowIn, StepWizard, pass StepPass / StepMissedPass /
    StepSafeThrow, special StepInitBomb, ttm StepInitScatterPlayer; UtilServerCards.
- [x] **R5.10 `gui_check.py` as a gate** (Q4.5; **closed 12-09 afternoon** but the human
  two-window game, which is the user's and moves to R8.1): every team (generated setups; today 18 saved
  setups among 541 teams); scenarios for timer, resume, spectator, replay, admin, human v agent;
  the Rust server's command stream compared with the Java server's for the same seeded game.
  Then one human two-window game (user).
  **(a)** 12-09 night: `--generate-setups` (every team playable), human v agent 2/2, agent v
  agent 1/1. **(b)** 12-09 afternoon, on a portable MariaDB 11.4 (user OK, `D:/ffb_mariadb`,
  127.0.0.1:3307 only): `gui_check --scenario spectator | resume | admin | replay | timer`, all
  PASS on the Rust server -- spectator (a third client by game id, sends nothing), resume (server
  and clients killed 96 s in; a new server loads the game from the DB, clients rejoin by id, the
  game ends), admin (`/admin/list` names the game, `/admin/message` reaches both sessions),
  replay (a finished game replayed by id: replay state, serverReplay batches), timer (`/option
  turntime 1`; gameSetTimeoutPossible true sent once a turn passes a second). AiMain gains
  `-gameId`, `-spectator`, `-replay`, `-talk`, `-nosound`. The first DB runs found and fixed:
  the pool ignored db.user / db.password; `useMysqlDialect` was true for "mariadb" (init-db
  wrote HSQLDB DDL); StepInitSelecting / StepSpectators never asked for their queueDbUpdate (no
  save between creation and the end of a game); every DB write now goes through Java's
  DbUpdater. **Java comparison:** the unmodified Java server (`ffb-server.zip` of the in-repo
  build) on the same MariaDB (own DB `ffbjava`), `gui_check --java-server`; both servers' DebugLogs
  at DEBUG compared by `scripts/server_stream_compare.py` (per command / model-change / report
  kind, the non-null keys). Fixed from it: an ordinary block's dice decoration carried
  blockKind BLOCK (Java null); a new acting player was sent with six reset flags (Java's
  setPlayerId resets silently). With the Java game and the Java-recorded fixtures as Java's side,
  what is left only on Rust's side is nine kinds Java defines with the same keys that its one game
  did not roll. Found on the Java server too: SD-001 (JAVA_DEFECTS.md) -- the standalone init-db
  BLOB is too small for a full game's state; both servers' saves fail from mid second half.

## R6 — Rules-level replay parity

- [x] **R6.0 Replays at model level on the head.** **Closed 12-08 01:10:** `replay_parity_check.py`
  DONE on the frozen cert18 jar (`ffb-ai-cert18.jar`) and the head's `ffb-replay-r60.exe`: both
  engines process 2,224 / 2,224 replays completely, states identical 2,224 / 2,224, actions
  identical 2,224 / 2,224 (`docs/replay_manifest.json` names run7 / rust7). Run as 3 Java + 3
  Rust processes over hard-linked thirds of the corpus (~2h50m instead of ~8h50m sequential).
  `scripts/replay_parity_check.py` was
  2,224 / 2,224 on 2026-11-24 and has not run since. It is one of the three tools of the test
  strategy and runs with the suites when the user approves a run.
- [x] **R6.1** **Closed 2026-12-13** (R6.1c/e/g): every Rust tape replays as Java does (BB2025
  1,582/1,582, bb2020 39/39); the follower's stops are classified in `docs/REPLAY_STOPS_BB2025.md`.
  `REPLAY_PARITY_PLAN.md` N1–N5 (Q5.1, Q5.2): Java follower, dice tape and decision
  tape, `ffb-parity --tape`, 10 of 10, then 100, then every BB2025 replay; then bb2020 (39
  replays). The corpus is the fixed 2,224; no new downloads to look for work. Known limits to record: the oracle is 3.2.0 against a live 3.4 / 3.5; six
  newer-server change kinds are dropped on both sides; 113 files on disk are not in the 2,224 run
  (find out why). **Answered 2026-12-12:** all 113 are `D:/ffb_replays/sample_strata/*.ffbr`,
  the ruleset-mix sample of `scripts/sample_fumbbl_rulesets.py` (one replay per id stratum over
  FUMBBL's history, `--rules ALL`, log `sample_v2.jsonl`: 120 strata = 83 BB2016, 25 BB2020,
  5 BB2025, 7 not found). They were fetched to estimate the edition mix, so the model-level run
  never took them. Rulesets by `rulesVersion` game option (all files read 12-12): the 2,224 =
  2,201 BB2025 + 14 BB2020 + 9 BB2016; sample_strata = 83 BB2016 + 25 BB2020 + 5 BB2025. **The
  "39 bb2020" of this item = the 14 in the 2,224 + the 25 in sample_strata** (1875891, the bb2020
  April tape, is one of the 25); list in `D:/ffb_scratch/bb2020_39.txt`.
  **Split 12-09 afternoon** (already in place from §O: `FumbblReplayParser.startOfGame`, the
  Rust Java-JSON game loader reproducing it byte for byte -- N3a). Tape infrastructure first: it
  fixes the format the follower writes and is checkable without FUMBBL data.
  - [x] **R6.1a Tapes (N3 b-d).** (**Closed 12-09 evening:** both gates met -- Rust replays its
    recordings bit for bit (993 / 900 / 1166 / 910 / 1102 / 942 commands) and Java replays a
    recorded Amazons v Chaos GUI game to the final whistle, 942 commands, same state hash and
    dice before each. On the way the tapes found six Rust differences, all fixed with tests:
    CLIENT_ACTING_PLAYER outside Java's activation steps, bb2020 / bb2025 StepBlockRoll's
    clearDiceDecorations, BLITZ parked like MOVE, the hash's ball-in-play without a square,
    dropPlayer's updateMoveSquares; plus the dice-decoration blockKind of the stream comparison.
    Tools: `tape_replay` (Rust), `TapeReplay` (Java), `FFB_TAPE_DIR` on the server.) Design settled 12-09: a tape is what a real game consists
    of -- the start state (`init.json`, Java's GameState JSON), the client commands each coach
    sent (side + Java JSON) and the dice (sides, value, in call order). ParityRunner is not the
    recorder: it also edits the model directly (team reset, dialog clearing) where its Rust twin
    mirrors the edit in code, which a command tape cannot carry. Recorded instead by the Rust
    server in a `gui_check` game (real Java clients). Consumed by both engines: Rust through the
    server's own command path (the same decode + bridge the GUI uses, setup loading included)
    with `GameRng` in tape mode; Java through a headless `GameState.handleCommand` with a
    Fortuna tape delegate. Per command both write the state hash and the dice consumed. Gates:
    (1) Rust replays a recorded game bit for bit; (2) Java on the same tape gives the same
    hashes. The FUMBBL follower (R6.1b-d) then writes this format.
  - [x] **R6.1b Start of match (N1).** (**Closed 12-09:** `ffb-ai` `simulation/ReplayFollower`
    cuts at the sync that opens the coin choice -- in every edition the last pregame step pushes
    `Kickoff(true)` onto an otherwise empty stack -- loads the start-of-game plus the pregame syncs
    through `GameState.initFrom`, pushes the edition's Kickoff and starts it, and writes an R6.1a
    tape (init.json, meta.json with `replay` / `cutSync`, empty dice, an end-only commands.jsonl).
    On the 10 replays of `D:/ffb_replays/fumbbl`: the followed game equals the replay's after the
    coin-choice sync (canonical JSON, the wall-clock `gameTime` aside, UtilServerTimer :33), 10/10;
    `tape_replay` and `TapeReplay` load every init.json with the same state hash, 10/10 each.)
    A Java `ReplayFollower` (harness) builds the GameState at
    the first kick-off: `startOfGame` + the replay's pregame syncs applied model-level (§O), the
    edition's kick-off sequence pushed. Gate: on the 10 replays the follower's game equals the
    replay's state at that sync (canonical JSON), and `init.json` loads in Rust.
  - [x] **R6.1c Dice and decisions from the replay (N2; R6.1d worked with it since 12-09).**
    **Closed 2026-12-13 with R6.1g** (the follower's reach is recorded in REPLAY_STOPS_BB2025.md). `simulation/ReplayFollow` (with
    `ReplayFollower --follow`). Design as built: Java syncs once per step and so did FUMBBL, so
    the replay's syncs are compared with the engine's -- per command, as a multiset of model
    changes and reports over the smallest run of replay syncs that matches (the newer server moves
    changes across step boundaries). Decisions are tried on a copy of the GameState (JSON round
    trip plus reflection for what the JSON leaves out: ActingPlayer strength/dodging/..,
    StepGoForIt.fBallandChainGfi, InjuryContext.fSufferedInjury -- three Java resume gaps, JD
    candidates) and the candidate whose syncs match is played: coin, receive, setup player / end
    setup / loaded setup, kick (walked back from kickoffScatter), touchback, select, move
    (prefixes), block, blitz target, pushback, follow-up, block dice, re-rolls, skill use,
    apothecary, deselect, end turn. Dice: per source (DiceRoller method, or Class.method for a
    bare rollDice) to report field, up to 8 syncs ahead. Left out of the comparison: player
    markers, Leader used-marks (drift D1), pushback squares (D2), the TargetSelectionState
    fields a later step sets before the send queue serializes. Reached: November set 49-435
    decisions (1966013 to sync 1104 of 3347); April window (`D:/ffb_replays/window` +
    sample_strata 1875891 / 1892282) 49-155. Later the same evening (commits up to "throw
    team-mate, pass and hand-off"): re-roll properties, kick-off player choice, High Kick, blitz
    cancel, foul, failed-at-once move, argue the call, inducement use, all block re-roll sources,
    TTM / pass / hand-off, and the pregame PrayerState rebuilt at the cut (Moles under the
    Pitch). April window now 90-481 decisions (1875891 to sync 1082). **Next:** DialogBribes;
    the block-dice choices that differ by many items (1887697 sync 437, 1897800 sync 223 -- check
    for a Pro / skill re-roll answer); a block whose dice show past 8 syncs (1875891 sync 1082);
    then the stop causes in order of count. Known drift stop:
    1965894's prayer BLESSING_OF_NUFFLE (unknown to this engine). Then write the tape
    (commands.jsonl + dice.tape) for the followed prefix and replay it in Rust (R6.1e).
    **12-10 00:30:** pushback candidates from the field's unlocked squares (chain push / Stand
    Firm), the copy refills value lists the JSON leaves out (pushbackStack, SD-002), Pick-Me-Up
    player choice from the players the next sync names, InjuryTypeServer carried past Java's
    unreadable JSON (SD-003). 1887698 165 -> 297 decisions; every tape still replays to its end in
    Java and Rust. Current stops (follower sync numbers count from the coin-choice sync and skip
    marker-only syncs, so they are NOT replay-file indices; read `next.txt` / `miss*`): 1887697
    985 follow-up; **1887698 786** (a GFI re-roll into the end zone: Java scores and reports "did
    not stall after all", the replay neither -- ball possession drifted earlier, not yet traced);
    1887699 280 (a 1-die block where the replay rolls 2 -- the follower's block strength or an
    earlier drift); 1897800 993 move; 1875891 1094 stand-up select (bb2020); 1892282 750 (a loaded
    setup ends its tape at 2 commands). Rust's resume of the SD-002 / SD-003 fields is unchecked.
  - [x] **R6.1e Tape parity, Java and Rust (N4; started 12-09).** **Closed 2026-12-13:** BB2025
    1,582/1,582 tapes OK on the last full run (Java and Rust per replay), bb2020_39 39/39. The follower writes its tape (commands.jsonl,
    dice.tape, end state) for the followed part; Java's TapeReplay replays all six April tapes to
    the end, `tape_replay` (Rust) is the parity check. Rust differences found and fixed (tests
    from the Java): the server deadlock on StepEndTurn's FUMBBL update (after_engine_command
    locked the game cache twice); dice decorations without RollMechanic.getTotalAttackerStrength
    (Cheering Fans assist, bb2025 Horns, bb2016/bb2020 weakenOpposingBlitzer). Follower side: a
    dialog is answered as its own coach (the Rust server takes the addressee's answer only;
    whether Rust's general gate matches each Java step's sender check is an open item).
    **12-09 22:30: the four BB2025 tapes replay to their end, every state equal to Java's.** Fixed
    on the way (each with a test from the Java): a blitz target is no defender until the block
    (StepSelectBlitzTarget/End; the agents' folded target moved to the unhashed
    `Game.folded_blitz_target`); a cancelled target selection releases the blitzer and pushes
    Select; dice decorations skip blitz bystanders / lastDefender / needsNoDiceDecorations;
    StepInitBlocking's BLITZ_MOVE -> BLITZ through changePlayerAction (move squares clear);
    UtilActingPlayer's BLOCKED reset only `if (changed)`; StepPushback adds its squares before the
    skill hooks, removes unlocked squares on a choice, keeps locked chain squares, and the field's
    squares are a set by coordinate (`FieldModel::add_pushback_square`); a follow-up's track number
    uses the coordinate it just published (Java publishParameter sets it on the step at once); a
    GUI pushback moves the player its Pushback names (`Action::Pushback`); block assists see only
    the player `getPlayer` returns per square; a named block re-roll (GUI Brawler) is the step's
    source. **bb2020 tapes** (1875891) stop at the first selection: the bb2020 StepInitSelecting
    has no DeclarePlayer arm (the GUI command split was ported for bb2025 only), and the bb2020 /
    bb2016 StepPushback ignore `Action::Pushback` -- both needed for bb2020 replays (R6.1f's bb2020
    half). Tools: `fdump.cmd <id> <n>` + `statediff.py <id> <n>` (both state strings, diffed),
    `ftrace.cmd <id>` (server debug log), `bprobe.cmd` / `TapeBlockProbe` (Java block strengths).
    **12-10 02:45: follow40 -- 40 November replays (every 54th of `fumbbl_night_20261122`,
    `make_follow40.py`) followed and replayed: Java 40/40, Rust 40/40 tapes identical to the
    end.** Rust started at 35/40; fixed (tests from the Java): the bb2025 dodge / rush skill re-roll
    also in the BLITZ turn mode (StepMoveDodge :574-582 / StepGoForIt :276-283 override the base
    REGULAR-only lookup; Charge kick-off) `5674b1c0e`; Side Step squares are the side-stepper's
    team's choice + waitingForOpponent, and StepPushback :221 clears it (bb2025 + bb2020)
    `3f268301a`; move squares carry skill GFI modifiers (Drunkard; UtilServerPlayerMove :173)
    `3debfb6d4`; CLIENT_USE_RE_ROLL decodes a known non-skill source (newer clients' Brilliant
    Coaching ReRoll) via ReRollSources.forName -- the step's useReRoll fails, no die -- and an
    unknown name as a decline `7bc2b6c35`. Follower: a pushback is sent from the coach whose squares
    they are (`isHomeChoice`), not the playing side `8dd14e0c6`. **Refuted:** carrying the dice
    window across a partial sync (1897800 993) -- it regressed 1892282 291 -> 276 decisions and was
    reverted. Scripts (D:/ffb_scratch): `refollow40_pinned.cmd` (follow + Java/Rust tapes),
    `cycle40.cmd` (engine_cycle + Rust tapes), `fdump40.cmd` / `ftrace40.cmd`, `rank_stops.py`.
    **12-10 06:15: first replay followed to the final whistle -- 1963933, 1,230 commands, Java and
    Rust tapes identical to the end.** follow40 decisions 7,627 -> 11,145 (`cmp_follow.py <base>
    <new>`; never down), Java 40/40 and Rust 40/40 tapes after every step. Follower: chain pushes
    (only the player the open squares push; the first push of a chain taken when it puts the next
    player's squares up) `6b5a7cba8`; drift D6 "did not stall after all" (this engine reports it on
    every touchdown, the newer server only after a staller detection) `b219117cc`; MVP nominates
    the replay's winner (a d1 is served as 1), the headless server drops end-of-game requests,
    gameSetFinished without its wall clock, END at a finished game `a25644610`. Engine (Rust, test
    from the Java): FieldModel.remove(Player) keeps the player state (crowd push, trap door)
    `78a1f05d7`.
    **12-10 evening: follow40 11,665 -> 17,187 decisions, six replays to the final whistle**
    (1963863, 1963933, 1964308, 1965205, 1965586, 1965652), Java 40/40 tapes. Follower: drift D7 (a
    failed Mascot's fallback reports "Mascot TRR" here, "Team ReRoll" on the newer server) and D8
    (the newer server keeps a failed Really Stupid stand-up confused; bit 0x200 masked in player
    state syncs), a hand-off to the player on the pass square, interception dialog answers
    `a9d5a09d0`. The longer tapes reached three Rust differences (37/40), fixed with tests from
    the Java: an unset `enableStallingCheck` / `inducementPrayersUseLeagueTable` is its
    GameOptionFactory default (true; Java getOptionWithDefault), so FUMBBL games had no stalling
    (1965205, 1965452) `f2702bff7`; a GUI SECURE_THE_BALL declaration parks in StepInitSelecting
    like MOVE (not forceDispatch), so a deselect before any move ends the action instead of the
    failed-secure turnover of StepEndMoving (1965586) `00909b7bb`. Follower: an armour roll a
    successful Steady Footing discards is served unreported (StepSteadyFooting :97, :264-266)
    `7d62195c3`; Pitch Invasion dice inverted from the report (StepApplyKickoffResult :782-826)
    `502e21e68` -- follow40 17,187 -> 18,051. The longer 1965025 tape found one more Rust
    difference: in DUMP_OFF the Dump-Off target step takes either coach's command (StepInitPassing
    :118; end turn keeps its sender check :164-165) `43ee451c7`; Rust 40/40 again. Next follower
    work: Pro / Brawler / Hatred as their own block commands (StepBlockRoll :108-124; Pro as
    CLIENT_USE_RE_ROLL left dieIndex -1; 1964366 105 -> 364); the newer server applies Hatred by
    itself (1965516, a drift to add); 1964429 stops at the final touchdown's KO recovery.
    12-10/11 night: follower Pro / Brawler / Hatred block commands (18,051 -> 19,993), MVP picks
    inverted from mostValuablePlayers (bb2025 StepMvp :172-181, randomPlayerId :289; 1964957 to
    the final whistle, Rust rolls them identically), Hit and Run as CLIENT_FIELD_COORDINATE
    (StepHitAndRun :94-101; 19,994 -> 22,362, six up, none down), Dodgy Snack victims inverted
    from kickoffDodgySnack (handleDodgySnack :728-768, randomPlayer :281; 1964114 669 -> 1,529).
    The longer 1964179 tape found Rust bug 31: the interceptor choice reaches StepIntercept from
    either coach (:102-110), a Dump-Off thrower's coach included `bdcdb6b00`; Rust 40/40 again.
    Open: 1964114 stops at a Steady Footing where Java and the replay show the same items but a
    stale carry leaves one over (print the carry in the stop message first).
    **Known limit K1 (server version, Java is the truth):** a blitz that moves against a Foul
    Appearance target. This engine's bb2025 Move sequence carries FOUL_APPEARANCE (Move.java :30),
    and FoulAppearanceBehaviour :47-67 takes the defender from the blitz target selection, commits
    it and rolls. BlitzBlock.java :37 then rolls again at the block. The replay server commits the
    target in StepInitMoving (:356; hasMoved + targetSelectionCommitted, no roll) and rolls once,
    at the block. Seen in 1963805 (sync 2470 / 2478, stops at 68%), 1963744 (sync 175 / 184,
    5%) and 1964702 (sync 653-656: Java's 3-square blitz move adds a foulAppearanceRoll the
    replay lacks; 24%), 1964574 (sync 785, after the end-of-drive dice mapping moved it from
    604: Java's blitz adds foulAppearanceRoll 4 the replay lacks; 26%), 1964527 (file 106-109,
    foulAppearanceRoll 5; 4%), 1965904 (file 107-110, foulAppearanceRoll 6; 4%), 1964620
    (file 2604-2610, foulAppearanceRoll 2; 93%); a blitz that blocks without moving matches (1963744 sync 368). No follower answer
    reaches past it.
    **Known limit K2 (server version, Java is the truth):** Projectile Vomit in a blitz. This
    engine's bb2025 StepEndBlocking :388 lets a blitzer move on after his block unless he used
    Stab, Chainsaw or Breathe Fire (`canMoveOn`), so a vomiting blitzer goes back to blitzMove
    with new move squares (:398-405). The replay server ends his activation instead (1964366 sync
    1720 = file 2010-2019: actingPlayerSetHasTriggeredEffect, the target selection cleared, the
    player deactivated, no move squares). Stops at 59% (sync 1720 of 2926). Also 1965989
    (sync 652 = file 736-739: the vomit badly hurts a Stunty, "no apothecary" matches every
    replay item, Java alone adds blitzMove + 7 move squares; 22%). Also 1964011 (sync 672, the
    vomit blitz's opening command: target bit 16652, GFI, hasBlocked, vomit 675, KO 677, then
    678-679 the replay ends the activation -- K2's divergence follows whatever answers 672; 27%).
    Also 1965299 (follower sync 98 = file 108-118: Foul Appearance passed 111, vomit 113, the
    replay ends the activation 117-118).
    **Known limit K3 (server version, Java is the truth):** a Ball and Chain player knocked down
    by a block rolls injury twice in this engine. The block's injury already counts his armour
    as broken (UtilServerInjury.handleInjury :73-76, `placedProneCausesInjuryRoll`) and rolls
    injury; then bb2025 StepHandleDropPlayerContext :137-139 drops him, and `dropPlayer`
    (UtilServerInjury :339-342) rolls a second InjuryTypeBallAndChain injury for the same
    player. The replay server rolls once (1964763 sync 225-229 = a BOTH DOWN against a fanatic:
    one injury roll [4,3] for him, reported twice as the CAS / EVERYTHING_BUT_CAS halves, then
    the attacker's armour [6,1]; the follower's stop names the asker, StepHandleDropPlayerContext
    :139 -> UtilServerInjury :341). Stops at 8% (sync 225 of 2966). Also 1965769 (follower sync
    2007 of 2794, 72%): a Ball and Chain move scatters him into the crowd (scatterPlayer, one
    crowdpush injury in the replay); this engine's StepFallDown :70-88 then drops him and
    UtilServerInjury :341 rolls a second InjuryTypeBallAndChain injury.
    **Known limit K4 (server version, Java is the truth):** a concession out of turn. The replay
    server concedes the away team during the home team's turn (1963846: sync 538 = file 538
    gameSetHomePlaying true, file 541 teamResultSetConceded away) and rolls no defection. This
    engine concedes only the playing coach's team (AbstractStep :263-266), and outside SETUP
    every concession is illegal (bb2025 GameMechanic.isLegalConcession :142-147), so
    StepPlayerLoss :59-74 rolls `rollPlayerLoss` for each player of the conceding team with 3+
    advancements (Skre Tabakis: Hatred, Juggernaut, Stand Firm over the Rat Ogre's five; KO'd,
    not dead). The replay has no defectingPlayers report to serve the die from (10 of the 135
    conceded replays in the set do have one, so the server rolls it for an in-turn concession).
    Stops at the end-game MVP, after the last turn (sync 495).
    **Known limit K5 (server version, Java is the truth):** a Leader who misses the start of a
    half. This engine registers every Leader at the half's first turn (bb2025 StepMasterChef
    :45-57, on the pitch or not) and grants the Leader re-roll at any later kick-off where one is
    on the pitch (bb2025 StateMechanic.updateLeaderReRollsForTeam :37-43). The replay server
    follows the rule text ("on the pitch at the start of a half"): 1963680's Leader 18154578 was
    knocked out in half 1 (file 960), still in the KO box at half 2, recovered at the touchdown's
    turn end and set up for the next drive (file 2219), and the replay grants nothing there, where
    Java reports leaderState AVAILABLE and a second home re-roll. Stops at 78% (sync 2059 of 2637).
    **Known limit K6 (server version, Java is the truth):** a gazeMove vampire whose first command
    is the gaze and whose Blood Lust fails. This engine keeps the gaze victim (StepInitSelecting
    publishes GAZE_VICTIM_ID; GAZE_MOVE is not in BloodLustBehaviour's action-change list
    :114-116, so the failure publishes only MOVE_STACK null) and rolls the Hypnotic Gaze when the
    next command arrives. The replay server switches the action to `move` and never gazes
    (1963724 file 3067-3072: gaze, bloodLustRoll 1, action move, then a 4-square move with
    dodges). The same server sets `gaze` / `move` around a failed Blood Lust on a first MOVE too
    (file 2389-2391): two action items the follower carries harmlessly. Stops at 94% (sync 2820
    of 2999). Also 1966075 (follower sync 2285 = file 2513-2518, 73%): a prone gazeMove vampire
    re-declared to `gaze` (clientActingPlayer); the replay server rolls Blood Lust at once (1,
    failed), then "failed to bite anyone causing a turnover" with no gaze; this engine waits in
    StepInitSelecting for the gaze target and rolls nothing on a deselect.
    **Known limit K7 (server version, Java is the truth):** Break Tackle on a dodge. This
    engine's bb2025 BreakTackle (ffb-common skill/bb2025/BreakTackle.java :28-45) is a dodge
    modifier applied whenever the skill is unused: the dodgeRoll report carries "Break Tackle ST
    5+" and the lower minimum, and the skill is marked used with it. The replay server rolls the
    dodge plain and offers Break Tackle afterwards (1966117 follower sync 665 = file 665-670:
    dodgeRoll 3 vs 5+ failed, a dialog, then skillUse Break Tackle). Same die, same outcome,
    different reports and minimum roll; no follower answer matches. Stops at 25% (sync 665 of
    2655).
    **Known limit K8 (server version, Java is the truth):** Grab against Sidestep in a Blitz.
    This engine's Grab (ffb-common skill/mixed/Grab.java, CancelSkillProperty
    canChooseOwnPushedBackSquare) cancels Sidestep on a block or a blitz, so bb2025
    SidestepBehaviour (:44-56) shows no dialog; the newer FUMBBL server follows the BB2025 FAQ
    (rules/core_rules/11_latest_faq.md:237-239, Grab is not used in a Blitz) and asks the
    defender's coach (1966155 follower sync 456 = file 527-528: a Grab blitzer, Sidestep dialog,
    pushbackMode sideStep). The follower carries the dialog items and goes on until the next
    pushback (sync 1299 of 3389, 38%).
    The original specs of R6.1c-e, now worked in the two entries above: *dice* -- the Fortuna
    delegate serves each die from a per-source queue (DiceRoller method + step -> report kind +
    field; `scripts/replay_feasibility/dice_exp_fields.py`), outcome-only randomness inverted or
    a named stop; *decisions* -- the follower answers each prompt by looking ahead and writes the
    tapes for the followed prefix (gate: at least 1 of the 10 to the final whistle, every other
    with a named stopping cause); *parity* on the followed replays (N4).
  - [x] **R6.1f 100 replays and a `replay` suite (N5).** **Closed 2026-12-12 07:35:** first
    `replay_suite.py run` (pinned, 6 workers, 665 s) **VERDICT GREEN, 100/100 as the manifest**
    (81 whistle, 19 K; 0 regressions, 0 tape failures). 2026-12-12 07:50: **the 100 replays
    are done** -- follow40 + follow60 on harness `b96c29709`: 81 reach the final whistle, 19 stop
    on named known limits (K1 x10, K2 x4, K3 x2, K4, K5, K6, K7, K8 -- one each), Java 100/100
    and Rust 100/100 tapes OK. The suite: `scripts/replay_suite.py` (run / check / write) over
    the manifest `docs/replay_suite.json` (each replay's end sync and its expected end, whistle
    or K); a stop before the manifest sync or a failed tape is RED, one after it asks for a
    manifest update. The checker was shown GREEN on the two runs (100/100) and RED on a doctored
    copy (a lost whistle, a moved K stop, a DIVERGED Rust tape: all three named). **Left:** the
    first `replay_suite.py run` (about 20 min pinned, night window) to GREEN, then tick.
  - [x] **R6.1g Classify the BB2025 follower stops (all 11 chunks).** **Closed 2026-12-13:** all
    351 stops of the last full run (440/791 to the whistle, tapes 1,582/1,582 OK) are classified
    in the generated `docs/REPLAY_STOPS_BB2025.md`: 223 named Ks, and the 124 of the tail in four
    classes, each with its signature and replays: T1 carried from a partial pick, T2 no candidate
    command, T3 hidden die at a named Java line, T4 model-change kinds only one side has at a
    named step. No stop is a Rust fix: every Rust tape matches Java on every followed decision.
    The tail was being worked one step-over at a time (1-10 games per 45-minute full run)
    and none of it tested Rust; it stops here. Original criterion: Done when every stop of
    bb25_c01..c11 is a named K (Java line + replay evidence), a follower fix, or a Rust fix.
    Tool: `D:/ffb_scratch/classify_stops.py <set>...` (stop text + the `miss1` diff -> a K
    signature, else step + the item kinds only one side has). **12-12 evening, on the chain
    logs: 791 stops;** by signature K1 186, K8 46 (a Sidestep dialog only in the replay: Java
    asks only without a cancelling skill, bb2025 SidestepBehaviour :43-58, i.e. Grab; 1963780 is a
    Grab blitz, `skillArray` in init.json), K3 41, K5 27, K7 20, K2 5, K4 3 = **328**. K3 / K5 /
    K7 each spot-checked on one replay (1964097: InjuryTypeBallAndChain from dropPlayer via
    StepSteadyFooting :259; 1963762: Java alone `leader` available + a second re-roll; 1965510:
    Break Tackle reports). Follower fix: the 17 "no sync" stops at END_BLOCKING are all an
    open DialogPileDriverParameter, which the follower never answered; it now sends
    CLIENT_PILE_DRIVER per listed player or none (StepEndBlocking :78-81, :370-377). 1964025
    goes from 442 decisions to the final whistle (1,018), and its Java and Rust tapes are both
    OK to the end. Left: about 445 in a long tail; the largest are "no sync" at INIT_SELECTING
    (21), INIT_SELECTING move squares (17), the catch scatter's hidden d8 (14) and the FOLLOWUP
    blitz move-on (13).

    Findings so far:
    - **"No sync" at INIT_SELECTING is not one cause.** Three of the 22 follow a K1 blitz within
      the last 12 tape commands (`tape_tail_probe.py FoulAppearance 12`: 1963778, 1964354,
      1964944). In 1963778 the K1 blitz half-matched and its block items were carried to the turn
      end. "Wisdom of the White Dwarf" items appear at every turn end of the replay server and
      are noise, not a cause.
    - **1966186 is a follower window problem.** A Bone Head 1 on a blitzer is re-rolled. Java
      3.2.0 takes the Leader re-roll through the team re-roll command (bb2025 RollMechanic
      useTeamReRoll :441-443 reports source LEADER), so "Team ReRoll" was the right answer. But
      the re-roll's window swallowed the blitz move and block syncs as carried-in items, and no
      single move candidate matches afterwards.
    - **The move-square class is mixed** (`dodge_diff.py`): Java's dodge minimums are +1, +2,
      +3, +5 or −1 against the replay's on a few squares. It looks like a tackle-zone drift from
      earlier, not a local cause.

    **2026-12-12 ~18:00, the tool exists (`0ba967041`).** The follower writes `partials.txt`, one
    line per partial pick (tape n, replay sync, items left, candidate). The 791 stopped replays
    were followed again on the new jar (set `stops25`, scratch `D:/ffb_scratch/make_stop_set.py`,
    `partial_origin.py`). **12 now run to the end**: the Pile Driver answer. 779 stop.
    Grouped by origin (the last partial pick at or before the first carried sync):
    - 408 have no carried items, so the stop is direct. The largest groups are INIT_SELECTING 79,
      PUSHBACK 64 (mostly K8 Sidestep), BLOCK_ROLL 53 and KICKOFF 29 (mostly K5).
    - 187 come from a partial **move** pick. 140 of them are K1 at the stop. Most of the other
      ~47 also have the K1 blitz move as their origin (7 stop inside FOUL_APPEARANCE). Count K1
      as roughly **230** of the 779.
    - 55 come from a partial **block** and 22 from a partial **block die**. These are blitz blocks
      after a skipped Foul Appearance / Grab move, plus Break Tackle (K7, the c10/c11 block-die
      group).
    - 42 come from a partial **deselect**, 11 from **setup** and 4 from **end setup**. These are
      the replay's own over-the-limit or admin syncs and have not been looked into yet.
    - The rest are groups of 5 or fewer.

    **2026-12-12 evening, the deselect-origin group (42), by the reports they carry:**
    - **Punt, 15: follower fixed (`14021891e`).** StepInitPunt waits for CLIENT_FIELD_COORDINATE
      (:92-101, :159-163) or CLIENT_PUNT_TO_CROWD (:102-106), and the follower offered neither.
      All 15 now follow to the whistle.
    - **One engine bug found by them, fixed (`98ddc4610`).** A Kick answer to the punt re-roll
      spent the team re-roll in Rust (Team Captain die). 1965615 now replays all 1140 commands.
      The other 29 punt tapes were already OK.
    - Projectile Vomit carried: 7 (K2). Hypnotic Gaze after a failed Blood Lust: 4 (K6; 1964087
      replay sync 3050-3051, the newer server applies the gaze after the Blood Lust roll fails,
      Java 3.2.0 goes to feeding).
    - The rest (~16) are single cases.
    - The 791-replay re-run tapes (old build): 1582/1582 OK.

    **Re-follow of stops25 on the punt follower: 27 to the end (12 Pile Driver, 15 punt), 763
    stop.** The 78 direct INIT_SELECTING stops break down as follows:
    - K1 25, K7 7, K3 3.
    - **8 are the K6 shape, wider than Blood Lust.** The coach declares a move variant, re-declares
      the plain action, then deselects. 4 are gazeMove → gaze (Blood Lust rolled by the replay:
      1963841, 1964030, 1963923, 1964002). 4 are throwTeamMateMove → throwTeamMate: Bone Head
      `confusionRoll` (1964639, 1965645) or `standUpRoll` (1963669, 1965649). The newer server
      re-runs the activation start on the re-declaration, Java 3.2.0 does not. K6 now names the
      re-declaration, not the gaze alone.
    - The rest are groups of 4 or fewer.

    **The 64 direct PUSHBACK stops:** K8 37 and K3 4. **11 are a new class, candidate K9: an
    automatic chain push into a Stand Firm player without a tackle zone.**
    - In 1964649 (replay file 1252-1254) the blitz pushes 17810980. The replay server shows the
      squares with West (14,4) already `selected+locked`, sends no client command, and pushes
      into 18436755 at (14,4). That player has Stand Firm but no tackle zone, so the replay
      reports `skillUse Stand Firm used=false noTackleZone` and pushes him on to (13,5).
    - Java 3.2.0 waits for the coach. The follower can't see which square was chosen, because it
      drops every PushbackSquare change from the comparison. It chose North (15,3), into
      18482102, and stopped at the next sync.
    - Stops: 1964649, 1963766, 1965047, 1966010, 1964601, 1964911, 1965157, 1964246, 1964110,
      1964344, 1964012.
    - Open: whether Java 3.2.0 (UtilServerPushback square choice) can reach the same result if the
      follower sends (14,4). Try FFB_FOLLOW forcing that candidate on 1964649 before naming K9.

    **The tapes of the second stops25 re-run: 1582/1582 OK after one fix (`df302eb35`).**
    1964222 diverged at tape command 185, where the home coach declines the away player's Rush
    re-roll. Java's AbstractStepWithReRoll takes a re-roll answer from either coach; the Rust
    bridge dropped it.

    **K9 withdrawn: it was the follower.** A chain push locks the chosen square and the next one
    in the same sync (file 1253: (14,4) and (13,5)). The follower ranked only the last one, which
    Java does not offer, so it fell back to field order. The replay server never chose the push.
    Fixed in the follower; of the 11, 6 now follow to the whistle and 5 stop later. Tapes 22/22 OK.

    **The 53 direct BLOCK_ROLL stops:**
    - K3 13, K7 1.
    - **11 are K5 the other way round: the replay re-rolls the block with a Leader re-roll (source
      `Leader`, through the team re-roll with a Team Captain roll), and Java's team has no Leader
      re-roll.** The "block re-roll Team ReRoll" candidate differs only in that report's source
      ("Team ReRoll" against "Leader"). Stops: 1964084, 1965255, 1964006, 1963820, 1964878,
      1966080, 1964076, 1964668, 1966098, 1964220, 1964919.
    - 8 are a hidden armour die (InjuryTypeBlock:83) and 7 are c10/c11 stops where Java puts up a
      dialog the replay does not. Neither is traced yet.

    **Known limit K10 (server version, Java is the truth): a Team Captain roll saves a Leader
    re-roll.**
    - Java 3.2.0 bb2025 `RollMechanic.useTeamReRoll` (:432-448) rolls Team Captain first, then
      sets `leaderState = USED` whether or not the re-roll was saved.
    - The newer server keeps the Leader re-roll and spends it again later in the half.
    - 1964084: Leader with Team Captain 6 at file 2527, then Leader again at file 2944, where
      Java has only the team re-roll and reports "Team ReRoll".
    - Confirmed in 10 of the 11 Leader stops (`D:/ffb_scratch/leader_saved.py`): 1964084,
      1965255, 1964006, 1963820, 1964878, 1966080, 1964076, 1964668, 1964220, 1964919.
      1966098 has no saved Leader re-roll and is still open.

    1966098 is **not** K10. Java's state dump before tape command 614 (`FFB_FOLLOW_DUMP_AT`)
    has the away team's Leader re-roll `available` and home's `used`, so the Leader states
    agree. The Team ReRoll candidate still differs from replay sync 1202 by 3 items. Open: the
    miss files don't name their candidate, so dump that candidate's own syncs first.

    **Hidden armour dice (InjuryTypeBlock:83), 10 stops in the current classifier:**
    - 4 were a block re-roll with Thinking Man's Troll. It was a follower gap plus a Rust engine
      bug.
      - The follower never offered `CLIENT_USE_CONSUMMATE_RE_ROLL_FOR_BLOCK` (StepBlockRoll
        :125-135), so its best match was a block die that knocks the defender down
        (7c2055664).
      - Rust bb2025 `StepBlockRoll` re-rolled only Pro and Consummate Professional as one die.
        Java :239-251 does it for every `canRerollSingleDieOncePerPeriod` skill. With Thinking
        Man's Troll Rust re-rolled the whole block, one die too many (f7659404e, test
        `thinking_mans_troll_rerolls_one_block_die`).
      - 1964183, 1965034, 1965129, 1964074 now follow to the whistle; tapes 20/20 OK; 5-seed
        gates 15/15.
    - 4 are K10 (a saved Leader re-roll spent again): 1963648, 1965588, 1964967, 1964401.
    - Open: 1964311 and 1966137, with no re-roll source in their misses.
    - Not checked: the bb2020 `step_block_roll.rs` single-die branch, which bb2020 dispatch
      does not reach yet (R4).

    - 1964311: the follower had no die mapping for `rollCornerThrowInDirection`. Fixed; now to
      the whistle.
    - 1966137 and 21 more: the newer server's skill-use dialog carries a `defaultValueKey`
      ("dodgeBlockAlways") that Java 3.2.0 never sets. It is now left out of the comparison on
      both sides. Of the 22 replays, 4 stop later (1966046 and 1966082 to the whistle) and none
      earlier; tapes 22/22 OK.

    **The "Java shows a dialog the replay lacks" stops at BLOCK_ROLL (9, all newest-server):**
    - 8 were the skill-use `defaultValueKey` (fixed above). They now stop later: 1966141,
      1966153 and 1966176 reach the whistle; 1966071, 1966150, 1966183, 1966066 and 1966090
      move on. Tapes 18/18 OK.
    - **Known limit K11 (server version, Java is the truth): which team re-roll is spent
      first.**
      - Java 3.2.0 `RollMechanic.useTeamReRoll` spends a one-drive re-roll (Brilliant Coaching,
        Pump Up The Crowd, Star of the Show) before the Leader re-roll
        (`updateTurnDataAfterReRollUsage` :464-480, then :441-443).
      - The newer server spends Leader first.
      - 1966039, follower sync 428: the replay reports "Leader"; Java reports "Brilliant
        Coaching ReRoll" and zeroes `reRollsBrilliantCoachingOneDrive`.
    - **Known limit K12 (server version, Java is the truth): an apothecary on a casualty without
      the second roll.**
      - Java 3.2.0 bb2025 `StepApothecary` :472-490 always makes the second casualty roll
        (`rollCasualty` :479, the rules' "the opposing Coach makes a second Casualty Roll") and
        shows `DialogApothecaryChoice` unless the new result is Badly Hurt.
      - The newer server mostly makes no second roll: `apothecaryRoll` with `casualtyRoll` null,
        no choice dialog, the casualty kept (1965939 file 985-986: Seriously Hurt (MNG) stays;
        34 casualty patch-ups in the group's 10 replays, 5 rolled). No pattern by modifiers,
        result or apothecary type was found.
      - The follower stops at "hidden die d16 (RollMechanic.rollCasualty) ... StepApothecary:479"
        (10 stops: 1965939, 1964926, 1965045, 1965453, 1966034, 1966000, 1964251, 1965745,
        1965529, 1965634).
    - **Arm Bar** (f23fac115): bb2025 StepMoveDodge.failDodge (:276-293) asks the opposing coach
      to choose among two or more Arm Bar players; the follower now picks the coming injury's
      attacker. 13 of the 16 stops at an Arm Bar choice follow to the whistle.
    - **Injury dice by player** (cf810ffa2): Java rolls an injury when the player drops and
      reports it at the apothecary step (a multiple block reports the defending team first), so
      dealing dice in report order gave the attacker the target's dice. Injury dice are tagged
      with the report's defenderId and preferred for the player being injured
      (StepDropFallingPlayers :156 / :192 / :202). 1965521 (12 multiple blocks) follows to the
      whistle. Re-follow of all 791: 85 to the whistle (83), 3 further, 0 earlier, tapes OK.
    - **The INIT_SELECTING dice-decoration group (11) is a symptom.** Each stop sits downstream
      of an earlier divergence the follower carried as a partial: a K1 blitz against Foul
      Appearance (1965916: the blitz move to (13,6) carried from follower sync 583; also 1965722,
      1964493, 1965801, 1964507) or a Wisdom of the White Dwarf choice before a kick-off
      (1965996, carry from sync 1365, not yet classified).
    - **K1 counted through its carries (12-12 night).** `classify_stops.py` now groups a carried
      stop by the command whose leftover items started the carry (partials.txt). A carry that
      starts at a block on a Foul Appearance player (34), or at the move of a player whose blitz
      target has Foul Appearance in a replay that rolls Foul Appearance for him (27), is K1; so
      is a hidden block die that Java's Foul Appearance roll took (9). K1 stands at **257 of 706**.
    - **Fumblerooskie.** The follower never sent `ClientCommandUseFumblerooskie` (bb2025
      StepInitSelecting :337-345, StepInitMoving :270-278); it now offers it when the replay
      reports `fumblerooskie` for the acting player. 1964586 follows to the whistle (was 47 %),
      1966129 goes from sync 571 to 780; tapes 2/2 OK both engines. The Rust server sent the
      whole game for the pending flag: Java ActingPlayer.setFumblerooskiePending :445 has no
      model change, so the diff now sends nothing for it (test
      `fumblerooskie_pending_travels_as_nothing`); cargo test green, gates 15/15.
    - **Known limit K13 (server version, Java is the truth): a gaze after a failed Blood Lust.**
      Java bb2025 BloodLustBehaviour :113-129: a failed roll on an action outside the :114-115
      list (GAZE is outside it) publishes an empty move stack and goes to the failure label,
      END_MOVING, so no gaze roll. The replay server rolls the gaze anyway (1963937 file
      2624-2627: bloodLustRoll 1, re-roll declined, hypnoticGazeRoll 6, then the feed). 5 stops:
      1965068, 1963937, 1964087, 1964047, 1964786.
    - **Raiding Party.** The follower never used it: Java takes the acting player's skill use at
      INIT_SELECTING (bb2025 StepInitSelecting :358-361), a RAIDING_PARTY player choice and a
      CLIENT_FIELD_COORDINATE in the home frame (StepRaidingParty :98-118). The team-mate shows
      only as the raidingParty report's playerIdOtherPlayer. 1964685 follows to the whistle (was
      45 %, two uses); tapes OK both engines.
    - **Re-follow of all 791 (12-13 ~00:30, after Arm Bar, injury dice by player, Fumblerooskie):**
      99 to the whistle (85), 15 further, **0 earlier**; tapes 791/791 OK on both engines.
    - **Chainsaw kickback attacker (17 stops, the BLOCK_CHAINSAW injury group).** The only
      difference was attackerId: Java passes null for the wielder's own injury (bb2025
      StepBlockChainsaw :179, mixed StepFoulChainsaw :138), the newer server names the wielder.
      Compared without it when it is the defender, as D10 for Breathe Fire / Projectile Vomit.
      9 of the 17 now reach the whistle, 0 earlier, tapes 34/34 OK. Left: 1964423 (re-roll at
      BLOCK_CHAINSAW), 1964371 and 1965091 (hidden block die).
    - **Runaway guard.** A candidate (often a retry with a forced die) can send Java round without
      end: 1965382 StackOverflowError, 1964165 an 8.5 GB heap. The second is mixed
      StepPenaltyShootout :80, rolling until one side wins, under a forced tie. An attempt
      that passes 2,000 syncs or 5,000 dice is refused ("runaway"). Also a null-safe read of
      skillUse reports (the Raiding Party candidate threw on a null `skillUse`, 3 replays).
    - **Penalty shoot-out.** Both coaches confirm (mixed StepPenaltyShootout :49-59); the first
      confirm sends nothing and is taken like the first push of a chain. 1964165 follows to the
      whistle through the shoot-out (was 2468); tapes OK on both engines. Two more stops wait
      there (1965997, 1965932; "no sync PENALTY_SHOOTOUT").
    - **K14 (new known limit): Swoop direction.** Java bb2025 StepSwoop :246-248 puts up the
      orthogonal squares (UtilServerPlayerSwoop.updateSwoopSquares) for the coach's
      CLIENT_SWOOP; the replay server rolls a swoopDirectionRoll and offers one square, diagonal
      too (1965382 sync 2501: roll 1, Southwest, square (6,11)). 12 stops (13 at SWOOP, one
      counted under K2). Named now: 457 of 692.
    - follow40 after this round: 35/40 to the whistle (unchanged; its five stops are in other
      classes), tapes 80/80 OK; base saved.
    - **Re-follow of all 791 (12-13 ~02:00, with the round above):** 112 to the whistle (99), 19
      further, **0 earlier**; Java tapes 791/791 OK. Named: 460 of 679 stops.
    - **D15: Leader as the name of a spent team re-roll.** 9 stops at GO_FOR_IT / MOVE_DODGE /
      BONE_HEAD showed one difference: reRollSource "Leader" in the replay, "Team ReRoll" in
      Java, with the same turnDataSetReRolls change. Compared as "Team ReRoll" on both sides,
      as D7 Mascot (null-safe now). 8 of the 9 reach the whistle, 1964653 515 -> 1528; tapes
      18/18 OK. The two Brilliant Coaching ones (1966142, 1966042) differ in the re-roll
      changes too and stay open.
    - **Plague Ridden rotters in the start teams (harness).** The follower's start game is the
      end-of-game teams minus what ClientReplayer.addTeam (:468-473) drops: mercenaries and
      RAISED_FROM_DEAD, not the bb2025 PLAGUE_RIDDEN type. A rotter raised in the game
      (UtilServerInjury.raisePlayer :278-310, id killedId + "R" + n; the replay's
      serverAddPlayer) sat in the box from the start, and Java's refreshBoxes at the end of the
      first setup (bb2025 StepSetup :98) packed it (1964555: 18481391R1 -> (-1,0)). Every
      player a later serverAddPlayer brings is now left out of the start. All 16 such replays
      pass their setup (stops at sync 11-86 before; now 137 to the whistle, 3 at the whistle,
      most past 1,000); tapes OK on both engines.
    - **The Ballista (1965043, a "no sync INIT_SELECTING" carry).** Three things:
      (a) D16, the newer server names The Ballista in the Throw Team-Mate re-roll dialog, Java
      asks with no skill (bb2025 ThrowTeamMateBehaviour :113) and takes it as a CLIENT_USE_SKILL
      (TheBallistaBehaviour); compared without it on both sides. (b) The follower offers that
      use-skill (the skill's re-roll source for the action, matched by name: the dialog's
      ReRolledAction is read back from JSON and Skill.rerollSources is keyed by the constant).
      (c) Players a pregame serverAddPlayer brings (stars, mercenaries) came with the
      end-of-game used-skill marks (file 7: The Ballista used, first used at sync 415); reset
      as the start teams are. 1965043 follows to the whistle (was 129); tapes OK on both.
    - **Engine fix, Maximum Carnage (1965394, the one Rust tape of the 12-13 791 re-follow that
      diverged, before command 797).** Rust StepEndBlocking (bb2025 and bb2020) offered the
      second chainsaw attack on `has_skill_property`; Java (both StepEndBlocking :428) needs
      `UtilCards.hasUnusedSkillWithProperty(canPerformSecondChainsawAttack)`, and
      StepBlockChainsaw :130 marks it used on the second attack, so Rust went on to a third.
      Test `maximum_carnage_needs_the_skill_unused` (red without the fix); workspace green;
      smoke 15/15; the 1965394 tape replays to the end on Rust (924 commands).
      The 12-13 791 re-follow (before this and the Ballista commit): 112 to the whistle,
      679 stops, Java tapes all OK, Rust 714/715 (this one).
    - **K15 (new known limit): Trickster pick-up.** Java bb2025 StepTrickster :209-212 asks the
      pick-up choice when the defender is put on the bouncing ball; the replay server rolls the
      pick-up without asking (1963825 syncs 586-588). All 4 TRICKSTER stops.
    - **791 re-follow 12-13 03:05 (harness at e2eaf3420): 144 to the whistle (was 112), 647
      stops; tapes 791/791 OK on Java AND Rust.** Named: K1 199 (+75 carried, +4), K3 42, K8 33,
      K5 30, K2 33, K7 22, K14 15, K12 10, K13 5, K4 4, K15 4.
    - **Setup onto an occupied square (5 SETUP stops, all to the whistle).** UtilServerSetup
      .setupPlayer :135-141 moves nothing and re-sends the dropped player's position, then the
      occupant's; the follower offers "setup <first> onto <second's square>" when the replay's
      next sync re-sends two (1964833 sync 20). Java tapes 5/5; Rust 4/5, 1965016 below.
    - **Engine fix, Mesmerising Dance (1965016 cmd 135).** Rust StepHypnoticGaze (bb2025 and
      bb2020) ignored CLIENT_USE_SKILL; Java (bb2025 :89-95, bb2020 :90-96) sets the re-rolled
      action and the skill's registered source. Rust spent the "TRR" it records at the ask
      (one die more). New `skill_reroll_source` (Skill.getRerollSource); test
      `mesmerising_dance_re_rolls_the_gaze_without_a_team_re_roll` (red without the fix).
    - **Open: 4 "hidden die rollInjury" stops** (1964844, 1965039, 1963784, 1963870): Java asks
      an injury die after the armour dice the replay's CAS/EVERYTHING_BUT_CAS pair shows; the
      follower serves only the armour dice. Not yet localised. A hidden-die stop now lists the
      window's values of the method's own fields and whether each was used: in all 4 the
      replay's injury dice are already used, though not served in the stopping attempt (e.g.
      1964844 `own fields 1734.2=5 used 1734.3=6 used`). Lead: an earlier command's injury
      (asked at StepDropFallingPlayers :156 / :202) took them. **Named: K3 carried.** The dice
      trace (FFB_FOLLOW_DICE_TRACE) shows an earlier command take them for a Ball and Chain
      injury: 1964844 follower sync 1706, InjuryTypeBallAndChain :28/:32 via
      StepHandleDropPlayerContext :139, injury 5,6 and casualty 16,2 from sync 1734's report.
      The replay shows no report for that fall (K3), so Java's roll took the next one. All 4
      games field Ball and Chain; the classifier names them.
    - **Gaze / Throw Team-Mate whose negatrait fails (6 INIT_SELECTING stops, all to the
      whistle, tapes 6/6 on both engines).** The coach declares gazeMove then gaze (or the TTM
      pair) and clicks the victim; bb2025 StepInitSelecting :247-253 passes the victim as a step
      parameter and the sequence rolls Blood Lust / Bone Head / Really Stupid first, so a failed
      roll names no victim (1964002 sync 1631). The follower now offers the gaze / throw at each
      adjacent player the action can name.
    - **K16 (new known limit): Weather Mage.** Java's StepWeatherMage replaces the weather
      (GameState.replaceWeather :389-396) and the next turn end restores it (restoreWeather
      :398-410: fieldModelSetWeather back to the old weather). The replay server keeps the mage's
      weather until the next weather change (1965300: Very Sunny at file sync 446, kept to the
      Weather Change kick-off at 2542; 1963849, 1965632 the same). 3 INIT_SELECTING stops.
    - **Follower window 30 → 48 syncs.** One command's syncs may span more than 30 replay syncs:
      a fumbled bomb that ends the turn spans 31, one sync per explosion roll and injury (1964695
      follower sync 274-304). 1965683 now to the whistle, 1964695 274 → 2697, 1963911 1076 →
      1332; tapes 30/30. Full 791 re-follow (12-13 04:40): **163 to the whistle**; against the
      saved 01:38 log (97) 104 replays further and none earlier (1964730 the same sync,
      reported as STOP).
    - **K17 (new known limit): Getting Even for a star or a mercenary.** Java bb2025
      StepApothecary :357-372 pushes StepGettingEven for every seriously injured player whose
      attacker has a keyword it can get even with. The replay server never rolls it for a Star or
      a Mercenary: of 931 gettingEvenRoll reports in the 791 replays, 0 name one (895 Regular,
      31 Big Guy, 5 Riotous Rookie), while 30 star / mercenary serious injuries go without.
      3 stops (1965288 Caelis Thyll, 1964353 a Gnoblar mercenary, 1965767 a star).
    - **Rust server fix: the GUI's STAND_UP declaration.** The 791 tapes after the window change:
      Java 791/791, Rust 790/791. 1964598 diverged at the end line only: Java's away turn data
      had turnStarted, Rust's not, after `clientActingPlayer standUp` for a player already
      standing. Java bb2025 StepInitSelecting :119-121 then executeStep :479-486 sends STAND_UP /
      STAND_UP_BLITZ / REMOVE_CONFUSION (no forceDispatch actions) to NEXT_STEP, and the Select
      sequence's StepStandUp marks the turn started for any player. `gui_declaration` decoded
      them to the agents' folded ActivatePlayer, which never reached StepStandUp; they now decode
      to DeclarePlayer like the other GUI declarations. Test
      `a_gui_acting_player_parks_while_init_selecting_waits` (red without the fix). Rust over
      all 791 tapes 791/791 (5beac752e). follow40 35/40, tapes 80/80.
    - **Classifier: two more K1 forms.** A stop AT the FOUL_APPEARANCE step (Java rolled it on
      the blitz move, the replay at the block, and the follower took the block as a partial:
      1965029, 1964573, 1965670 traced) was filed as "carried from: setup". And 3 hidden
      block-dice stops at a pushback (StepBlockRoll:92, the Frenzy second block) are all a
      Frenzy blocker against a Foul Appearance defender (1963721, 1964385, 1965984); the replay
      rolls Foul Appearance again before the second block (1963721 file 135, 147). Filed K1?.
    - **K18 (new known limit): an enforced timeout.** Java's CLIENT_ENFORCE_TIMEOUT sets
      timeoutEnforced and timeoutPossible=false, and bb2025 StepInitSelecting executeStep
      :457-462 ends the turn at the timed-out coach's next declaration. The replay server sets
      timeoutPossible back to true in the same sync and lets that coach go on declaring
      (1965504 follower sync 142: timeoutEnforced, timeoutPossible false then true; 143 a
      deselect, 144 a new secureTheBall declaration; 1964838 sync 723-725, 1964985 171-178 the
      same). 3 stops.
    - **Follower fix: a copied game's chomps.** The follower copies the GameState through JSON;
      JsonStringListMapOption.getFrom (:28) reads FieldModel.chomped back as Arrays.asList, so
      FieldModel.removeChomp (:1001) threw UnsupportedOperationException on the first push away
      from a Monstrous Mouth chomper (1965762 follower sync 2215). `ReplayFollow.copy` now makes
      the lists ArrayLists again. 1965762 goes from 967 decisions to the whistle (1,171); Java
      and Rust tapes OK to the end. A follower exception stop now names its first 4 frames.
    - **Follower fix: the end setup carries the client's squares.** ClientCommandEndTurn
      holds the coach's player coordinates and bb2025 StepSetup :71-73 applies them before
      checkSetup, so a client whose view differs moves a player in the end sync itself, also
      when the setup is refused (1964306 file sync 70: 18102183 to [16,7] beside a "12 players"
      setupError). The follower now also offers the end with the sync's on-pitch squares.
      1964306 goes from sync 267 to the whistle (1,279 decisions); 6/6 tapes OK.
    - **K19 (new known limit): the `dwarfenWisdom` inducement.** The replay server offers a
      useInducement dialog with inducementTypeArray ["dwarfenWisdom"] between the end setup
      and the kick-off (1966023 file sync 55-56, 1965996 file 44); this Java has no such
      InducementType (FumbblReplayParser already drops it as unknown) and goes straight to the
      kick-off. 2 stops.
    - **"Carried from: decline Stand Firm" (3).** Followed without that partial: 1965900 and
      1964875 differ on "use Stand Firm" only by Java's gettingEvenRoll for a seriously hurt
      Star (1278834S1; 18143015), so K17. 1965185 differs only by Java's
      actingPlayerSetStrength 0 at the deselect after the block (Java ActingPlayer.setPlayerId
      :100 -> setStrength :322-327, value was 4); the replay emits none there yet sets 4 again
      at the next activation (file sync 3083-3084). Unexplained; 1 stop, left in the tail.
    - **Follower tolerance: the newest server's Dodge question.** The 4 "carried from: block
      die" stops (1966130, 1966037, 1966073, 1966146) all start at a Stumble against a Dodge
      defender: the newest replays ask "use Dodge?" every time (defaultValueKey
      "dodgeBlockAlways"), while Java asks only for a chain push, a sideline push or a push
      over the half (mixed StepBlockDodge.findDodgeChoice :103-143) and otherwise uses Dodge
      when the defender has tackle zones (AbstractDodgingBehaviour :43-55). A command now also
      matches when the replay holds exactly one Dodge skill-use dialog round trip more
      (dialog, close, waiting on, waiting off); a coach who declined still differs in the
      skillUse report. With it, each first goes wrong later, at a separate cause each
      (stop syncs unchanged).
    - **K20 (new known limit): Diving Tackle in the move squares.** The newest server counts a
      possible Diving Tackle in a move square's minimumRollDodge; Java builds it from the dodge
      modifiers only (UtilServerPlayerMove :161-166) and offers Diving Tackle at the dodge
      itself. 1966130 follower command 174: AG 3 mover at (12,6) next to a Diving Tackle
      opponent (13,7): Java 4+/4+/3+, replay 6+/6+/5+ on all three squares.
    - **Follower: stepping over K1 when the roll passes (12-13, testing).** K1 is the largest
      group (about 270 stops). Java's blitz move rolls Foul Appearance (FoulAppearanceBehaviour
      :47-73) and the block rolls it again; the newer server rolls once, at the block. When the
      move-time roll passes, the game state is the same on both sides: the move command differs
      from the replay by exactly one successful foulAppearanceRoll report, and the follower had
      served its die from the replay's block roll (1963622 follower sync 373: Java roll 3, the
      replay's block roll 3). The follower now takes that command and releases the die, so Java's
      second roll at the block takes the reported value again. Both rolls are on the tape, so the
      Java-vs-Rust tape check is unchanged. A failed roll still stops: Java ends the blitz at the
      move. Sample of 30 K1 replays: 27 went further, 24 to the whistle (none before), none fell
      back; follow40 35 -> 38/40 to the whistle, tapes 80/80.
    - **Engine fix found by it (Rust):** a MOVE whose Animal Savagery lash-out hit a
      Foul-Appearance team-mate rolls Foul Appearance in Java (AnimalSavageryBehaviour.lashOut
      :225 sets the defender; FoulAppearanceBehaviour :47-56 reads it whatever the action);
      Rust's action gate skipped it (1965329 tape command 887: Java 5 dice, Rust 4). Unit test
      `move_rolls_foul_appearance_against_a_lashed_out_team_mate`, red without the fix; smoke
      15/15, renegades and chaos v nurgle 10/10; 1965329 tape replays to the end.
    - **Full re-follow after the K1 step-over (12-13):** 373/791 to the whistle (165 before),
      tapes 1,582/1,582 OK. Left by signature: K3 43, K8 36, K5 32, K2 33, K7 25, K1 48 (failed
      rolls and carried), K14 16, the tail.
    - **Follower: K8 Sidestep step-over (12-13).** When Java never asked Sidestep (a Grab
      attacker) and the defender's square is one Java offers too, the replay's Sidestep dialog,
      waiting flags, sidestep squares and sideStep report are the only difference. Taken only
      when Java's own Sidestep question was not open at the command (else the coach's answer is
      followed). Sample of the 40 K8 stops: 1 further, 1 to the whistle -- the defenders mostly
      sidestep to a square a normal push does not offer (1963780 file 1056-1058: one normal
      square (12,5), sidestepped to (10,7)), which stays a real difference.
    - **Follower: K7 Break Tackle step-over (12-13).** Java applies the modifier to the dodge
      (BreakTackle.java :28-45); the newer server rolls plain and offers it in a
      reRollModifierChoice dialog on a failure (1966116 file 386-388). Same die, same outcome.
      Sample of the 22 K7 stops: 7 further, 1 to the whistle, none back. The rest are mostly
      a Leader re-roll only the replay offers (1966154 file 789: reRollProperties TRR+LEADER,
      the coach took Leader; Java offers TRR only) = K5 the other way round.
    - **Engine fix found by it (Rust server):** Java's StepPushback.handleCommand :91-98 takes
      CLIENT_PUSHBACK from either coach, also while the Sidestep question to the defender's coach
      is open (executeStep hides the dialog, :130); Rust's command_reaches_step dropped the
      attacker's push as the other coach's (1966055 cmd 512, 1966066 cmd 760, 1966071 cmd 1206:
      Rust left the pushed player in place). `pushback_reaches_step`: a Pushback reaches a
      waiting StepPushback from either side. Unit test red without it; the three tapes replay to
      the end; workspace green (ffb-parity does not use ffb-server, smoke unchanged).
    - **Full re-follow after K7/K8 (12-13, a17df018b, 14 workers unpinned):** 376/791 to the
      whistle (373 before), tapes 1,582/1,582 OK. Left: K3 43+6, K8 35, K5 32, K2 21+7+5,
      K7 21, K1 18+16+7+7, K14 16, INIT_SELECTING no sync 13, K17 13, K12 10, the tail.
    - **Follower: K2 Projectile Vomit step-over (12-13).** Two halves. (1) The vomit command:
      the vomit report and its outcome match; Java alone adds the move-on items of StepEndBlocking
      :398-405 (blitzMove, target selection cleared, move squares) -> taken
      (`onlyVomitBlitzMovesOn`). (2) The coach's next command ends the activation in Java; Java
      takes back its move squares, the replay's deactivation sync has actingPlayerSetHasTriggered
      Effect + target selection cleared -> taken only right after (1) (`onlyVomitDeactivation`,
      1963649 sync 397-398). Half (1) alone set 8 of the 33 back (they then stopped at the
      deselect). Both: 24 of 33 further, 16 to the whistle, none back, tapes 66/66 OK;
      follow40 39/40 (38 before).
    - **Full re-follow after K2 (12-13, 6a71b0f9e):** 393/791 to the whistle (376 before),
      tapes 1,582/1,582 OK.
    - **Follower: K1 failed side (12-13).** The blitz move's Foul Appearance roll (the one the
      newer server never makes) took the replay's block-time die and failed on it (1965062 sync
      1877: Java roll 1, re-roll dialog; the replay rolls at the block). A K1 round retries a
      move candidate with a passing die of its own for that roll (served only when
      FoulAppearanceBehaviour asks during BLITZ_MOVE in a move command; on the tape, so the Rust
      replay rolls it too); the replay's die stays for Java's roll at the block, and
      blitzMoveFoulAppearance takes the success report. The 48 K1 stops (direct and carried):
      34 further, 33 to the whistle, none back, tapes 96/96 OK.
    - **Full re-follow after the K1 failed side (12-13, 062730aa6):** 425/791 to the whistle
      (393 before), tapes 1,582/1,582 OK.
    - **K14 Swoop: no step-over (tried 12-13, removed).** 11 of the 16 rolls are diagonal
      (Southwest 6, Southeast 2, Northeast 2, Northwest 1), a square Java never offers; the 5
      orthogonal ones come with a reRollProperties dialog for "Swoop Direction" (1964717 sync
      2484: West, roll 4), so the coach's re-roll answer decides the square. A step-over on
      "the rolled square is one of Java's four" moved none of the 16. K14 stays a named limit.
    - **The tail by origin (12-13).** `D:/ffb_scratch/origin_follow.py` re-follows each carried
      stop with no partial pick at its first partial decision (FFB_FOLLOW_NO_PARTIAL_AT), so it
      stops where the carry began; classify_stops on that set names the origin. 67 carried
      stops -> origins: K20 4, a lone carried dialog close 4, K17 (1965297: Getting Even for
      star 1318335S2 after a foul), timeouts (gameSetTimeoutPossible) 6, the rest single.
    - **Follower: K20 step-over and the carried dialog close (12-13).** (1) Only move squares
      differ and they are the same squares added / removed on both sides (their roll targets
      differ) -> taken (`onlyMoveSquareTargets`). (2) The only difference is one dialog close
      that an earlier partial pick left in the carry -> taken (`onlyLateDialogClose`, only when
      the close is the carry's: allowing any lone replay close set 1966087 and 1966071 back).
      The 67: 11 further, 5 to the whistle, none back, tapes 134/134 OK.
    - **Full re-follow after K20 + carried close (12-13, df0d1272a):** 430/791 to the whistle
      (425 before), tapes 1,582/1,582 OK.
    - **Follower: the turn timer's flag inside a command's window (12-13).** The replay's only
      extra items are gameSetTimeoutPossible changes (the wall clock, UtilServerTimer.syncTime
      :36-38) and Java's game already ends with the replay's last value -> taken
      (`onlyTimeoutFlag`; 1887699 sync 691 flag already up in Java, 1964506 sync 335-339 up
      and down around a turn end). The timer candidates only cover a flag that leads a sync.
      The 67 carried: 6 more further, all 6 to the whistle, none back, tapes OK.
    - **Classifier on the fresh 692 stops:** K2 also at its own sync (the acting vomiter's
      blitzMove + move squares in any candidate's Java-only items; 22 more), K12 named from its
      hidden casualty die. Named: K1 265, K3 42, K2 34, K8 33, K5 29, K7 23, K12 10, K13 5,
      K4 4 = **445 of 692**.
    - **Classifier tally (12-12 night, same 706 stops):** K1 265 (187 direct, 74 through a carry,
      4 hidden block die), K3 42, K8 33, K5 29, K7 23, K2 13 (5 direct, 8 carried), K12 10,
      K13 5, K4 4 = **424 named**. The rest are small groups (largest: 12 INIT_SELECTING
      "no sync", 10 MOVE_DODGE injury, 9 INIT_MOVING move squares, 9 setup carries).

    **Fresh stops25 tally (12-12 evening, after the fixes above):**
    - 64/791 follow to the whistle (28 before); 53 stop later; none earlier. Tapes 1582/1582 OK.
    - 727 stops. Known limits lead: K1 187, K3 42, K8 37, K5 28, K7 23.
    - Fixed since then:
      - **Diving Catch.** The follower offers each declared catcher. The declaration sync names
        nobody, so it only offered declining. 14 stops: 11 now to the whistle, 3 later; tapes
        28/28 OK.
      - **bb2020 `StepBlockRoll`.** Same single-die fix as bb2025 (2bd81da06, test
        `thinking_mans_troll_rerolls_one_block_die`); gates 15/15.

      - **Dodge question.** The newer server asks a defender's coach about Dodge on every block;
        Java 3.2.0 asks only when there is a choice (mixed StepBlockDodge :82-83) and otherwise
        uses Dodge with the same result. The replay's question round trip rode the follower's
        carry for hundreds of decisions; a complete round trip in the carry now cancels. Of 86
        stops from a block partial: 8 now to the whistle, 18 later, none earlier; tapes 172/172
        OK.
    - Classified: 1965509 (no sync at INIT_SELECTING) is K2.
    - **Direct INIT_SELECTING, 81 stops, sub-classed.** K1 26, K7 10, K3 3. Of the next group of
      9 (the replay rolls Blood Lust or Animal Savagery at selection), 7 are K6: a Gaze or Throw
      Team-Mate re-declared as its move variant. The other 2 are Multiple Block (1964534,
      1965521), which the follower could not play at all.
    - **Multiple Block** (e2d624aa4, e3932d70e; engine eed21f831, da4e85392):
      - Follower: mark and unmark targets and start the block in either target order
        (StepInitSelecting :322-336, :514-525). Each target's first roll is read from the re-roll
        dialog, the only place the replay shows it (StepBlockRollMultiple :222-235), in
        blockRollId order, which is the command's order. The dialog is compared without the fields
        the newer server fills differently: roll ids, a preselected die, the listed sources.
        Answers per target are a die (only the one the replay's blockChoice names) or a re-roll by
        source. Java re-sends the dialog after each kept die, and the newer server does not; that
        re-send is dropped.
      - **Engine bug 1:** a Multiple Block's team re-roll was never spent in Rust. The step keeps
        Java's source name "Team ReRoll", and `use_reroll` knew only Rust's "TRR" tag (Java
        RollMechanic.useReRoll tests `TEAM_RE_ROLL == reRollSource`). Test
        `a_team_re_roll_for_a_target_is_spent_and_rerolls_its_dice`.
      - **Engine bug 2:** a multiple block's roll took the target's state from the field, with
        the selected-target mark, instead of the original state the client sent (init bb2025
        :111-116, bb2020 :76-79). A skull's target kept the mark. Tests
        `a_roll_keeps_the_targets_original_state_from_the_command`, both editions.
      - 1964534 now follows to the whistle and its 1,301-command tape replays on Rust; 1965521
        reaches a pushback. Gates 15/15 after each engine fix.
      - **Engine bug 3** (57cf55ed8): a marked multiple-block target still assisted. Java
        ServerUtilPlayer.findBlockStrength :64 asks `isValidAssist(isMultiBlock, ...)`, which in
        bb2020 / bb2025 refuses a marked target; Rust had neither the check nor the flag. The roll
        mechanics, both multi-block roll steps and the dice decoration now pass it. Rust tapes
        1966023 and 1964730 diverged on a decoration (1 die against Java's 2); both replay now.
        Test `a_marked_multi_block_target_gives_no_assist_in_a_multiple_block`, three editions.
    - **Inducement dialog order** (3d9f204da): StepInitInducement.findUseableInducements builds a
      HashSet of InducementType objects, so the dialog's type order changes per JVM. The follower
      compares it as a set; 1964222 (sync 514) now follows to the whistle.
    - **Re-follow 12-12 evening, all 791:** 84 to the whistle (63 before), 44 further, 747 same,
      0 earlier. Tapes: all replay on both engines after the fixes above (two Java-side
      ClassNotFoundException failures at start-up were a load glitch; re-run OK). follow40
      unchanged at 35 / 40 (none of its five stops is in today's classes); base saved.

    **Next:** the following unclassified groups.
    - INIT_SELECTING move-square, 16 and 9.
    - "no sync INIT_SELECTING", 15.
    - FOLLOWUP, 11.
    - Hidden casualty die (`RollMechanic:93`), 10.
    - Hidden block dice (`StepBlockRoll:276`), 10.

## R7 — Unit tests

Unit tests are written in Rust and derived from the Java class under test (user, 2026-12-04;
`docs/TEST_STRATEGY.md`). Java has about 140 tests in all, so most of Rust's 15,000 were written
from the port and share its reading of the code: a test counts as verification where it can be
traced to the Java method, line by line.

- [x] **R7.1** Port the Java tests not yet ported (Q6.4: 38 of 120 generators, about 50 steps).
  **Closed 2026-12-05 by inventory** (scratch `notests.py` over `ffb-engine/src/step`): 49 of 509
  files have no test. 17 are the three-line "Stub placeholder" re-exports (`step_id.rs`,
  `i_step.rs`, ...). The other 32 are the top-level abstract generator classes
  (`generator/block.rs` = Java `step/generator/Block.java`: a SequenceParams struct and a Builder,
  no logic); every edition generator (`generator/bb20xx/*`) and every step file has tests. The
  Java tree itself has no step or generator tests (`ffb-server/src/test` holds five unrelated
  classes), so the item meant Rust tests for untested files, which leaves nothing with logic.
- [x] **R7.2** (closed 2026-12-05: every listed file has tests now; counts `#[test]` +
  `#[tokio::test]`: ruleset_skill_names 1, injury_context_modification 4 (two Java-derived added
  12-05 with the `context()` port), server_communication 5, join 5, fumbbl_team_loaded 3,
  close_game 4, user_settings 3, join_approved 9, server_start_game 14, model_change_processor 8
  (its open decoders are R5.2 / R6), dialog_parameter_factory 4 plus a round-trip test in every
  dialog file.) Original: Files with no tests: `ffb-model/src/factory/ruleset_skill_names.rs`,
  `ffb-engine/src/injury/modification/injury_context_modification.rs`,
  `ffb-server/src/net/server_communication.rs`, handlers join, fumbbl_team_loaded, close_game,
  user_settings. Thin: `server_command_handler_join_approved.rs`, `util/server_start_game.rs`,
  `model_change_processor.rs`, `dialog_parameter_factory.rs`.
- [x] **R7.3** For every step whose branches R1's census shows unreached and Java-reachable only
  by rare dice: a Java-derived unit test per branch. **Closed 12-08 night** over R1.3's list
  (`docs/NEVER_REACHED.md`, the report kinds the census records): `scripts/never_reached_tests.py`
  checks, per edition, that an engine test names each reachable report (class or ReportId). It
  found five without one; now each has its Java-derived test: showStarReRollLost (bb2025
  StepEndTurn :661-672, the three one-drive losses in order with their counts),
  apothecaryChoice (bb2025 StepApothecaryMultiple :565-602, KO -> STUNNED / RESERVE by injury
  type, BH -> RESERVE), cardEffectRoll (bb2016 WitchBrewHandler :24-34; the effect now written
  by `name()` as Java's JSON, not the Debug text that happened to equal it),
  modifiedDodgeResultSuccessful (bb2020 + bb2025 StepMoveDodge :463-468, asserted in the
  Incorporeal and Swift As The Breeze offers). All three editions: every reachable report tested
  but the two Java cannot reach headless (fumbblResultUpload, timeoutEnforced). Workspace green.
- [x] **R7.4** Rust unit tests for the fixes of 2026-12-03 / 12-04 that were closed by a gate
  alone. Done 2026-12-04, each test derived from the Java class and shown to fail with the fix
  removed: StepStandUp, StepPushback, StepTakeRoot, StepEndTurn (Star of the Show), bb2025
  StepInitSelecting (stalling reset on the no-target deselect), bb2016 StepStab (Ball and Chain
  roll on the drop), bb2020 StepMoveDodge (Break Tackle on the Diving Tackle re-check), Blood
  Lust and Really Stupid (commitTargetSelection; bb2020's StepBloodLust wraps the bb2025 one).

## R8 — Final certification

- [~] **R8.1** When I judge the port ready (user, 2026-12-13: "use your own judgement, considering
  what makes sense at the time"; the user's go is no longer needed), inside a compute window, on
  one frozen exe + jar and at the fixed sizes: mirror
  330 x 2, cross 4,012 x 2, star 4,012 x 2, skill squads x 10, the options suite, the view
  suites (mirror x 2, cross and star x 1), the 2,224 replays at model and rules level,
  `gui_check` all scenarios, all on the R2 verdict. Census: every zero Java-proved. Tracker: 0 ○, 0 ~, 0 dead twin outside the
  GUI. R4.1 allow-list empty. The human two-window game: `docs/HUMAN_GAME.md` +
  `scripts/play_two.py` (user plays it 2026-12-14 afternoon on another computer). Manifest, README, HISTORY written from that run; pushed; merged to
  main.
  - 12-14 progress: cert24 all suites green incl. the three views (README table, U0.3).
    gui_check on cert24 12/16; the 4 reds fixed (agent, merged 12-14 ~10:40): games game03 was an
    engine bug (StepGettingEven passed "Getting Even" for the re-rolled action, the client NPE'd;
    now GETTING_EVEN as Java :91-92, test); resume and admin ran without a DB (gui_check now
    refuses them without an override; resume kills the server first, else the server deletes the
    test game on the last socket close as Java does); generated game02's ignored command is Java's
    silent drop of a command before the opponent joins (now counted as a Java ignore). Each re-ran
    green. `D:/ffb_scratch/cert24/gui_check_all.cmd` now starts MariaDB and passes the override.
    **Decided:** the engine changed after cert24 (U6.2, U6.3, U3.3, Getting Even), so R8.1's
    certificate is a fresh frozen pair (cert25) once the §U items that change Rust are in; cert24
    stands as the record of 0c25b915b.
    **Decided 12-14 13:20 (which §U items):** cert25 is the certificate on the 3.2.0 oracle, so it
    waits for the items that change Rust or the suites on that oracle -- U3.2 (bb2020 tape fixes),
    U5.1 (BC verdict), U4.2 (census denominators), U2.4's first recorded run -- and NOT for U1.5:
    U1.5 moves the oracle to the upstream head, whose certificate is U8.1. cert25 runs the new
    `bias` and `replay` suites too (U5.2, U2.4), and freezes `tape_replay` with the pair.
  - 12-15: cert27 all green but star 4,010/4,012 (both reds fixed on the head); cert28
    (458d4a7a8) star 4,011/4,012 (one heuristic-agent red, ball carrier on a shared square, fixed
    ffd132d04), skill / mirror / three mirror views green, cross 4,011/4,012 no red. **Decided:**
    cert28 superseded before its bias / options / replay ran, because U1.7 then found a server bug
    in the frozen ffb-server (a game loaded from the DB took the newest revision, so the resume
    scenario stalled) that R8.1's `gui_check` must not carry. **cert29** frozen at 27ca7de57
    (`D:/ffb_star/bin/*cert29*`; Java unchanged, jar = cert28's), smoke 6/6, chain
    `D:/ffb_scratch/cert29/cert29_chain.cmd` + views `view29_chain.cmd`.
    **`gui_check` on cert29: all green** (`D:/ffb_gui_check/cert29/chain.log`): games 5/5, bot
    2/2, bots 2/2, spectator, replay (replay_sent=8), timer, resume (resumed_from_db), admin,
    generated 3/3; whole_game_fallbacks 0 throughout.
  - 12-15 ~15:00 **Decided (which freeze certifies what):** the BC set's 45 cert25 reds, re-played
    on cert29: 38 GREEN, 6 fixed after the freeze (Rust: Intensive Training "Claws", multi-keyword
    Hatred in Getting Even, the move after a Quick Foul waits in StepInitSelecting; BC client:
    `clientUseReRollForTarget`), 1 model fault (illegal setup loop). None of the fixes is on a
    path the game suites reached (cert29 star 3,360+ green, gate 22/22 on the fix). So **cert29
    stays R8.1's certificate** (game suites, options, bias, replay, views, `gui_check`, the 2,224
    replays); refreezing for every BC-found fix would never end. **The BC set's certificate run
    (R9.1 / U5.1) is on the next freeze, cert30**, which carries these fixes and is also U1.8's
    base pair on the head oracle.
  - 12-15 ~18:05 **Decided (census wording):** R8.1's "every zero Java-proved" is met by U4.2's
    classification: every zero is either Java-proved unreachable (a / n / f) or class b
    (reachable, not fielded by any agent: 11 bb2016, 30 bb2020, 42 bb2025, mostly tape client
    commands and dialogs) with the certificate naming each and counting what rests on a unit test
    alone. No step id is class b. Forcing a cell for every class b row is U4.3's job, already
    done inside the suites' sizes; nothing further blocks R8.1 on the census.
  - 12-15 evening, the parts that need no running suite (agent):
    **Done.** Tracker regenerated on the cert13 head (5ca39aa10): 2,542 ✓, **0 ~, 0 ○**, 407 —,
    step files 351 live / **0 dead twin**; the file did not change. **R4.1 allow-list empty**
    (`step/java_step_dispatch_open.txt` holds no row). **Census**: every zero in
    `docs/NEVER_REACHED.md` (cert27) is classified, a + f + b + c + n = zeros in all 18 rows; the
    step counts are cert24's views (cert27 ran none) and move to cert29's when its views finish.
    Open for the census line "every zero Java-proved": the class-b zeros (reachable, not fielded;
    U4.2 accepted them and U4.3 sent them to cells) are bb2016 11, bb2020 30, bb2025 42 (mostly
    client commands and dialogs on tapes; the step-id column has none). Manifest
    `docs/cert_manifest.json` rewritten for cert29 (commit, sha256 of the five frozen files, suite
    paths and verdicts; the jar is cert28's byte for byte; `ffb-replay-cert29.exe` was copied at
    14:32, after the 12:31 freeze, so its source commit is to be confirmed). README certification
    table and a HISTORY row written from cert29.
    **Remaining (each marked PENDING in README / manifest / HISTORY):** the replay suite; view-cross
    and view-star (3,725 / 4,012 at writing, no red); the 2,224 replays at model level (Java side
    running into `D:/ffb_replay_parity/cert29_java`) and at rules level; `cargo test` count; the
    census regenerated with cert29's step counts; then the verdict, push and merge to main; the
    human two-window game (the user's).
  - 12-16 **Replay 1963972 (cert33r vs cert29_java, states line 3327 of 3,677): fixed** (4ca85b0eb).
    A Dwarfen Wisdom player-choice dialog, then `gameSetTurnMode dwarfenWisdom`: the 3.2.0 enums
    end at AUTO_GAZE_ZOAT (`PlayerChoiceMode.java:8-17`) and THEN_I_STARTED_BLASTIN
    (`TurnMode.java:23`), so the jar reads both as null; Rust knew the §U1.5 modes. Same kind as
    03342da7f: `PlayerChoiceMode` / `TurnMode` got `introduced_by` and read as of
    `loading_revision()` (dialog parameter, TURN_MODE model-change value, `Game.init_from`). Model
    reading only, no engine change. 1963972 states and actions identical; the 19-replay subset
    19/19; `cargo test --workspace` 16,938 passed.
  - 12-16 **Audit: no other upstream enum value reaches an older loading revision** (agent).
    Every Rust enum read from model JSON (model `init_from`, model-change values, dialog
    parameters, reports, the step JSON of a resumed GameState, client commands) diffed against
    the 3.2.0 enum in `ffb-java/`. Newly read as of `loading_revision()` on their existing §U1.5
    switches: PlayerAction squigRage, ApothecaryMode squigRage, ApothecaryStatus pastries (3),
    CatchScatterThrowInMode catchMissedBomb, SkillUse (4), ReRolledAction "Squig Rage" (+ the
    step re-roll source), ReportId (3; ReportList fails below the switch as `forId(null)`),
    ModelChangeId in `ModelChange.init_from`; TurnMode / PlayerChoiceMode also on the step resume
    paths and the client commands. Left alone: NetCommandId (envelope), chat-text turn mode,
    Usage, the dead `model/turn_mode.rs`. One unit test per family, each seen failing; workspace
    16,962 passed; replay subset 19/19; 10 base cells 10/10 at base (cert35) and at u14head
    (cert36h).
  - 12-16 **Replays 1965996 (states line 1486) and 1966023 (line 1656), cert33r vs cert29_java:
    already fixed by 4ca85b0eb** (agent). Java dumps (`D:/ffb_replay_parity/agent1965996`,
    `agent1966023`) against the cert33r Rust dumps differ in one field only,
    `dialogParameter/playerChoiceMode` = dwarfenWisdom (Rust) vs null (3.2.0): the same Dwarfen
    Wisdom dialog as 1963972; cert33r's exe predates the fix. `ffb-replay` built from the cert13
    head (cc8e81778): states 2/2 and actions 2/2 identical. No code change.
  - 12-21 16:45 **The 2,224 replays at model level: GREEN.** `ffb-replay-cert36r.exe` (cert13
    35de7f624, which carries 4ca85b0eb and the enum audit) against the reused Java output
    `cert29_java` (fingerprint 70901139fe66…, jar `ffb-ai-cert29.jar`; the Java engine is
    unchanged, so no new Java run): states 2,224 / 2,224 identical (6,621,983 Rust state lines),
    actions 2,224 / 2,224 identical (1,140,873 records), 0 errors; `replay_parity_check.py` DONE
    on `docs/replay_manifest.json` (now cert36r; merged 78979f885). This closes the PENDING
    "2,224 replays at model level" row. Still PENDING for R8.1: the rest of the docs close-out
    (README / manifest / HISTORY rows, census, test count) and the human two-window game (the
    user's). The rules-level and replay-suite rows move into U8.1's certificate on cert37.
  - 12-21 **Docs close-out (agent, no runs).** Every PENDING in README, `cert_manifest.json` and
    HISTORY resolved from what is on disk, except one. Resolved: the replay suite (cert29's own
    run had finished green: 150 / 150 as the manifest, 0 regressions,
    `D:/ffb_replay_suite/cert29/verdict.txt`); the 2,224 at model level (the 16:45 numbers;
    `ffb-replay-cert36r.exe` sha256 83a0dc62… in the manifest); view-star 4,012 / 4,012, coverage
    OK; view-cross out of the certificate per PARITY_SUITE_REVIEW step 4 (stopped at 2,528 / 4,012:
    2,527 OK, 1 BAD = necromantic v ogre 1301269, the StepFoul alreadyDropped fix since); unit tests
    16,976 passed (`cargo test --workspace` at 237e9344e); census regenerated as cert29's
    (`census.py cert29`, read-only; `docs/CENSUS.md`, `NEVER_REACHED.md` reconciled: 3 zeros now
    reached, 4 new zeros each class f from an earlier green run; c rows bb2020 10 -> 7); the README
    verdict. **Still PENDING:** the 2,224 replays at rules level, moved into U8.1's certificate on
    cert37. R8.1 stays `[~]` for the human two-window game (the user's).
  - **2026-12-22, the certificate: the cert40 / cert40h clean run** (user: "I need a full clean
    re-run before we can close the backlog"; written in full under U8.1 in
    `docs/UPSTREAM_BACKLOG.md`). Every suite once on one frozen pair and the seed map: mirror,
    cross, star, skill squads, options, the views (mirror x3, cross, star), bias, the `replay`
    suite, the 2,224 replays at model level and the bb2020 300, the BC set 1,000, `gui_check`
    every mode; all green, 0 parity reds; census zeros all classified in `NEVER_REACHED.md`.
    Everything R8.1 asks for is done but the human two-window game (`docs/HUMAN_GAME.md`), which
    is the user's; R8.1 stays `[~]` for that game alone.

## R9 — BC-model parity matches (user, 2026-12-05)

- [x] **R9.1 A new parity set driven by the BC model.** (closed 2026-12-22: cert40 1,000 / 1,000, last entry) Not an option on the existing suites:
  its own set, more expensive and run occasionally (a milestone run I start when it makes sense,
  user 2026-12-13, like the
  other suites). Each game: two teams sampled from the FUMBBL replays (the home and away team need
  not come from the same replay), always BB2025 rules, both sides played by the behaviour-cloning
  model (`ffb-parity` `model_agent.rs` / the game BC network). The model plays **probabilistically**
  (it samples its policy rather than taking the argmax), with each game's randomness taken from
  the game's unique seed (`scripts/seed_alloc.py`, never-played seeds; the verdict line names
  them, so a red game can be replayed). Java plays the same decisions (the harness mirrors the
  model's choices on the Java side, as for the heuristic agent), and the verdict is the usual
  one: parity, reports, events, stack. **Size: 1,000 games.** Parts: (a) team sampling from the
  replay corpus into team specs both engines load; (b) seeded sampling in the model agent on both
  sides; (c) a worker / `gate.py` mode and a tally line in `cert_tally.py`; (d) a first small
  run to shake out reds, then the 1,000 when that run is clean.

  **2026-12-13 built (branch `r9.1-bcset`), first run 0/20, not done.**
  *Design.* One game = one Rust `ffb-server` with both seats bots (`FFB_BOT`, model agent through
  `ml/game_bc/serve.py --temperature 1.0 --seed {seed}`; the checkpoint is g17_seed2 epoch 117).
  Dice come from `FFB_GAME_SEED` (the seed from `seed_alloc.py`); each seat's sampler seed is
  `bot::seat_seed(seed, seat)`. Teams: `scripts/bc_set.py` samples two of the 1,582 sides in
  the 791 stops25 BB2025 `init.json`s, with stars, mercenaries and riotous rookies stripped
  and at least 11 fit players required. The sampled teams are written as Java Team JSON and
  served by `game_cache::register_json_team`. Each live bot decision is encoded
  (`bot_wire.rs`) into the Java client's wire commands and recorded on an R6.1a tape. The
  tape is then replayed by Rust `tape_replay` (the GUI command path) and by Java `TapeReplay`.
  *Verdict:* GREEN when both replays reach the tape's end. That checks the state hash and
  dice count before every decision and at the end. Two kinds of decision are not checked:
  the later commands inside one decision's group, and the decision right after a bare
  declaration (the folded engine dispatches it at once, the GUI parks it). Reports, events
  and the step stack are not compared yet. A decision with no client command writes
  `unencoded` and the game is red. The `bc` tally line in `cert_tally.py` is printed but is
  not part of ALL GREEN.
  *Run `bc1` (20 games, 4 workers, `D:/ffb_bcset/bc1`): 0 GREEN, 20 RED.*
  - 15 reds are `unencoded`: the encoder has no command yet for UseProReRollForBlock (5),
    UseInducement wizard (2), ThrowTeamMate / KickTeamMate (3), HitAndRun, Intercept
    {attempt:false}, ApothecaryChoice and UseBrawler. Since the run, ProReRoll, Brawler,
    UseInducement and ApothecaryChoice are encoded; none of these four has been replayed yet.
  - 5 reds are `replay`, and in all 5 Rust and Java agree with each other. Each comes from
    the same pattern: the model declares Move and at once ends the action (deselect). For a
    prone player the folded engine stands him up at the declaration, which sets
    `turn_started`. On the deselect he is put back prone, but `turn_started` stays set. In
    Java (and on Rust's GUI path) the MOVE declaration plus deselect changes nothing.
    Seen on s1177311: away `td` bit `turn_started` 1 live, 0 in both replays.
    This is a Rust engine red in the folded agent path; it is not fixed yet.
  - Harness fixes on the way: TapeReplay puts back the null bb2025 StepBuyInducements gold
    that `initFrom` reads as 0 (this skipped the second team's purchase). The block dice
    dialog's re-roll decline sends no command. An apothecary answer always names a type.
  **Round 2 (2026-12-13): `bc2` 7/20 GREEN; the red that is left is one Rust-fold timing
  difference.**
  - *Prone Move-then-end:* a Rust fold bug, fixed the Java way. Java's fold
    (ParityRunner `sendMoveAction` :5792-5803) deselects at phase 2. A MOVE declaration parks
    in StepInitSelecting: it is not force-dispatched and not a stand-up (:131-138,
    :466-485), so StepStandUp (:84 `setTurnStarted(true)`) never runs. Rust's fold had already
    run StandUp. `restore_turn_started_on_phase2_deselect` (bb2025 and bb2020
    StepInitMoving) puts `turnStarted` back. Test
    `deselect_before_any_square_keeps_turn_started_as_before`. Gates: vampire, goblin, ogre,
    khemri and undead mirrors in all three editions, 5 seeds each: 15/15 green
    (D:/ffb_bcset/gate). s1177311 is now GREEN.
  - Newly encoded:
    - Throw/Kick Team-Mate (two commands);
    - Hit and Run (CLIENT_FIELD_COORDINATE);
    - Intercept yes/no;
    - Pro / Brawler / single-die block re-rolls;
    - UseInducement, and its decline (CLIENT_USE_INDUCEMENT with no type, not a confirm);
    - wizard spell and its cancel;
    - ApothecaryChoice (from the dialog);
    - SelectSkill;
    - KeywordSelection;
    - Pile Driver (CLIENT_PILE_DRIVER);
    - a player choice now sends the chosen player first (Java reads `getPlayerId()`).
  - *bc2 (20 new seeds, 2 workers):* `7 GREEN, 13 RED: replay 5, unencoded 7, unfinished 1`.
    - The 7 unencoded and 2 of the replay reds are encoded or fixed since; the repros of
      s1182860, s1183851 and s1183902 now get past those points.
    - Every replay red left has the same cause: **a negatrait roll at a bare Move
      declaration**. The Rust fold dispatches a Move at once, so it rolls Bone Head, Really
      Stupid or Take Root before the move prompt. Java (its fold, and the GUI) rolls it only
      at the first CLIENT_MOVE. The model can decline the re-roll or end the action after
      seeing that roll, and no Java client command sequence reaches that state.
    - Seen in s1182603, s1182643, s1184952, s1182860@371, s1183851@218 and s1183902@912.
      In each, Rust and Java agree with each other.
    - The fix is an engine flow change: the fold has to park a MOVE until its first
      square, as Java does. The suites' agents always move after a declaration, so they
      never see this.
  - *Unfinished:* s1182829 hung in the live game. A star's blitzMove was followed by EndTurn
    in turn mode selectBlitzTarget. Not investigated.
  - *Round 3 (2026-12-13):*
    - The fold parks a MOVE declaration in StepInitSelecting until its path or a deselect,
      as Java's does (bb2025 + bb2020; bb2016 already parked). The round-2 turnStarted
      bridge is gone. The other *_MOVE folds still dispatch at once. Gates on the worktree
      exe all ok on parity, reports, events and stack: 7 negatrait/vampire mirrors x 3
      editions x 5 seeds, the 15-game smoke, 30 cross cells x 2 seeds.
    - s1182829 is JD-012 (Java StepSelectBlitzTarget clears the kickoff's steps on End
      Turn in a Charge! turn). The BC agent sends END_MOVE there instead.
    - bc3 (20 new seeds): 13 GREEN, 7 RED. All 7 are green on repro after harness fixes:
      - apothecary choice between two serious injuries of one state: the injury kept
        names the side (s1192927);
      - a pass beyond the Long Bomb: Java waits, the Rust step ends the turn; the BC agent
        ends the action instead (s1191810, s1192616, s1192667);
      - encodings for MultiBlock, BloodlustAction, PositionSelection and a multiple
        block's die (CLIENT_BLOCK_OR_RE_ROLL_CHOICE_FOR_TARGET);
      - a bare *_MOVE declaration goes to the engine as the server takes the client's
        command (`gui_declaration`, parked), so the live game takes the tape's path
        (s1192625: the folded GAZE_MOVE kept move squares Java clears).
  *Left before the 1,000:*
  - a clean run of 20 and of 100 on the round-3 harness (12-14 11:30: bc8 on the merged cert13
    head, 20 new seeds, 19 GREEN; s1198747 red: Java's TapeReplay diverges before command 268
    after 107 dice while Rust's replay matches the live game. Cause: a Rust engine bug,
    `Game::add_zapped_player` cleared the player's temporary skills (a Bad Habits Loner) and
    `restore_original` put back the zap-time snapshot; Java's ZappedPlayer passes temporary
    skills, modifiers and properties through to the original player (ZappedPlayer.java
    :276-324). Fixed + test `a_zapped_player_keeps_the_temporary_skills_of_the_original`; repro
    GREEN; gate 10 cells x 3 all ok. **bc9 (12-14 12:20, head with the zap + dialog fixes, 20
    new seeds): 20/20 GREEN -- the clean 20.** bc10 (100 games) running. Before that, bc7, 20 new seeds, 19 GREEN; the one red, s1197958, was the kick-off PlaceBallSquare with no client command, now CLIENT_FIELD_COORDINATE + test, merged into cert13 with rounds 2-3);
  - reports and events in the verdict.
  - **2026-12-22, closed:** the 1,000-game set on the frozen cert40 binaries, 1,000 / 1,000
    GREEN with states, reports and events SAME in every game (U5.1, U8.1's certificate in
    `docs/UPSTREAM_BACKLOG.md`).

---

## Appendix

### Report kinds never produced in cert13 (33)
apothecaryChoice, biasedRef, bribesRoll, cardDeactivated, cardEffectRoll, defectingPlayers,
doubleHiredStaff, doubleHiredStarPlayer, fumbblResultUpload, gameOptions, inducement,
kickTeamMateRoll, kickoffSequenceActivationsCount, kickoffSequenceActivationsExhausted,
lookIntoMyEyesRoll, mascotUsed, masterChefRoll, nervesOfSteel, noPlayersToField, none,
penaltyShootout, playCard, prayerAmount, riotousRookies, skillWasted, swoopDistanceRoll,
teamEvent, throwAtPlayer, timeoutEnforced, weatherMageResult, weatherMageRoll,
weepingDaggerRoll, wizardUse.

### Carry-over from §Q (`archive/HARDENING_BACKLOG.md`; complete 2026-12-04, R0.3)

Every unticked `[ ]` / `[~]` item of that file (20 on 2026-12-04) has a row; so do the
sub-items (Q1.xb) that are open inside ticked parents.

| §Q item | Owner |
| --- | --- |
| Q1.4b, Q1.6b | R2.1 |
| Q1.5b | R3.7 |
| Q1.2b | R4.5 |
| Q2.2, Q2.3, Q2.8, Q2.10 | R3.4 |
| Q2.4 | R3.3 |
| Q2.5b | R4.4 |
| Q2.6, Q2.9, Q4.1 | R3.2 |
| Q3.1, Q3.8 | R3.6 |
| Q3.3, Q3.3a, Q3.3b | R3.5 |
| Q3.9 | R3.7 |
| Q3.10 | R1.1 |
| Q4.2 | R5.1 |
| Q4.3 | decided: BB2025 only |
| Q4.4, Q6.8 (BB2025 part) | R5.2 |
| Q6.8 (bb2020 / bb2016 part: `DialogReRollParameter`) | not needed: the server is BB2025 only (decision 2026-12-02, Q4.3); the engine's re-roll prompts of the other editions are compared by the match suites |
| Q4.5 | R5.10 |
| Q4.6 | R5.3–R5.9 |
| Q5.1, Q5.2 | R6.1 |
| Q6.3 | R4.6 |
| Q6.4 | R7.1 |
| Q6.5, Q6.6, Q6.7 | R0.1 (cert14) |
| Q6.9 | R3.1 |
| game_bc items in the §Q log (retrain, buy labels) | not port work; stay with the game_bc campaign |

### Carry-over from `BACKLOG.md` (complete 2026-12-04, R0.3)

The older queue. Its open work sits in the lettered lists §D / §E / §F (written at §H.56, the
last place they were confirmed open), the campaign sections §K and §P, and ten checkboxes left
from August.

| item | owner or closure |
| --- | --- |
| §D1 `end_game_sequence` edition-blind | closed: every edition builds its own sequence generators (R4.2g); `check_generator_ports.py` 77 of 77 equal |
| §D2 audit the shared builders against `@RulesCollection` | closed: R4.1 (dispatch table generated from Java, held by a test) and the four source checkers |
| §D3 dead bb2016 / bb2020 twins | closed: R4.2 routed them; the tracker shows 0 dead twins (351 live step files) |
| §E1 turn the pregame on | closed by §I.9 (real edition pregame, purchases) and cert13 / cert14 (inducement purchase and star / mercenary hires gated); what no suite buys yet is R3.4 |
| §E2 game options never exercised (MVP nominations, extra MVP, admin mode) | R3.6 |
| §E3 concession never happens | R3.6 |
| §E4 MVP selection mismatch (harness `pids[0]` against a Rust draw) | R4.5 (verify; the end-of-game reports have matched in every cert since cert9) |
| §E5 `timeoutEnforced` needs the clock | R5.3 |
| §F1 event stream not compared | R2.2 |
| §F2 `gaps.py` wired into the sweep | R1.1 (the census replaces it) |
| §F3 per-scale coverage view | R1.1 |
| §F4 mark unreachable kinds exempt | closed by decision: no exempt list (user, 2026-11-22); unreachable kinds are proved so with a Java line (R1.3) |
| §K coverage reach (mechanics the agents never use) | R3 (R3.1 to R3.8) |
| §M open question (bb2016 skills no roster carries) | answered (b) on 2026-11-20; what is still not fielded is R3.7 |
| §P GUI integration, remaining P2-P5 work | R5 and the GUI audit (`docs/GUI_COMMAND_AUDIT.md`) |
| `BACKLOG.md:614` probes still in tree | closed: the env-gated probes are the documented debug switches (`FFB_TRACE`, `FFB_DICE_TRACE`, ...) |
| `BACKLOG.md:646`, `:647`, `:649` Hail Mary on the bomb route, uniform agent and the bomb re-throw, the bomb gate | closed with the bomb chain (§5, `7fa7b7ad9`, 2026-08-19, 30 / 30 / 30) |
| `BACKLOG.md:698`, `:700` TTM matrix gate and push | closed with §4 (Throw Team-Mate, 2026-08-18, 30 / 30 / 30) |
| `BACKLOG.md:879` batch the remaining star specials | closed by §L (every star, cert4 onward) |
| `BACKLOG.md:980` inventory update | R1.1 |
| `BACKLOG.md:981` no `skillUse` GameEvent for the Old Pro dialog | R2.2 |
| `BACKLOG.md:3772` make the coverage checklist edition-aware | R1.1 |

## Log

(one dated entry per iteration: item, what was verified or changed, gate numbers with counts,
refuted hypotheses, next concrete step)

**2026-12-02 19:40, R0.2 (docs; cert14 running, so no build).**
- `scripts/gen_translation_tracker.py`: the server packages (db, handler, net, admin, commandline,
  request) and `ffb-common` report / stats / xml are tracked now instead of `—` (they are to be
  ported, R5); only `ffb/json/` stays `—`. Rust keywords get the trailing underscore
  (`Move.java` → `move_.rs`), which removes the four false `○` generator rows. Header names what is
  not translated by design (`ffb-ai`, the Swing client). Regenerated: 2,100 ✓, 431 `~`, 383 `○`
  (86 outside `ffb-client-logic`), 35 `—`, step files 228 live / 122 dead twin. Every db / handler /
  net / admin / request class has a Rust file by name; whether it is connected is R5.
- **Audit finding refuted:** `T3_COVERAGE.md` and `FULL_MECHANIC_COVERAGE.md` are not stale docs;
  they are untracked outputs that every `ffb-parity` run rewrites.
- **Audit finding confirmed and closed:** `crates/ffb-engine/src/step/engine.rs` (3,583 lines, the
  pre-driver engine) was still on disk though no `mod` compiled it and `CLAUDE.md` called it
  deleted. Deleted.
- HISTORY (intro no longer claims more than is verified; rows for cert13, the 12-02 work and the
  review; 411 / 411 annotated; §O named model-level), README (replays "processed", JD-010 row,
  latest-cert pointer), PROGRESS_REPLAY_PROCESSING (O4 done), REPLAY_PARITY_PLAN (status),
  PARITY_STATE_HASH (a "what it covers today" section), DEAD_STEP_INVENTORY (stale banner),
  COVERAGE_REPORT (reports are cert-required), HARDENING_BACKLOG (Q4.3, Q4.6, Q6.3, Q6.5, Q6.6
  boxes), CLAUDE.md (dead twins, live queue, tracker legend).
- Not built: the deletion of an uncompiled file and doc edits need no gate; the next iteration's
  `cargo test` confirms the workspace still compiles.

**2026-12-02 19:50, R4.1 + R4.2a + one R4.4 finding.** `cargo test --workspace` (debug,
`../target-fix`): all green (engine 7,728, model 2,963, client 1,532, mechanics 1,174, protocol 882,
server 734, parity 80 + 90, replay 37; 0 failed).
- **R4.1 done.** How Java dispatches, read from `StepFactory.initialize` + `Scanner`: classes whose
  `@RulesCollection` is the edition or COMMON, and of two with one StepId the edition's own wins.
  No StepId is ambiguous in any edition; `CLOUD_BURSTER` and `TEST` have no class at all.
  Table, test, open list and `docs/DISPATCH_WORKLIST.md` (generated by
  `scripts/dispatch_worklist.py`: the open rows ranked by the Java-to-Java diff, with the size of
  the Rust twin against its Java class). **118 open: 1 pair of identical Java classes, 51 that
  differ by 1–20 code lines, 66 larger; DROP_FALLING_PLAYERS (`action/`) and WEATHER_MAGE
  (`mixed/`) have no Rust twin file.**
- **R4.4 `step_id_factory` confirmed and fixed.** `for_name` returned `None` for six Java names:
  `lookIntoMyEyes` (shadowed by a placeholder arm), `dropPileDriverPlayer` (typo with a space),
  `kickoffAnimation`, `kickoffResultRoll`, `kickoffReturn`, `nextStepAndRepeat` (no arm). Nothing
  in parity calls `for_name`; a saved game with one of these steps on its stack could not have
  been loaded (R5.4). Test `for_name_resolves_every_java_step_name_and_name_for_returns_it` runs
  over every name in the table.
- **R4.2a StepPrayer.** The table showed the one case where a BB2025 game got another edition's
  class: `make_step` built `bb2020::StepPrayer` for everything and that file branched on
  `game.rules`; `bb2025/step_prayer.rs` was a stub that applied no prayer. Java's two classes
  differ in the report only (and get per-edition factories). Now `bb2025/step_prayer.rs` is the
  bb2025 class, the bb2020 file has no bb2025 branch, and both call `hideDialog` first as Java
  does (neither did). Six tests from the Java class. **Gate still owed** (a prayer must fire in
  both editions); until then the item stays `[~]`.
- New tool: `scripts/cargo_quiet.py` (cargo with only errors, failures and totals; the workspace
  prints hundreds of warnings).

**2026-12-02 20:00, R4.2c: eleven bb2020 classes dispatched as Java does** (open rows 118 → 107;
`cargo test -p ffb-engine` 7,748 passed, 0 failed). Method in R4.2 ("rebuild the twin"); tool
`scripts/java_twin_diff.py`. Each twin replaced a stale file that had never run.

| Step (bb2020) | What Java's bb2020 class does differently from bb2025's | Was the difference in Rust before? |
|---|---|---|
| HANDLE_DROP_PLAYER_CONTEXT | nothing (identical code) | n/a |
| INIT_FOULING | no `CHECK_FORGO` on END_TURN | **no** (published in bb2020 too; only bb2025's forgo step reads it) |
| INIT_THROW_TEAM_MATE | no `CHECK_FORGO`; bb2020 `PassMechanic` through the factory | **no** (and the bb2025 mechanic was hard-wired) |
| ALWAYS_HUNGRY | `setPassUsed` for `setTtmUsed` | yes, as a `game.rules` branch (removed from the bb2025 file) |
| BLOCK_CHOICE | SKULL: attacker falls first, then the defender's state is restored | **no** (bb2025 order; the order of two model changes) |
| FALL_DOWN | three-argument `dropPlayer` (no Safe Pair of Hands) | yes, branch (removed) |
| HIT_AND_RUN | `isRooted` for `isPinned` | yes, branch (removed) |
| INIT_ACTIVATION | no `clearEyeGouge` | **no** |
| LOOK_INTO_MY_EYES | cancelled TTM action: `setPassUsed` for `setTtmUsed` | **no**: a hash-visible flag (`pass_used`) was wrong in bb2020 whenever a Look Into My Eyes player cancelled a throw-team-mate action; no suite reached it |
| MOVE | `isRooted` for `isPinned` | **no** (equal in effect while nothing is chomped in bb2020) |
| RAIDING_PARTY | `isRooted` for `isPinned` | **no** (same) |

**Gate (`scripts/gate.py`, seeds 1-20, heuristic, fresh JVM, in-repo jar):** bb2020 ogre, amazon,
goblin, underworld, orc v skaven; bb2025 human, lizardman; bb2016 dwarf v elf: 8 / 8 cells
20 / 20 steps and reports. Pushed (`3f…`, see `git log`).

Tests: every split test keeps its own edition in each file; new
`cancelling_a_throw_team_mate_action_spends_the_pass_in_bb2020`. Still owed per twin: a test for
the BLOCK_CHOICE order, MOVE and RAIDING_PARTY (need a chomped or rooted fixture).
Next by the worklist: MVP, BLOOD_LUST, BRIBES, SHADOWING, TAKE_ROOT, THROW_TEAM_MATE,
KICKOFF_RESULT_ROLL (bb2020), then the shared-class rows (R4.2b). **Found while reading the
diffs, not yet ported (no `game.rules` branch in the serving file): bb2020 INIT_END_GAME
(a conceded game is scored `winner + loser + 1` and publishes TOUCHDOWNS / TEAM_ID; bb2025
`max(winner, 2)`) and bb2020 PLAYER_LOSS (`countAdvancements` without bb2025's
`canSaveReRolls` offset).** Both sit behind a concession, which no suite plays (R3.6).

**2026-12-02 20:20, R4.2c batches two and three** (open rows 107 → 96).

Batch two, gated 17 / 17 cells 20 / 20 steps + reports (bb2020 human, orc, skaven, dwarf,
wood_elf, dark_elf, chaos, norse, ogre; bb2016 human, orc, wood_elf, skaven; bb2025 human, orc,
dwarf, amazon) and pushed:
- bb2020 TREACHEROUS: a throw-team-mate action spends the PASS; no PUNT arm. **Not in Rust before.**
- HAND_OVER, Java's COMMON `action.pass.StepHandOver` for bb2016 + bb2020: always ends the
  action; `canMoveAfterHandOff` is bb2025's. **Not in Rust before** (no bb2016 / bb2020 skill has
  the property, so no behaviour changed).
- bb2020 PUSHBACK: no PUSHED_ON_BALL. The twin shares `StepPushbackHookState` with the bb2025 file
  (`pub use`): every Stand Firm / Side Step / Grab / Take Root modifier downcasts to that one
  struct. **Rule for twins: a hook-state struct is re-exported, never redefined.** Its Side Step
  test needs `SkillId::SideStep` (bb2025's skill is the distinct `Sidestep`).
- **Live BB2025 fix:** Java bb2025 `StepPushback.pushPlayer` publishes PUSHED_ON_BALL, which
  `StepSteadyFooting` reads (`removeCatchMode = !value`); the Rust step never published it, so a
  Steady Footing player pushed onto the ball and keeping their feet would have swallowed the
  scatter. Test `push_onto_a_moving_ball_publishes_scatter_ball_and_pushed_on_ball`.
- bb2020 WINNINGS: branch moved into its own file (the twin was an orphan, not even in `mod.rs`).

Batch three, unit-green (engine 7,795 passed), gate pending:
- **PLAYER_LOSS, all three editions. The live bb2025 step was wrong against Java's bb2025
  class:** it defected on 1-2 (Java 1-3, `isPlayerDefecting`), counted `extra_skills.len()`
  (Java: `countAdvancements(all) - countAdvancements(position) >= 3`, STAT_DECREASE left out,
  minus 2 for a `canSaveReRolls` skill, dead players skipped) and took the home team when both
  conceded (Java: away). Ported; bb2020 = same without the offset; the bb2016 twin (current SPP
  >= 51) was already faithful apart from the team pick. Seven new tests.
- INIT_END_GAME bb2020 and bb2016: **both twins were already faithful ports** (bb2020
  `winner + loser + 1` plus TOUCHDOWNS / TEAM_ID; bb2016 "one more than the loser" and
  `handlePoisonedPlayers`), never dispatched and, for bb2020, not in `mod.rs`. Routed as they
  were. **Lesson: read the existing twin before rebuilding it; the `end/` twins are good.**
- CATCH_OF_THE_DAY: **the live bb2025 `mark_action_used` lacked Java's KICK_EM_BLITZ,
  KICK_TEAM_MATE and PUNT arms and the `allowsAdditionalFoul` guard**; fixed. bb2020 twin: a
  throw-team-mate spends the PASS, no PUNT.

Concession-only code (PLAYER_LOSS, INIT_END_GAME, WINNINGS' zeroing, MVP's extra award) is now
unit-tested per edition but still reached by no parity game: R3.6 owns that.

**2026-12-02 20:40, batch three gated and pushed; batch four committed, gate running.**
- Batch three (+ MVP per edition: bb2020 gives no extra MVP on an illegal concession, bb2016 has
  its own eligibility): gate 22 / 22 cells 20 / 20 steps + reports (12 bb2020, 5 bb2016,
  5 bb2025), pushed `18dc8d30e`.
- **Gates no longer block the loop** (user, 2026-12-02: "make sure the loop doesn't wait"):
  `scripts/gate_worktree.py` checks the main HEAD out in the scratch worktree `../ffb-gate-wt`,
  builds it into `../target-gate` and runs `gate.py` from the main tree; it runs in the
  background while the next batch is edited. Push a gated batch with
  `git push origin <gated commit>:cert13`, since HEAD is already ahead.
- Batch four (open rows 96 → 88; engine tests 7,816 passed): bb2020 BALEFUL_HEX and BLACK_INK
  (branches moved out of the bb2025 files), BRIBES (`isCoachBanned(modifiedRoll)` and
  `fBribesChoice = false` on a ban; the bb2025 file still carries the bb2016 path until that row
  is done), END_FURIOUS_OUTBURST (no CHECK_FORGO), STAND_UP (`isRooted`, throw-team-mate spends
  the pass, no PUNT), PLACE_BALL (no REVERT_END_TURN, `leave` keeps the move squares).
- **Not covered by the dispatch table: sequence generators.** Java has per-edition generator
  classes too (`generator/bb2016|bb2020|bb2025|mixed`), and several rebuilt twins still call
  `step::generator::bb2025::…` with a `rules` field (EndPlayerAction in END_FURIOUS_OUTBURST).
  New item **R4.2g**: the same table + test + worklist for `SequenceGeneratorFactory`.
- `play_bot.py --human-team <id>` starts a human v agent game with no dialog (server opens the
  game through `FFB_BOT_GAME`, the client joins game 1 with `-auth` and `-teamId`).

**2026-12-02 21:10, batch four gated (24 / 24 cells 20 / 20 steps + reports) and pushed
`3be7d1c3d`; batch five committed, gate running; batch six in progress.**
- Batch five: bb2020 HYPNOTIC_GAZE (gaze modifiers, victim hypnotised), END_FOULING (no
  CHECK_FORGO; `SNEAKY_GIT_CAN_MOVE_AFTER_FOUL` in the condition), SHADOWING (six edition
  branches moved), KICKOFF_RESULT_ROLL (overtime "blitz" → bb2020 BLITZ; **was bb2025's CHARGE**),
  THROW_TEAM_MATE (four branches moved; keeps the shared chain's parameters), INIT_BLOCKING
  (no USING_CHOMP, no CHECK_FORGO; **neither was distinguished before**).
- **Latent edition bug found in END_FOULING and fixed in the twin:** the shared step built its
  Move and Select sequences with `MoveParams::default()` / `..Default::default()`, whose `rules`
  defaults to BB2025, so a BB2020 game got BB2025 sequences from this step. **Rule for twins:
  every generator params struct gets `rules: game.rules`.** Other shared steps may do the same:
  `grep -n "Params::default()\|\.\.Default::default()" crates/ffb-engine/src/step/bb2025` is a
  worklist of its own (R4.2g).
- Batch six so far: bb2020 BLOCK_CHAINSAW. **Not in Rust before:** bb2020 always uses the plain
  `InjuryTypeChainsaw` (no `…ForSpp`), and the kick-back on the attacker is published as a
  DROP_PLAYER_CONTEXT, not wrapped in bb2025's STEADY_FOOTING_CONTEXT. Watch goblin bb2020 in the
  gate: the kick-back now takes Java's path.
- Deferred, each needs its tests split across three editions first: TAKE_ROOT (bb2020, bb2016;
  its `cancel_take_root_player_action` also carries a stale "move squares are not tracked" stub,
  `UtilServerPlayerMove::update_move_squares` exists), INTERCEPT (bb2020, bb2016), HAIL_MARY_PASS
  (bb2020), BRIBES bb2016, STAND_UP bb2016, INIT_KICKOFF / KICKOFF (mixed: the bb2025 file
  serves bb2016 + bb2020 without `updatePlayerStateDependentProperties` in InitKickoff and with
  the bb2025 `StateMechanic`).
- Open rows: 118 at the start, **82 now**.

**2026-12-02 21:40, batch six (unit-green, engine 7,836 passed; gate after batch five's).**
- bb2016 DROP_DIVING_TACKLER: the twin was faithful except one publish (PLAYER_ENTERING_SQUARE
  is the mixed class's); routed. bb2016 FOUL_APPEARANCE: the bb2016 failure path (hasBlocked +
  turnStarted + goto, nothing else) moved out of the mixed file into its own class, with its own
  five tests.
- bb2020 RESOLVE_PASS: deflection branch as Java has it. **New against the shared file:** when a
  deflection is also an outright catch, bb2020 moves only a bomb in this step, not the ball.
- TAKE_ROOT for bb2016 and bb2020: three classes now. bb2016: recoverTacklezones, no
  startedStanding, `setGoingForIt(false)`, no thrower on PASS_MOVE / HAND_OVER_MOVE, no
  KICK_EM_BLITZ arm. bb2020: no startedStanding, no SECURE_THE_BALL / PUNT_MOVE.
  **Still a stub in all three:** `cancel_take_root_player_action` does not call
  `UtilServerPlayerMove.updateMoveSquares` where Java does (MOVE and friends); not changed
  tonight because the client-view suites are frozen (cert14).
- Tool for twins whose copied tests are another edition's: `cut_tests.py` (scratchpad; replaces
  the `#[cfg(test)]` module of a file by another file's contents, read-then-write). Worth moving
  into `scripts/` if used again.
- **GUI finding (R5.10):** the generated bb2025 roster XML has no `<baseIconPath>`, `<portrait>`
  or `<iconSet>`, so a human sees no player icons. `play_bot.py` works around it with a private
  copy of the server files (`prepare_server_dir`, icons taken from the LRB6 roster of the race).
  The real fix is in `scripts/gen_java_parity_data.py` (and the Rust roster JSON), after cert14:
  a roster change is a cert-relevant data change.
- Open rows now: **77** (`docs/DISPATCH_WORKLIST.md`).

**2026-12-02 late evening, batches five and six gated; batch seven committed, gate running.**
(The clock times in the entries above ran ahead of the wall clock; order is what counts.)
- **Gates.** Batch five (`cfdcee6b3`): 30 / 30 cells, 20 / 20 steps + reports each. Batch six
  (`9c6a7d430`): 32 / 32 cells. Both pushed. Batch seven is gated at `c8a5899ca` (39 cells: 22
  bb2020, 11 bb2016, 6 bb2025 controls); the commits after it wait for the next gate.
- TAKE_ROOT bb2016 + bb2020 and BLITZ_TURN bb2020 (the bb2025 step used to delegate to the
  bb2020 class from inside; the driver builds it now).
- **bb2020 INIT_FEEDING / END_FEEDING.** The live bb2025 file had no BlitzTurnState block, so a
  bb2020 Blitz! turn never counted activations against its d3 + 3 limit and never wrote
  `kickoffSequenceActivationsCount` / `...Exhausted`. The existing twin had it; brought up to
  the live port (hide / show dialog, PlayerChoice prompt) and routed. END_FEEDING rebuilt from
  the live port without `checkForgo`. No suite reaches a second activation in a Blitz! turn
  (both agents end it), so this is unit-tested only: it joins R3.3.
- **bb2020 KICKOFF_SCATTER_ROLL, a real difference the gates never reached.** Java bb2020
  rolls d8 + d6 and reports BEFORE asking about Kick, shows `DialogKickSkillParameter`, halves
  the rolled d6 on yes, and writes the skill-use report when the scatter is applied. The shared
  file asked first and rolled a d3 (the BB2025 rule) for every edition. Ported from the Java
  class; the Kick answer rolls nothing. Master Chef rolls stay in this class for bb2020.
- bb2020 TRICKSTER (no pick-up choice, no `usingChomp`), THEN_I_STARTED_BLASTIN (the four
  bb2020 branches moved out of the bb2025 file), MULTI_BLOCK_FORK (stab group, `USING_STAB`
  consumed; moved out of the bb2025 file), FOLLOWUP (rooted, not pinned; no Taunt question),
  HAIL_MARY_PASS (no Safe Pass state; WILDLY_INACCURATE cascade; the bb2025 file is BB2025 only
  now, its bb2016 branch was dead since bb2016 builds its own class).
- bb2020 BLOOD_LUST: the Java class is textually the bb2025 one, so the twin wraps the bb2025
  struct; the edition lists live with the behaviour (`shows_bloodlust_action_dialog`), R4.3.
- **mixed INIT_KICKOFF and KICKOFF for bb2016 + bb2020.** INIT_KICKOFF now uses the mixed
  StateMechanic and calls `updatePlayerStateDependentProperties` after `startTurn` as Java
  does; KICKOFF does not set `TurnMode.KICKOFF` while waiting (only bb2025 has that branch).
  These touch every bb2016 / bb2020 game, so batch seven's gate is the test.
- **Tool:** `scripts/resolve_edition_gates.py IN OUT --is Bb2020` (twin) / `--not Bb2020`
  (serving file) resolves `game.rules ==` gates structurally and marks what it cannot simplify
  with `/*GATE*/`. It does not replace reading the Java-to-Java diff: KICKOFF_SCATTER_ROLL had
  two gates and four differences.
- Lesson kept: a copied test module tells you the edition differences the gates encode. For
  HAIL_MARY_PASS five copied tests failed under bb2020 and each failure was one Java difference
  (WILDLY_INACCURATE instead of FUMBLE, re-roll source not cleared, no reRolledAction on entry,
  no Safe Pass, no DONT_DROP_FUMBLE).
- Open rows now: **63** (118 at the start of the night).

**2026-12-02 22:10, batch seven gated after one red; batch eight re-gating after one red.**
Two reds tonight, both the same kind of mistake, and both worth more than the rows:

1. **A step row can be half of a pair (batch seven, bb2020 2 / 20).** The mixed `StepKickoff`
   does not set `TurnMode.KICKOFF` while it waits; Java's bb2020 and bb2016 `StepSetup` set it
   when the second setup ends. KICKOFF was routed, SETUP was still the bb2025 class. Fixed by
   routing SETUP for both editions (bb2016 also gets `checkNoPlayersInBoxOrField`). Gate at
   `e802e3cbe`: 39 / 39 cells, pushed.
2. **A step row can be coupled to the SHAPE OF ITS SEQUENCE (batch eight, bb2020 human
   15 / 20).** The bb2020 GO_FOR_IT, JUMP and MOVE_DODGE classes publish `INJURY_TYPE` and
   fail to the label the generator gives them. Rust runs BB2020 through the bb2025 generators
   with `rules` gates, and those still sent the three steps to a `STEADY_FOOTING` step, which
   without a `SteadyFootingContext` just continues. The unit is: the three classes + the
   Move, BlitzMove, BlitzBlock and Block sequences without that step for BB2020 (Java
   `generator/bb2020/*.java`) + every call site passing `rules` (seven did not:
   `scripts/generator_rules_audit.py`). Re-gating at `8aadd655a`.

**Consequence for the order of work (R4.2g moves up).** The rows left are not independent.
Before a row is routed, check (a) which parameters the Java class publishes that another
step's class reads (`TurnMode`, `INJURY_TYPE` vs `STEADY_FOOTING_CONTEXT`,
`DROP_PLAYER_CONTEXT`), and (b) which labels its sequence gives it in
`generator/<edition>/<Sequence>.java` against what `generator/bb2025/*.rs` builds for that
edition. Steps still publishing a `SteadyFootingContext` for an edition whose Java has no
STEADY_FOOTING step: DROP_FALLING_PLAYERS (bb2016 + bb2020, Java `action/block`),
SPECIAL_EFFECT, INIT_SCATTER_PLAYER, RIGHT_STUFF, STALLING / THROW_A_ROCK, ANIMAL_SAVAGERY
(mixed). bb2016 END_INDUCEMENT is coupled to bb2016 END_FEEDING / INIT_FEEDING (which
inducement windows are pushed at a turn's end), so those three are one unit as well.

Rows done since the last entry: bb2020 SETUP + bb2016 SETUP, bb2020 END_INDUCEMENT,
BREATHE_FIRE (linear in its sequence, so safe alone), SELECT_BLITZ_TARGET, GO_FOR_IT + JUMP +
MOVE_DODGE (JD-004's test moved to the bb2020 Jump class), INTERCEPT, MISSED_PASS.
**Open rows: 53.**

Tools added tonight (all in `scripts/`): `resolve_edition_gates.py` (now follows
`let bb2020 = ..` aliases, leaves the test module alone, keeps indentation), `drop_tests.py`,
`replace_in_file.py`, `cut_between.py` (the last two exist because a `python -c` rewrite
emptied two files; they read before they write), `gate_fail.py`,
`generator_rules_audit.py`. Shell arguments must not contain backticks (bash runs them).

Findings not acted on:
- bb2025 `StepGoForIt.findSkillReRollSource` also allows `TurnMode.BLITZ`; the shared
  `find_skill_reroll_source` allows REGULAR only (R4.4).
- `StepSelectBlitzTarget` (all editions): the CLIENT_USE_SKILL arms that push a sequence
  (BlackInk, BalefulHex, CatchOfTheDay, AutoGazeZoat in bb2020, ...) are not in the step; check
  where Rust dispatches them (R4.4).
- BB2020's END_INDUCEMENT twin still builds the bb2025 EndTurn sequence (it starts with
  FORGONE_STALLING, which Java's bb2020 generator does not have): sequence-shape work.

### 2026-12-03 02:00 — R4.2 batches nine to eleven, R5.2 GUI bridge (audit items 1-4)

Gated and pushed since the last entry: batch nine `60658a805` (42/42 cells) and ten
`09f5ee5df` (42/42): bb2020 PICK_UP, CATCH_SCATTER_THROW_IN, END_PASSING,
WISDOM_OF_THE_WHITE_DWARF, INIT_BOMB, PRAYERS, INIT_INDUCEMENT (card path not ported, R3.5),
PASS, INIT_MOVING.

**R5.2 / R5.10, GUI bridge** (`docs/GUI_COMMAND_AUDIT.md`; user reports from a played game):
- 2026-12-02: a human's Blitz never opened the target selection (`BLITZ_MOVE` decoded to a
  plain Move); the move-first declarations (foul, pass, hand-over, gaze, throw / kick
  team-mate, punt) and the one-to-one menu actions were not mapped. Fixed in
  `server_command_handler_factory.rs` (`blitz_declaration`, `player_action_to_choice`).
- 2026-12-03 `0a68a5684`, gated 14/14 cells × 20 seeds, all three editions: audit items 1-4.
  New engine actions `ChangePlayerAction`, `BlockKind`, `ThrowTeamMateCommand`; a deselect is
  `EndPlayerAction` in the six init steps; `DriverGameState::current_step_id`. Tests from the
  Java arms in each step. **Not played through the GUI yet**; `target/debug/ffb-server.exe`
  was rebuilt with the fixes. Audit items 5-11 are open.

R4.2 rows since batch ten (committed; gate eleven running when this was written): bb2020
END_MOVING (`UtilPlayer::is_next_to_gaze_target` added), END_SELECTING, END_BLOCKING,
BLOCK_ROLL. **Open rows: 40.** INIT_SELECTING bb2020 is next and is the large one: the Java
classes differ in the stalling check (bb2020 has none), CHECK_FORGO, Incorporeal and Zoat.

`replace_in_file.py`: `\n` is converted in NEW only, so an OLD that spans lines never
matches. Use Edit for multi-line replacements.

### 2026-12-03 02:45 — R4.2 gates eleven to fourteen, 40 → 20 open rows

Gated green and pushed (20 seeds a cell, heuristic agents, all classes):
- gate eleven `74029e7bf` 20/20 cells: bb2020 END_MOVING, END_SELECTING.
- gate thirteen `03d1b285d` 19/19: bb2020 END_BLOCKING, BLOCK_ROLL; bb2016
  BLOCK_BALL_AND_CHAIN, WIZARD, BLOOD_LUST, STAND_UP, PASS_BLOCK, MOVE_BALL_AND_CHAIN, BRIBES.
- gate fourteen `141463323` 19/19: bb2016 INTERCEPT; bb2016 + bb2020 SPECIAL_EFFECT; mixed
  SWOOP (bb2016 + bb2020).

Committed, gate fifteen running when this was written: mixed SWARMING and action/block
DROP_FALLING_PLAYERS (bb2016 + bb2020 each), WEATHER_MAGE moved to `mixed/inducements` (the
never-built bb2020 copy deleted), bb2020 END_THROW_TEAM_MATE, bb2020 INIT_SELECTING.

**Gate twelve was red and is the night's one retraction:** bb2016 BLITZ_TURN routed to its own
class stalled every Blitz! kick-off (seeds 4 and 19 of every bb2016 cell failed at step 0,
others at the last turn of a half with TurnMode left in BLITZ). Java's class leaves BLITZ only
on END_TURN, which reaches it through bb2016 END_FEEDING → Inducement(END_OF_OWN_TURN) →
bb2016 END_INDUCEMENT → the bb2016 EndTurn sequence. Those are still the bb2025 classes for a
BB2016 game, so the row is un-routed again (the ported file stays, with its tests).

Units that must be routed together (do not take a row of one alone):
- **bb2016 turn end:** BLITZ_TURN, END_FEEDING, INIT_FEEDING, END_INDUCEMENT, INIT_INDUCEMENT,
  END_TURN. Java's bb2016 END_FEEDING pushes ONE inducement window (END_OF_OWN_TURN) for every
  turn mode but PASS_BLOCK; Rust runs the bb2025 shape (opponent window, own window, PickMeUp).
- **bb2016 bomb:** INIT_BOMB, END_BOMB. Java's bb2016 END_BOMB has no hand-back of the acting
  player to the original bombardier, yet Rust needs one for parity (goblin bb2016 seed 4), so
  the hand-back lives somewhere else in Java's bb2016 chain: find it first.
- **bb2016 pass:** PASS, END_PASSING (INTERCEPT is routed; its twin is the gate-resolved
  shared file, the interceptor is still published the bb2025 way).
- **bb2020 Throw Team-Mate:** INIT_SCATTER_PLAYER, DISPATCH_SCATTER_PLAYER,
  END_SCATTER_PLAYER, RIGHT_STUFF, with a bb2020 `ScatterPlayer` generator (CRASH_LANDING, no
  STEADY_FOOTING step). The mixed SWOOP twin still publishes USING_SWOOP for the bb2025
  INIT_SCATTER_PLAYER; drop that with this unit.

Single rows left: bb2020 END_TURN (a 2,300-line shared file, about twenty edition gates, half
of them in forms `resolve_edition_gates.py` does not resolve), BLOCK_ROLL_MULTIPLE,
APOTHECARY, APOTHECARY_MULTIPLE, APPLY_KICKOFF_RESULT; bb2016 APOTHECARY.

Differences seen and not applied (each is Java-traceable, none reached by the suites):
- bb2020 INIT_SELECTING: `onlyMarkedAsStandingUp` is `isStandingUp() && currentMove ==
  MINIMUM_MOVE_TO_STAND_UP` (bb2025: `hasOnlyStandingUpMove()`); a Throw Team-Mate is refused
  on `isPassUsed()` (bb2025: `isTtmUsed()`). The folded Rust activation has neither test.
- bb2016 INTERCEPT: Java returns without a next action when there is no thrower; Rust gotos
  the failure label.

### 2026-12-03 03:40 — R4.2: the dispatch allow-list is empty (20 → 0 open rows)

`python -I scripts/dispatch_worklist.py` reports 0 rows and
`step/java_step_dispatch_open.txt` is empty: for every StepId × edition, `make_step_for`
builds the class of the package Java's StepFactory builds. 8,133 engine unit tests pass.

Gates (20 seeds a cell unless noted, heuristic agents, steps and reports identical):
- gate fifteen `d5bc1e6fd` 22/22 cells: mixed SWARMING, action/block DROP_FALLING_PLAYERS.
- gate sixteen `d662c6a17` 20/20 real cells (three more cells were roster names that do not
  exist, `shambling_undead` / `necromantic_horror`: step 0, java=None rust=None; the rosters are
  `undead` and `necromantic` and ran in gate seventeen): WEATHER_MAGE, bb2020
  END_THROW_TEAM_MATE and INIT_SELECTING, APOTHECARY bb2016 + bb2020.
- gate seventeen `e0fcd85db` 23/23: bb2020 BLOCK_ROLL_MULTIPLE, APOTHECARY_MULTIPLE,
  APPLY_KICKOFF_RESULT.
- gate eighteen `f1423a386` 25/25 (12 bb2016 cells): bb2020 END_TURN; the bb2016 turn-end unit
  (BLITZ_TURN, INIT_FEEDING, END_FEEDING, INIT_INDUCEMENT, END_INDUCEMENT) and bb2016 END_TURN.
- gate nineteen `d801f4655` 22/22 at **30 seeds** (14 bb2016 cells): the bb2016 pass unit
  (PASS, END_PASSING) and bomb unit (INIT_BOMB, END_BOMB). The mechanics fired, with equal
  counts on both sides (`python -I scripts/report_counts.py D:/ffb_scratch/gate/goblin_vs_goblin_bb2016_1.0`,
  30 games): passRoll 172 / 172, spellEffectRoll 197 / 197 (the bomb's effect rolls),
  interceptionRoll 31 / 31, argueTheCall 76 / 76, turnEnd 1017 / 1017.
- gate twenty `076f2d065` 20/20 at 30 seeds: the bb2020 scatter-player unit, the bomb
  clean-up, and the first R4.2g row (bb2016 SpecialEffect sequence).

**The four "coupled units" of the 02:45 entry, and what each turned out to need:**
- **bb2016 turn end.** Routed as one change. END_FEEDING and END_INDUCEMENT are shaped by hand
  to Java's classes: one END_OF_OWN_TURN window for every turn mode but PASS_BLOCK, which chains
  into the EndTurn sequence; no END_OF_OPPONENT_TURN window, no PICK_ME_UP, no hand-over of the
  playing team in END_INDUCEMENT (StepEndTurn flips it, as it always did), no turn-mode write,
  the defender id kept. With that chain BLITZ_TURN receives its END_TURN and the 02:45 stall is
  gone (seeds 4 and 19 of every bb2016 cell green).
- **bb2016 bomb.** The open question was where Java's bb2016 chain hands the acting player back
  to the bombardier. It does not, and does not need to: `UtilActingPlayer.changeActingPlayer`
  retires an outgoing THROW_BOMB player inactive only if he owns the Bombardier skill and has
  used it, so the catcher who re-threw stays active without any hand-back. The Rust port of
  that function has the carve-out since the goblin campaign, which made the hand-back in the
  shared END_BOMB redundant for BB2016. END_BOMB is the 1:1 port; INIT_BOMB explodes the bomb
  itself (Java's reversed `findAdjacentCoordinates` walk, the same as bb2025 RESOLVE_BOMB) and
  bb2016 END_PASSING pushes the three-step bb2016 Bomb sequence.
- **bb2016 pass.** END_PASSING is ported from the Java class (no Blood Lust continuation, no
  move after a pass, interceptor from INTERCEPTOR_ID, yards by the playing team even in a
  dump-off). PASS is the shared step with its gates resolved for BB2016.
- **bb2020 Throw Team-Mate.** The four scatter-player classes are the shared steps with their
  gates resolved for BB2020, routed together.

**Not every row is a re-port. Three kinds of twin exist now; the difference matters for R4.4 /
R4.6 and is not visible in the dispatch test:**
1. *Ported from the Java class* (read against it, differences applied, tests from the Java):
   the rows of the earlier entries, plus bb2016 END_FEEDING, END_INDUCEMENT, END_PASSING,
   END_BOMB, INIT_BOMB, BLITZ_TURN.
2. *Gate-resolved and then read against the Java diff, ungated differences applied by hand:*
   bb2020 END_TURN (no stalling / additional-assist / shadower reset, no Dodgy Snack removal),
   bb2016 END_TURN (dead later-edition code cut), APOTHECARY ×2, APPLY_KICKOFF_RESULT,
   BLOCK_ROLL_MULTIPLE (each class its own `generate_block_evaluation_sequence`).
3. *Gate-resolved only* (behaviour of the edition as the suites certify it, structure still the
   shared step's): bb2016 PASS, INIT_FEEDING, INIT_INDUCEMENT; bb2020 APOTHECARY_MULTIPLE,
   DISPATCH_SCATTER_PLAYER, INIT_SCATTER_PLAYER, END_SCATTER_PLAYER, RIGHT_STUFF. Known
   differences from the Java class that these still carry:
   - bb2016 PASS: Java's ACCURATE branch publishes the catch mode itself and continues with
     NEXT_STEP (the bb2016 Pass sequence has no label jump there); the twin follows the shared
     sequence.
   - bb2020 END_SCATTER_PLAYER: Java takes CRASH_LANDING and publishes no OLD_DEFENDER_STATE;
     the twin is still the bb2025 class and builds the bb2025 ScatterPlayer generator
     (`generator/bb2020/scatter_player.rs` has the Java shape and is not built by anything).
   - bb2020 DISPATCH_SCATTER_PLAYER: `hasSkillProperty` (Java) against the usable-skill test,
     and the USING_BULLSEYE / OLD_DEFENDER_STATE publishes Java does not make here (the comment
     in the file records why they were kept: ogre bb2020 seeds 5 and 55).
   - the mixed SWOOP twin still publishes USING_SWOOP for the scatter chain.
   These are the content of **R4.2g** (the sequence-generator table): the step classes are
   dispatched per edition, the generators that feed them are not yet.

**Also found:**
- `resolve_edition_gates.py` stopped at the first `#[cfg(test)]`, which in `step_end_turn.rs`
  is a test-only helper in the middle of the file: half the gates were silently left alone. It
  now cuts at the test module.
- The resolver substitutes a local alias (`let bb2025 = game.rules == ..`) by name inside the
  alias's block and so rewrites a path like `crate::step::bb2025::..` in that block. It leaves
  a `/*GATE*/` literal there, so grep for it after every run.
- Rebuilding a twin from the serving file deletes whatever else lived in the old twin: the old
  bb2020 `step_block_roll_multiple.rs` held the `generate_block_evaluation_sequence` both
  editions called. Check `cargo check` before the tests, and `git show HEAD:<twin>` for
  functions other files import.
- Each rebuilt twin carried the other edition's tests. They are split per file; where a test
  compared editions in one loop, each file keeps its own half. Tests that existed only for the
  other edition are dropped from the twin, not rewritten.

Scripts added earlier this night: `drop_lines.py FILE TEXT..` (remove every line whose stripped text equals TEXT;
do not use it on a line that ends a statement chain), and `cargo_quiet.py` /
`replace_in_file.py` no longer die on a cp1252 console (they hid test failures behind a
UnicodeEncodeError).

### 2026-12-03 04:10 — R4.2g started: sequence generators per edition

Java picks the generator class by edition through `SequenceGeneratorFactory`, as it picks
steps. Rust has no factory: each step names a generator module, most of them the bb2025 one
with a `rules` field. Two tools make that visible (both read-only):

- `python -I scripts/gen_generator_dispatch.py` → `docs/GENERATOR_DISPATCH.md`: the table
  Type × edition → Java class (93 rows) with the Rust file and how many non-test lines build
  it, and the worklist of bb2016 / bb2020 step files that build another package's generator,
  each marked **delegates** (the bb2025 generator hands over to the edition's module: a
  rename), **branches** (decides on `rules` inside) or **none** (one sequence for every
  edition: a real difference).
- `python -I scripts/find_edition_default_params.py`: push sites that build an edition-switched
  params struct without `rules` (its `Default` is BB2025).

Rows done (committed; gate twenty-one running when this was written, see RESUME HERE):
- **SpecialEffect, bb2016:** INIT_BOMB and WIZARD built bb2025's / bb2020's sequence (with
  PLACE_BALL, and STEADY_FOOTING for the bomb); now `generator::bb2016::special_effect`
  (SPECIAL_EFFECT, APOTHECARY, NEXT_STEP). Gated in gate twenty.
- **EndTurn, bb2016 + bb2020:** Java builds `generator.mixed.EndTurn`, the single END_TURN
  step. Four classes built bb2025's FORGONE_STALLING, STEADY_FOOTING, PLACE_BALL,
  APOTHECARY(HIT_PLAYER), CATCH_SCATTER_THROW_IN, END_TURN for those editions.
- **Bomb, bb2020:** END_PASSING built bb2025's six steps; now the three-step bb2020 sequence.
- **ScatterPlayer, bb2020:** the bb2020 generator (no STEADY_FOOTING; PASS_DEVIATES and
  CRASH_LANDING to INIT_SCATTER_PLAYER). **The bb2020 crash landing was never implemented**
  (the field was stored and unused): a player thrown without tackle zones who comes down in
  an empty square is dropped and scatters once more. Ported in INIT_SCATTER_PLAYER,
  DISPATCH_SCATTER_PLAYER (`CRASH_LANDING = !oldPlayerState.hasTacklezones()`, the plain Swoop
  property test, no Bullseye) and END_SCATTER_PLAYER, with tests. No suite throws such a
  player today, so the gate can only show it broke nothing: it needs a squad (R3.7).
- **Move, Pass, bb2016:** PASS_BLOCK, END_FEEDING and END_PASSING built the bb2025 generators,
  which branch for BB2020 only, so BB2016 got the BB2025 shape; now `generator::bb2016`.
- **Five sites without the edition:** bb2020 END_PASSING (animosity re-try), bb2020
  END_SELECTING (parameter-less foul, rooted-gaze Select), bb2020 LOOK_INTO_MY_EYES, mixed
  SELECT_BLITZ_TARGET_END ×2. Seven sites are left, all in classes only BB2025 builds.

**Gate twenty-one (`73a6d0f67`, 30 seeds) was red on two cells and is the second retraction
of the night:** bb2020 goblin and snotling 0 / 30, every game at its first THROW_BOMB; the
other 24 cells green. Cause: the bb2020 Bomb generator was switched while the Rust bb2020
`StepInitBomb` still left the explosion to BB2025's RESOLVE_BOMB step, which the three-step
sequence does not have. Java's bb2020 class explodes the bomb itself. Fixed by porting that
(blood spot, bb2020 SpecialEffect sequences in the reversed adjacent walk, BOMB_EXPLODED) with
a test, in the commit after the red one; gate twenty-two covers it. **Lesson: a generator and
the steps it lists are one unit, like the step units of 02:45.**

Also in gate twenty-two: the shared END_KICKOFF step and the end-player-action helper ask
`sequences::end_turn_sequence_for(rules, ..)` (BB2016 / BB2020: the single END_TURN), and
the BB2020 BlitzMove sequence lost a PLACE_BALL Java's class does not have.

**Gate twenty-two `883835a28`: 31 / 31 cells at 30 seeds, pushed** (bb2020 goblin, snotling
and goblin v ogre among them: the bb2020 bomb with the three-step sequence is green). It
covers every R4.2g row above. A closing gate over all 29 bb2016 and 40 bb2020 rosters plus
ten bb2025 ones (20 seeds) ran on the head `a328a70e9`: **79 / 79 cells green**, steps and
reports identical (one bb2025 cell ends a game at a stock-Java exception Rust mirrors, as
before). That is the night's evidence for R4.2 + R4.2g on the mirror cells of the two
editions that changed; cross, star and skill cells have not run on this build (cert15).

**Gate twenty-four `23e0fa571`: 43 / 43 (all 40 bb2020 rosters, 20 seeds), pushed.** Two more
types off the agreement list: the BB2020 Foul and Move sequences list SET_DEFENDER
unconditionally, as Java's bb2020 generators do (`ActivationSequenceBuilder::
set_defender_always`). **Gate twenty-five `59d9d0152`: 17 / 17 at 30 seeds** (the bb2020
rosters that throw team-mates): the BB2020 ThrowTeamMate sequence has the BB2020 activation;
its builder had not been told the edition. **Gate twenty-six `6b08a9197`: 42 / 42** (all
bb2020 rosters): the same for the BB2020 Block activation (block stays on the list for its
tails). All pushed. **Nine types left**: block, blitz_block, select,
treacherous, throw_keg, raiding_party, catch_of_the_day, black_ink, baleful_hex.
`FFB_GEN_DIFF=<file>` on that test writes the two step lists of each. Of these, `select`'s
extra FOUL_APPEARANCE is deliberate (it stands in for bb2020's SelectBlitzTarget sequence,
which the one-command blitz of the agents never builds) and goes when blitz target selection
is a sequence of its own; block and blitz_block are the STEADY_FOOTING / FALL_DOWN tails
(read `activation_sequence_builder.rs` on why the move-sequence copies could not simply be
dropped, then check whether that still holds now that GO_FOR_IT, JUMP and MOVE_DODGE are
bb2020 classes).

**The 20 "branches" pairs, measured.** `step/generator/edition_agreement.rs` builds, per
type, the bb2025 generator's sequence for `rules = Bb2020` and the bb2020 generator port's, and
compares step ids and labels: **13 of 16 types differ** (pass, multi_block, look_into_my_eyes
agree). The bb2025 generators keep STEADY_FOOTING / CHOMP steps for BB2020 in block,
blitz_block, throw_keg, throw_team_mate; blitz_move has a PLACE_BALL the port lacks; five
special-action generators differ in the activation's BoneHead label; black_ink in a
FOUL_APPEARANCE. The test carries the list and fails when a type leaves or joins it. It does
not say which side is Java (the bb2020 ports never ran): each row is "read
`generator/bb2020/X.java`, make the bb2020 module equal it, point the BB2020 steps at it,
gate". Extra steps that no-op are invisible to the parity gate, which is how these survived.

Evidence that the routed mechanics fire (`scripts/report_counts.py`, equal on both sides):
bb2020 goblin v ogre, 30 games: throwTeamMateRoll 115, rightStuffRoll 104, scatterPlayer 334,
prayerRoll 9, kickoffOfficiousRef 2. Not fired by any gate tonight, so closed by unit test
only: the bb2020 crash landing, the bb2016 wizard's SpecialEffect sequence (no wizard was
cast in bb2016 human v halfling), bb2016 Kick-off Return, Pass Block moves.

### 2026-12-03 evening — R0 closed, R4.2g closed but for Select, two source checkers

**R0.1.** cert14 view-cross ended 4,012 / 4,012; the skill ledger ran on the cert14 exe
(8,354 mirror / cross / star jobs + 121 skill squads); `skill_parity_check.py`: 410 / 411
ruleset skills fire, bb2016 Multiple Block missing (R3.1), as in cert13. Manifest and README
name cert14 (`f65cf18ae`).

**R4.2g, the generators.** Every BB2020 sequence is now built by the port of Java's bb2020
generator class, and the bb2025 generators carry no BB2020 branch (a BB2020 game is handed to
the bb2020 module at the top of `build_sequence`, as Java's factory would). What that changed
in a BB2020 game: Treacherous / Raiding Party / Baleful Hex / Catch of the Day / Throw Keg
have a plain BONE_HEAD (no GOTO_LABEL before it); Black Ink rolls FOUL_APPEARANCE; Block and
BlitzBlock have the FALL_DOWN / DROP_FALLING_PLAYERS tails and no STEADY_FOOTING or CHOMP
step; Look Into My Eyes' BLOOD_LUST has no failure label; a null defender id is no parameter
(the ports passed an empty string, which StepSetDefender stores as an id). The ports were
fixed where they were not Java: the second DROP_FALLING_PLAYERS of Block / BlitzBlock carries
its label (the ball-and-chain GO_FOR_IT of BlitzBlock jumps to it), MultiBlock passes the
block targets with their kind, Select always passes BLOCK_TARGETS.
- **bb2016 Pass**: the sequence is Java's (no RESOLVE_PASS step; GOTO_LABEL_ON_END =
  END_PASSING) and `bb2016/pass/step_pass.rs` picks the catch mode of an accurate pass
  itself, sends a saved fumble to the end label and publishes PASS_DEVIATES, as
  `bb2016/StepPass.java`.
- **bb2025, found by the checker**: the Bomb sequence had a RECHECK_EXPLODE_SKILL step and
  InitBomb published SKIP for it; neither exists in the Java this project is measured
  against (removed from the sequence; the step file is dead and owed to R4.6). ScatterPlayer
  passed PASS_DEVIATES and the TTM dispatch could deviate (bb2020 leftovers; Java bb2025 does
  neither). EndPlayerAction did not pass RESET_FOR_FAILED_BLOCK. Block / BlitzBlock passed a
  MULTI_BLOCK_DEFENDER_ID nobody set.
- `scripts/check_generator_ports.py` compares every generator with its Java class from
  source: **76 of 77 equal**. The one left is `bb2025/Select` (RESUME HERE, step 2).
  `step::generator::edition_agreement` stays as the guard on the hand-off (`KNOWN = select`).

**R4.2c, the steps.** `scripts/check_step_parameters.py` reads all 350 Java step classes of
the dispatch table and their Rust files and compares the parameters accepted (`setParameter`
and `init`) and published, the report classes and the injury types. Keys only Java had, all
ported with a test from the Java lines:
- bb2025 Steady Footing: a ball carrier who keeps their feet clears the pending catch mode
  (`removeCatchMode && hasBall`); it was left as "deferred".
- RightStuff (bb2020, bb2025) publishes THROWN_PLAYER_STATE after restoring the state.
- CatchScatterThrowIn (bb2020, bb2025): with the Spiked Ball option (or
  droppedBallCausesArmourRoll) Java rolls `InjuryTypeStab(true)` for the player under a
  dropped ball, drops them on a broken armour and publishes INJURY_RESULT. Rust pushed the
  apothecary sequence and rolled nothing. (bb2016 already had it.)
- bb2020 StallingPlayer drops the player itself and publishes INJURY_RESULT; it published a
  SteadyFootingContext, which no BB2020 sequence consumes.
- EndBlocking (bb2020, bb2025) took the multi-block targets from PLAYER_ID; Java (and Rust's
  own BlockRollMultiple) use TARGET_PLAYER_ID, so the list was never filled and any stray
  PLAYER_ID was swallowed.
- KickTeamMateDoubleRolled built an InjuryResult by hand; it runs
  `handleInjury(InjuryTypeKTMCrowd)` now and restores the DEFENDER's state, as Java.
- bb2020 InitBomb: the dead SKIP publish is gone.
28 differences are recorded in the script's `KNOWN` table with their owner: R5.1 (fields of
client commands the engine's `Action` lacks), R3.3 (Quick Snap moves), R3.1 (bb2016 Multiple
Block), R3.4 (Igor), and four that are the same thing under another name. None of the ported
branches is reached by a cert suite (no Spiked Ball, no stalling check, no multi-block pile
driver, no steady-footing ball carrier in the right order), which is why the certs were
green without them: they are closed by unit test, and are candidates for the R3 "options"
suite.

**R4.5.** The checker's dice column (Java rolls in the class, Rust never uses its rng) found
the three rng-less `drop_player` sites of that item: DropDivingTackler (bb2016 and mixed) and
DropActingPlayer use the full `dropPlayer` port now (a Ball and Chain player takes its injury
roll instead of being placed prone).

**R4.3, a third checker.** `python -I scripts/check_skill_behaviours.py`: for each of the 94
Java skill behaviours with step hooks, what it publishes, reports, injures with and whether
it rolls, against the Rust behaviour file plus the Rust file of the hooked step. 0 open, 11
tracked (bb2016 Swoop, R3.7; the canAddStrengthToPass offer on a Hail Mary Pass). Ported:
- bb2025 Stand Firm, Take Root and Monstrous Mouth publish BALL_KNOCKED_LOSE false and a null
  catch mode when the push is avoided (marked "deferred, no Rust plumbing" until now): a
  Strip Ball against a player who stands firm no longer leaves the scatter pending.
- A saved Hail Mary BOMB fumble publishes CATCHER_ID null and clears the mode (bb2025).
- bb2020 Hail Mary Pass, saved fumble: Java's bb2020 PassBehaviour offers the Pass-skill
  re-roll, asks no team re-roll, and then (its SAVED_FUMBLE arm sets GOTO but the closing
  block still runs) puts the ball on the PASS coordinate and goes on like a missed pass.
  Rust jumped to the failure label with the ball at the thrower. Ported literally; if this
  is a Java defect it belongs in JAVA_DEFECTS.md with a fix flag, not in a silent deviation.
42 of the 94 behaviours have no Rust file of their own in their edition's package (the
logic sits in the step or in another edition's behaviour file): that is the file-per-edition
half of R4.3, still open; what they DO is now checked.

**R4.6, a measured size.** `python -I scripts/method_census.py --write` →
`docs/METHOD_CENSUS.md`: of the 6,166 non-trivial methods of the 2,531 Java classes that
have a Rust file, 67 % have a Rust `fn` of the same name (79 % weighted by statements; steps
87 %, handlers 96 %, client state and reports 99 %, `server/util` 46 %, `server/admin` 26 %,
`server/net` 45 %, `GameState` 4 %). A missing name is not proof of missing logic (helpers
get folded into callers), so it is a worklist ordered by size, not a verdict; its top rows
that are real are the R3.3 kick-off placements (`handleSolidDefense`, `handleExtraReRoll`),
`AbstractStep.handleConcedeGame` (R3.6) and the server classes of R5.

Gates (20 seeds, steps and reports identical): BB2020 special actions on three star cells
`8097256d4` (raidingParty 35 / 35, thrownKeg 22 / 22 reports on both sides); BB2020 Block /
BlitzBlock on 20 cells `87dcfe3e9`; bb2016 Pass + the BB2020 hand-offs on 23 cells
`2e354c3f0`; the bb2025 clean-up on 27 cells across the three editions `e6b85c4c2`.

### 2026-12-03 17:30 — the skill tables against the Java skill classes (fourth checker)

`python -I scripts/check_skill_properties.py --rust-only`: for each of the 426 (Java skill
class, edition) pairs, what the class registers (`registerProperty`, cancelled properties,
`registerConflictingProperty`, `registerRerollSource`) against the Rust tables in
`ffb-model/src/enums/skill_id.rs` (`properties_for`, `conflicting_properties_for`,
`reroll_sources_for`). **0 only in Java, 0 only in Rust, nothing tracked as known.** What it
found, all fixed in the table with a test (`bcdd9b2d2`, `6ad89085e`, `7592522e9`):
- **Sure Feet carried `canMakeAnExtraGfiOnce`**, which is Burst of Speed's property: a Sure
  Feet player was offered a third rush and lost the skill by taking it. No roster of a cert
  suite moves far enough with Sure Feet to have shown it.
- bb2025 Pogo: cancels `makesJumpingHarder` and `canAttemptToTackleJumpingPlayer`, and has no
  failed-rush property (that is Pogo Stick, bb2016 / bb2020).
- bb2016 Blood Lust and bb2020 A Sneaky Pair register nothing; Pump Up the Crowd per edition.
- Re-roll sources per edition: bb2025 Monstrous Mouth is no CATCH source (bb2016 / bb2020
  are); bb2020 The Ballista has no KICK_TEAM_MATE; Kick's punt re-rolls, Brawler's
  SINGLE_BOTH_DOWN, Pro's SINGLE_DIE_PER_ACTIVATION and Lord of Chaos' SINGLE_BLOCK_DIE are
  bb2025 only. The bb2020 block roll names `ReRollSources.BRAWLER / PRO` directly, as
  `bb2020/block/StepBlockRoll.java` does; its Rust file had the bb2025 dialog code sitting
  unreachable behind early `return`s (230 lines), now deleted.
- Conflicting properties of Leap, Shadowing, Steady Footing, Diving Tackle, Frenzy, Multiple
  Block and On the Ball added (in a game Java consults only Grab's, the Side Step canceller's
  and Brawler's; the rest decide skill assignment).

**R4.6, what the compiler and two scans found** (`ab01aee0b`, `759b7249f`, `602cae8b8`):
- `unreachable_code` warnings: seven tails behind an early `return` / `continue`, all bb2025
  code in a file that serves one edition now (bb2016 Pass, bb2020 ApothecaryMultiple,
  RightStuff, ApplyKickoffResult, bb2025 ApplyKickoffResult's old Solid Defence,
  bb2025 ApothecaryMultiple, MoveBallAndChain). The engine builds with none left.
- Step parameters only Rust accepts, 146 → 117. Gone: six variants nothing ever built
  (ARM_BAR_PLAYER_ID, DT_REROLL_ASKED, FEED_ON_PLAYER_CHOICE, ORIGINAL_BOMBARDIER,
  SHADOWER_WAS_PREVIOUS_DEFENDER, USING_SHADOWING: step state in Java, never parameters) and
  nine arms no step of the edition can feed (bb2025 DEFLECTION_SUCCESSFUL: only bb2020
  `StepIntercept` sets the flag in Java; bb2016 IN_SELECT, OLD_PLAYER_STATE,
  GOTO_LABEL_ON_SAVED_FUMBLE, USING_MODIFYING_SKILL; bb2020 USING_CHOMP, JUMPED); bb2025
  InitScatterPlayer lost the BB2020 `deviate` / `crashLanding` code.
- The 117 left are of three kinds, none a leftover: Java `PassState` / skill-behaviour state
  that Rust carries as a parameter (PASS_RESULT, INTERCEPTOR_ID, USING_MODIFYING_SKILL, …),
  END_TURN / END_PLAYER_ACTION that Java's `Init*` steps take through `AbstractStep`, and the
  agents' folded commands (IN_SELECT, the USING_* kinds of EndMoving). A mistake to avoid: a
  "Rust-only" key can be Java's key under another name (HAIL_MARY_PASS_FLAG = HAIL_MARY_PASS,
  now an alias in the checker; known rows 28 → 25).
- bb2016 / bb2020 `step_apothecary.rs` were the bb2025 step with its gates resolved, and so
  still ran **Getting Even** (any serious injury by an attacker whose position has a keyword
  the defender can get even with; inert only because the bb2016 / bb2020 rosters carry no
  keywords), the bb2025 raise from `raisePositions`, and the Regeneration team re-roll
  answer. Read against `bb2016/StepApothecary.java` and `bb2020/StepApothecary.java`: the
  tail is `handleInjurySideEffects` + NEXT_STEP and nothing else; `rollApothecary` cures the
  poison unless a knock-out becomes a stun (Rust skipped the cure for every KO, also the
  crowd-push one that goes to the reserves); the bb2020 declined-apothecary report carries
  the casualty modifiers. 290 lines less per file, tests from the Java. Open in both: the
  Igor / Mortuary Assistant offer and `USE_IGOR` (R3.4), the apothecary type of the command
  (R5.1).
- Still to do in this vein: the same method-by-method read for the other twins that came
  out of `resolve_edition_gates.py` (R4.2 step 1; the next Log entry has the worklist).

### 2026-12-03 18:15 — R4.2 step 1: the twins read against their Java class

`python -I scripts/twin_similarity.py` is the worklist: for each bb2016 / bb2020 step file
with a bb2025 file of the same name it compares how similar the two RUST files are with how
similar the two JAVA classes are. A twin far closer to the bb2025 Rust file than its Java
class is to the bb2025 Java class is the bb2025 step with its gates resolved, not a port.
152 twins; at a gap of 0.2 it listed seven. Done tonight, each with tests from the Java:

| twin | what was not the edition's class |
|---|---|
| bb2020 `StepApothecaryMultiple` (`03a0eb1cf`, `5374c08d9`) | Regeneration was rolled up front (bb2025); Java applies each result and THEN rolls, a failed roll of a regular player waits for the Mortuary Assistant (`DialogUseMortuaryAssistantsParameter`, CLIENT_USE_IGORS). The declined-apothecary report was written before the coach had answered. `handleInjurySideEffects` never ran (no raise after a multi-block kill). Getting Even, position-choice raise and the team re-roll of a Regeneration are bb2025. |
| bb2020 `StepBlockRollMultiple` (`753063868`) | Pro was re-rolled without its own roll (`useReRoll(PRO)`: 3+ in BB2020; a failed one uses up the die); after a team re-roll every source is gone; Brawler keeps the other skill sources; the single-die source is the UNUSED skill's; Hatred is bb2025. |
| bb2020 `StepInitScatterPlayer` (`a7b9f344c`) | Rewritten from the Java: a kicked player with a throw scatter walks to the target first (`kickPlayer`; over the line = crowd), a swoop needs only its direction, the thrown player stands on the last pitch square also when he goes to the crowd; Bullseye, SPP injury types, swoop re-roll, USING_SWOOP, OLD_DEFENDER_STATE are bb2025. |
| bb2020 `StepBlockRoll` (`7592522e9`, `f57dfa152`) | The dialog code of bb2025 behind early returns, the Hatred command, `removeAdditionalAssist`; the Savage Blow arm never falls through to a fresh roll. |
| bb2016 / bb2020 `StepApothecary` (`ec6bd1784`) | See the entry above. |
| bb2016 `StepIntercept` (`6ceb2b6a7`) | A success clears `outOfBounds` and leaves the ball in flight (stopping it is bb2020 / bb2025); the report's bomb flag is THROW_BOMB only; CATCH re-roll source from the edition's table. |
| bb2016 `StepPass` (`c0f76a36f`) | Read line by line: the live logic already was the bb2016 class's (the out-of-range pass, the inverted `bombAction`, one report per roll are measured parity facts and stay). Removed: modifying skill, Safe Pass answer, PASSING_DISTANCE publish. |

Left on the list (gap ≥ 0.15): bb2016 `StepEndTurn` (0.88 / 0.61, 550 Java lines), bb2020
`StepApplyKickoffResult` (0.92 / 0.73, 615), bb2016 `StepInitInducement`, `StepStandUp`.
None of the corrected branches is reached by a cert suite (no Pro on a multi-block, no Igor,
no kick over the side line), so they are closed by unit test; they are candidates for the
R3 "options" suite.

**A report difference older than tonight, found by gating a star cell on 20 seeds instead of
the suite's one:** dwarf + Grim Ironjaw bb2025 seed 17 (cert14's build shows it too). Rust
committed Break Tackle right after the roll; Java's `dodge()` commits it at its very end and
only for SUCCESS, i.e. AFTER the pre-emptive "Diving Tackle can make this dodge fail" re-roll
offer has returned. The re-rolled die was judged with the skill already used and without
Java's WOULD_NOT_HELP report; a later dodge of the same activation would have had no Break
Tackle. Fixed in `bb2025/move_/step_move_dodge.rs` with a test (`2f4524cde`).
- A wrong turn on the way, kept here so it is not taken again: Java's "try BT + DT before
  reroll" guard reads `getUnusedSkillWithProperty(player, canAddStrengthToDodge) != null`,
  and that overload returns an `Optional`, never null. So the check runs for EVERY player: a
  roll Break Tackle saves from the Diving Tackle sets `fUsingBreakTackle`, gets no re-roll
  offer, and Break Tackle is NOT marked used (the mark goes by property and finds only
  Incorporeal). Narrowing it to Incorporeal, as the line reads, made dwarf v orc + Grim seed 5
  red (a re-roll offer Java does not make; found by `gate_worktree.py --commit` bisect,
  fixed `07b24e80c`).
- Same cell, seed 18, also older than tonight: bb2025 `StepApothecaryMultiple` builds
  `regenerationFailedResults` from two groups, the players who cannot roll to save from an
  injury first, then those who can. Rust kept the block order, so with a Troll and a Black
  Orc down the cas-roll reports came in the other order (`5ec1da263`).
Lesson for R8: the star and skill suites run ONE seed per cell. Six Grim Ironjaw bb2025
cells are 20 / 20 on steps and reports on `5ec1da263`.

**`scripts/star_seeds.py`, first sample (180 star cells × 20 seeds on the cert15 build):
179 green, 1 red.** Renegades + Withergrasp Doubledrool v nippon bb2020 seed 15: Java's
`WatchOutBehaviour` is the same `AbstractDodgingBehaviour` as Dodge, so a risky push (chain
push, side line, own half on the first turn) asks the coach whether to use Watch Out!; Rust
asked for Dodge only and applied Watch Out! silently. Fixed in `mixed/step_block_dodge.rs`
with a test (`1f93359e9`; three Withergrasp cells 20 / 20). cert15 was frozen before this
fix: a star cell with Withergrasp can be red there for this reason. A second sample (up to
900 cells, same verdict log) runs on the head build until 07:00.

Also after the freeze, gated green (20 + 10 cells): bb2020 `StepApplyKickoffResult` without
Charge / Dodgy Snack / the bb2025 Solid Defence choice (`f5aefca85`); bb2016 `StepEndTurn`:
the NO_PLAYERS_TO_FIELD drive, the bribes question put again after a failed bribe, no Star
of the Show (`199a2b4f3`, `718c6ab8d`). bb2016 `StepEndTurn` still wants the full
method-by-method read (its executeStep is restructured around measured parity facts).

Gates (20 seeds, steps and reports identical): 28 cells `ec6bd1784` (undead, necromantic,
nurgle, khemri, vampire in bb2016 and bb2020), 24 cells `a7b9f344c` (goblin, ogre, halfling,
snotling, underworld: throw and kick team-mate, swoop), 8 Grim Ironjaw bb2020 cells
`5374c08d9` (halfling v necromantic: 23 regeneration rolls and 63 apothecary reports on
both sides; the ninth cell of that run, bb2025 dwarf, is the seed-17 difference above).

Gates: 29 cells on `20e715dde`, 24 cells on `bcdd9b2d2`, 30 cells on `ab01aee0b` (three
editions, 20 seeds, steps and reports identical).

### 2026-12-04 night: the second star-seed sample (900 cells × 20 seeds), 15 reds, all closed

`scripts/star_seeds.py` on the head build of 2026-12-03 evening: **884 of 900 cells green**
(the 16th red is the Watch Out! cell of the first sample). Every red was read to its cause;
eleven causes, nine in the engine and two in the heuristic agent. None is visible on the one
seed the star suite plays, and cert15 (frozen at `5ec1da263`) has none of the fixes.

Engine (each with a test from the Java class):
- `4a476d6bd` StepTentacles (bb2020, bb2025): a held mover publishes COORDINATE_FROM = null;
  Rust rolled Shadowing for a player the Tentacles had just held (Maple Highgrove, 2 cells).
- `f2991da8f` StepJuggernaut publishes all of `initPushback`: Strip Ball knocks the ball
  loose on a Juggernaut push (Ivan Deathshroud bb2025, Setekh bb2016).
- `f2991da8f` bb2025 StepInitSelecting: a gaze with no victim still runs `checkForStaller`
  on its GAZE_MOVE declaration, and the deselect resets the flag (Count Luthor, Eldril).
- `db5eedc75` Prayer player selection: Java's loop bound `min(amount, available.size())` is
  re-read while the list shrinks, so 3 wanted of 3 or 4 eligible picks 2 (Bad Habits).
- `545a08df3` StepPass (bb2020, bb2025): the saved fumble of a thrown bomb publishes
  CATCHER_ID = null (bb2016 already did); the old target caught a bomb that was gone.
- `ad0f61424` Blast It!: `PassState.usingBlastIt` is `game.using_blast_it`, set by
  StepMissedPass, read by the catch modifiers, cleared by a failed catch or a bounce, null
  again when a pass sequence is built. Rust always passed null (Barik Farblast).
- `9fa5ebaf4` Injury modifications re-check the armour with `getArmourWithModifiers` and the
  edition's rule; the base value hid Crushing Blow against a defender with modified armour
  (Mighty Zug). `FFB_MOD_PROBE=1` prints the modification and its verdict.
- `7afbcbdc4` StepResolvePass (bb2020, bb2025): PASS_ACCURATE is true on Java's one branch
  only; Rust counted a completion for an accurate pass to a catcher without tackle zones.
  Found on a difference with NO report and NO die: one `completions` counter in the hash.

Heuristic agent (the Rust mirror of Java's parity agent):
- `2c959ca65` `Features::build` walks home roster then away roster as Java's
  `Features.snapshot`. Two players on one square is a state both engines reach; the later
  writer wins the occupancy raster, and the coordinate HashMap made that winner change from
  run to run (halfling + Bigfist bb2016 seed 4: 2 green, 1 red on one build).
- `b9b44fb2b` `pass_weight` reads the BASE passing-distance table as Java's
  `BallMoves.basePassingDistance`; the bb2025 PASS_TO_PARTNER override made the Rust agent
  score a Swift Twins pass at no range modifier (2 cells).

Re-check on `b9b44fb2b` (`D:/ffb_star/bin/ffb-parity-seeds3.exe`): **all 16 red cells of
both samples 20 / 20, steps and reports** (`verdicts_red_recheck.log`); workspace tests
pass; `check_step_parameters.py --java-only` 0 differ, `check_generator_ports.py` 76 / 77;
regression gate 28 cells without stars (three editions, 20 seeds) 28 / 28.
A third sample (the rest of the star schedule, same verdict log, new build) runs until 07:00.

Third sample, first ~170 new cells on `b9b44fb2b`: 4 reds, four more causes, each cell
20 / 20 after:
- bb2025 StepJump: a FAILED leap (also one whose re-roll was declined) has published JUMPED,
  so StepShadowing stands down (Grak v Anqi Panqi seed 17).
- bb2025 StepInitSelecting: the Shot to Nothing skillUse report follows the declaration's
  stallerDetected (Gloriel Summerbloom seed 12, reports only).
- Blast It!: Java clears the bonus in `bounceBall`, not in `scatterBall`; the first port put
  it in the wrong one (Barik v Morg seed 8).
- bb2016 StepDivingTackle: "minimum roll without Break Tackle" is against AGILITY once the
  use-strength modifier is out of the set; Rust kept strength, so the two minimums were
  always equal and the "only to force Break Tackle" question was never put (Slibli v Morg
  seed 14).
- bb2020 StepMoveDodge: Java's failure arm removes the Break Tackle modifier only
  `if (pDoRoll)`, so the Diving Tackle re-check report (roll 0) keeps it, name and minimum
  (Dribl v Maple Highgrove seed 9, reports only; gate only, no unit test).
- StepJump (bb2020, bb2025): a leap roll of 1 publishes COORDINATE_FROM = null (the leaper
  is put back); Rust published nothing and bb2020 Shadowing rolled from the stale square
  (Anqi Panqi v Helmut Wulf seed 14). Two existing unit tests asserted the non-Java behaviour
  and were corrected.
Sample closed at 07:00 on 2026-12-04: **1,456 of 4,012 star cells judged** over the three
samples, 25 RED lines, all 25 cells 20 / 20 on the head (`verdicts_red_recheck.log` for the
first 16, single gates under `D:/ffb_scratch/red/v*` and `r1255`, `r1332`, `r1375` for the
rest). 2,556 cells of `jobs3/w1.txt` are not judged yet; the last ~400 judged ran on
`b9b44fb2b`, before the six later fixes.

**cert15, 07:00:** mirror 330 / 330, cross 4012 / 4012, star 4012 / 4012, skill 121 / 121 —
all game suites green on `5ec1da263`; view-mirror 330 and view-star 4012 green with coverage
OK; view-cross 484 / 4012, stopped at 07:45 by the STOP files (delete them before resuming).
No manifest, ledger or README change was made for cert15.

The third sample kept running on `b9b44fb2b`'s exe, so later RED lines can repeat these
four causes: re-gate a red cell on the head before reading it.

How each was localised, for the next sample: `report_diff.py` for the first differing
report; `FFB_DICE_TRACE=1` (Java prints the caller chain of every die) when the dice differ
without a report saying why; `statediff_step.py --step N+1` when hashes agree at N and the
post-hash differs; `FFB_DEC=1` (JPICK / RPICK, JPICKED / RPICKED) then `FFB_CANDSUM=1` and
`FFB_CAND=<k>` when the state agrees and the agents choose differently; and the same seed
three times before anything else when the reports are identical (a flake is a HashMap).

Open from this sample, not fixed: the catch step still skips Java's Blast It! dialog after a
failed catch (`successfulWithBlastIt`, `usingBlastIt == null`), and bb2020 / bb2025
StepResolvePass sends an accurate pass to a catcher without tackle zones as
CATCH_ACCURATE_PASS_EMPTY_SQUARE where Java sends CATCH_MISSED_PASS when the catcher id is
set. Both are read differences, no seed shows them yet.

### 2026-12-04 evening: the bridge removed, the star schedule resumed on two workers

`star_seeds.py` got `--mask`, so two workers run on disjoint cores and job files (ten cores,
about 6 cells a minute together). 2,556 cells were left at 17:25; the first 294 of them ran on
`seeds4` (`afb3ca7c5`), the rest on `seeds5` (`9cccfe8c7`). Reds so far, each 20 / 20 on the
head afterwards:

| cell (seed) | cause | commit |
|---|---|---|
| amazon + Dribl and Drull v high_elf + Akhorne bb2025 (9); undead + Skrull v slann_fumbbl + Dribl bb2025 | A Sneaky Pair's +1 went on the armour roll AND the injury roll of a foul / stab; Java's injury modifier has `noneMatch(affectsEitherArmourOrInjuryWithPartner)` on the armour modifiers | `ee007fee2` |
| lizardman + Quetzal v goblin + Fungus bb2016 (15) | cancel lookups read the union of the editions' skill tables: bb2016 Ball and Chain "cancelled" Fend. `UtilCards::*_in(player, rules, ..)`, 15 engine call sites | `9cccfe8c7` |
| bretonnian + Karla v old_world_alliance_ogre + Cindy bb2025 (19) | bb2025 StepSteadyFooting with a success label published END_TURN = false for ANY player; Java only for the acting team. It undid a bomb's turnover | `9cccfe8c7` |

Other changes:
- `6d1b41ec0` StepResolvePass (bb2020, bb2025): an accurate pass to a declared catcher
  without tackle zones publishes CATCH_MISSED_PASS / CATCH_BOMB (one of the two read
  differences of the night; both modes take the same arm of the catch step).
- `8399b91db` **the blitz bridge**. A survey showed the agents already send Java's commands
  in bb2020 / bb2025 (ActivatePlayer -> BLITZ_SELECT -> SelectBlitzTarget, SelectPlayer,
  Block). A probe in the bridge arm of StepEndSelecting and in the FOUL_APPEARANCE(IN_SELECT)
  copy fired 0 times in 50 games (nurgle, goblin, ogre, vampire; bb2020 and bb2025). Removed:
  the hand-built activation + FOUL_APPEARANCE + DUMP_OFF + `blitz_used` in both
  StepEndSelecting twins (now Java's `case BLITZ`), the copy in `generator/bb2025/select.rs`
  (which now always passes BLOCK_TARGETS, as Java), `in_select` in the mixed and the bb2016
  StepFoulAppearance, both KNOWN lists. Gate: 13 cells x 20 seeds in three editions.
- The other read difference stays open and belongs to R3.2: the catch step skips Java's
  Blast It! dialog after a failed catch. Java reaches it only when the thrower's coach
  DECLINES the Blast It! re-roll of the Hail Mary scatter without "never use"
  (`usingBlastIt == null`); both agents always use it.

A lesson for the next union-table bug: `SkillId::properties()` is the union over the
editions and is wrong wherever the classes differ; `properties_for(rules)` is Java. The
remaining callers of the union are worth a pass (R4.3).

**gnome + Cindy Piewhistle v dark_elf_league_fumbbl + Roxanna bb2020 seed 7, closed.** Three
causes in one game, all from two players on one square: a rooted Treeman (home_10) "moved",
the Shadowing dark elf (away_03) followed him into the square he never left. (1), (2) agent:
a blitz victim's tackle zones come from his own state, and the marked opponent on a square is
the first in roster order, as Java's `ActivationDriver.blockTargets` / `Features`. (3)
engine, bb2020 and bb2025 StepPushback: the player a push moves is Java's `state.defender =
fieldModel.getPlayer(startingSquare)`, the LAST to arrive on the square, on the first push as
on a chain push. Rust took the block's defender for the first push, so Java pushed away_03
and Rust home_10. Found with a temporary probe in `FieldModel::set_player_coordinate` (who
arrived when) next to `FFB_DRIVE_TRACE=1`. Cell 20 / 20, eight regression cells 20 / 20. No
unit test for (3); the cell is its gate. Still a single-occupant read: the agent's `carrier`
(one id from `player_at(ball)`); Java treats every player on the ball's square as carrier.

**20:05, same evening.** 2,086 of 4,012 star cells judged; the workers now run
`ffb-parity-seeds6.exe` (`da13b12f5`; re-gate a red on the head before reading it). They were
stopped 18:38-19:32 at the user's word (memory). Four more causes, each cell 20 / 20 after:

| cell (seed) | cause | commit |
|---|---|---|
| chaos_pact + Morg v halfling + Maple bb2025 (6) | the no-target deselect did not reset stalling (Java `resetStalling()` in each deselect arm): a staller who declared a Throw Team-Mate and gave it up was thrown at | `7e64c9e65` |
| ogre + Scrappa v khemri + Count Luthor bb2025 (3) | StepEndTurn (bb2020, bb2025): Star of the Show's re-roll was granted BEFORE startHalf and wiped by it; Java starts the half first | `7e64c9e65` |
| nippon + Grak v snotling + Scrappa bb2025 (11) | InjuryTypeTTMHitPlayerForSpp read the Stunty table; Java gathers no injury modifiers there (the variant without SPP does) | `7e64c9e65` |
| halfling + Grak v khemri + Wilhelm Chaney bb2025 (8), reports only | the modified injury context was a whole clone; Java's `newContext` copies no casualty roll or serious injury | `b11ba026d` |

Seen in two gate logs and not looked at: `UNHANDLED_STEP: SWARMING turnMode=SWARMING` (snotling)
and `UNHANDLED_DIALOG: SELECT_KEYWORD` lines from the Java harness. The games match, so both
agents skip the same thing; they belong to R1.2 (every unhandled dialog gets a mirrored rule).

**21:40, same evening.** 2,412 cells judged at 21:00. Five reds in that batch: one already green
on the head (necromantic + Count Luthor v dark_elf + Kiroth bb2020), two fixed, two OPEN.

| cell (seed) | cause | commit |
|---|---|---|
| slann + Hemlock v goblin + Ripper bb2016 (9) | bb2016 StepStab dropped the victim through the rng-less `drop_player`: a stabbed Ball and Chain player gets Java's InjuryTypeBallAndChain roll (two dice) in `UtilServerInjury.dropPlayer` | `1881d8a69` |
| nurgle + Guffle v goblin + Morg bb2025 (6), reports only | two chompRemoved reports in the other order: Java reports by iterating a `HashMap<String, Boolean>` keyed by player id. The engine now orders by Java's HashMap rule; the harness (two id spaces) compares a run of them as a multiset, like prayerEnd | `55159ef32` |

**OPEN 1: slann + Zolcath v halfling + Grombrindal bb2025 seed 8, step 27 (state only, reports
identical).** away_04 (a Treeman, prone) holds Break Tackle from Wisdom of the White Dwarf,
declares a Blitz, fails the stand-up roll and the action ends. Java keeps the temporary skill
(`,t1` in the state string), Rust removes it in `cleanup_granted_skills_on_deselect`
(`util_server_steps.rs`, reached from EndFeeding) because `acting_player.acted()` is false.
Java's `UtilActingPlayer.changeActingPlayer` has the same `if (!actingPlayer.hasActed())`
guard and the same enhancement name, so in Java `hasActed()` must be TRUE there: something on
the failed blitz path sets hasMoved / hasBlocked / hasTriggeredEffect / a used skill / forgone
that Rust does not. Not found by reading StepStandUp, StepSelectBlitzTargetEnd, StepEndMoving,
StepRemoveTargetSelectionState. Next: print the five flags from ParityRunner at each step
(harness only, `mvn package`, run WITHOUT `PARITY_CP`) and compare with Rust at step 28.

**OPEN 2, a question for the user: goblin + Scrappa v black_orc + Grak bb2025 seed 11.** Java
HANGS: after a Kick 'Em While They're Down foul by Grak with an apothecary roll, StepReferee is
current with `injuryResultDefender == null`, executes nothing and sets no next action
(`step/action/foul/StepReferee.java:97`); the harness ends the game as `stuck_step`. Rust
parks at the same step with the same state hash (`no_prompt`). `comparator.rs` counts an
aborted game as a match only for the documented pairs in `MIRRORED_JAVA_CRASH` (a Java
EXCEPTION mirrored by a Rust stop), so this is red. To make it green: (a) find why the
parameter does not reach StepReferee and record it in `JAVA_DEFECTS.md` (next free number
JD-011), (b) add "java stuck_step, rust no_prompt" to the mirrored pairs. (b) changes what a
suite certifies, so it waits for the user.

D: was cleaned at 20:50 (user: remove temporary files that are no longer needed): raw output
of cert9-cert13, old probe and gate roots, about 100 old frozen builds. Kept: cert14, cert15,
the live star_seeds files, the replays, the BC data. Rule saved to memory.

**OPEN 2, more (21:35).** It is not Kick 'Em While They're Down: it is the JD-002 situation
(`JAVA_DEFECTS.md`), a foul on a PRONE BALL AND CHAIN player, whose armour is broken without
a roll. JD-002 is the variant where the referee hook reads the null armour dice and throws
(`java_crash`, Rust `stalled`, a mirrored pair). Here the victim's team has an apothecary: the
report stream ends foul, injury (no armourRoll), apothecaryRoll, and StepReferee then has
`injuryResultDefender == null`, runs no hook and sets no next action, so Java hangs instead of
throwing (`stuck_step`, Rust `no_prompt`, same step, same state hash). Three cells so far, all
goblin at home on seed 11 (v black_orc + Grak, v renegades + Grashnak, v wood_elf +
Swiftvine); the cert15 exe gives the same result, so it is old. The cert suites' own seeds do
not reach it (cert15 star 4012 green). Still waiting for the user on whether the pair
"java stuck_step, rust no_prompt" counts as a match like a mirrored crash; these three cells
stay red in `verdicts.log` until then and do not hold up cert16.

### 2026-12-04 late night: R4.2i + R4.2j, the bb2016 blitz in Java's commands (`403c6d017`)

- Refuted while reading: "the harness sends ACTING_PLAYER, CLIENT_BLITZ_MOVE([]), CLIENT_BLOCK
  and the block is answered at StepInitMoving". The empty CLIENT_BLITZ_MOVE fails isValidMove and
  is dropped; the CLIENT_BLOCK is answered by bb2016 StepInitSelecting and dispatches BLOCK.
- R4.2h's arms accepted an empty path; fixed in all six with tests.
- Gate: 35/35 heuristic (5 seeds x 7 cells), random bb2016 orc + human 10/10, reports identical.

### 2026-12-04/05 night: R4.2k (`eb931d5a9`)

- bb2020 / bb2025 StepInitSelecting no longer continues a blitz on its own: the second pass
  waits, the CLIENT_BLOCK arm (new in Rust) dispatches BLITZ. Gate 65/65 + random 15/15, blitz
  counts equal. Not reached in the gate: Gored by the Bull (Grashnak, 5 seeds); unit tests hold it.

### 2026-12-05 early: R4.3a Blood Lust, and two regressions of R4.2i / R4.2k (`75bbabd49`, `03593d16f`)

- R4.3a's vampire gate went red; the committed head was red the same way and the frozen cert15 exe
  green, so the cause was R4.2i / R4.2k, whose gates had no Blood Lust team. (1) bb2016: Java's
  phase-2 CLIENT_BLOCK does not mark the heuristic plan fired; after a failed Blood Lust the next
  move prompt replays the plan and blocks. (2) bb2020 / bb2025: the Blood Lust move-stack debt was
  not settled by the blitz's first command now that it lands in StepInitSelecting.
- Lesson: a change to the activation flow is gated on teams with negatraits and Blood Lust
  (vampire) in all three editions; a 135-game, 45-cell wide gate went green after the fixes.

### 2026-12-05 day: R4.5 closed

- Each finding read against the Java first. Fixed (one commit each, test from the Java line):
  prayers, XML `<rule>`, nine rng-less drop sites, the client jump flag, E1, E2/E10, E3, E4, E11.
  Gates 5 seeds each, all identical with reports: drop sites 40/40, Treacherous + vampire / ogre
  ×3 editions 50/50 (Hakflem's stab fired once, same report line both sides), E3 20/20 (Blitz and
  Quick Snap kickoffs in them), E4 40/40 (Chainsaw in goblin mirrors, Furious Outburst 8 / 8),
  E11 25/25.
- Refuted from the scans: bb2020 canStillJump (already Java's), the dead ttm `apply_to` (gone
  with R4.2), E3's "30 sites" (29 are test setup), E4's "~15 sites" (26 of 32 are `markUsed` in
  Java and right).
- A stale exe nearly gave E4 a false green: the first E4 gate ran the E3 build (exe 4 minutes
  old, edits newer). Rebuilt, re-ran. Check the gate's "built N min ago" against the last edit.
- Next: R4.6 (stub-marker sweep).

### 2026-12-05: R4.6a-e, R7.1/R7.2, R2.1a-f

- R4.6a-d closed, R4.6e partly (e1-e3 open sub-items). R7.1 and R7.2 closed (injury context port).
- R2.1a-f: six new state-hash parts, both engines, one commit each with a unit test, smoke on a
  fresh jar each. Two found real engine differences at once: R2.1e `home_first_offense` default
  (every start state), R2.1f the deselect reset (`change_player_action_to_none` kept strength,
  hasJumped, wasProne; ported `ActingPlayer.setPlayerId(null)` 1:1). After each fix 30/30.
- R2.1g1, g2, h, Q1.6b, Q1.4b: R2.1 closed. Jar for the head: `D:/ffb_star/bin/ffb-ai-r21h.jar`.
- R2.2a: the EVENTS verdict (37 pairs at first). R2.2b: 12 more pairs, each a real emit gap
  found by the new verdict and fixed at the report site (list in the R2.2 entry). Smokes 60-70
  games each, parity / reports / events all identical. One slip: the injury-pairing commit left
  event_compare's own unit test red; fixed in the next commit. Run the whole workspace before
  every commit, including after a harness-only change.
- R2.2b continued and closed: skillUse, confusionRoll, dodgeRoll, five roll kinds and the
  pitch invasion bridged from their reports (hand-built emits deleted), scatterPlayer at the
  report sites, E7. R2.2 closed with 57 pairs.
- R2.3 closed: step-stack digest in the gate; it found the bb2025 kick-off sequence gap (labels,
  jump, BLITZ_TURN; stray APOTHECARY steps) and the PlayerAction events moved to the bridge
  (gaze moves had none). Smoke 80/80 on parity, reports, events and stacks.
- R2.4 waits for the user's word on a mirror suite run (suites are milestone runs). Next day-sized
  work: R3 / R4 items.

### 2026-12-05 weekend loop: R5.3, R5.8, R5.2, R5.9, R5.5a/b1; unique seeds

- User: "One unique seed per run". `scripts/seed_alloc.py` hands out never-played ranges from a
  locked counter (D:/ffb_scratch/parity_seed_counter.txt); every gate / worker draws fresh seeds
  and names them in its verdict (`95ae98d7d`). All smokes below ran on fresh seeds from 1000001.
- R5.3 timer (a, b, c), R5.8 talk commands to 55 of 65 (Roll with R5.9), R5.2a sounds (BB2025
  sites; `51cb139e1` ... `5bf3a37bc`).
- R5.9 dice (`661cb8af4`, `56566e909`): Fortuna / EntropyPool / AES ported with Java-printed
  known answers; GameRng carries DiceRoller's test-roll queues; the server's games roll on the
  server's Fortuna; client entropy feeds it; DiceCategory family re-ported; 42 category sites.
- R5.2b-d (`70b890f34` ... `a8eff61ce`): Mascot / Pro re-roll sources (the engine had no
  Mascot), StepInitSelecting deselect + CLIENT_CONFIRM in bb2025 / bb2020 (flow gate 60 games
  in all three editions; it found the chainsaw-roll event gap), hired stars / mercenaries
  forwarded with serverRemovePlayer, infamous staff (addStaff), the rest closed on evidence.
- R5.5a (`dadcef2fe`): PasswordChallenge was an empty holder; MD5 challenge / response ported,
  seven placeholder sites replaced. R5.5b1 (`1b85b6ed7`): /admin/* mounted, its commands act.
- D: cleanup: star_seeds run dirs (6.4 GB), cert15 outputs and frozen pair, seeds6 probe exe.


### 2026-12-05 R3 afternoon

- R3.1 (`9ef82e1b3`) bb2016 Multiple Block in both agents (Log above).
- R3.2a (`4cce4cb53`) the coverage-bias branches that already existed, recorded. R3.2c E13: no
  Throw / Kick Team-Mate declaration without an adjacent throwable team-mate, both heuristics.
- R3.2d (`1f26f3752`) Diving Catch declared under the bias. Engine: bb2020 / bb2025
  StepCatchScatterThrowIn took one diver and kept home as control team when both teams declared
  (Java :143-164); the bb2020 / bb2025 Hail Mary hook emitted no PassRoll event (EVENTS red).
- R3.2e (`6693d976e`) Pile Driver declined under the bias.
- R3.2f (`340de152b`) Blood Lust change under the bias. Engine: a changed action owed the
  deferred move-stack discard and ate the vampire's path (Block -> Move, Blitz -> Move); bb2025
  StepEndBlocking handed the action to the Move sequence (Java :241 passes none). Harness clears
  the answered Blood Lust dialog (Java never hides it; DIALOG_LOOP_CLEARED on bb2020 blitzes).
- R3.3a (`990cea979`) Charge players chosen. R3.3c (`a17464896`) kick-off Blitz turns played:
  both harnesses' turn guards lifted for TurnMode BLITZ under the bias, the runner logs turn-0
  activations. Engine: bb2016 StepBlitzTurn lost its label; StepEndMoving in all three editions
  passed its field where Java passes endPlayerAction = true (Blitz! activation count missing
  after a turnover).
- R3.3d (`e5efc43eb`) Quick Snap played. Engine: handleQuickSnap ported 1:1 in bb2025 and
  bb2020 (waits, TRAP_DOOR re-push, exhausted reports); ActivationsCount arguments swapped.
- Every item: workspace tests, gates with and without the bias on fresh seeds, all green before
  the commit; jars r25 ... r32 deleted as superseded (r33 current).

### 2026-12-05 R3 evening

- R3.3b (`5afe6cd63`) Solid Defence chosen and re-set-up (bb2025). R3.3c Kick-off Return
  (`6b956126c`) and Pass Block window (`3a4072777`) played under the bias; R3.3e (`69ceda940`)
  bb2016 StepApplyKickoffResult placed no player on CLIENT_SETUP_PLAYER (Java :154-158), fixed;
  R3.3f (`7b4d841c2`) High Kick played; R3.3g (`271d14935`) bb2016 Perfect Defence / bb2020 Solid
  Defence re-set-up played.
- R3.2g (`31c1fe230`, `dd1e881e6`, `6cc8df8d2`) re-roll sources: Pro / Mascot taken; bb2025
  StepApothecaryMultiple dropped a regenerated casualty; bb2016 / bb2020 showed no
  DialogReRollParameter; `use_reroll` had no Lord of Chaos branch (ported, gate with Lord Borak
  45/45, the re-roll in 42 games).
- R3.2h (`464379bd7`) Secure the Ball offered by the client rule; R3.2j (`8fe1ba1b3`) dump-off
  with no receiver thrown at an empty square.
- R3.2i (`09b68f8f1`) Piling On declined: a declined Piling On spent a team re-roll, and the
  defender's dropPlayer parameters were lost on the dialog's early return (no ball bounce
  either way). Refuted on the way: "no squad fields Piling On" (three bb2016 squads do).
- R3.7 (`f2d9f7f30`) closed by the earlier user rulings plus a gate: Eye Gouge, Indomitable,
  Putrid Regurgitation fire; Insignificant has no Java behaviour; every positional fielded.
- R3.2b / R3.2 closed (Leader reported 53 times in 15 bb2016 human_sk games).
- Jars r33 ... r48 deleted as superseded (r49 current); every gate root removed after use.

### 2026-12-05 night: R3.4e5 closed

- `7d5b1d757` Riotous Rookies: the two open reds were not rookie code. Seed 1005201 (bb2025
  goblin v snotling) parted on the dice after a foul: the Looney's Dirty Player from Intensive
  Training is valued "0" (the bb2025 class has no default) and Rust's variable modifier added 0,
  where Java bb2016 / bb2025 register a static +1 (bb2020 alone is variable). Seed 1005246
  (bb2020 ogre v goblin) was event-count-only: the Ball and Chain crowd-push GOTO dropped the
  off-pitch scatter's event, in both the mixed and the bb2016 step. Tests red without the fix,
  then green. Gates: red seeds green, fresh 90/90 with 2M gold + bias, smoke 75/75.
- Refuted on the way: "Rust's ActingPlayer keeps Really Stupid used across activations" (the
  missed confusion roll was a different die after the injury roll, not a skipped hook).
- Tooling lesson: a probe exe built from a HEAD that dropped a purchase-list entry no longer
  matches a jar built with it; the game parts at step 1. Rebuild with the same list as the jar.
- Jars r23, r58, r59 deleted (r60 current, cert14 pair kept); gate roots rk4-rk10, rkt*, the
  rookie traces removed.

### 2026-12-05 night: R3.5 cards closed (a-f)

- R3.5a `bda2f6f25` card model (short name, type, phases, description; Gikta remains in play).
- R3.5b `ba3b0d38a` bb2016 StepInitInducement offers playable cards, pushes the Card sequence.
- R3.5c `212ebc470` activation / deactivation enhancements, ReportCardDeactivated, Lucky Charm
  by property source.
- R3.5d `2379419bb`, `fd5110142`, `adf35752c`: FFB_CARDS fixed hands both harnesses, agent card /
  target / substitution rules; engine bugs found by the card gates: Lucky Charm in
  handleInjury, bb2016 turn-end card order, card-effect temporary skills, Custard Pie owner
  team, Illegal Substitution set-up. All 24 cards gated green (55 + 10 + 6 games).
- R3.5e `64ecd41ac` CardDeck.build + StepBuyCards purchase; the buy gated up to the draw
  (JD-003): 10/10 identical prefixes.
- R3.5f closed by R2.1d (cards already in the hash).
- Refuted on the way: "lizardmen" is not a bb2016 team name (it is `lizardman`); a failed Maven
  build left a stale jar that `cp` froze as r61 -- check Maven's exit before freezing a jar.
- Jars r60-r62 deleted (r63 current); every gate root removed after use.

### 2026-12-05 night: R3.6 game options and endings closed (a-e)

- R3.6a `3b71a9324` FFB_GAME_OPTIONS in both harnesses + `scripts/options_gate.py`; batches
  1-3 (one option per cell, skill squads, 5 fresh seeds): engine bugs StepApothecaryMultiple
  events, bb2025 ask-after kick-off scatter event, bb2025 Saboteur stale state (`a027c3e6f`),
  the Poisoned card effect.
- R3.6b `3b71a9324` FFB_CONCEDE; bb2020 end game ASSIGN_TOUCHDOWNS.
- R3.6c `4c86ebb52` an overtime tie ended the game in all three StepEndTurn ports; the
  shoot-out and the golden goal were then counted equal in both engines (bb2016, bb2020,
  bb2025). The same commit has R3.4f's bb2016 `usePredefinedInducements` (the buy dialog is
  still asked). Smoke 15/15.
- R3.6d closed without a change: the timeout is wall-clock only in Java, so the headless
  harness cannot reach it (R1.3).
- R3.6e green in the batch.
- Not reachable for want of a squad (R1.3): Piling On bb2020 / bb2025, Brawler / KTM / Ball
  & Chain / Animal Savagery bb2016, TTM bb2020.

### 2026-12-06 night: R5.4a and R5.4b closed (server game state in Java's JSON)

- R5.4a `84c000f92`: `FFB_GAMESTATE_DIR` in both harnesses (Java GameState.toJsonValue at each
  activation and dialog; Rust DriverGameState::to_json_value at each activation); step base
  (stack top first, IStepLabel values, StepResult); `scripts/gamestate_check.py`.
- R5.4b in six commits: every step id of three editions writes Java's keys (fixture test) and,
  on 22 games, Java's values. bb2020 / bb2016 edition classes by two parallel agents in disjoint
  directories (both reported, diff reviewed: additions only), shared structs by hand.
- Engine fixes the comparison found (tests from the Java): StepKickoffAnimation listened to
  KICKING_PLAYER_COORDINATE instead of KICKED_; bb2025 StepBlitzTurn and mixed StepPassBlock
  rebuilt themselves instead of re-pushing the instance; bb2020 / bb2016 StepApothecary called
  passedRegeneration; mixed StepSwarming lacked limitingAmount; StepMissedPass doRoll default.
- Jar r67 (adds the dump) current, r66 deleted; gate roots gs* removed.

### 2026-12-06 / 12-07 night: server features (R5.5b2-b5, R5.6a-d2, R5.7b5, R5.8)

All server-side, each with tests from the Java class; workspace tests green at every commit
(engine 8419, server 790 -> 801); the engine untouched, so no smoke run.
- `/backup/*` mounted (`ef934dc25`), `/admin/backup` (`9b0619a8e`), `/admin/logfile`
  (`3a968582c`), `/admin/forcelog` + `/admin/loglevel` on a ported DebugLog (`154088d23`),
  `/admin/redeploy` + `/redeploy` talk (`799cc7e26`), `/reset_state` talk (`97e317ae4`).
- Bugs found and fixed: two game statuses (a socket-closed pause never seen, the games-info
  row by name instead of Java's type string so the admin list never matched, `333488238`);
  `ServerCommunication.close` removed the session before SocketClosed ran (no leave, no
  pause, `281b5dd7c`); the request processor never ran, and with Java's retry the markings
  and team loads had to end as Java does on failure (`4d91e7892`); markings loaded and
  dropped on update / join / start (`7465b53b0`, `1ff6f666e`); standalone games were never
  test games (`b7c201d8b`).
- Server properties as Java's main loads them (ini + override, `55db80ff1`): test mode,
  spectator cooldown, `client.*` user settings, redeploy settings. Run from
  ffb-java/ffb/ffb-server, the server now reads Java's server.ini (server.test=true).
- Left open, not started: DebugLog command logging (send sites hold the game cache; needs a
  lock-safe "game started" view), the FFB_* settings onto Java keys, StepEndGame's server
  tail, the FUMBBL requests.
- Later the same night: GUI audit items 9 (Indomitable / Lord of Chaos choices), 6 (Bribery
  and Corruption re-roll), 11 (stale end turn ignored; the apothecary type through an optional
  `Action::UseApothecary` field, `644e387f7`, smoke 15/15, seeds 1007013-1007027); every one
  of the 56 decode arms now has a test (30 had none); a factory test that raced the started
  request processor fixed (`8bf9a4b57`). `neverUse` (Blast It) would need a field on
  `Action::UseSkill` (266 sites): left.
- `gui_check.py --games 2` on the head (`771589b0a`, debug ffb-server, Java's server.ini now
  read): 2/2 games PASS (amazon v chaos, chaos dwarf v dwarf; no panic, no client exception,
  nothing undecoded or unanswered); `--bots heuristic` 1/1 PASS (the bot path, end-game tail
  from the bot loop).
